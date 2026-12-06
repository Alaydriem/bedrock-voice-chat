use x509_parser::certification_request::X509CertificationRequest;
use x509_parser::extensions::{GeneralName, ParsedExtension};
use x509_parser::prelude::FromDer;

use super::{SpkiPublicKey, X509SignatureVerifier};
use crate::errors::CryptoError;

#[derive(Debug, Clone)]
pub struct CertificateRequest {
    dns_names: Vec<String>,
    public_key: SpkiPublicKey,
}

impl CertificateRequest {
    pub fn from_der(csr_der: &[u8]) -> Result<Self, CryptoError> {
        let (rest, request) = X509CertificationRequest::from_der(csr_der)
            .map_err(|e| CryptoError::Malformed(e.to_string()))?;
        if !rest.is_empty() {
            return Err(CryptoError::Malformed(
                "trailing bytes after the certificate request".to_string(),
            ));
        }

        X509SignatureVerifier::verify_csr(&request)?;

        let mut dns_names = Vec::new();
        if let Some(extensions) = request.requested_extensions() {
            for extension in extensions {
                if let ParsedExtension::SubjectAlternativeName(san) = extension {
                    for name in &san.general_names {
                        if let GeneralName::DNSName(dns) = name {
                            dns_names.push(dns.to_ascii_lowercase());
                        }
                    }
                }
            }
        }

        let public_key = SpkiPublicKey::from_der(request.certification_request_info.subject_pki.raw)?;
        Ok(Self {
            dns_names,
            public_key,
        })
    }

    pub fn dns_names(&self) -> &[String] {
        &self.dns_names
    }

    pub fn public_key(&self) -> &SpkiPublicKey {
        &self.public_key
    }
}
