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
        "Balance Today",
        "In window · incl. forecast",
        "All time · due ≤ today",
        "Cashflow",
        "Monthly",
        "Weekly",
        "Include Forecast",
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

#[test]
fn finance_weekly_cashflow_collapses_beyond_eight_weeks_with_toggle() {
    let today = date("2026-12-01");
    let mut store = Store::default();
    for week in 0..10i64 {
        let day = date("2026-11-02") + Duration::days(week * 7);
        store
            .add(&priced_draft(
                &format!("Expense {week}"),
                Some(day),
                FlowKind::Expense,
                10_000 + (week as u64) * 100,
                Some("Groceries"),
                None,
            ))
            .unwrap();
    }

    let mut harness = AppHarness::sample(store, today).with_size(1400.0, 2400.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness
        .app
        .finance_state
        .select_timeframe(crate::finance::FinanceTimeframe::M3, today);
    harness.app.finance_state.cashflow_period = crate::ui::finance::CashflowPeriod::Weekly;
    let default_out = harness.frame(vec![], Modifiers::NONE);
    let default_texts = collect_texts(&default_out);
    let include_rect = crate::test_support::control_rect(&default_out, "Include Forecast");
    assert!(default_texts.iter().any(|t| t == "Cashflow"));
    assert!(!default_texts.iter().any(|t| t.contains("· Est.")));
    assert!(!default_texts.iter().any(|t| t == "Show All 10 Weeks"));

    harness.app.finance_state.show_forecast = true;
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);
    let hide_rect = crate::test_support::control_rect(&out, "Hide Forecast");
    let show_all_rect = crate::test_support::control_rect(&out, "Show All 10 Weeks");
    assert_eq!(hide_rect, include_rect);
    assert!(texts.iter().any(|t| t == "Hide Forecast"));
    assert!(texts.iter().any(|t| t.contains("· Est.")));
    assert!(texts.iter().any(|t| t == "Show All 10 Weeks"));
    assert!(!texts.iter().any(|t| t == "2 Nov – 8 Nov '26"));

    harness.app.finance_state.weekly_expanded = true;
    let expanded_out = harness.frame(vec![], Modifiers::NONE);
    let expanded_texts = collect_texts(&expanded_out);
    let show_fewer_rect = crate::test_support::control_rect(&expanded_out, "Show Fewer");
    assert_eq!(show_fewer_rect.size(), show_all_rect.size());
    assert_eq!(show_fewer_rect.left(), show_all_rect.left());
    assert!(expanded_texts.iter().any(|t| t == "Show Fewer"));
    assert!(expanded_texts.iter().any(|t| t == "2 Nov – 8 Nov '26"));
}

