use hickory_proto::op::ResponseCode;

// Which allowance a response draws on. Answers are counted per owner name; NXDOMAIN and
// errors each share one allowance per source, whatever the name, so rotating names does
// not buy more of them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlayDnsRateBucket {
    // The owner name, lowercase, without the trailing dot.
    Answer(String),
    NxDomain,
    Error,
}

impl PlayDnsRateBucket {
    // Case is folded because resolvers randomise it (0x20); otherwise one name could be
    // split into many allowances.
    pub fn for_response(code: ResponseCode, name: Option<&str>) -> Self {
        match (code, name) {
            (ResponseCode::NoError, Some(name)) => {
                Self::Answer(name.trim_end_matches('.').to_ascii_lowercase())
            }
            (ResponseCode::NXDomain, _) => Self::NxDomain,
            _ => Self::Error,
        }
    }
}
