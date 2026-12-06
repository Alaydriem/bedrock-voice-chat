use std::sync::atomic::{AtomicI64, Ordering};

use base64::Engine;
use common::crypto::{CertificateRequest, MlDsaSigningKey, X509SignatureVerifier};
use common::curia;
use rcgen::Issuer;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use time::OffsetDateTime;
use x509_parser::prelude::{FromDer, X509Certificate};

use crate::config::PlayCaConfig;

use super::error::PlayError;
use super::leaf_template::PlayLeafTemplate;
use super::root_pin::PlayRootPin;

// Signs play leaves with the ML-DSA-87 intermediate that sits on the registry host.
//
// The intermediate chains to a root that clients pin. The registry holds the intermediate
// key and nothing above it.
pub struct IntermediateSigner {
    issuer: Issuer<'static, MlDsaSigningKey>,
    intermediate_pem: String,
    root_pem: String,
    not_after: i64,
    last_warning: AtomicI64,
}

impl IntermediateSigner {
    // Warn when less than this is left.
    pub const EXPIRY_WARNING_SECONDS: i64 = 21 * 86_400;
    // At most one warning in this many seconds.
    pub const WARNING_INTERVAL_SECONDS: i64 = 86_400;

    // An intermediate that is past its end date still loads, so the registry starts and
    // reports it, and every signing attempt is refused.
    pub fn new(
        certificate_pem: &str,
        key_pem: &str,
        roots: &[CertificateDer<'static>],
    ) -> Result<Self, PlayError> {
        let unreadable = |what: &str, why: String| {
            PlayError::IntermediateUnreadable(format!("the intermediate {what}: {why}"))
        };

        let mut certificates = Vec::new();
        for certificate in CertificateDer::pem_slice_iter(certificate_pem.as_bytes()) {
            certificates.push(certificate.map_err(|e| unreadable("certificate", e.to_string()))?);
        }
        let Some(intermediate_der) = certificates.first().cloned() else {
            return Err(unreadable("certificate", "the file holds no certificate".to_string()));
        };
        if certificates.len() > 1 {
            curia::warn!("the play intermediate file holds more than one certificate; only the first is used", { "count": certificates.len().to_string() });
        }

        let key = MlDsaSigningKey::from_pkcs8_pem(key_pem).map_err(|e| {
            if key_pem.contains("ENCRYPTED PRIVATE KEY") {
                unreadable("key", "it is encrypted; install the plaintext key".to_string())
            } else {
                unreadable("key", e.to_string())
            }
        })?;

        let (_, certificate) = X509Certificate::from_der(intermediate_der.as_ref())
            .map_err(|e| unreadable("certificate", e.to_string()))?;

        let spki = certificate.public_key();
        if spki.algorithm.algorithm.to_id_string() != X509SignatureVerifier::ML_DSA_87_OID
            || spki.subject_public_key.data.as_ref() != key.public_key_raw()
        {
            return Err(PlayError::IntermediateKeyMismatch);
        }

        let is_ca = match certificate.basic_constraints() {
            Ok(Some(extension)) => extension.value.ca,
            _ => false,
        };
        if !is_ca {
            return Err(PlayError::IntermediateNotCa);
        }

        let root = Self::find_root(&certificate, roots)?;

        let issuer = Issuer::from_ca_cert_der(&intermediate_der, key)
            .map_err(|e| unreadable("certificate", e.to_string()))?;

        Ok(Self {
            issuer,
            intermediate_pem: Self::pem("CERTIFICATE", intermediate_der.as_ref()),
            root_pem: Self::pem("CERTIFICATE", root.as_ref()),
            not_after: certificate.validity().not_after.timestamp(),
            last_warning: AtomicI64::new(i64::MIN),
        })
    }

    // Reads the two files the configuration names and checks the intermediate against the
    // roots that clients pin.
    pub fn from_config(config: &PlayCaConfig) -> Result<Self, PlayError> {
        let read = |path: &str| {
            std::fs::read_to_string(path).map_err(|e| {
                PlayError::IntermediateUnreadable(format!("reading {path}: {e}"))
            })
        };
        let certificate_pem = read(&config.intermediate_cert)?;
        let key_pem = read(&config.intermediate_key)?;

        let roots = PlayRootPin::roots()
            .map_err(|e| PlayError::Signer(format!("reading the pinned play roots: {e}")))?;
        let signer = Self::new(&certificate_pem, &key_pem, &roots)?;

        let subject = CertificateDer::pem_slice_iter(certificate_pem.as_bytes())
            .next()
            .and_then(|der| der.ok())
            .and_then(|der| {
                X509Certificate::from_der(der.as_ref())
                    .ok()
                    .map(|(_, c)| c.subject().to_string())
            })
            .unwrap_or_default();
        curia::info!("Play intermediate loaded", { "subject": subject, "not_after": signer.not_after.to_string() });

        signer.check_expiry(OffsetDateTime::now_utc().unix_timestamp());
        Ok(signer)
    }

    // The root the intermediate chains to.
    pub fn root_pem(&self) -> &str {
        &self.root_pem
    }

    // The leaf followed by the intermediate. The root is never part of the chain.
    pub fn sign(&self, csr_der: &[u8], fqdn: &str) -> Result<String, PlayError> {
        let now = OffsetDateTime::now_utc();
        if now.unix_timestamp() >= self.not_after {
            curia::error!("Play certificate refused: the play intermediate has expired", { "not_after": self.not_after.to_string() });
            return Err(PlayError::IntermediateExpired(self.not_after.to_string()));
        }

        let request = CertificateRequest::from_der(csr_der)
            .map_err(|e| PlayError::CsrRejected(format!("the request is unusable: {e}")))?;

        let issuer_not_after = OffsetDateTime::from_unix_timestamp(self.not_after)
            .map_err(|e| PlayError::Signer(format!("the intermediate's end date: {e}")))?;
        let params = PlayLeafTemplate::params(&request, fqdn, now, Some(issuer_not_after))?;
        let leaf = params
            .signed_by(request.public_key(), &self.issuer)
            .map_err(|e| PlayError::Signer(format!("signing the leaf: {e}")))?;

        Ok(format!("{}{}", leaf.pem(), self.intermediate_pem))
    }

    // True when it logged: under 21 days left, and not more than once a day.
    pub fn check_expiry(&self, now: i64) -> bool {
        let remaining = self.not_after - now;
        if remaining >= Self::EXPIRY_WARNING_SECONDS {
            return false;
        }

        let last = self.last_warning.load(Ordering::Relaxed);
        if now.saturating_sub(last) < Self::WARNING_INTERVAL_SECONDS {
            return false;
        }
        self.last_warning.store(now, Ordering::Relaxed);

        if remaining <= 0 {
            curia::error!("The play intermediate has expired. No play certificate can be issued until it is rotated.", { "not_after": self.not_after.to_string() });
        } else {
            curia::warn!("The play intermediate expires soon. Rotate it: docs/runbooks/play-ca-rotation.md", { "not_after": self.not_after.to_string(), "days_left": (remaining / 86_400).to_string() });
        }

        true
    }

    // A root whose name is the certificate's issuer, and whose key verifies its signature.
    fn find_root(
        certificate: &X509Certificate<'_>,
        roots: &[CertificateDer<'static>],
    ) -> Result<CertificateDer<'static>, PlayError> {
        for root in roots {
            let Ok((_, parsed)) = X509Certificate::from_der(root.as_ref()) else {
                continue;
            };
            if parsed.tbs_certificate.subject.as_raw() == certificate.tbs_certificate.issuer.as_raw()
                && X509SignatureVerifier::verify_certificate(certificate, parsed.public_key())
                    .is_ok()
            {
                return Ok(root.clone());
            }
        }

        Err(PlayError::IntermediateUntrusted)
    }

    fn pem(label: &str, der: &[u8]) -> String {
        let encoded = base64::engine::general_purpose::STANDARD.encode(der);
        let mut pem = format!("-----BEGIN {label}-----\n");
        for line in encoded.as_bytes().chunks(64) {
            pem.push_str(std::str::from_utf8(line).expect("base64 is ASCII"));
            pem.push('\n');
        }
        pem.push_str(&format!("-----END {label}-----\n"));
        pem
    }
}
