use super::{ErrorReport, LogReport};

#[derive(Clone)]
pub enum Report {
    Log(LogReport),
    Error(ErrorReport),
}
