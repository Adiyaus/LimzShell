use limzshell_core::models::ShellAnimationStyle;
use windows::Win32::Foundation::RECT;

#[cfg(test)]
use crate::layout::RectF;
use crate::state_machine::TopPillMorphTarget;

pub const MAX_DT_SECS: f32 = 0.025;
pub const MAX_SUBSTEP_SECS: f32 = 1.0 / 240.0;
pub const DRAWER_GAP_DIP: f32 = 8.0;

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

/// Live screen-space geometry snapshot of `BottomDockHost`'s Center Apps Dock for floating drawers.
#[derive(Debug, Clone, Copy)]
pub struct DockCenterAnchorSnapshot {
    pub monitor_rect: RECT,
    pub scale: f32,
    pub dock_center_x_px: i32,
    pub dock_top_y_px: i32,
    pub dock_bottom_y_px: i32,
    pub dock_w_dip: f32,
    pub dock_radius_dip: f32,
    pub unfold_downward: bool,
    pub animation_style: ShellAnimationStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverlayMorphPhase {
    #[default]
    Hidden,
    Opening,
    Open,
    Closing,
}

/// Shared 1/240s sub-stepped spring morph controller for floating dock drawers (`WinSearch` & `Alt+Tab`).
#[derive(Debug, Clone, Copy)]
pub struct OverlayMorphState {
    pub width: SpringValue,
    pub height: SpringValue,
    pub radius: SpringValue,
    pub content_t: SpringValue,
    pub phase: OverlayMorphPhase,
    pub idle_w: f32,
    pub idle_h: f32,
    pub idle_r: f32,
    pub target_w: f32,
    pub target_h: f32,
    pub target_r: f32,
    pub unfold_downward: bool,
    pub style: ShellAnimationStyle,
}

impl Default for OverlayMorphState {
    fn default() -> Self {
        let (k, d, m) = spring_params(ShellAnimationStyle::Smooth);
        Self {
            width: SpringValue::new(280.0, k, d, m),
            height: SpringValue::new(28.0, k, d, m),
            radius: SpringValue::new(14.0, k, d, m),
            content_t: SpringValue::new(0.0, k, d, m),
            phase: OverlayMorphPhase::Hidden,
            idle_w: 280.0,
            idle_h: 28.0,
            idle_r: 14.0,
            target_w: 604.0,
            target_h: 556.0,
            target_r: 20.0,
            unfold_downward: false,
            style: ShellAnimationStyle::Smooth,
        }
    }
}

impl OverlayMorphState {
    pub fn begin_open(
        &mut self,
        anchor: DockCenterAnchorSnapshot,
        target_w: f32,
        target_h: f32,
        target_r: f32,
        reduced_motion: bool,
    ) {
        self.style = anchor.animation_style;
        self.unfold_downward = anchor.unfold_downward;
        self.target_w = target_w.max(220.0);
        self.idle_w = anchor.dock_w_dip.clamp(220.0, self.target_w);
        self.idle_h = 28.0;
        self.idle_r = anchor.dock_radius_dip.clamp(8.0, 14.0);
        self.target_h = target_h.max(self.idle_h);
        self.target_r = target_r.max(4.0);

        let (k, d, m) = spring_params(self.style);
        for s in [
            &mut self.width,
            &mut self.height,
            &mut self.radius,
            &mut self.content_t,
        ] {
            s.stiffness = k;
            s.damping = d;
            s.mass = m;
        }

        if reduced_motion || self.style == ShellAnimationStyle::Reduced {
            self.width.snap_to(self.target_w);
            self.height.snap_to(self.target_h);
            self.radius.snap_to(self.target_r);
            self.content_t.snap_to(1.0);
            self.phase = OverlayMorphPhase::Open;
        } else {
            self.width.snap_to(self.idle_w);
            self.height.snap_to(self.idle_h);
            self.radius.snap_to(self.idle_r);
            self.content_t.snap_to(0.0);
            self.width.set_target(self.target_w);
            self.height.set_target(self.target_h);
            self.radius.set_target(self.target_r);
            self.content_t.set_target(1.0);
            self.phase = OverlayMorphPhase::Opening;
        }
    }

