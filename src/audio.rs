use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[inline]
fn f32_to_bits(v: f32) -> u32 {
    v.to_bits()
}
#[inline]
fn bits_to_f32(b: u32) -> f32 {
    f32::from_bits(b)
}

struct AudioShared {
    muted: AtomicBool,
    master_vol: AtomicU32,
    friction_vol: AtomicU32,
    room_vol: AtomicU32,
    slip: AtomicU32,
    pressure: AtomicU32,
    warmth: AtomicU32,
    breath_phase: AtomicU32,
    pan: AtomicU32,
}

impl AudioShared {
    fn new() -> Self {
        Self {
            muted: AtomicBool::new(false),
            master_vol: AtomicU32::new(f32_to_bits(0.68)),
            friction_vol: AtomicU32::new(f32_to_bits(0.75)),
            room_vol: AtomicU32::new(f32_to_bits(0.60)),
            slip: AtomicU32::new(f32_to_bits(0.0)),
            pressure: AtomicU32::new(f32_to_bits(0.0)),
            warmth: AtomicU32::new(f32_to_bits(0.0)),
            breath_phase: AtomicU32::new(f32_to_bits(0.0)),
            pan: AtomicU32::new(f32_to_bits(0.0)),
        }
    }
}

/// Lock-free native Rust procedural audio engine (cpal/ALSA/PipeWire).
/// - Strict zero sliding sound when resting still (`slip == 0.0`)
/// - Soft silk/skin micro-grain friction scaled by relative slip & pressure
/// - Quiet blue-hour room warmth + delicate independent breathing exhale
/// - Subtle warm resonant fifth harmonic that blooms gently with body-heat warmth
pub struct NativeAudio {
    shared: Arc<AudioShared>,
    _stream: Option<cpal::Stream>,
}

impl NativeAudio {
    pub fn try_start() -> Self {
        let shared = Arc::new(AudioShared::new());
        let stream = Self::spawn_stream(Arc::clone(&shared));
        Self {
            shared,
            _stream: stream,
        }
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
        if muted {
            self.shared.slip.store(f32_to_bits(0.0), Ordering::Relaxed);
        }
    }

    pub fn set_volumes(&self, master: f32, friction: f32, room: f32) {
        self.shared
            .master_vol
            .store(f32_to_bits(master.clamp(0.0, 1.0)), Ordering::Relaxed);
        self.shared
            .friction_vol
            .store(f32_to_bits(friction.clamp(0.0, 1.0)), Ordering::Relaxed);
        self.shared
            .room_vol
            .store(f32_to_bits(room.clamp(0.0, 1.0)), Ordering::Relaxed);
    }

    pub fn update(&self, slip: f32, pressure: f32, warmth: f32, breath_phase: f32, pan: f32) {
        self.shared.slip.store(f32_to_bits(slip), Ordering::Relaxed);
        self.shared
            .pressure
            .store(f32_to_bits(pressure), Ordering::Relaxed);
        self.shared
            .warmth
            .store(f32_to_bits(warmth), Ordering::Relaxed);
        self.shared
            .breath_phase
            .store(f32_to_bits(breath_phase), Ordering::Relaxed);
        self.shared
            .pan
            .store(f32_to_bits(pan.clamp(-0.85, 0.85)), Ordering::Relaxed);
    }

