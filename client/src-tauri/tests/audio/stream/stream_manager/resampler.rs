use bvc_client_lib::audio::AudioResampler;

#[test]
fn test_no_resampler_for_48khz() {
    let result = AudioResampler::new_if_needed(48000);
    assert!(result.is_none());
}

#[test]
fn test_resampler_created_for_44100() {
    let result = AudioResampler::new_if_needed(44100);
    assert!(result.is_some());
    let resampler = result.unwrap().unwrap();
    assert_eq!(resampler.source_rate(), 44100);
}

#[test]
fn test_resampler_created_for_16000() {
    let result = AudioResampler::new_if_needed(16000);
    assert!(result.is_some());
    let resampler = result.unwrap().unwrap();
    assert_eq!(resampler.source_rate(), 16000);
}

#[test]
fn test_resampling_44100_output_count() {
    let mut resampler = AudioResampler::new_if_needed(44100).unwrap().unwrap();

    // 882 samples at 44.1 kHz (20ms) should produce ~960 samples at 48 kHz
    let input: Vec<f32> = vec![0.5; 882];
    let output = resampler.process(&input);

    // Output should be approximately 960 samples (882 * 48000/44100 ≈ 960)
    // Allow some tolerance for resampler buffering
    assert!(
        output.len() >= 900 && output.len() <= 1000,
        "Expected ~960 samples, got {}",
        output.len()
    );
}

#[test]
fn test_resampling_16000_output_count() {
    let mut resampler = AudioResampler::new_if_needed(16000).unwrap().unwrap();

    // 320 samples at 16 kHz (20ms) should produce ~960 samples at 48 kHz
    let input: Vec<f32> = vec![0.5; 320];
    let output = resampler.process(&input);

    // Output should be approximately 960 samples (320 * 48000/16000 = 960)
    // Allow some tolerance for resampler buffering
    assert!(
        output.len() >= 900 && output.len() <= 1000,
        "Expected ~960 samples, got {}",
        output.len()
    );
}

#[test]
fn process_reuses_its_output_buffer() {
    let mut resampler = AudioResampler::new_if_needed(44100).unwrap().unwrap();
    let input: Vec<f32> = vec![0.5; 882];

    let first = resampler.process(&input).as_ptr() as usize;
    let second = resampler.process(&input).as_ptr() as usize;

    assert_eq!(first, second);
}
