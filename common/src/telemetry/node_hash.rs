/// The id a registry node is known by in telemetry: blake3 of its node id, in hex.
///
/// The server and the registry both compute it from the iroh `PublicKey::to_string()` form,
/// so a server's own event and the registry's events about it share one value.
pub struct NodeHash;

impl NodeHash {
    pub fn of(node_id: &str) -> String {
        blake3::hash(node_id.as_bytes()).to_hex().to_string()
    }
}