    fn spawn_stream(shared: Arc<AudioShared>) -> Option<cpal::Stream> {
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let config = device.default_output_config().ok()?;
        let sample_rate = config.sample_rate().0 as f32;
        let channels = config.channels() as usize;

        let mut rng_state: u32 = 0x1234_5678;
        let mut brown: f32 = 0.0;
        let mut lp_room: f32 = 0.0;
        let mut bp_s1: f32 = 0.0;
        let mut bp_s2: f32 = 0.0;
        let mut breath_lp: f32 = 0.0;
        let mut smooth_master: f32 = 0.0;
        let mut smooth_fric: f32 = 0.0;
        let mut osc1_phase: f32 = 0.0;
        let mut osc2_phase: f32 = 0.0;

        let stream = device
            .build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| {
                    let muted = shared.muted.load(Ordering::Relaxed);
                    let target_master = if muted {
                        0.0
                    } else {
                        bits_to_f32(shared.master_vol.load(Ordering::Relaxed))
                    };
                    let fric_vol = bits_to_f32(shared.friction_vol.load(Ordering::Relaxed));
                    let room_vol = bits_to_f32(shared.room_vol.load(Ordering::Relaxed));
                    let slip = bits_to_f32(shared.slip.load(Ordering::Relaxed));
                    let pressure = bits_to_f32(shared.pressure.load(Ordering::Relaxed));
                    let warmth = bits_to_f32(shared.warmth.load(Ordering::Relaxed));
                    let breath_phase = bits_to_f32(shared.breath_phase.load(Ordering::Relaxed));
                    let pan = bits_to_f32(shared.pan.load(Ordering::Relaxed));

                    let norm_slip = if slip <= 0.004 {
                        0.0
                    } else {
                        (slip / 0.85).min(1.0)
                    };
                    let target_fric =
                        norm_slip.powf(0.82) * (0.45 + pressure * 0.55) * fric_vol * 0.24;

                    let exhale = (breath_phase - 0.5).sin().max(0.0).powf(2.4);
                    let breath_amp = exhale * room_vol * 0.032;

                    // Soft warm resonant drone (A2=110 Hz + E3=165 Hz) blooming gently with body heat
                    let warm_pad_amp = warmth.powf(1.6) * room_vol * 0.045;
                    let fric_freq = (1350.0 + norm_slip * 1850.0).clamp(600.0, 4200.0);
                    let f_coeff = (2.0 * std::f32::consts::PI * fric_freq / sample_rate).min(0.45);

                    let pan_l = ((1.0 - pan) * 0.5).sqrt();
                    let pan_r = ((1.0 + pan) * 0.5).sqrt();

                    for frame in data.chunks_mut(channels) {
                        // Fast white noise
                        rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
                        let white = ((rng_state >> 8) as f32 / 8_388_608.0) - 1.0;

                        smooth_master += (target_master - smooth_master) * 0.0025;
                        smooth_fric += (target_fric - smooth_fric) * 0.004;

                        // 1. Quiet blue-hour room tone (lowpassed brown noise)
                        brown = (brown + 0.018 * white) / 1.018;
                        lp_room += (brown - lp_room) * 0.028;
                        let room_sig = lp_room * room_vol * 0.14;

                        // 2. Bandpass dry silk/skin friction whisper
                        bp_s1 += f_coeff * (white - bp_s1 - 0.65 * bp_s2);
                        bp_s2 += f_coeff * bp_s1;
                        let fric_sig = bp_s1 * smooth_fric;

                        // 3. Soft independent breathing whisper
                        breath_lp += (white * 0.4 - breath_lp) * 0.065;
                        let breath_sig = breath_lp * breath_amp;

                        // 4. Warm harmonic resonance (blooms subtly when thermal warmth accumulates)
                        osc1_phase = (osc1_phase + 110.0 / sample_rate) % 1.0;
                        osc2_phase = (osc2_phase + 164.81 / sample_rate) % 1.0;
                        let pad = ((osc1_phase * std::f32::consts::TAU).sin() * 0.65
                            + (osc2_phase * std::f32::consts::TAU).sin() * 0.35)
                            * warm_pad_amp;

                        let left = (room_sig * 0.92 + breath_sig * 0.7 + pad + fric_sig * pan_l)
                            * smooth_master;
                        let right = (room_sig * 0.75 + breath_sig * 1.0 + pad + fric_sig * pan_r)
                            * smooth_master;

                        if channels >= 2 {
                            frame[0] = left.clamp(-0.95, 0.95);
                            frame[1] = right.clamp(-0.95, 0.95);
                            for ch in frame.iter_mut().skip(2) {
                                *ch = 0.0;
                            }
                        } else if !frame.is_empty() {
                            frame[0] = ((left + right) * 0.5).clamp(-0.95, 0.95);
                        }
                    }
                },
                |_err| {},
                None,
            )
            .ok()?;

        stream.play().ok()?;
        Some(stream)
    }
}