    pub fn begin_close(&mut self, reduced_motion: bool) {
        if self.phase == OverlayMorphPhase::Hidden {
            return;
        }
        if reduced_motion || self.style == ShellAnimationStyle::Reduced {
            self.width.snap_to(self.idle_w);
            self.height.snap_to(self.idle_h);
            self.radius.snap_to(self.idle_r);
            self.content_t.snap_to(0.0);
            self.phase = OverlayMorphPhase::Hidden;
        } else {
            self.width.set_target(self.idle_w);
            self.height.set_target(self.idle_h);
            self.radius.set_target(self.idle_r);
            self.content_t.set_target(0.0);
            self.phase = OverlayMorphPhase::Closing;
        }
    }

    pub fn is_visible(&self) -> bool {
        self.phase != OverlayMorphPhase::Hidden
    }

    pub fn is_open_or_opening(&self) -> bool {
        matches!(
            self.phase,
            OverlayMorphPhase::Opening | OverlayMorphPhase::Open
        )
    }

    pub fn is_animating(&self) -> bool {
        matches!(
            self.phase,
            OverlayMorphPhase::Opening | OverlayMorphPhase::Closing
        )
    }

    pub fn step(&mut self, dt_secs: f32, reduced_motion: bool) -> bool {
        if !self.is_animating() {
            return false;
        }
        let reduce = reduced_motion || self.style == ShellAnimationStyle::Reduced;
        self.width.step(dt_secs, reduce);
        self.height.step(dt_secs, reduce);
        self.radius.step(dt_secs, reduce);
        self.content_t.step(dt_secs, reduce);

        let early_close_settle = self.phase == OverlayMorphPhase::Closing
            && self.height.position <= 34.0
            && self.content_t.position <= 0.08;

        let settled = early_close_settle
            || (self.width.is_settled(0.6, 1.5)
                && self.height.is_settled(0.6, 1.5)
                && self.radius.is_settled(0.3, 1.0)
                && self.content_t.is_settled(0.01, 0.05));

        if settled {
            match self.phase {
                OverlayMorphPhase::Opening => {
                    self.width.snap_to(self.target_w);
                    self.height.snap_to(self.target_h);
                    self.radius.snap_to(self.target_r);
                    self.content_t.snap_to(1.0);
                    self.phase = OverlayMorphPhase::Open;
                }
                OverlayMorphPhase::Closing => {
                    self.width.snap_to(self.idle_w);
                    self.height.snap_to(self.idle_h);
                    self.radius.snap_to(self.idle_r);
                    self.content_t.snap_to(0.0);
                    self.phase = OverlayMorphPhase::Hidden;
                }
                OverlayMorphPhase::Hidden | OverlayMorphPhase::Open => {}
            }
        }
        true
    }

    pub fn content_alpha(&self) -> f32 {
        let t = self.content_t.position.clamp(0.0, 1.0);
        match self.phase {
            OverlayMorphPhase::Closing => ((t - 0.70) / 0.30).clamp(0.0, 1.0),
            OverlayMorphPhase::Hidden => 0.0,
            OverlayMorphPhase::Opening | OverlayMorphPhase::Open => {
                ((t - 0.18) / 0.82).clamp(0.0, 1.0)
            }
        }
    }

    pub fn content_settle_y(&self) -> f32 {
        let dir = if self.unfold_downward { -5.0 } else { 5.0 };
        (1.0 - self.content_t.position.clamp(0.0, 1.0)) * dir
    }

