//! The node hash is a contract between the server and the registry: both compute it, and a
//! server's events join the registry's on it. A change here splits every series in two.

use common::telemetry::NodeHash;

#[test]
fn node_hash_is_stable() {
    assert_eq!(
        NodeHash::of("abc"),
        "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
    );
}

#[test]
fn different_nodes_hash_differently() {
    assert_ne!(NodeHash::of("node-a"), NodeHash::of("node-b"));
}
