mod common;

use std::sync::Arc;

use krakel_audio::{AbLoop, DecodedSource, MeterHandle, PlayRequest, SourceControl};
use rodio::Source;
use tempfile::tempdir;

fn open_source(
    path: &std::path::Path,
    configure: impl FnOnce(&SourceControl),
    start_ms: u64,
) -> (DecodedSource, Arc<SourceControl>, MeterHandle) {
    let control = Arc::new(SourceControl::new());
    configure(&control);
    let meter = MeterHandle::new();
    let request = PlayRequest::local("fixture", path).with_start_ms(start_ms);
    let source = DecodedSource::open(&request, control.clone(), meter.clone()).unwrap();
    (source, control, meter)
}

fn drain(source: &mut DecodedSource, max_samples: usize) -> Vec<f32> {
    let mut out = Vec::new();
    while out.len() < max_samples {
        match source.next() {
            Some(sample) => out.push(sample),
            None => break,
        }
    }
    out
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn local_wav_decodes_reports_duration_and_end() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("tone.wav");
    common::write_wav(&path, 8_000, 1, 200, 440.0);
    let (mut source, control, meter) = open_source(&path, |_| {}, 0);

    assert!(source.total_duration().is_some());
    let samples = drain(&mut source, 1_000_000);
    assert!(!samples.is_empty());
    assert!(samples.iter().all(|s| s.is_finite()));
    assert!(samples.iter().any(|s| s.abs() > 0.1));
    assert!(control.is_finished());
    assert!(
        control.duration_ms() >= 180,
        "duration={}",
        control.duration_ms()
    );
    let snapshot = meter.snapshot();
    assert!(snapshot.peak > 0.1, "peak={}", snapshot.peak);
    assert!(snapshot.bands.iter().any(|b| *b > 0.0));
}

#[test]
fn start_position_seek_updates_position() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("seek.wav");
    common::write_wav(&path, 8_000, 1, 500, 330.0);
    let (mut source, control, _) = open_source(&path, |_| {}, 200);
    assert!(control.position_ms() >= 195 && control.position_ms() <= 205);
    let samples = drain(&mut source, 80);
    assert!(!samples.is_empty());
    assert!(control.position_ms() >= 200);

    // Mid-playback seek through the shared control.
    control.request_seek(50);
    let _ = drain(&mut source, 80);
    let position = control.position_ms();
    assert!((48..=120).contains(&position), "position={position}");
}

#[test]
fn ab_loop_wraps_instead_of_finishing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("loop.wav");
    common::write_wav(&path, 8_000, 1, 500, 440.0);
    let (mut source, control, _) = open_source(
        &path,
        |control| {
            let mut loop_state = AbLoop::default();
            loop_state.set_points(100, 200);
            loop_state.enabled = true;
            control.sync_ab_loop(&loop_state);
        },
        0,
    );

    // 300 ms of output exceeds the 100 ms loop span and would hit EOF without looping.
    let samples = drain(&mut source, 2_400);
    assert_eq!(samples.len(), 2_400);
    let position = control.position_ms();
    assert!((95..=201).contains(&position), "position={position}");
    assert!(!control.is_finished());
}

#[test]
fn speed_changes_output_frame_count_and_is_clamped() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("speed.wav");
    common::write_wav(&path, 8_000, 1, 400, 220.0);

    let (mut normal, _, _) = open_source(&path, |c| c.set_speed(1.0), 0);
    let normal_len = drain(&mut normal, 1_000_000).len();

    let (mut fast, _, _) = open_source(&path, |c| c.set_speed(2.0), 0);
    let fast_len = drain(&mut fast, 1_000_000).len();

    let (mut slow, control, _) = open_source(&path, |c| c.set_speed(0.25), 0);
    assert_eq!(control.speed(), 0.5);
    let slow_len = drain(&mut slow, 1_000_000).len();

    assert!(
        fast_len < normal_len,
        "fast={fast_len}, normal={normal_len}"
    );
    assert!(
        slow_len > normal_len,
        "slow={slow_len}, normal={normal_len}"
    );
    assert!(fast_len >= normal_len / 2 - 64);
    assert!(slow_len <= normal_len * 2 + 64);
}

#[test]
fn equalizer_volume_and_replay_gain_shape_output() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("dsp.wav");
    common::write_wav(&path, 8_000, 1, 200, 500.0);

    let (mut flat, _, _) = open_source(&path, |_| {}, 0);
    let flat_samples = drain(&mut flat, 800);
    let flat_rms = rms(&flat_samples);

    let (mut boosted, _, _) = open_source(&path, |c| c.set_eq_gain(4, 12.0), 0);
    let boosted_rms = rms(&drain(&mut boosted, 800));
    assert!(
        boosted_rms > flat_rms * 1.3,
        "boosted={boosted_rms}, flat={flat_rms}"
    );

    let (mut quiet, _, _) = open_source(
        &path,
        |c| {
            c.set_volume(0.25);
        },
        0,
    );
    let quiet_rms = rms(&drain(&mut quiet, 800));
    assert!(
        (quiet_rms / flat_rms - 0.25).abs() < 0.03,
        "quiet={quiet_rms}, flat={flat_rms}"
    );

    let (mut muted, _, _) = open_source(&path, |c| c.set_volume(0.0), 0);
    let muted_samples = drain(&mut muted, 400);
    assert!(muted_samples.iter().all(|s| *s == 0.0));

    let (mut half_gain, _, _) = open_source(&path, |c| c.set_replay_gain(0.5), 0);
    let half_rms = rms(&drain(&mut half_gain, 800));
    assert!(
        (half_rms / flat_rms - 0.5).abs() < 0.03,
        "half={half_rms}, flat={flat_rms}"
    );
}

#[test]
fn stereo_frames_stay_interleaved() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("stereo.wav");
    common::write_wav(&path, 8_000, 2, 100, 440.0);
    let (mut source, _, _) = open_source(&path, |_| {}, 0);
    assert_eq!(source.channels(), 2);
    assert_eq!(source.sample_rate(), 8_000);
    let samples = drain(&mut source, 2_000);
    assert_eq!(samples.len() % 2, 0);
    for pair in samples.as_chunks::<2>().0 {
        assert!((pair[0] - pair[1]).abs() < 1e-6);
    }
}
