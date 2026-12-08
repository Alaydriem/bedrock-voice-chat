mod health_monitor;
mod input;
mod output;

pub(crate) use common::traits::StreamTrait;
pub(crate) use health_monitor::HealthMonitorState;
pub(crate) use input::InputStream;
pub(crate) use output::OutputStream;

pub(crate) enum StreamTraitType {
    Input(InputStream),
    Output(OutputStream),
}

impl common::traits::StreamTrait for StreamTraitType {
    fn is_stopped(&self) -> bool {
        match self {
            Self::Input(stream) => stream.is_stopped(),
            Self::Output(stream) => stream.is_stopped(),
        }
    }

    async fn stop(&mut self) -> Result<(), anyhow::Error> {
        match self {
            Self::Input(stream) => stream.stop().await,
            Self::Output(stream) => stream.stop().await,
        }
    }

    async fn start(&mut self) -> Result<(), anyhow::Error> {
        match self {
            Self::Input(stream) => stream.start().await,
            Self::Output(stream) => stream.start().await,
        }
    }

    async fn metadata(
        &mut self,
        metadata: common::structs::audio::StreamMetadata,
    ) -> Result<(), anyhow::Error> {
        match self {
            Self::Input(stream) => stream.metadata(metadata).await,
            Self::Output(stream) => stream.metadata(metadata).await,
        }
    }
}
