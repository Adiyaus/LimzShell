use crate::theme::{EXPANDED_HEIGHT, EXPANDED_RADIUS, EXPANDED_WIDTH, IDLE_HEIGHT, IDLE_RADIUS};

const MAX_DT_SECS: f32 = 0.033;
const SMOOTH_STIFFNESS: f32 = 360.0;
const SMOOTH_DAMPING: f32 = 30.0;
const SMOOTH_MASS: f32 = 0.85;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringValue {
    pub position: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl SpringValue {
    pub const fn new(initial: f32, stiffness: f32, damping: f32, mass: f32) -> Self {
        Self {
            position: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
            mass,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    pub fn snap_to(&mut self, value: f32) {
        if value.is_finite() {
            self.position = value;
            self.target = value;
            self.velocity = 0.0;
        }
    }

    pub fn step(&mut self, dt_secs: f32, reduced_motion: bool) {
        if reduced_motion {
            self.snap_to(self.target);
            return;
        }
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        let dt = dt_secs.min(MAX_DT_SECS);
        let mass = if self.mass.is_finite() && self.mass > 1e-4 {
            self.mass
        } else {
            1.0
        };

        // Two semi-implicit Euler substeps stay stable up to high stiffness across 30-240Hz.
        let sub_dt = dt * 0.5;
        for _ in 0..2 {
            let displacement = self.position - self.target;
            let force = -self.stiffness * displacement - self.damping * self.velocity;
            let accel = force / mass;
            self.velocity += accel * sub_dt;
            self.position += self.velocity * sub_dt;
        }

        if !self.position.is_finite() || !self.velocity.is_finite() {
            self.snap_to(self.target);
        }
    }

    pub fn is_settled(&self, pos_eps: f32, vel_eps: f32) -> bool {
        (self.position - self.target).abs() <= pos_eps && self.velocity.abs() <= vel_eps
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PillAnimator {
    pub width: SpringValue,
    pub height: SpringValue,
    pub radius: SpringValue,
    pub expand_progress: SpringValue,
}

impl PillAnimator {
    pub fn new(initial_idle_width: f32) -> Self {
        Self {
            width: SpringValue::new(
                initial_idle_width,
                SMOOTH_STIFFNESS,
                SMOOTH_DAMPING,
                SMOOTH_MASS,
            ),
            height: SpringValue::new(IDLE_HEIGHT, SMOOTH_STIFFNESS, SMOOTH_DAMPING, SMOOTH_MASS),
            radius: SpringValue::new(IDLE_RADIUS, SMOOTH_STIFFNESS, SMOOTH_DAMPING, SMOOTH_MASS),
            expand_progress: SpringValue::new(0.0, SMOOTH_STIFFNESS, SMOOTH_DAMPING, SMOOTH_MASS),
        }
    }

    pub fn set_state(&mut self, expanded: bool, idle_width: f32) {
        if expanded {
            self.width.set_target(EXPANDED_WIDTH);
            self.height.set_target(EXPANDED_HEIGHT);
            self.radius.set_target(EXPANDED_RADIUS);
            self.expand_progress.set_target(1.0);
        } else {
            self.width.set_target(idle_width);
            self.height.set_target(IDLE_HEIGHT);
            self.radius.set_target(IDLE_RADIUS);
            self.expand_progress.set_target(0.0);
        }
    }

    pub fn step(&mut self, dt_secs: f32, reduced_motion: bool) {
        self.width.step(dt_secs, reduced_motion);
        self.height.step(dt_secs, reduced_motion);
        self.radius.step(dt_secs, reduced_motion);
        self.expand_progress.step(dt_secs, reduced_motion);

        if !self.is_active() {
            self.width.snap_to(self.width.target);
            self.height.snap_to(self.height.target);
            self.radius.snap_to(self.radius.target);
            self.expand_progress.snap_to(self.expand_progress.target);
        }
    }

    pub fn is_active(&self) -> bool {
        !(self.width.is_settled(0.15, 0.5)
            && self.height.is_settled(0.15, 0.5)
            && self.radius.is_settled(0.1, 0.5)
            && self.expand_progress.is_settled(0.005, 0.02))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_smoothly_without_nan_or_wild_overshoot() {
        let mut spring = SpringValue::new(34.0, 360.0, 30.0, 0.85);
        spring.set_target(148.0);

        let mut max_pos = 34.0_f32;
        for _ in 0..240 {
            spring.step(1.0 / 120.0, false);
            assert!(spring.position.is_finite());
            assert!(spring.velocity.is_finite());
            max_pos = max_pos.max(spring.position);
        }

        assert!(max_pos < 160.0, "overshoot too large: {max_pos}");
        assert!(spring.is_settled(0.1, 0.5));
        assert!((spring.position - 148.0).abs() < 0.1);
    }

    #[test]
    fn spring_clamps_huge_or_invalid_dt_safely() {
        let mut spring = SpringValue::new(186.0, 360.0, 30.0, 0.85);
        spring.set_target(420.0);

        spring.step(f32::NAN, false);
        assert!(spring.position.is_finite());
        spring.step(-0.5, false);
        assert!(spring.position.is_finite());
        spring.step(2.0, false);
        assert!(spring.position.is_finite());
        assert!(spring.position > 186.0 && spring.position < 500.0);
    }

    #[test]
    fn spring_snaps_instantly_when_reduced_motion_enabled() {
        let mut spring = SpringValue::new(17.0, 360.0, 30.0, 0.85);
        spring.set_target(26.0);
        spring.step(1.0 / 120.0, true);

        assert_eq!(spring.position, 26.0);
        assert_eq!(spring.velocity, 0.0);
        assert!(spring.is_settled(0.05, 0.05));
    }

    #[test]
    fn pill_animator_settles_to_zero_activity_after_morph() {
        let mut anim = PillAnimator::new(220.0);
        assert!(!anim.is_active());

        anim.set_state(true, 220.0);
        assert!(anim.is_active());

        for _ in 0..240 {
            anim.step(1.0 / 120.0, false);
            if !anim.is_active() {
                break;
            }
        }

        assert!(!anim.is_active());
        assert_eq!(anim.width.position, EXPANDED_WIDTH);
        assert_eq!(anim.height.position, EXPANDED_HEIGHT);
        assert_eq!(anim.radius.position, EXPANDED_RADIUS);
        assert_eq!(anim.expand_progress.position, 1.0);
    }
}
