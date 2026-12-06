use std::net::IpAddr;
use std::time::Duration;

use crate::validation::{AddressProbe, LiveAddressProbe};

use super::error::PlayError;

// Proves a play name's candidate address reaches the server that holds the name.
//
// Asks for the nonce the registry just issued, over TLS, with the certificate checked
// against the play root alone. Tries again after each delay, because the server starts
// its listener around the same moment it checks in.
pub struct PlayAddressProbe {
    probe: AddressProbe,
    delays: Vec<Duration>,
}

impl PlayAddressProbe {
    pub const PRODUCTION_DELAYS: [Duration; 3] = [
        Duration::from_secs(2),
        Duration::from_secs(10),
        Duration::from_secs(30),
    ];

    // `delays` has one entry per attempt: the wait before it.
    pub fn new(probe: AddressProbe, delays: Vec<Duration>) -> Self {
        Self { probe, delays }
    }

    // The deployed probe: the play root only, at the production delays.
    //
    // `root_pem` is the root the intermediate chains to, which the signer has already
    // matched against the roots that clients pin.
    pub fn live(root_pem: &str) -> Result<Self, PlayError> {
        let probe = LiveAddressProbe::with_roots(root_pem)
            .map_err(|e| PlayError::Signer(format!("the play root is unusable: {e}")))?;

        Ok(Self::new(
            AddressProbe::Live(probe),
            Self::PRODUCTION_DELAYS.to_vec(),
        ))
    }

    // True at the first attempt that succeeds.
    pub async fn verify(&self, fqdn: &str, address: IpAddr, port: u16, nonce: &str) -> bool {
        for delay in &self.delays {
            tokio::time::sleep(*delay).await;

            if self
                .probe
                .serves_nonce(fqdn, &address.to_string(), port, nonce)
                .await
            {
                return true;
            }
        }

        false
    }
}
