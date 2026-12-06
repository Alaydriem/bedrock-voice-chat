use common::Game;

// Classification of an accepted QUIC connection's mTLS-authenticated identity
// (the client certificate's Common Name).
//
// A player cert CN is `{game}:{playername}` (issued by
// `CertificateService::sign_player_cert`).
//
// A CN that is not a known-game player CN is `Rejected` and the connection is refused,
// so a malformed CN can never slip onto the player path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionKind {
    // A normal player. `game` and `name` are split from the CN so the game drives
    // membership keying and the bare name is what inbound packets are stamped with.
    Player {
        game: Game,
        name: String,
    },
    // An identity that is not a known-game player CN. The connection is refused
    // (fail closed).
    Rejected {
        identity: String,
    },
}