    #[cfg(test)]
    pub fn live_capsule_rect(
        &self,
        canvas_w: f32,
        canvas_h: f32,
        edge_inset: f32,
        center_x: f32,
    ) -> RectF {
        let w = self.width.position.clamp(40.0, canvas_w);
        let h = self.height.position.clamp(24.0, canvas_h);
        let x = (center_x - w * 0.5).clamp(0.0, (canvas_w - w).max(0.0));
        let y = if self.unfold_downward {
            edge_inset
        } else {
            (canvas_h - edge_inset - h).max(0.0)
        };
        RectF {
            x,
            y,
            width: w,
            height: h,
        }
    }
}

/// Computes physical `win_x_px` and local `capsule_center_x_dip` clamped inside the monitor
/// with `8 DIP` horizontal margins for same-VBlank horizontal lockstep tracking.
pub fn compute_dock_overlay_horizontal_pos(
    monitor_rect: RECT,
    scale: f32,
    center_x_px: i32,
    canvas_w_dip: f32,
) -> (i32, f32) {
    let s = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    let w_px = (canvas_w_dip * s).round() as i32;
    let margin_px = (8.0 * s).round() as i32;
    let min_x = monitor_rect.left + margin_px;
    let max_x = (monitor_rect.right - margin_px - w_px).max(min_x);
    let win_x = (center_x_px - w_px / 2).clamp(min_x, max_x);
    let center_x_dip = ((center_x_px - win_x) as f32 / s).clamp(0.0, canvas_w_dip);
    (win_x, center_x_dip)
}

/// Computes physical `(win_x_px, win_y_px)` and local `capsule_center_x_dip` so an overlay canvas
/// anchors cleanly outside Center Apps Dock by `DRAWER_GAP_DIP` (below for Top bar, above for Bottom bar)
/// while clamping safely inside the monitor with `8 DIP` horizontal margin.
pub fn compute_dock_overlay_window_pos(
    anchor: DockCenterAnchorSnapshot,
    canvas_w_dip: f32,
    canvas_h_dip: f32,
    edge_inset_dip: f32,
) -> (i32, i32, f32) {
    let s = if anchor.scale.is_finite() && anchor.scale > 0.25 {
        anchor.scale
    } else {
        1.0
    };
    let (win_x, center_x_dip) = compute_dock_overlay_horizontal_pos(
        anchor.monitor_rect,
        s,
        anchor.dock_center_x_px,
        canvas_w_dip,
    );
    let h_px = (canvas_h_dip * s).round() as i32;
    let inset_px = (edge_inset_dip * s).round() as i32;
    let gap_px = (DRAWER_GAP_DIP * s).round() as i32;
    let win_y = if anchor.unfold_downward {
        anchor.dock_bottom_y_px + gap_px - inset_px
    } else {
        anchor.dock_top_y_px - gap_px - h_px + inset_px
    };
    (win_x, win_y, center_x_dip)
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

    #[test]
    fn dock_overlay_floating_drawer_anchors_above_bottom_dock_with_zero_overlap() {
        let floating_anchor = DockCenterAnchorSnapshot {
            monitor_rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            scale: 1.0,
            dock_center_x_px: 960,
            dock_top_y_px: 1022,
            dock_bottom_y_px: 1072,
            dock_w_dip: 320.0,
            dock_radius_dip: 25.0,
            unfold_downward: false,
            animation_style: ShellAnimationStyle::Smooth,
        };
        let canvas_w = 632.0;
        let canvas_h = 562.0;
        let edge_inset = 2.0;
        let (wx, wy, cx) =
            compute_dock_overlay_window_pos(floating_anchor, canvas_w, canvas_h, edge_inset);

        let mut morph = OverlayMorphState::default();
        morph.begin_open(floating_anchor, 604.0, 556.0, 20.0, false);
        assert_eq!(morph.phase, OverlayMorphPhase::Opening);

        // Frame 0 starts as a 28 DIP tall floating drawer strictly above dock_top_y_px by DRAWER_GAP_DIP.
        let r0 = morph.live_capsule_rect(canvas_w, canvas_h, edge_inset, cx);
        assert_eq!(r0.width, 320.0);
        assert_eq!(r0.height, 28.0);
        let drawer_bottom_px = wy as f32 + r0.bottom();
        assert!(
            drawer_bottom_px < floating_anchor.dock_top_y_px as f32,
            "Bottom-bar drawer must stay strictly above dock_top_y_px"
        );
        assert!(
            (drawer_bottom_px - (floating_anchor.dock_top_y_px as f32 - DRAWER_GAP_DIP)).abs()
                <= 1.0,
            "Expected drawer bottom at {}, got {drawer_bottom_px}",
            floating_anchor.dock_top_y_px as f32 - DRAWER_GAP_DIP
        );
        assert!(
            (wx as f32 + r0.x + r0.width * 0.5 - floating_anchor.dock_center_x_px as f32).abs()
                <= 1.0
        );

        for _ in 0..480 {
            if !morph.step(1.0 / 120.0, false) {
                break;
            }
        }
        assert_eq!(morph.phase, OverlayMorphPhase::Open);
        let r_open = morph.live_capsule_rect(canvas_w, canvas_h, edge_inset, cx);
        assert_eq!(r_open.width, 604.0);
        assert_eq!(r_open.height, 556.0);
        assert!(
            (wy as f32 + r_open.bottom()
                - (floating_anchor.dock_top_y_px as f32 - DRAWER_GAP_DIP))
                .abs()
                <= 1.0
        );

        // Closing settles early once height <= 34 DIP and content_t <= 0.08 (no slow spring tail).
        morph.begin_close(false);
        assert_eq!(morph.phase, OverlayMorphPhase::Closing);
        let mut close_frames = 0usize;
        for _ in 0..480 {
            close_frames += 1;
            if !morph.step(1.0 / 120.0, false) {
                break;
            }
        }
        assert_eq!(morph.phase, OverlayMorphPhase::Hidden);
        assert!(
            close_frames < 90,
            "Early close settle should avoid slow spring tail, took {close_frames} frames"
        );
    }

    #[test]
    fn dock_overlay_floating_drawer_anchors_below_top_dock_and_clamps_monitor_edges() {
        let split_anchor = DockCenterAnchorSnapshot {
            monitor_rect: RECT {
                left: 0,
                top: 0,
                right: 1366,
                bottom: 768,
            },
            scale: 1.0,
            dock_center_x_px: 1050,
            dock_top_y_px: 8,
            dock_bottom_y_px: 46,
            dock_w_dip: 260.0,
            dock_radius_dip: 19.0,
            unfold_downward: true,
            animation_style: ShellAnimationStyle::Smooth,
        };
        let canvas_w = 980.0;
        let canvas_h = 220.0;
        let edge_inset = 2.0;
        let (wx, wy, cx) =
            compute_dock_overlay_window_pos(split_anchor, canvas_w, canvas_h, edge_inset);
        assert!(wx >= 8);
        assert!(wx + canvas_w as i32 <= 1366 - 8);

        let mut morph = OverlayMorphState::default();
        morph.begin_open(split_anchor, 952.0, 212.0, 20.0, false);
        let r0 = morph.live_capsule_rect(canvas_w, canvas_h, edge_inset, cx);
        // Frame 0 starts strictly below dock_bottom_y_px by DRAWER_GAP_DIP.
        let drawer_top_px = wy as f32 + r0.y;
        assert!(
            drawer_top_px > split_anchor.dock_bottom_y_px as f32,
            "Top-bar drawer must stay strictly below dock_bottom_y_px"
        );
        assert!(
            (drawer_top_px - (split_anchor.dock_bottom_y_px as f32 + DRAWER_GAP_DIP)).abs() <= 1.0,
            "Expected drawer top at {}, got {drawer_top_px}",
            split_anchor.dock_bottom_y_px as f32 + DRAWER_GAP_DIP
        );
        assert!((wx as f32 + r0.x + r0.width * 0.5 - 1050.0).abs() <= 1.0);

        for _ in 0..480 {
            if !morph.step(1.0 / 120.0, false) {
                break;
            }
        }
        let r_open = morph.live_capsule_rect(canvas_w, canvas_h, edge_inset, cx);
        assert!(
            (wy as f32 + r_open.y - (split_anchor.dock_bottom_y_px as f32 + DRAWER_GAP_DIP)).abs()
                <= 1.0
        );
        assert!(wx as f32 + r_open.right() <= 1366.0 - 8.0 + 0.5);
        assert!(wx as f32 + r_open.x >= 8.0 - 0.5);

        // Rapid switch simulation: closing overlay immediately superseded by another overlay.
        morph.begin_close(false);
        assert_eq!(morph.phase, OverlayMorphPhase::Closing);
        morph.begin_open(split_anchor, 604.0, 556.0, 20.0, false);
        assert_eq!(morph.phase, OverlayMorphPhase::Opening);
    }
}
