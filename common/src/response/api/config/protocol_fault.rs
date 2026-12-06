/// Which side of an incompatible client and server pair is behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolFault {
    /// The client is behind, which an update of the app can fix.
    ClientTooOld,
    /// The server is behind, which only its operator can fix.
    ServerTooOld,
}
