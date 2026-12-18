use std::f32::consts::TAU;
use std::sync::mpsc::{self, Sender};
use std::thread;

use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamHandle, Sink};

const SAMPLE_RATE: u32 = 44_100;

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Square,
}

struct ToneSpec {
    freq_hz: f32,
    delay_sec: f32,
    dur_sec: f32,
    wave: Wave,
    peak: f32,
}

/// Renders one or more overlapping tones into a mono 44.1 kHz PCM buffer matching
/// the WebAudio envelopes defined in dist/index.html.
fn synthesize(specs: &[ToneSpec]) -> Vec<f32> {
    let total_sec = specs
        .iter()
        .map(|s| s.delay_sec + s.dur_sec)
        .fold(0.0_f32, f32::max);
    let total_samples = ((total_sec + 0.02) * SAMPLE_RATE as f32).ceil() as usize;
    let mut buf = vec![0.0_f32; total_samples];

    for spec in specs {
        let start_idx = (spec.delay_sec * SAMPLE_RATE as f32).round() as usize;
        let len = (spec.dur_sec * SAMPLE_RATE as f32).round() as usize;
        if len == 0 {
            continue;
        }
        let attack_sec = 0.01_f32.min(spec.dur_sec * 0.5);
        let decay_dur = (spec.dur_sec - attack_sec).max(0.001);
        let exp_k = (0.0001_f32 / spec.peak.max(0.0002)).ln() / decay_dur;

        for i in 0..len {
            let idx = start_idx + i;
            if idx >= buf.len() {
                break;
            }
            let t = i as f32 / SAMPLE_RATE as f32;
            let env = if t < attack_sec {
                0.0001 + (spec.peak - 0.0001) * (t / attack_sec)
            } else {
                spec.peak * (exp_k * (t - attack_sec)).exp()
            };

            let phase = (TAU * spec.freq_hz * t).sin();
            let sample = match spec.wave {
                Wave::Sine => phase,
                // Slight softening on square transitions keeps the beep crisp without harsh aliasing.
                Wave::Square => phase.signum() * 0.7 + phase * 0.3,
            };
            buf[idx] += sample * env;
        }
    }

    for s in &mut buf {
        *s = s.clamp(-0.95, 0.95);
    }
    buf
}

fn samples_for_sound(name: &str) -> Vec<f32> {
    match name {
        "Chime" => synthesize(&[
            ToneSpec {
                freq_hz: 660.0,
                delay_sec: 0.0,
                dur_sec: 0.25,
                wave: Wave::Sine,
                peak: 0.3,
            },
            ToneSpec {
                freq_hz: 990.0,
                delay_sec: 0.12,
                dur_sec: 0.45,
                wave: Wave::Sine,
                peak: 0.3,
            },
        ]),
        "Bell" => synthesize(&[
            ToneSpec {
                freq_hz: 523.25,
                delay_sec: 0.0,
                dur_sec: 1.6,
                wave: Wave::Sine,
                peak: 0.35,
            },
            ToneSpec {
                freq_hz: 1046.5,
                delay_sec: 0.0,
                dur_sec: 1.1,
                wave: Wave::Sine,
                peak: 0.12,
            },
        ]),
        _ => synthesize(&[ToneSpec {
            freq_hz: 880.0,
            delay_sec: 0.0,
            dur_sec: 0.15,
            wave: Wave::Square,
            peak: 0.2,
        }]),
    }
}

#[derive(Clone)]
pub struct AudioPlayer {
    tx: Sender<String>,
}

impl AudioPlayer {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<String>();
        thread::Builder::new()
            .name("pinger-audio".into())
            .spawn(move || {
                let mut output: Option<(OutputStream, OutputStreamHandle)> = None;
                while let Ok(sound_name) = rx.recv() {
                    let samples = samples_for_sound(&sound_name);
                    if output.is_none() {
                        output = OutputStream::try_default().ok();
                    }

                    let mut played = false;
                    if let Some((_, ref handle)) = output {
                        if let Ok(sink) = Sink::try_new(handle) {
                            sink.append(SamplesBuffer::new(1, SAMPLE_RATE, samples.clone()));
                            sink.detach();
                            played = true;
                        }
                    }

                    // Audio output devices can change (e.g. headphones plugged in); retry once with a fresh stream.
                    if !played {
                        output = OutputStream::try_default().ok();
                        if let Some((_, ref handle)) = output {
                            if let Ok(sink) = Sink::try_new(handle) {
                                sink.append(SamplesBuffer::new(1, SAMPLE_RATE, samples));
                                sink.detach();
                            }
                        }
                    }
                }
            })
            .expect("failed to spawn pinger audio thread");

        Self { tx }
    }

    pub fn play(&self, sound_name: &str) {
        let _ = self.tx.send(sound_name.to_string());
    }
}
