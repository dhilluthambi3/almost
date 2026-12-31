use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchGesture {
    Caress, // 0: Velvet elastic drag + lingering thermal warmth + soft shiver ripple
    Part,   // 1: Opens luminous silk veil outward & apart in depth, mends on release
    DrawIn, // 2: Draws nearby constellations gently toward fingertip in a warm vortex
    Ripple, // 3: Sends slow liquid silk tension waves across the figure
    Turn,   // 4: Orbit / inspect camera with left button
}

impl TouchGesture {
    pub fn as_u32(self) -> u32 {
        match self {
            Self::Caress => 0,
            Self::Part => 1,
            Self::DrawIn => 2,
            Self::Ripple => 3,
            Self::Turn => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Caress => "Caress",
            Self::Part => "Part",
            Self::DrawIn => "Draw in",
            Self::Ripple => "Ripple",
            Self::Turn => "Turn",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactPhase {
    Idle,
    Land,
    Slide,
    Linger,
    Lift,
}

impl ContactPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::Land => "LAND",
            Self::Slide => "SLIDE",
            Self::Linger => "LINGER",
            Self::Lift => "LIFT",
        }
    }
}

/// Shared Tactile Contact Solver (Page 4, 6, 7, 9)
/// Distinguishes moving slip from lingering stillness:
/// - Holding still on the breathing figure yields `relative_slip == 0.0` (zero friction sound!)
///   while gradually warming `linger_warmth` and pulsing the figure's heartbeat softly.
/// - Withdrawal or focus-loss latches `require_fresh_input`, so holding the button cannot reattach.
pub struct ContactState {
    pub active: bool,
    pub phase: ContactPhase,
    pub point: Vec3,
    pub velocity: Vec3,
    pub pressure: f32,
    pub relative_slip: f32,
    pub linger_duration: f32,
    pub warmth_energy: f32,
    pub heart_bpm: f32,
    pub breath_phase: f32,
    pub breath_level: f32,
    pub heart_pulse: f32,
    pub require_fresh_input: bool,
    pub withdrawn: bool,

    prev_point: Vec3,
    has_prev: bool,
    lift_timer: f32,
    heart_phase: f32,
}

impl ContactState {
    pub fn new() -> Self {
        Self {
            active: false,
            phase: ContactPhase::Idle,
            point: Vec3::ZERO,
            velocity: Vec3::ZERO,
            pressure: 0.0,
            relative_slip: 0.0,
            linger_duration: 0.0,
            warmth_energy: 0.0,
            heart_bpm: 62.0,
            breath_phase: 0.0,
            breath_level: 0.5,
            heart_pulse: 0.0,
            require_fresh_input: false,
            withdrawn: false,
            prev_point: Vec3::ZERO,
            has_prev: false,
            lift_timer: 0.0,
            heart_phase: 0.0,
        }
    }

    pub fn force_release(&mut self, latch_fresh: bool) {
        self.active = false;
        if latch_fresh {
            self.require_fresh_input = true;
        }
        self.pressure = 0.0;
        self.relative_slip = 0.0;
        self.velocity = Vec3::ZERO;
        self.has_prev = false;
        self.linger_duration = 0.0;
        self.lift_timer = 0.32;
        self.phase = ContactPhase::Lift;
    }

