use limzshell_core::models::ShellAnimationStyle;

use crate::state_machine::TopPillMorphTarget;

const MAX_DT_SECS: f32 = 0.033;

fn spring_params(style: ShellAnimationStyle) -> (f32, f32, f32) {
    match style {
        ShellAnimationStyle::Smooth => (360.0, 30.0, 0.85),
        ShellAnimationStyle::Snappy => (480.0, 34.0, 0.75),
        ShellAnimationStyle::Reduced => (900.0, 65.0, 0.40),
    }
}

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

    #[cfg(test)]
    pub fn set_physics(&mut self, stiffness: f32, damping: f32, mass: f32) {
        self.stiffness = stiffness;
        self.damping = damping;
        self.mass = mass;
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
    pub top_radius: SpringValue,
    pub bottom_radius: SpringValue,
    pub expand_progress: SpringValue,
    pub style: ShellAnimationStyle,
}

impl PillAnimator {
    pub fn new(initial: TopPillMorphTarget, style: ShellAnimationStyle) -> Self {
        let (k, d, m) = spring_params(style);
        Self {
            width: SpringValue::new(initial.width, k, d, m),
            height: SpringValue::new(initial.height, k, d, m),
            top_radius: SpringValue::new(initial.top_radius, k, d, m),
            bottom_radius: SpringValue::new(initial.bottom_radius, k, d, m),
            expand_progress: SpringValue::new(0.0, k, d, m),
            style,
        }
    }

    #[cfg(test)]
    pub fn set_style(&mut self, style: ShellAnimationStyle) {
        self.style = style;
        let (k, d, m) = spring_params(style);
        self.width.set_physics(k, d, m);
        self.height.set_physics(k, d, m);
        self.top_radius.set_physics(k, d, m);
        self.bottom_radius.set_physics(k, d, m);
        self.expand_progress.set_physics(k, d, m);
    }

    pub fn set_target(&mut self, target: TopPillMorphTarget, content_progress: f32) {
        self.width.set_target(target.width);
        self.height.set_target(target.height);
        self.top_radius.set_target(target.top_radius);
        self.bottom_radius.set_target(target.bottom_radius);
        self.expand_progress
            .set_target(content_progress.clamp(0.0, 1.0));
    }

    pub fn snap_target(&mut self, target: TopPillMorphTarget, content_progress: f32) {
        self.width.snap_to(target.width);
        self.height.snap_to(target.height);
        self.top_radius.snap_to(target.top_radius);
        self.bottom_radius.snap_to(target.bottom_radius);
        self.expand_progress
            .snap_to(content_progress.clamp(0.0, 1.0));
    }

    pub fn step(&mut self, dt_secs: f32, os_reduced_motion: bool) {
        let instant = os_reduced_motion || self.style == ShellAnimationStyle::Reduced;
        self.width.step(dt_secs, instant);
        self.height.step(dt_secs, instant);
        self.top_radius.step(dt_secs, instant);
        self.bottom_radius.step(dt_secs, instant);
        self.expand_progress.step(dt_secs, instant);

        if !self.is_active() {
            self.width.snap_to(self.width.target);
            self.height.snap_to(self.height.target);
            self.top_radius.snap_to(self.top_radius.target);
            self.bottom_radius.snap_to(self.bottom_radius.target);
            self.expand_progress.snap_to(self.expand_progress.target);
        }
    }

    pub fn is_active(&self) -> bool {
        !(self.width.is_settled(0.15, 0.5)
            && self.height.is_settled(0.15, 0.5)
            && self.top_radius.is_settled(0.1, 0.5)
            && self.bottom_radius.is_settled(0.1, 0.5)
            && self.expand_progress.is_settled(0.005, 0.02))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_smoothly_without_nan_or_wild_overshoot() {
        let mut spring = SpringValue::new(34.0, 360.0, 30.0, 0.85);
        spring.set_target(224.0);

        let mut max_pos = 34.0_f32;
        for _ in 0..240 {
            spring.step(1.0 / 120.0, false);
            assert!(spring.position.is_finite());
            assert!(spring.velocity.is_finite());
            max_pos = max_pos.max(spring.position);
        }

        assert!(max_pos < 245.0, "overshoot too large: {max_pos}");
        assert!(spring.is_settled(0.1, 0.5));
        assert!((spring.position - 224.0).abs() < 0.1);
    }

    #[test]
    fn spring_clamps_huge_or_invalid_dt_safely() {
        let mut spring = SpringValue::new(186.0, 360.0, 30.0, 0.85);
        spring.set_target(454.0);

        spring.step(f32::NAN, false);
        assert!(spring.position.is_finite());
        spring.step(-0.5, false);
        assert!(spring.position.is_finite());
        spring.step(2.0, false);
        assert!(spring.position.is_finite());
        assert!(spring.position > 186.0 && spring.position < 520.0);
    }

    #[test]
    fn pill_animator_settles_and_honors_reduced_animation_style() {
        let initial = TopPillMorphTarget {
            width: 220.0,
            height: 34.0,
            top_radius: 17.0,
            bottom_radius: 17.0,
        };
        let expanded = TopPillMorphTarget {
            width: 454.0,
            height: 224.0,
            top_radius: 28.0,
            bottom_radius: 28.0,
        };
        let mut anim = PillAnimator::new(initial, ShellAnimationStyle::Smooth);
        assert!(!anim.is_active());

        anim.set_target(expanded, 1.0);
        assert!(anim.is_active());

        for _ in 0..240 {
            anim.step(1.0 / 120.0, false);
            if !anim.is_active() {
                break;
            }
        }

        assert!(!anim.is_active());
        assert_eq!(anim.width.position, expanded.width);
        assert_eq!(anim.height.position, expanded.height);
        assert_eq!(anim.top_radius.position, expanded.top_radius);
        assert_eq!(anim.bottom_radius.position, expanded.bottom_radius);
        assert_eq!(anim.expand_progress.position, 1.0);

        anim.set_style(ShellAnimationStyle::Reduced);
        anim.set_target(initial, 0.0);
        anim.step(1.0 / 120.0, false);
        assert!(!anim.is_active());
        assert_eq!(anim.width.position, initial.width);
    }
}
