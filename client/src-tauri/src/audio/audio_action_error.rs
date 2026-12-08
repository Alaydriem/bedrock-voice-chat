/// Why an audio action could not be carried out.
#[derive(Debug, thiserror::Error)]
pub enum AudioActionError {
    #[error("No current player")]
    NoCurrentPlayer,

    #[error("jukebox gain must be finite")]
    NonFiniteJukeboxGain,
}