    pub fn step(
        &mut self,
        dt: f32,
        touching: bool,
        target_pressure: f32,
        world_point: Vec3,
        reduced_motion: bool,
    ) {
        let safe_dt = dt.max(1e-4);

        // 1. Living breathing rhythm (~12.5 breaths/min = 0.21 Hz)
        let breath_rate = if reduced_motion {
            0.0
        } else {
            0.21 * std::f32::consts::TAU
        };
        self.breath_phase = (self.breath_phase + safe_dt * breath_rate) % std::f32::consts::TAU;
        let raw_b = (self.breath_phase - std::f32::consts::FRAC_PI_2).sin() * 0.5 + 0.5;
        self.breath_level = if reduced_motion {
            0.5
        } else {
            raw_b.powf(1.28)
        };

        // 2. Heartbeat rhythm (62 bpm at rest, warming gently up to ~74 bpm with unhurried intimacy)
        let target_bpm = 62.0 + self.warmth_energy * 12.0;
        self.heart_bpm += (target_bpm - self.heart_bpm) * (1.0 - (-0.35 * safe_dt).exp());
        self.heart_phase = (self.heart_phase + safe_dt * (self.heart_bpm / 60.0)) % 1.0;
        // Double lub-dub cardiac envelope
        let lub = (-((self.heart_phase - 0.12) / 0.045).powi(2)).exp();
        let dub = (-((self.heart_phase - 0.28) / 0.055).powi(2)).exp() * 0.58;
        self.heart_pulse = if reduced_motion {
            0.0
        } else {
            (lub + dub).min(1.0)
        };

        // 3. Clear fresh-input latch only when the user actually releases input
        if !touching {
            self.require_fresh_input = false;
            self.withdrawn = false;
        }

        let wants_contact = touching && !self.require_fresh_input && !self.withdrawn;
        if !wants_contact {
            if self.active {
                self.force_release(false);
            }
            self.lift_timer = (self.lift_timer - safe_dt).max(0.0);
            self.pressure *= (-14.0 * safe_dt).exp();
            self.relative_slip = 0.0;
            self.velocity *= (-10.0 * safe_dt).exp();
            self.warmth_energy *= (-0.18 * safe_dt).exp(); // Warmth lingers tenderly after lift!
            self.phase = if self.lift_timer > 0.02 {
                ContactPhase::Lift
            } else {
                ContactPhase::Idle
            };
            return;
        }

        let just_landed = !self.active;
        if just_landed {
            self.active = true;
            self.prev_point = world_point;
            self.has_prev = true;
            self.linger_duration = 0.0;
        }

        self.point = world_point;
        let clamped_p = target_pressure.clamp(0.16, 1.0);
        self.pressure += (clamped_p - self.pressure) * (1.0 - (-14.0 * safe_dt).exp());

        let disp = if self.has_prev {
            world_point - self.prev_point
        } else {
            Vec3::ZERO
        };
        self.prev_point = world_point;
        self.has_prev = true;

        let inst_vel = disp / safe_dt;
        self.velocity = self.velocity.lerp(inst_vel, 1.0 - (-18.0 * safe_dt).exp());

        let speed = self.velocity.length();
        // Strict deadzone: a still hand produces zero sliding slip (Page 7 & 9)
        self.relative_slip = if speed < 0.014 {
            0.0
        } else {
            (speed - 0.014).min(3.0)
        };

        if self.relative_slip == 0.0 {
            self.linger_duration += safe_dt;
            // Slow lingering stillness builds deep warmth quietly
            self.warmth_energy = (self.warmth_energy + safe_dt * 0.22 * self.pressure).min(1.0);
            self.phase = if just_landed {
                ContactPhase::Land
            } else {
                ContactPhase::Linger
            };
        } else {
            self.linger_duration = (self.linger_duration - safe_dt * 0.8).max(0.0);
            // Slow unhurried caresses warm deeply; frantic harsh shaking cools slightly
            let tenderness = (1.0 - ((self.relative_slip - 0.55).max(0.0) / 1.8)).clamp(0.0, 1.0);
            self.warmth_energy = (self.warmth_energy
                + safe_dt * (0.28 * tenderness - 0.14 * (1.0 - tenderness)))
                .clamp(0.0, 1.0);
            self.phase = ContactPhase::Slide;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_hand_produces_zero_slip_and_lingers() {
        let mut c = ContactState::new();
        for _ in 0..30 {
            c.step(1.0 / 60.0, true, 0.4, Vec3::new(0.1, 0.2, 0.1), false);
        }
        assert!(c.active);
        assert_eq!(c.relative_slip, 0.0);
        assert_eq!(c.phase, ContactPhase::Linger);
        assert!(c.warmth_energy > 0.02);
    }

    #[test]
    fn withdrawal_latch_cannot_reattach_while_held() {
        let mut c = ContactState::new();
        c.step(1.0 / 60.0, true, 0.4, Vec3::ZERO, false);
        assert!(c.active);

        c.force_release(true);
        assert!(!c.active);

        // Holding button cannot reattach
        c.step(1.0 / 60.0, true, 0.4, Vec3::ZERO, false);
        assert!(!c.active);

        // Releasing then pressing fresh re-enables contact
        c.step(1.0 / 60.0, false, 0.4, Vec3::ZERO, false);
        c.step(1.0 / 60.0, true, 0.4, Vec3::ZERO, false);
        assert!(c.active);
    }
}
