mod common;

use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

use krakel_audio::{
    http_range::HttpRangeReader, AudioEngine, AudioError, DecodedSource, EqPreset, MeterHandle,
    PlayRequest, ReplayGain, ReplayGainMode, SfxKind, SourceControl,
};
use krakel_model::AppConfig;

#[test]
fn http_range_reader_seeks_and_sends_bearer() {
    let data = common::wav_bytes(8_000, 1, 500, 440.0);
    let server = common::RangeServer::start("/api/v1/tracks/9/audio", data.clone(), "token-123");
    let mut reader = HttpRangeReader::open(&server.url, Some("token-123")).unwrap();
    assert_eq!(reader.total_len(), Some(data.len() as u64));

    let mut head = [0_u8; 16];
    reader.read_exact(&mut head).unwrap();
    assert_eq!(&head[..], &data[..16]);

    reader.seek(SeekFrom::Start(1_000)).unwrap();
    let mut middle = [0_u8; 32];
    reader.read_exact(&mut middle).unwrap();
    assert_eq!(&middle[..], &data[1_000..1_032]);

    reader.seek(SeekFrom::End(-16)).unwrap();
    let mut tail = [0_u8; 16];
    reader.read_exact(&mut tail).unwrap();
    assert_eq!(&tail[..], &data[data.len() - 16..]);

    assert!(server.requests.load(std::sync::atomic::Ordering::SeqCst) >= 2);
    assert!(server.auth_all_ok.load(std::sync::atomic::Ordering::SeqCst));
    server.stop();
}

#[test]
fn http_range_stream_decodes_and_plays_end() {
    let data = common::wav_bytes(8_000, 1, 250, 500.0);
    let server = common::RangeServer::start("/api/v1/tracks/7/audio", data, "secret");
    let control = Arc::new(SourceControl::new());
    let meter = MeterHandle::new();
    let request = PlayRequest::remote("7", server.url.clone()).with_bearer_token(Some("secret"));
    let mut source = DecodedSource::open(&request, control.clone(), meter.clone()).unwrap();
    let mut samples = Vec::new();
    for sample in &mut source {
        samples.push(sample);
        if samples.len() > 1_000_000 {
            break;
        }
    }
    assert!(!samples.is_empty());
    assert!(samples.iter().any(|s| s.abs() > 0.1));
    assert!(control.is_finished());
    assert!(meter.snapshot().peak > 0.1);
    assert!(server.auth_all_ok.load(std::sync::atomic::Ordering::SeqCst));
    server.stop();
}

#[test]
fn engine_exposes_transport_dsp_and_sfx_controls_offline() {
    let mut engine = AudioEngine::new();
    assert_eq!(engine.set_volume(1.5), 1.0);
    assert_eq!(engine.set_volume(f32::NAN), 0.0);
    assert_eq!(engine.set_speed(9.0), 2.0);
    assert_eq!(engine.set_speed(0.1), 0.5);
    assert_eq!(engine.speed(), 0.5);

    engine.set_eq_preset(EqPreset::Rock);
    assert_eq!(engine.eq_gains_db(), EqPreset::Rock.gains_db());
    assert_eq!(
        engine.set_eq_gain(4, 99.0).unwrap(),
        krakel_audio::MAX_GAIN_DB
    );
    assert!(engine.set_eq_gain(10, 1.0).is_err());

    let linear = engine.set_replay_gain(
        ReplayGain::from_track_gain(-6.0, None),
        ReplayGainMode::Track,
    );
    assert!((linear - 0.501).abs() < 0.01);
    assert_eq!(engine.replay_gain_linear(), linear);

    engine.set_ab_loop_points(500, 100);
    assert!(engine.toggle_ab_loop());
    assert_eq!(engine.ab_loop().active_range(), Some((100, 500)));
    engine.clear_ab_loop();
    assert_eq!(engine.ab_loop().active_range(), None);

    assert!(!engine.is_playing());
    assert_eq!(engine.position_ms(), 0);
    assert_eq!(engine.duration_ms(), 0);
    assert_eq!(engine.progress(), 0.0);
    assert_eq!(engine.meter_snapshot(), Default::default());
    assert!(engine.poll_event().is_none());
    assert!(matches!(engine.seek(100), Err(AudioError::NoActiveTrack)));

    assert!(!engine.mechanical_sfx_enabled());
    assert!(!engine.trigger_sfx(SfxKind::Click).unwrap());
    engine.set_mechanical_sfx(true);
    assert!(engine.mechanical_sfx_enabled());
}

#[test]
fn engine_from_config_honors_initial_volume_and_sfx_toggle() {
    let config = AppConfig {
        initial_volume: 40,
        mechanical_sfx: false,
        ..AppConfig::default()
    };
    let mut engine = AudioEngine::from_config(&config);
    assert!((engine.volume() - 0.4).abs() < 1e-6);
    assert!(!engine.mechanical_sfx_enabled());
    assert_eq!(engine.set_volume(0.75), 0.75);
}
