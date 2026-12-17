use std::sync::Arc;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::Source;

use crate::control::SourceControl;
use crate::decoder::DecodedTrack;
use crate::dsp::eq::{Equalizer, BAND_COUNT};
use crate::error::AudioError;
use crate::media::PlayRequest;
use crate::meter::{MeterHandle, SpectrumMeter};
use crate::transport::clamp_speed;

enum RawStep {
    Frame,
    Seeked,
    End,
}

/// Rodio source that decodes a local/remote track, applies EQ + ReplayGain +
/// volume, resamples for speed changes, loops A-B, and feeds the meter.
pub struct DecodedSource {
    track: DecodedTrack,
    control: Arc<SourceControl>,
    eq: Equalizer,
    eq_last_gains: [f32; BAND_COUNT],
    meter: SpectrumMeter,
    sample_rate: u32,
    channels: usize,
    duration_ms: u64,
    position_frames: u64,
    frame_a: Vec<f32>,
    frame_b: Vec<f32>,
    out_frame: Vec<f32>,
    out_pos: usize,
    have_a: bool,
    have_b: bool,
    frac: f32,
    finished: bool,
}

impl DecodedSource {
    pub fn open(
        request: &PlayRequest,
        control: Arc<SourceControl>,
        meter: MeterHandle,
    ) -> Result<Self, AudioError> {
        let track = DecodedTrack::open(request)?;
        let sample_rate = track.sample_rate();
        let channels = track.channels() as usize;
        let duration_ms = track.duration_ms();
        control.set_sample_rate(sample_rate);
        control.set_duration_ms(duration_ms);

        let mut eq = Equalizer::new(sample_rate, channels);
        let initial_gains = clamped_gains(control.eq_gains());
        eq.set_gains(initial_gains);

        let mut source = Self {
            track,
            control,
            eq,
            eq_last_gains: initial_gains,
            meter: SpectrumMeter::new(sample_rate, meter),
            sample_rate,
            channels,
            duration_ms,
            position_frames: 0,
            frame_a: vec![0.0; channels],
            frame_b: vec![0.0; channels],
            out_frame: vec![0.0; channels],
            out_pos: channels,
            have_a: false,
            have_b: false,
            frac: 0.0,
            finished: false,
        };
        if request.start_position_ms > 0 {
            source.perform_seek(request.start_position_ms);
        }
        Ok(source)
    }

    pub fn position_ms(&self) -> u64 {
        self.position_frames.saturating_mul(1000) / u64::from(self.sample_rate.max(1))
    }

    fn finish(&mut self) {
        if !self.finished {
            self.finished = true;
            self.control.mark_finished();
        }
    }

    fn perform_seek(&mut self, position_ms: u64) -> bool {
        let target = if self.duration_ms > 0 {
            position_ms.min(self.duration_ms)
        } else {
            position_ms
        };
        if self.track.seek_ms(target).is_err() {
            self.finish();
            return false;
        }
        let frames = target.saturating_mul(u64::from(self.sample_rate)) / 1000;
        self.position_frames = frames;
        self.control.set_position_frames(frames);
        self.eq.reset_state();
        self.have_a = false;
        self.have_b = false;
        self.frac = 0.0;
        self.out_pos = self.channels;
        true
    }

    fn apply_control_gains(&mut self) {
        let target = clamped_gains(self.control.eq_gains());
        if target != self.eq_last_gains {
            self.eq.set_gains(target);
            self.eq_last_gains = target;
        }
    }

    fn next_processed_raw(&mut self, dest: &mut Vec<f32>) -> RawStep {
        if self.control.stop_requested() {
            self.finish();
            return RawStep::End;
        }
        if let Some(position_ms) = self.control.take_seek_request() {
            return if self.perform_seek(position_ms) {
                RawStep::Seeked
            } else {
                RawStep::End
            };
        }
        if let Some((a_ms, b_ms)) = self.control.ab_loop() {
            if self.position_ms() >= b_ms {
                return if self.perform_seek(a_ms) {
                    RawStep::Seeked
                } else {
                    RawStep::End
                };
            }
        }
        if dest.len() != self.channels {
            dest.resize(self.channels, 0.0);
        }
        if !self.track.next_frame(dest) {
            self.finish();
            return RawStep::End;
        }
        self.position_frames = self.position_frames.saturating_add(1);
        self.control.set_position_frames(self.position_frames);
        self.apply_control_gains();
        self.eq.process_frame(dest);
        let gain = self.control.replay_gain() * self.control.volume();
        for sample in dest.iter_mut() {
            *sample = (*sample * gain).clamp(-1.0, 1.0);
        }
        RawStep::Frame
    }

