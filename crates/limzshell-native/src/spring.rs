use limzshell_core::models::ShellAnimationStyle;

use crate::state_machine::TopPillMorphTarget;

pub const MAX_DT_SECS: f32 = 0.025;
pub const MAX_SUBSTEP_SECS: f32 = 1.0 / 240.0;

fn spring_params(style: ShellAnimationStyle) -> (f32, f32, f32) {
    match style {
        ShellAnimationStyle::Smooth => (380.0, 34.0, 0.85),
        ShellAnimationStyle::Snappy => (520.0, 39.0, 0.75),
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

        // Fixed micro-substeps keep trajectories identical across 60Hz, 120Hz, 144Hz, and 165Hz.
        let steps = ((dt / MAX_SUBSTEP_SECS).ceil() as usize).max(1);
        let sub_dt = dt / steps as f32;
        for _ in 0..steps {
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

    fn snap_if_settled(&mut self, pos_eps: f32, vel_eps: f32) {
        if self.is_settled(pos_eps, vel_eps) {
            self.snap_to(self.target);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PillAnimator {
    pub width: SpringValue,
    pub height: SpringValue,
    pub top_radius: SpringValue,
    pub bottom_radius: SpringValue,
    pub expand_progress: SpringValue,
    pub tab_indicator_x: SpringValue,
    pub tab_indicator_w: SpringValue,
    pub tab_content_t: SpringValue,
    pub tab_slide_dir: f32,
    pub hud_display_level: SpringValue,
    pub pomodoro_ring_progress: SpringValue,
    pub media_display_progress: SpringValue,
    pub notif_scroll_y: SpringValue,
    pub stash_scroll_y: SpringValue,
    pub hover_t: SpringValue,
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
            tab_indicator_x: SpringValue::new(0.0, 560.0, 42.0, 0.78),
            tab_indicator_w: SpringValue::new(0.0, 560.0, 42.0, 0.78),
            tab_content_t: SpringValue::new(1.0, 420.0, 38.0, 0.80),
            tab_slide_dir: 0.0,
            hud_display_level: SpringValue::new(0.0, 360.0, 34.0, 0.80),
            pomodoro_ring_progress: SpringValue::new(1.0, 280.0, 30.0, 0.85),
            media_display_progress: SpringValue::new(0.0, 320.0, 32.0, 0.80),
            notif_scroll_y: SpringValue::new(0.0, 460.0, 41.0, 0.82),
            stash_scroll_y: SpringValue::new(0.0, 460.0, 41.0, 0.82),
            hover_t: SpringValue::new(0.0, 620.0, 46.0, 0.82),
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

    pub fn set_tab_indicator(&mut self, x: f32, w: f32, snap: bool) {
        if snap || self.tab_indicator_w.position <= 0.1 {
            self.tab_indicator_x.snap_to(x);
            self.tab_indicator_w.snap_to(w);
        } else {
            self.tab_indicator_x.set_target(x);
            self.tab_indicator_w.set_target(w);
        }
    }

    pub fn trigger_tab_transition(&mut self, dir: f32, reduced_motion: bool) {
        self.tab_slide_dir = if dir > 0.0 {
            1.0
        } else if dir < 0.0 {
            -1.0
        } else {
            0.0
        };
        if reduced_motion || self.style == ShellAnimationStyle::Reduced {
            self.tab_content_t.snap_to(1.0);
        } else {
            self.tab_content_t.position = 0.0;
            self.tab_content_t.velocity = 0.0;
            self.tab_content_t.set_target(1.0);
        }
    }

    pub fn set_hud_level(&mut self, ratio: f32, snap: bool) {
        let clamped = ratio.clamp(0.0, 1.0);
        if snap {
            self.hud_display_level.snap_to(clamped);
        } else {
            self.hud_display_level.set_target(clamped);
        }
    }

    pub fn set_pomodoro_progress(&mut self, ratio: f32, snap: bool) {
        let clamped = ratio.clamp(0.0, 1.0);
        if snap {
            self.pomodoro_ring_progress.snap_to(clamped);
        } else {
            self.pomodoro_ring_progress.set_target(clamped);
        }
    }

    pub fn set_media_progress(&mut self, ratio: f32, snap: bool) {
        let clamped = ratio.clamp(0.0, 1.0);
        if snap {
            self.media_display_progress.snap_to(clamped);
        } else {
            self.media_display_progress.set_target(clamped);
        }
    }

    pub fn set_notif_scroll_target(&mut self, target_y: f32, snap: bool) {
        let clamped = target_y.max(0.0);
        if snap {
            self.notif_scroll_y.snap_to(clamped);
        } else {
            self.notif_scroll_y.set_target(clamped);
        }
    }

    pub fn set_stash_scroll_target(&mut self, target_y: f32, snap: bool) {
        let clamped = target_y.max(0.0);
        if snap {
            self.stash_scroll_y.snap_to(clamped);
        } else {
            self.stash_scroll_y.set_target(clamped);
        }
    }

    pub fn trigger_hover_transition(&mut self, active: bool, reduced_motion: bool) {
        let target = if active { 1.0 } else { 0.0 };
        if reduced_motion || self.style == ShellAnimationStyle::Reduced {
            self.hover_t.snap_to(target);
        } else {
            if active {
                self.hover_t.position = 0.0;
                self.hover_t.velocity = 0.0;
            }
            self.hover_t.set_target(target);
        }
    }

    pub fn step(&mut self, dt_secs: f32, os_reduced_motion: bool) {
        let instant = os_reduced_motion || self.style == ShellAnimationStyle::Reduced;
        self.width.step(dt_secs, instant);
        self.height.step(dt_secs, instant);
        self.top_radius.step(dt_secs, instant);
        self.bottom_radius.step(dt_secs, instant);
        self.expand_progress.step(dt_secs, instant);
        self.tab_indicator_x.step(dt_secs, instant);
        self.tab_indicator_w.step(dt_secs, instant);
        self.tab_content_t.step(dt_secs, instant);
        self.hud_display_level.step(dt_secs, instant);
        self.pomodoro_ring_progress.step(dt_secs, instant);
        self.media_display_progress.step(dt_secs, instant);
        self.notif_scroll_y.step(dt_secs, instant);
        self.stash_scroll_y.step(dt_secs, instant);
        self.hover_t.step(dt_secs, instant);

        self.width.snap_if_settled(0.15, 0.5);
        self.height.snap_if_settled(0.15, 0.5);
        self.top_radius.snap_if_settled(0.1, 0.5);
        self.bottom_radius.snap_if_settled(0.1, 0.5);
        self.expand_progress.snap_if_settled(0.005, 0.02);
        self.tab_indicator_x.snap_if_settled(0.15, 0.5);
        self.tab_indicator_w.snap_if_settled(0.15, 0.5);
        self.tab_content_t.snap_if_settled(0.005, 0.02);
        self.hud_display_level.snap_if_settled(0.002, 0.01);
        self.pomodoro_ring_progress.snap_if_settled(0.001, 0.01);
        self.media_display_progress.snap_if_settled(0.001, 0.01);
        self.notif_scroll_y.snap_if_settled(0.25, 1.0);
        self.stash_scroll_y.snap_if_settled(0.25, 1.0);
        self.hover_t.snap_if_settled(0.008, 0.03);
    }

    pub fn is_active(&self) -> bool {
        !(self.width.is_settled(0.15, 0.5)
            && self.height.is_settled(0.15, 0.5)
            && self.top_radius.is_settled(0.1, 0.5)
            && self.bottom_radius.is_settled(0.1, 0.5)
            && self.expand_progress.is_settled(0.005, 0.02)
            && self.tab_indicator_x.is_settled(0.15, 0.5)
            && self.tab_indicator_w.is_settled(0.15, 0.5)
            && self.tab_content_t.is_settled(0.005, 0.02)
            && self.hud_display_level.is_settled(0.002, 0.01)
            && self.pomodoro_ring_progress.is_settled(0.001, 0.01)
            && self.media_display_progress.is_settled(0.001, 0.01)
            && self.notif_scroll_y.is_settled(0.25, 1.0)
            && self.stash_scroll_y.is_settled(0.25, 1.0)
            && self.hover_t.is_settled(0.008, 0.03))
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

    #[test]
    fn substepped_spring_is_consistent_across_60hz_120hz_144hz_and_50ms_spikes() {
        let simulate = |dt: f32, total_secs: f32| -> f32 {
            let mut s = SpringValue::new(34.0, 380.0, 34.0, 0.85);
            s.set_target(244.0);
            let steps = (total_secs / dt).round() as usize;
            for _ in 0..steps {
                s.step(dt, false);
                assert!(s.position.is_finite());
                assert!(s.velocity.is_finite());
            }
            s.position
        };

        // 0.25s is an exact integer multiple of 60Hz (15), 120Hz (30), and 144Hz (36).
        let p60 = simulate(1.0 / 60.0, 0.25);
        let p120 = simulate(1.0 / 120.0, 0.25);
        let p144 = simulate(1.0 / 144.0, 0.25);
        assert!(
            (p60 - p120).abs() < 0.25,
            "60Hz ({p60}) and 120Hz ({p120}) trajectories diverged"
        );
        assert!(
            (p120 - p144).abs() < 0.25,
            "120Hz ({p120}) and 144Hz ({p144}) trajectories diverged"
        );

        let mut spike = SpringValue::new(34.0, 380.0, 34.0, 0.85);
        spike.set_target(244.0);
        for _ in 0..20 {
            spike.step(0.050, false);
            assert!(spike.position.is_finite());
            assert!(spike.velocity.is_finite());
            assert!(spike.position <= 265.0);
        }
    }

    #[test]
    fn micro_interaction_springs_converge_to_inactive_and_snap_in_reduced_motion() {
        let initial = TopPillMorphTarget {
            width: 220.0,
            height: 34.0,
            top_radius: 17.0,
            bottom_radius: 17.0,
        };
        let mut anim = PillAnimator::new(initial, ShellAnimationStyle::Smooth);
        assert!(!anim.is_active());

        anim.set_tab_indicator(120.0, 70.0, true);
        anim.set_tab_indicator(210.0, 70.0, false);
        anim.trigger_tab_transition(1.0, false);
        anim.set_hud_level(0.75, false);
        anim.set_pomodoro_progress(0.42, false);
        anim.set_media_progress(0.65, false);
        anim.set_notif_scroll_target(88.0, false);
        anim.set_stash_scroll_target(44.0, false);
        anim.trigger_hover_transition(true, false);
        assert!(anim.is_active());

        for _ in 0..360 {
            anim.step(1.0 / 120.0, false);
            if !anim.is_active() {
                break;
            }
        }

        assert!(!anim.is_active());
        assert_eq!(anim.tab_indicator_x.position, 210.0);
        assert_eq!(anim.tab_indicator_w.position, 70.0);
        assert_eq!(anim.tab_content_t.position, 1.0);
        assert_eq!(anim.hud_display_level.position, 0.75);
        assert_eq!(anim.pomodoro_ring_progress.position, 0.42);
        assert_eq!(anim.media_display_progress.position, 0.65);
        assert_eq!(anim.notif_scroll_y.position, 88.0);
        assert_eq!(anim.stash_scroll_y.position, 44.0);
        assert_eq!(anim.hover_t.position, 1.0);

        // Reduced motion snaps every micro-interaction spring in a single step.
        anim.set_tab_indicator(150.0, 70.0, false);
        anim.set_hud_level(0.25, false);
        anim.set_notif_scroll_target(12.0, false);
        anim.trigger_hover_transition(false, true);
        anim.step(1.0 / 120.0, true);
        assert!(!anim.is_active());
        assert_eq!(anim.tab_indicator_x.position, 150.0);
        assert_eq!(anim.hud_display_level.position, 0.25);
        assert_eq!(anim.notif_scroll_y.position, 12.0);
        assert_eq!(anim.hover_t.position, 0.0);
    }
}