#[test]
fn finance_cashflow_rows_expand_to_show_per_category_breakdown() {
    let today = date("2026-12-03");
    let mut store = Store::default();
    store
        .add(&priced_draft(
            "Rent",
            Some(date("2026-12-01")),
            FlowKind::Expense,
            180_000,
            Some("Housing"),
            None,
        ))
        .unwrap();
    store
        .add(&priced_draft(
            "Market",
            Some(date("2026-12-02")),
            FlowKind::Expense,
            12_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1400.0, 1400.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let collapsed = collect_texts(&harness.frame(vec![], Modifiers::NONE));
    assert!(!collapsed.iter().any(|t| t == "▸" || t == "▾"));
    assert!(!collapsed.iter().any(|t| t == "Savings Rate"));
    assert!(!collapsed.iter().any(|t| t == "No income"));

    harness
        .app
        .finance_state
        .expanded_weeks
        .insert(crate::finance::week_start(date("2026-12-01")));
    harness
        .app
        .finance_state
        .expanded_months
        .insert(crate::model::month(date("2026-12-01")));
    let expanded = collect_texts(&harness.frame(vec![], Modifiers::NONE));
    assert_eq!(expanded.iter().filter(|t| t.as_str() == "No income").count(), 1);
    assert!(expanded.iter().any(|t| t == "Housing"));
    assert!(expanded.iter().any(|t| t == "Groceries"));

    harness.app.finance_state.cashflow_period = crate::ui::finance::CashflowPeriod::Weekly;
    let weekly_expanded = collect_texts(&harness.frame(vec![], Modifiers::NONE));
    assert_eq!(
        weekly_expanded
            .iter()
            .filter(|t| t.as_str() == "No income")
            .count(),
        1
    );
    assert!(weekly_expanded.iter().any(|t| t == "Housing"));
    assert!(weekly_expanded.iter().any(|t| t == "Groceries"));
}

#[test]
fn finance_chart_zoom_requires_ctrl_scroll_and_supports_zoom_buttons() {
    let today = date("2026-12-01");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1200.0, 900.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let initial_span = harness.app.finance_state.active_viewport(today).span_days;

    let zoom_in_rect = crate::test_support::control_rect(&out, "Zoom In");
    let zoom_out_rect = crate::test_support::control_rect(&out, "Zoom Out");
    let plot_pos = pos2(zoom_out_rect.left() - 120.0, zoom_out_rect.bottom() + 80.0);

    harness.frame(
        vec![
            Event::PointerMoved(plot_pos),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                source: MouseWheelSource::Unknown,
                phase: TouchPhase::Move,
                delta: vec2(0.0, 120.0),
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    assert_eq!(
        harness.app.finance_state.active_viewport(today).span_days,
        initial_span
    );

    harness.frame(
        vec![
            Event::PointerMoved(plot_pos),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                source: MouseWheelSource::Unknown,
                phase: TouchPhase::Move,
                delta: vec2(0.0, 120.0),
                modifiers: Modifiers::CTRL,
            },
        ],
        Modifiers::CTRL,
    );
    let zoomed_in_span = harness.app.finance_state.active_viewport(today).span_days;
    assert!(zoomed_in_span < initial_span);

    harness.click(zoom_out_rect.center());
    let zoomed_out_span = harness.app.finance_state.active_viewport(today).span_days;
    assert!(zoomed_out_span > zoomed_in_span);

    harness.click(zoom_in_rect.center());
    assert!(harness.app.finance_state.active_viewport(today).span_days < zoomed_out_span);
}

#[test]
fn finance_ledger_keeps_active_category_chip_visible_when_zero_results() {
    let today = date("2026-12-01");
    let mut store = Store::default();
    store
        .add(&priced_draft(
            "Rent",
            Some(today),
            FlowKind::Expense,
            180_000,
            Some("Housing"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1400.0, 1400.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.category = crate::finance::CategoryFilter::Named("Groceries".into());
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(texts.iter().any(|t| t == "Groceries · $0"));
    assert!(
        texts
            .iter()
            .any(|t| t == "No “Groceries” transactions in this window.")
    );
    assert!(!texts.iter().any(|t| t == "Clear Filter"));

    let all_rect = crate::test_support::control_rect(&out, "All Categories");
    harness.click(all_rect.center());
    assert_eq!(
        harness.app.finance_state.category,
        crate::finance::CategoryFilter::All
    );
}

#[test]
fn finance_cashflow_empty_state_surfaces_hidden_forecast_count() {
    let today = date("2026-12-01");
    let mut store = Store::default();
    store
        .add(&priced_draft(
            "Future Bonus",
            Some(date("2027-01-15")),
            FlowKind::Income,
            300_000,
            Some("Salary"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1200.0, 1000.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness
        .app
        .finance_state
        .select_timeframe(crate::finance::FinanceTimeframe::M3, today);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(
        texts
            .iter()
            .any(|t| t == "No past or current cashflow in this window. 1 future month hidden.")
    );
}

#[test]
fn finance_narrow_layout_with_large_amounts_and_long_categories_renders_cleanly() {
    let today = date("2026-12-01");
    let mut store = Store::default();
    store
        .add(&priced_draft(
            "Commercial Lease Payment for North Warehouse",
            Some(today),
            FlowKind::Expense,
            125_000_050,
            Some("Operations & Facilities Management"),
            None,
        ))
        .unwrap();
    store
        .add(&priced_draft(
            "Quarterly Enterprise Retainer Invoice",
            None,
            FlowKind::Income,
            250_000_000,
            Some("Long Consulting Category Name"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(900.0, 500.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(texts.iter().any(|t| t == "Balance Today"));
    assert!(texts.iter().any(|t| t == "-$1,250,000.50"));
    assert!(texts.iter().any(|t| t == "Undated"));
}
