#[cfg(feature = "bedrock-protocol")]
mod bedrock;
mod log_sink_type;

#[cfg(feature = "bedrock-protocol")]
pub use bedrock::BedrockSink;
pub use log_sink_type::LogSinkType;
