#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Defect,
    Panic,
    Web,
    Message,
}
