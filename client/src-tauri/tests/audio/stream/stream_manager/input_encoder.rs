use bvc_client_lib::NetworkPacket;
use bvc_client_lib::audio::{AudioFrame, AudioFrameData, InputEncoder};
use bvc_client_lib::groups::protected::SealGate;
use common::structs::packet::QuicNetworkPacketData;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn tone_frame() -> AudioFrame {
    let pcm = (0..960)
        .map(|n| (2.0 * std::f32::consts::PI * 440.0 * n as f32 / 48000.0).sin() * 0.5)
        .collect();
    AudioFrame::F32(AudioFrameData {
        pcm,
        captured_at_ms: 1,
    })
}

fn encoder(bus: flume::Sender<NetworkPacket>) -> InputEncoder {
    InputEncoder::new(
        Arc::new(bus),
        Arc::new(SealGate::new()),
        None,
        None,
        "Alaydriem".to_string(),
        1,
    )
    .expect("an Opus encoder at 48 kHz mono")
}

#[tokio::test]
async fn encoder_sends_a_packet_per_frame() {
    let (bus_tx, bus_rx) = flume::bounded::<NetworkPacket>(16);
    let (frames_tx, frames_rx) = flume::bounded::<AudioFrame>(16);
    let handle = encoder(bus_tx).spawn(frames_rx, Arc::new(AtomicBool::new(false)));

    frames_tx.send(tone_frame()).unwrap();

    let packet = tokio::time::timeout(Duration::from_secs(1), bus_rx.recv_async())
        .await
        .expect("a packet within 1 s")
        .expect("the bus stays open");
    assert!(matches!(packet.data.data, QuicNetworkPacketData::AudioFrame(_)));
    assert!(bus_rx.is_empty());

    drop(frames_tx);
    tokio::time::timeout(Duration::from_secs(1), handle)
        .await
        .expect("the encoder ends within 1 s")
        .expect("the encoder task does not panic");
}

#[tokio::test]
async fn encoder_stops_when_the_frame_channel_closes() {
    let (bus_tx, _bus_rx) = flume::bounded::<NetworkPacket>(16);
    let (frames_tx, frames_rx) = flume::bounded::<AudioFrame>(16);
    let handle = encoder(bus_tx).spawn(frames_rx, Arc::new(AtomicBool::new(false)));

    drop(frames_tx);

    tokio::time::timeout(Duration::from_secs(1), handle)
        .await
        .expect("the encoder ends within 1 s")
        .expect("the encoder task does not panic");
}
