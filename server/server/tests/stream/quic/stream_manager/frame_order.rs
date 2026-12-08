use bvc_server_lib::stream::quic::stream_manager::FrameOrder;

#[test]
fn test_decide_accept_none_prev() {
    assert_eq!(FrameOrder::decide(None, 100), FrameOrder::Accept);
}

#[test]
fn test_decide_accept_older_or_equal() {
    assert_eq!(FrameOrder::decide(Some(100), 99), FrameOrder::Reject);
    assert_eq!(FrameOrder::decide(Some(100), 100), FrameOrder::Reject);
}

#[test]
fn test_decide_accept_newer_small_delta() {
    assert_eq!(FrameOrder::decide(Some(100), 150), FrameOrder::Accept);
}

#[test]
fn test_decide_accept_large_jump() {
    assert_eq!(
        FrameOrder::decide(Some(1000), 1000 + FrameOrder::LARGE_JUMP_FORWARD_MS + 1),
        FrameOrder::AcceptAfterJump {
            delta_ms: FrameOrder::LARGE_JUMP_FORWARD_MS + 1
        }
    );
}
