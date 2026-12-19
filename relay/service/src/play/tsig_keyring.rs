use std::net::IpAddr;

use common::curia;
use hickory_proto::rr::TSigner;

use super::{PlayTsigKeyId, PlayTsigSigned};
use crate::config::PlayDnsConfig;
use crate::play::PlayError;

/// The TSIG keys for zone transfers and NOTIFY: the shared key, and any secondary's own.
///
/// A secondary with its own key may transfer only with that key; one without uses the
/// shared key. A transfer must come from the secondary's own address as well.
pub struct PlayTsigKeyring {
    shared: Option<TSigner>,
    // Indexed as `dns.secondaries`; `None` where a secondary has no key of its own.
    per_secondary: Vec<Option<TSigner>>,
    // Each secondary's `transfer_from`, in canonical form.
    transfer_from: Vec<Vec<IpAddr>>,
}

impl PlayTsigKeyring {
    pub fn new(dns: &PlayDnsConfig) -> Self {
        let shared = dns.tsig.as_ref().and_then(|tsig| match tsig.signer() {
            Ok(signer) => Some(signer),
            Err(e) => {
                curia::error!("Play TSIG key is unusable. Zone transfers with it are refused.", { "error": e.to_string() });
                None
            }
        });
        let per_secondary = dns
            .secondaries
            .iter()
            .map(|secondary| {
                secondary.tsig.as_ref().and_then(|tsig| match tsig.signer() {
                    Ok(signer) => Some(signer),
                    Err(e) => {
                        curia::error!("A play secondary's TSIG key is unusable. Its transfers are refused.", { "error": e.to_string() });
                        None
                    }
                })
            })
            .collect();
        let transfer_from = dns
            .secondaries
            .iter()
            .map(|secondary| secondary.transfer_from.iter().map(IpAddr::to_canonical).collect())
            .collect();

        Self {
            shared,
            per_secondary,
            transfer_from,
        }
    }

    /// `Ok(None)` for an unsigned message; the verified MAC and key for one signed with a
    /// configured key inside the time window; an error for anything else.
    pub fn verify(&self, message: &[u8], signed: bool, now: u64) -> Result<Option<PlayTsigSigned>, PlayError> {
        if !signed {
            return Ok(None);
        }

        let candidates = self
            .shared
            .iter()
            .map(|signer| (PlayTsigKeyId::Shared, signer))
            .chain(self.per_secondary.iter().enumerate().filter_map(|(index, signer)| {
                signer.as_ref().map(|signer| (PlayTsigKeyId::Secondary(index), signer))
            }));

        let mut tried = false;
        for (key, signer) in candidates {
            tried = true;
            match signer.verify_message_byte(message, None, true) {
                Ok((mac, _time, window)) if window.contains(&now) => {
                    return Ok(Some(PlayTsigSigned { mac, key }));
                }
                Ok(_) => return Err(PlayError::Dns("the TSIG time is outside the window".to_string())),
                Err(_) => continue,
            }
        }

        if tried {
            Err(PlayError::Dns("TSIG verification failed with every configured key".to_string()))
        } else {
            Err(PlayError::Dns("no TSIG key is configured".to_string()))
        }
    }

    /// Whether `source`, having signed with `key`, may pull the zone.
    pub fn permits(&self, source: IpAddr, key: PlayTsigKeyId) -> bool {
        let source = source.to_canonical();
        self.transfer_from
            .iter()
            .enumerate()
            .filter(|(_, addresses)| addresses.contains(&source))
            .any(|(index, _)| self.key_of(index) == Some(key))
    }

    /// The key that signs a response to a request verified with `key`.
    pub fn signer(&self, key: PlayTsigKeyId) -> Option<&TSigner> {
        match key {
            PlayTsigKeyId::Shared => self.shared.as_ref(),
            PlayTsigKeyId::Secondary(index) => self.per_secondary.get(index)?.as_ref(),
        }
    }

    /// The key NOTIFY to `secondaries[index]` is signed with.
    pub fn signer_for(&self, index: usize) -> Option<&TSigner> {
        self.signer(self.key_of(index)?)
    }

    // A secondary's own key when it has one, else the shared key.
    fn key_of(&self, index: usize) -> Option<PlayTsigKeyId> {
        match self.per_secondary.get(index) {
            Some(Some(_)) => Some(PlayTsigKeyId::Secondary(index)),
            Some(None) if self.shared.is_some() => Some(PlayTsigKeyId::Shared),
            _ => None,
        }
    }
}
