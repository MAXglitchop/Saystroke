//! Damped harmonic spring physics matching Wispr Flow's extracted `motion` presets.
//!
//! Presets sourced from `motion-spring-presets.json` in `wispr-flow-research`:
//! - `status` (snappy Flow Bar): 600/35, 420/34, 300/28, 260/20 (m=0.8)
//! - `hub`: 500/45, 620/46 (m=0.9), 260/20 (m=0.8)

#[derive(Clone, Copy, Debug)]
pub struct SpringConfig {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl SpringConfig {
    pub const FLOW_SNAP: Self = Self { stiffness: 600.0, damping: 35.0, mass: 1.0 };
    pub const FLOW_EXPAND: Self = Self { stiffness: 420.0, damping: 34.0, mass: 1.0 };
    pub const CARD_ENTER: Self = Self { stiffness: 300.0, damping: 28.0, mass: 1.0 };
    pub const HUB_STANDARD: Self = Self { stiffness: 500.0, damping: 45.0, mass: 1.0 };
    pub const HUB_PLAYFUL: Self = Self { stiffness: 260.0, damping: 20.0, mass: 0.8 };
}

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Spring {
    pub fn new(initial: f32) -> Self {
        Self { value: initial, velocity: 0.0, target: initial }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Advance with semi-implicit Euler substeps for unconditional stability.
    /// Returns `true` if still settling (caller should request repaint).
    pub fn step(&mut self, dt: f32, cfg: SpringConfig) -> bool {
        let clamped_dt = dt.clamp(0.0, 0.05);
        let steps = 4;
        let h = clamped_dt / steps as f32;
        for _ in 0..steps {
            let force = -cfg.stiffness * (self.value - self.target) - cfg.damping * self.velocity;
            let accel = force / cfg.mass;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        let settled = (self.value - self.target).abs() < 0.002 && self.velocity.abs() < 0.01;
        if settled {
            self.value = self.target;
            self.velocity = 0.0;
        }
        !settled
    }
}
