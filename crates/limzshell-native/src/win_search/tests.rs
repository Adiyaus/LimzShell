use super::calc::{evaluate_quick_calc, QuickCalcResult};
use super::list::{
    apply_query_backspace, apply_query_insert_char, az_jump_rail_metrics,
    search_power_button_rects, select_frequent_app_indices,
};
use super::{AZ_RAIL_HEIGHT, AZ_RAIL_TOP_OFFSET, SEARCH_BODY_HEIGHT_DIP, SEARCH_BODY_WIDTH_DIP};
use limzshell_core::models::{AppLaunchStat, InstalledApp};

#[test]
fn query_edit_supports_unicode_insert_and_ctrl_backspace() {
    let mut q = String::new();
    let mut cur = 0usize;
    for ch in "visual studio".chars() {
        apply_query_insert_char(&mut q, &mut cur, ch);
    }
    assert_eq!(q, "visual studio");
    assert_eq!(cur, 13);

    apply_query_backspace(&mut q, &mut cur, true);
    assert_eq!(q, "visual ");
    assert_eq!(cur, 7);

    apply_query_backspace(&mut q, &mut cur, false);
    assert_eq!(q, "visual");
    assert_eq!(cur, 6);
}

#[test]
fn select_frequent_apps_returns_up_to_five_ranked_by_frecency() {
    let apps: Vec<InstalledApp> = (0..6)
        .map(|i| InstalledApp {
            id: format!("a{i}"),
            name: format!("App {i}"),
            launch_path: format!(r"C:\App{i}.exe"),
            args: None,
            icon_base64: None,
            source: "startMenu".into(),
        })
        .collect();
    let stats = vec![AppLaunchStat {
        app_key: r"c:\app4.exe".into(),
        launch_count: 20,
        last_launched_ms: u64::MAX / 2,
    }];
    let top = select_frequent_app_indices(&apps, &stats, 5);
    assert_eq!(top.len(), 5);
    assert_eq!(top[0], 4);
}

#[test]
fn az_jump_rail_has_no_vertical_overlap_for_all_27_letters() {
    let (slot_h, pill_h) = az_jump_rail_metrics();
    assert!(
        slot_h >= 13.5,
        "A-Z rail slot_height too cramped: {slot_h:.2}"
    );
    assert!(
        pill_h <= slot_h,
        "Active pill ({pill_h:.2}) exceeds slot height ({slot_h:.2})"
    );
    const {
        assert!(AZ_RAIL_TOP_OFFSET + AZ_RAIL_HEIGHT <= SEARCH_BODY_HEIGHT_DIP - 42.0);
    }
}

#[test]
fn win_search_power_buttons_fit_all_four_labels_without_truncation() {
    let rects = search_power_button_rects(20.0, SEARCH_BODY_WIDTH_DIP, 518.0);
    assert!(rects[0].width >= 64.0, "Lock button too narrow");
    assert!(rects[1].width >= 68.0, "Sleep button too narrow");
    assert!(rects[2].width >= 78.0, "Restart button too narrow");
    assert!(rects[3].width >= 90.0, "Shut down button too narrow");
    for pair in rects.windows(2) {
        assert!(pair[0].right() < pair[1].x, "Power buttons overlap");
    }
}

#[test]
fn quick_calc_evaluates_precedence_parens_decimals_unary_and_shorthand() {
    assert_eq!(
        evaluate_quick_calc("2 + 3 * 4"),
        Some(QuickCalcResult {
            display: String::from("= 14"),
            plain: String::from("14"),
        })
    );
    assert_eq!(
        evaluate_quick_calc("(2 + 3) * 4"),
        Some(QuickCalcResult {
            display: String::from("= 20"),
            plain: String::from("20"),
        })
    );
    assert_eq!(
        evaluate_quick_calc("((10.5 - 2.5) * 3) / 4"),
        Some(QuickCalcResult {
            display: String::from("= 6"),
            plain: String::from("6"),
        })
    );
    assert_eq!(
        evaluate_quick_calc("-5 + 12"),
        Some(QuickCalcResult {
            display: String::from("= 7"),
            plain: String::from("7"),
        })
    );
    assert_eq!(
        evaluate_quick_calc("-(3 + 4) * 2"),
        Some(QuickCalcResult {
            display: String::from("= -14"),
            plain: String::from("-14"),
        })
    );
    assert_eq!(
        evaluate_quick_calc("17 % 5"),
        Some(QuickCalcResult {
            display: String::from("= 2"),
            plain: String::from("2"),
        })
    );
    assert_eq!(
        evaluate_quick_calc("1,500 x 107.3"),
        Some(QuickCalcResult {
            display: String::from("= 160,950"),
            plain: String::from("160950"),
        })
    );
    assert_eq!(
        evaluate_quick_calc("10 / 4"),
        Some(QuickCalcResult {
            display: String::from("= 2.5"),
            plain: String::from("2.5"),
        })
    );
}

#[test]
fn quick_calc_rejects_app_names_bare_numbers_div_zero_and_abuse() {
    for rejected in [
        "7-Zip",
        "1Password",
        "2026",
        "42",
        "-42",
        "100%",
        "10 / 0",
        "10 % 0",
        "5 / (3 - 3)",
        "notepad",
        "1 +",
        "",
    ] {
        assert_eq!(
            evaluate_quick_calc(rejected),
            None,
            "expected None for query `{rejected}`"
        );
    }
    let deep = format!("{}1+1{}", "(".repeat(40), ")".repeat(40));
    assert_eq!(evaluate_quick_calc(&deep), None);
    let huge = "999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999 * 10";
    assert_eq!(evaluate_quick_calc(huge), None);
}
