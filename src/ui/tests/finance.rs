use super::*;
use crate::{
    test_support::{AppHarness, collect_texts, date, priced_draft},
    ui::finance::BALANCE_CURVE_STROKE_WIDTH,
};

fn collect_balance_curve_colors(output: &FullOutput) -> Vec<Color32> {
    fn visit(shape: &epaint::Shape, colors: &mut Vec<Color32>) {
        match shape {
            epaint::Shape::LineSegment { stroke, .. }
                if (stroke.width - BALANCE_CURVE_STROKE_WIDTH).abs() < 0.05 =>
            {
                colors.push(stroke.color);
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, colors);
                }
            }
            _ => {}
        }
    }
    let mut colors = Vec::new();
    for clipped in &output.shapes {
        visit(&clipped.shape, &mut colors);
    }
    colors
}

#[test]
fn finance_screen_renders_chart_metrics_categories_and_undated() {
    let today = date("2026-12-01");
    let mut store = Store::default();
    store
        .add(&Draft {
            priority: 2,
            ..priced_draft(
                "Rent",
                Some(today),
                FlowKind::Expense,
                180_000,
                Some("Housing"),
                None,
            )
        })
        .unwrap();
    store
        .add(&priced_draft(
            "Salary",
            Some(today + Duration::days(3)),
            FlowKind::Income,
            250_000,
            Some("Salary"),
            None,
        ))
        .unwrap();
    store
        .add(&priced_draft(
            "Monitor",
            None,
            FlowKind::Expense,
            45_000,
            Some("Tech"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1600.0, 1200.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    for expected in [
        "Finance",
        "1W",
        "1M",
        "3M",
        "6M",
        "12M",
        "Money In",
        "Money Out",
        "Window Net",
        "Monthly Cashflow",
        "Ledger",
        "Undated",
    ] {
        assert!(texts.iter().any(|t| t == expected), "missing {expected}");
    }
    assert!(!texts.iter().any(|t| t == "Set Balance"));
    assert!(!texts.iter().any(|t| t == "Update Balance"));
    assert!(texts.iter().any(|t| t.contains("-$1,800")));
    assert!(texts.iter().any(|t| t.contains("+$2,500")));
    assert!(texts.iter().any(|t| t.contains("Housing")));
}

#[test]
fn finance_screen_new_action_opens_expanded_editor() {
    let today = date("2026-12-01");
    let mut harness = AppHarness::sample(Store::default(), today);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.frame(vec![], Modifiers::NONE);

    harness.app.act(Action::New(None));
    let editor = harness.app.editor.as_ref().expect("editor should open");
    assert!(editor.finance_expanded);
    assert!(!editor.changed());
}

#[test]
fn finance_header_renders_date_range_once_and_empty_state_copy() {
    let today = date("2026-12-01");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1200.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    let vp = harness.app.finance_state.active_viewport(harness.app.today);
    let expected_range = format!(
        "{} – {}",
        vp.start.format("%-d %b"),
        vp.end().format("%-d %b %Y")
    );
    let range_count = texts.iter().filter(|t| t.as_str() == expected_range).count();
    assert_eq!(
        range_count, 1,
        "date range '{expected_range}' should appear exactly once, got texts: {texts:?}"
    );
    assert!(texts.iter().any(|t| t == "No cashflow activity in this window."));
}

#[test]
fn finance_empty_balance_curve_uses_neutral_past_and_forecast_colors() {
    let today = date("2026-12-01");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1200.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let curve_colors = collect_balance_curve_colors(&out);

    assert!(
        !curve_colors.is_empty(),
        "expected balance curve segments to be painted"
    );
    assert!(
        curve_colors.contains(&MUTED),
        "expected past $0 curve segments in MUTED"
    );
    assert!(
        curve_colors.contains(&FINANCE_NEUTRAL_FORECAST),
        "expected future $0 curve segments in FINANCE_NEUTRAL_FORECAST"
    );
    assert!(
        curve_colors
            .iter()
            .all(|&c| c == MUTED || c == FINANCE_NEUTRAL_FORECAST),
        "flat $0 curve should not use green or red: {curve_colors:?}"
    );
}

#[test]
fn finance_ledger_labels_completed_income_as_received() {
    let today = date("2026-12-01");
    let mut store = Store::default();
    let salary_id = store
        .add(&priced_draft(
            "Salary",
            Some(today),
            FlowKind::Income,
            250_000,
            Some("Salary"),
            None,
        ))
        .unwrap();
    store.toggle(salary_id).unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1200.0, 1200.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(texts.iter().any(|t| t == "Received"));
    assert!(!texts.iter().any(|t| t == "Paid"));
}
