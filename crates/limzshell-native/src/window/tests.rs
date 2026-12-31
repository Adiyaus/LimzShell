use super::region::{
    compute_pill_window_bounds, compute_top_pill_region_rects, GpuTrimCommand, GpuTrimScheduler,
};
use super::*;
use crate::dock_state::BarPosition;
use crate::layout::compute_morph_pill_rect;
use crate::state_machine::{TOP_PILL_CANVAS_HEIGHT, TOP_PILL_CANVAS_WIDTH};
use windows::Win32::Foundation::{LPARAM, RECT};

#[test]
fn decode_lparam_coords_preserves_negative_multi_monitor_coordinates() {
    let x: i16 = -320;
    let y: i16 = -45;
    let packed = ((y as u16 as usize) << 16) | (x as u16 as usize);
    assert_eq!(decode_lparam_coords(LPARAM(packed as isize)), (-320, -45));

    let px: i16 = 960;
    let py: i16 = 18;
    let packed_pos = ((py as u16 as usize) << 16) | (px as u16 as usize);
    assert_eq!(decode_lparam_coords(LPARAM(packed_pos as isize)), (960, 18));
}

#[test]
fn compute_pill_window_bounds_anchors_top_and_bottom_across_dpi_scales() {
    let mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    for scale in [1.0_f32, 1.25, 1.5] {
        let center_dip = (1920.0 / scale) * 0.42;
        let (tx, ty, tw, th) =
            compute_pill_window_bounds(mon, Some(center_dip), scale, BarPosition::Top);
        assert_eq!(ty, mon.top);
        assert_eq!(tw, (TOP_PILL_CANVAS_WIDTH * scale).round() as u32);
        assert_eq!(th, (TOP_PILL_CANVAS_HEIGHT * scale).round() as u32);
        let pill_cx_px = tx as f32 + TOP_PILL_CANVAS_WIDTH * 0.5 * scale;
        assert!((pill_cx_px - center_dip * scale).abs() <= 1.0);

        let (bx, by, bw, bh) =
            compute_pill_window_bounds(mon, Some(center_dip), scale, BarPosition::Bottom);
        assert_eq!(bx, tx);
        assert_eq!((bw, bh), (tw, th));
        assert_eq!(by + bh as i32, mon.bottom);
    }
}

#[test]
fn gpu_trim_scheduler_delays_trim_cancels_on_interaction_and_fires_once() {
    let mut sched = GpuTrimScheduler::default();

    assert_eq!(sched.on_settled_idle(), GpuTrimCommand::None);
    assert_eq!(sched.on_frame_rendered(), GpuTrimCommand::None);
    assert_eq!(
        sched.on_settled_idle(),
        GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
    );
    assert_eq!(sched.on_settled_idle(), GpuTrimCommand::None);

    assert_eq!(sched.on_interaction(), GpuTrimCommand::CancelTimer);
    assert_eq!(sched.on_interaction(), GpuTrimCommand::None);

    assert_eq!(
        sched.on_settled_idle(),
        GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
    );
    assert_eq!(sched.on_timer_fired(true), GpuTrimCommand::None);

    assert_eq!(
        sched.on_settled_idle(),
        GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
    );
    assert_eq!(sched.on_timer_fired(false), GpuTrimCommand::ExecuteTrim);
    assert_eq!(sched.on_settled_idle(), GpuTrimCommand::None);
    assert_eq!(sched.on_timer_fired(false), GpuTrimCommand::None);
}

#[test]
fn compute_top_pill_region_rects_tracks_top_downward_and_bottom_upward_capsules() {
    let top_idle = compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 188.0, 38.0, BarPosition::Top);
    let top_rects = compute_top_pill_region_rects(top_idle, 19.0, 1.25);
    assert_eq!(top_rects.len(), 1);
    assert!(!top_rects[0].contains_px(4, 24));
    assert!(!top_rects[0].contains_px(297, 300));
    assert!(top_rects[0].contains_px(297, 30));

    let bot_idle = compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 188.0, 38.0, BarPosition::Bottom);
    let bot_idle_rects = compute_top_pill_region_rects(bot_idle, 19.0, 1.0);
    assert_eq!(bot_idle_rects.len(), 1);
    assert!(!bot_idle_rects[0].contains_px(238, 40));
    assert!(bot_idle_rects[0].contains_px(238, 250));

    let bot_exp = compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 454.0, 244.0, BarPosition::Bottom);
    let bot_exp_rects = compute_top_pill_region_rects(bot_exp, 28.0, 1.0);
    assert_eq!(bot_exp_rects.len(), 1);
    assert!(bot_exp_rects[0].contains_px(238, 40));
    assert!(bot_exp_rects[0].contains_px(238, 250));
}