    fn load_b(&mut self) -> RawStep {
        let mut buf = std::mem::take(&mut self.frame_b);
        let step = self.next_processed_raw(&mut buf);
        self.frame_b = buf;
        if matches!(step, RawStep::Frame) {
            self.have_b = true;
        }
        step
    }

    fn produce_output_frame(&mut self) -> bool {
        if self.finished {
            return false;
        }
        let speed = clamp_speed(self.control.speed());
        for _ in 0..16 {
            if !self.have_a {
                let mut buf = std::mem::take(&mut self.frame_a);
                let step = self.next_processed_raw(&mut buf);
                self.frame_a = buf;
                match step {
                    RawStep::Frame => {
                        self.have_a = true;
                        self.frac = 0.0;
                    }
                    RawStep::Seeked => {
                        self.have_a = false;
                        self.have_b = false;
                        self.frac = 0.0;
                        continue;
                    }
                    RawStep::End => return false,
                }
            }

            if (speed - 1.0).abs() < 1e-4 {
                self.out_frame.copy_from_slice(&self.frame_a);
                self.out_pos = 0;
                self.have_a = false;
                self.meter.process_frame(&self.out_frame);
                return true;
            }

            if !self.have_b {
                match self.load_b() {
                    RawStep::Frame => {}
                    RawStep::Seeked => {
                        self.have_a = false;
                        self.have_b = false;
                        self.frac = 0.0;
                        continue;
                    }
                    RawStep::End => {
                        self.out_frame.copy_from_slice(&self.frame_a);
                        self.out_pos = 0;
                        self.have_a = false;
                        self.have_b = false;
                        self.meter.process_frame(&self.out_frame);
                        self.finish();
                        return true;
                    }
                }
            }

            let frac = self.frac.clamp(0.0, 1.0);
            for channel in 0..self.channels {
                self.out_frame[channel] =
                    self.frame_a[channel] * (1.0 - frac) + self.frame_b[channel] * frac;
            }
            self.out_pos = 0;
            self.meter.process_frame(&self.out_frame);

            self.frac += speed;
            while self.frac >= 1.0 {
                if !self.have_b {
                    match self.load_b() {
                        RawStep::Frame => {}
                        RawStep::Seeked => {
                            self.have_a = false;
                            self.have_b = false;
                            self.frac = 0.0;
                            return true;
                        }
                        RawStep::End => {
                            self.have_a = false;
                            self.have_b = false;
                            self.finish();
                            return true;
                        }
                    }
                }
                std::mem::swap(&mut self.frame_a, &mut self.frame_b);
                self.have_b = false;
                self.frac -= 1.0;
            }
            return true;
        }
        self.finish();
        false
    }
}

impl Iterator for DecodedSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.out_pos >= self.channels && !self.produce_output_frame() {
            return None;
        }
        let sample = self.out_frame[self.out_pos];
        self.out_pos += 1;
        Some(sample)
    }
}

impl Source for DecodedSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels as u16
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        (self.duration_ms > 0).then(|| Duration::from_millis(self.duration_ms))
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let ms = u64::try_from(pos.as_millis()).unwrap_or(u64::MAX);
        if self.perform_seek(ms) {
            Ok(())
        } else {
            Err(SeekError::NotSupported {
                underlying_source: "krakel-audio",
            })
        }
    }
}

fn clamped_gains(gains: [f32; BAND_COUNT]) -> [f32; BAND_COUNT] {
    std::array::from_fn(|index| Equalizer::clamp_gain_db(gains[index]))
}
