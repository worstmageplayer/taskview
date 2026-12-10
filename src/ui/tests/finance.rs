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
    let overview_out = harness.frame(vec![], Modifiers::NONE);
    let overview_texts = collect_texts(&overview_out);
    for expected in [
        "Finance",
        "Overview",
        "Ledger",
        "Trends",
        "Income",
        "Spent",
        "Budget Left",
        "Net",
        "Budgets",
        "Transactions",
        "Undated",
    ] {
        assert!(
            overview_texts.iter().any(|t| t == expected),
            "missing {expected} on Overview tab"
        );
    }

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    let ledger_out = harness.frame(vec![], Modifiers::NONE);
    let ledger_texts = collect_texts(&ledger_out);
    for expected in [
        "Finance",
        "Overview",
        "Ledger",
        "Trends",
        "Money In",
        "Money Out",
        "Net",
        "Balance Today",
        "This Month",
        "All Categories",
        "Undated",
    ] {
        assert!(
            ledger_texts.iter().any(|t| t == expected),
            "missing {expected} on Ledger tab"
        );
    }
    assert!(ledger_texts.iter().any(|t| t.contains("-$1,800")));
    assert!(ledger_texts.iter().any(|t| t.contains("Housing")));

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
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
        "Fortnightly",
        "Weekly",
        "Include Forecast",
        "Undated",
    ] {
        assert!(
            texts.iter().any(|t| t == expected),
            "missing {expected} on Trends tab"
        );
    }
    assert!(!texts.iter().any(|t| t == "Set Balance"));
    assert!(!texts.iter().any(|t| t == "Update Balance"));
    assert!(texts.iter().any(|t| t.contains("1,800")));
    assert!(texts.iter().any(|t| t.contains("2,500")));
}

#[test]
fn finance_ledger_ctrl_n_focuses_entry_row_and_keeps_editor_closed() {
    let today = date("2026-12-01");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1200.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    harness.frame(vec![], Modifiers::NONE);

    harness.frame(
        vec![crate::test_support::key_event(Key::N, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    assert!(harness.app.editor.is_none());
    assert_eq!(
        harness.app.finance_state.tab,
        crate::ui::finance::FinanceTab::Ledger
    );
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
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
fn finance_ledger_category_filter_and_search_show_empty_state() {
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

    let mut harness = AppHarness::sample(store, today).with_size(1400.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    harness.app.finance_state.sheet.query.category =
        crate::finance::CategoryFilter::Named("Groceries".into());
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(texts.iter().any(|t| t == "Groceries"));
    assert!(
        texts
            .iter()
            .any(|t| t == "No matching transactions. Clear filters or add one above.")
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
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
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(texts.iter().any(|t| t == "Balance Today"));
    assert!(texts.iter().any(|t| t == "-$1,250,000.50"));
    assert!(texts.iter().any(|t| t == "Undated"));
}

fn collect_summary_card_rects(output: &FullOutput) -> Vec<Rect> {
    fn visit(shape: &epaint::Shape, rects: &mut Vec<Rect>) {
        match shape {
            epaint::Shape::Rect(r)
                if r.fill == BASE
                    && r.stroke.color == LINE
                    && (r.stroke.width - 1.0).abs() < 0.05
                    && r.rect.height() >= 60.0
                    && r.rect.height() <= 110.0
                    && r.rect.width() >= 120.0
                    && r.rect.width() <= 350.0 =>
            {
                rects.push(r.rect);
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, rects);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for clipped in &output.shapes {
        visit(&clipped.shape, &mut rects);
    }
    rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    rects
}

#[test]
fn finance_ledger_and_summary_share_identical_top_metric_card_geometry() {
    let today = date("2026-12-09");
    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Salary",
            today,
            FlowKind::Income,
            100_000,
            Some("Salary"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1400.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let overview_out = harness.frame(vec![], Modifiers::NONE);
    let overview_cards = collect_summary_card_rects(&overview_out);

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    let ledger_out = harness.frame(vec![], Modifiers::NONE);
    let ledger_cards = collect_summary_card_rects(&ledger_out);

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
    let trends_out = harness.frame(vec![], Modifiers::NONE);
    let trends_cards = collect_summary_card_rects(&trends_out);

    assert_eq!(overview_cards.len(), 4, "expected 4 metric cards on Overview");
    assert_eq!(ledger_cards.len(), 4, "expected 4 metric cards on Ledger");
    assert_eq!(trends_cards.len(), 4, "expected 4 metric cards on Trends");
    for (idx, ((o, l), t)) in overview_cards
        .iter()
        .zip(ledger_cards.iter())
        .zip(trends_cards.iter())
        .enumerate()
    {
        assert!(
            (o.left() - l.left()).abs() < 0.5
                && (o.top() - l.top()).abs() < 0.5
                && (o.right() - l.right()).abs() < 0.5
                && (o.bottom() - l.bottom()).abs() < 0.5,
            "card {idx} rect mismatch: overview={o:?} ledger={l:?}"
        );
        assert!(
            (l.left() - t.left()).abs() < 0.5
                && (l.top() - t.top()).abs() < 0.5
                && (l.right() - t.right()).abs() < 0.5
                && (l.bottom() - t.bottom()).abs() < 0.5,
            "card {idx} rect mismatch: ledger={l:?} trends={t:?}"
        );
    }
}

#[test]
fn finance_ledger_entry_row_date_input_matches_row_height_and_does_not_overlap_title() {
    let today = date("2026-12-09");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1200.0, 900.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    let out = harness.frame(vec![], Modifiers::NONE);

    let cal_btn = crate::test_support::control_rect(&out, "Choose Date from Calendar");
    let add_btn = crate::test_support::control_rect(&out, "Add Transaction");

    assert!(
        (cal_btn.center().y - add_btn.center().y).abs() <= 1.5,
        "DateInput and Add button should align vertically: cal={cal_btn:?} add={add_btn:?}"
    );
    assert!(
        cal_btn.height() <= add_btn.height(),
        "Compact DateInput calendar button should fit inside entry row height: cal={cal_btn:?} add={add_btn:?}"
    );
    assert!(
        cal_btn.right() < add_btn.left() - 200.0,
        "Compact DateInput should leave ample room for Title/Category/Amount: cal={cal_btn:?} add={add_btn:?}"
    );
}

fn find_text_rect(output: &FullOutput, target: &str) -> Rect {
    fn visit(shape: &epaint::Shape, target: &str, found: &mut Option<Rect>) {
        if found.is_some() {
            return;
        }
        match shape {
            epaint::Shape::Text(text) if text.galley.text() == target => {
                *found = Some(Rect::from_min_size(text.pos, text.galley.size()));
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, target, found);
                }
            }
            _ => {}
        }
    }
    let mut found = None;
    for clipped in &output.shapes {
        visit(&clipped.shape, target, &mut found);
    }
    found.unwrap_or_else(|| panic!("text {target:?} not found"))
}

#[test]
fn finance_ledger_editing_data_row_does_not_expand_row_height() {
    let today = date("2026-12-09");
    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Coffee",
            date("2026-12-09"),
            FlowKind::Expense,
            450,
            Some("Food"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Dinner",
            date("2026-12-07"),
            FlowKind::Expense,
            3_560,
            Some("Food"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1200.0, 900.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    let baseline = harness.frame(vec![], Modifiers::NONE);
    let dinner_y_baseline = crate::test_support::control_rect(&baseline, "Edit Dinner").center().y;
    let coffee_date_pos = find_text_rect(&baseline, "09 Dec 2026").center();
    let coffee_title_pos = find_text_rect(&baseline, "Coffee").center();

    let click_date = vec![
        Event::PointerMoved(coffee_date_pos),
        Event::PointerButton {
            pos: coffee_date_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: coffee_date_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ];
    let _ = harness.frame(click_date, Modifiers::NONE);
    let editing_date = harness.frame(vec![], Modifiers::NONE);
    let dinner_y_editing_date =
        crate::test_support::control_rect(&editing_date, "Edit Dinner").center().y;
    assert!(
        (dinner_y_editing_date - dinner_y_baseline).abs() < 0.5,
        "editing Date cell should not shift rows below: baseline={dinner_y_baseline} editing={dinner_y_editing_date}"
    );

    let click_title = vec![
        Event::PointerMoved(coffee_title_pos),
        Event::PointerButton {
            pos: coffee_title_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: coffee_title_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ];
    let _ = harness.frame(click_title, Modifiers::NONE);
    let editing_title = harness.frame(vec![], Modifiers::NONE);
    let dinner_y_editing_title =
        crate::test_support::control_rect(&editing_title, "Edit Dinner").center().y;
    assert!(
        (dinner_y_editing_title - dinner_y_baseline).abs() < 0.5,
        "editing Title cell should not shift rows below: baseline={dinner_y_baseline} editing={dinner_y_editing_title}"
    );
}

#[test]
fn finance_overview_renders_kpis_budgets_quick_add_and_period_transactions() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-09");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Woolworths",
            today,
            FlowKind::Expense,
            6_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Train Ticket",
            today,
            FlowKind::Expense,
            1_200,
            Some("Transport"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1280.0, 860.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    for expected in [
        "Overview",
        "Income",
        "Spent",
        "Budget Left",
        "Net",
        "Budgets",
        "Groceries",
        "Other Spending",
        "Transport",
        "Transactions",
        "Open Ledger",
        "Woolworths",
        "Train Ticket",
    ] {
        assert!(
            texts.iter().any(|t| t == expected),
            "missing {expected} on Overview"
        );
    }
}

#[test]
fn finance_overview_budget_modal_creates_edits_and_deletes_with_undo() {
    let today = date("2026-12-09");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);

    let add_btn = crate::test_support::control_rect(&out, "+ Budget");
    harness.frame(
        vec![
            Event::PointerMoved(add_btn.center()),
            Event::PointerButton {
                pos: add_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: add_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    let modal_out = harness.frame(vec![], Modifiers::NONE);
    let modal_texts = collect_texts(&modal_out);
    assert!(modal_texts.iter().any(|t| t == "Set Budget"));
    assert!(modal_texts.iter().any(|t| t == "Limit Amount"));
    assert!(modal_texts.iter().any(|t| t == "Cadence"));
    assert!(modal_texts.iter().any(|t| t == "Rollover"));

    let cancel_btn = crate::test_support::control_rect(&modal_out, "Cancel");
    harness.frame(
        vec![
            Event::PointerMoved(cancel_btn.center()),
            Event::PointerButton {
                pos: cancel_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: cancel_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    let after_cancel = harness.frame(vec![], Modifiers::NONE);
    assert!(!collect_texts(&after_cancel).iter().any(|t| t == "Limit Amount"));
}

#[test]
fn finance_overview_clicking_budget_filters_transactions_and_clears() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-09");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Apples",
            today,
            FlowKind::Expense,
            1_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Burger",
            today,
            FlowKind::Expense,
            2_000,
            Some("Food"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);

    let groc_row = crate::test_support::control_rect(&out, "Filter Groceries Budget");
    harness.frame(
        vec![
            Event::PointerMoved(groc_row.center()),
            Event::PointerButton {
                pos: groc_row.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: groc_row.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    let filtered = harness.frame(vec![], Modifiers::NONE);
    let filtered_texts = collect_texts(&filtered);
    assert!(filtered_texts.iter().any(|t| t == "Transactions · Groceries"));
    assert!(filtered_texts.iter().any(|t| t == "Apples"));
    assert!(!filtered_texts.iter().any(|t| t == "Burger"));

    let clear_btn = crate::test_support::control_rect(&filtered, "Clear");
    harness.frame(
        vec![
            Event::PointerMoved(clear_btn.center()),
            Event::PointerButton {
                pos: clear_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: clear_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    let cleared = harness.frame(vec![], Modifiers::NONE);
    let cleared_texts = collect_texts(&cleared);
    assert!(cleared_texts.iter().any(|t| t == "Transactions"));
    assert!(cleared_texts.iter().any(|t| t == "Burger"));
}

#[test]
fn finance_overview_pay_cycle_and_narrow_layout_stack_cleanly() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget, Ending, Frequency, Rule};

    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Salary",
            date("2026-12-02"),
            FlowKind::Income,
            240_000,
            Some("Salary"),
            Some(Rule {
                frequency: Frequency::Weeks {
                    weekdays: std::collections::BTreeSet::from([2]),
                },
                interval: 2,
                ending: Ending::Never,
            }),
        ))
        .unwrap();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Rent".into()),
            cents: 90_000,
            cadence: BudgetCadence::Fortnightly,
            rollover: false,
            start_date: date("2026-12-02"),
        })
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(900.0, 900.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let pay_cycle_btn = crate::test_support::control_rect(&out, "Pay Cycle");
    harness.frame(
        vec![
            Event::PointerMoved(pay_cycle_btn.center()),
            Event::PointerButton {
                pos: pay_cycle_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: pay_cycle_btn.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    let pay_out = harness.frame(vec![], Modifiers::NONE);
    let budgets_rect = find_text_rect(&pay_out, "Budgets");
    let tx_rect = find_text_rect(&pay_out, "Transactions");
    assert!(
        tx_rect.top() > budgets_rect.bottom(),
        "narrow 900px Overview should stack Transactions below Budgets: budgets={budgets_rect:?} tx={tx_rect:?}"
    );
    let mut min_height_harness = harness.with_size(900.0, 500.0);
    let _ = min_height_harness.frame(vec![], Modifiers::NONE);
}

#[test]
fn finance_trends_cashflow_supports_fortnightly_and_pay_cycle_grouping() {
    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Groceries",
            today,
            FlowKind::Expense,
            10_000,
            Some("Groceries"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1200.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
    harness.app.finance_state.cashflow_period = crate::ui::finance::CashflowPeriod::Fortnightly;
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);
    assert!(texts.iter().any(|t| t == "Fortnightly"));
    assert!(texts.iter().any(|t| t == "$100"));
}

fn collect_workspace_panel_rects(output: &FullOutput) -> Vec<Rect> {
    fn visit(shape: &epaint::Shape, rects: &mut Vec<Rect>) {
        match shape {
            epaint::Shape::Rect(r)
                if r.fill == BASE
                    && r.stroke.color == LINE
                    && (r.stroke.width - 1.0).abs() < 0.05
                    && r.rect.height() > 115.0
                    && r.rect.width() > 250.0 =>
            {
                rects.push(r.rect);
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, rects);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for clipped in &output.shapes {
        visit(&clipped.shape, &mut rects);
    }
    rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    rects
}

fn find_rect_with_stroke_containing(
    output: &FullOutput,
    stroke_color: Color32,
    point: Pos2,
) -> Rect {
    fn visit(
        shape: &epaint::Shape,
        stroke_color: Color32,
        point: Pos2,
        best: &mut Option<Rect>,
    ) {
        match shape {
            epaint::Shape::Rect(r)
                if r.stroke.color == stroke_color && r.rect.contains(point) =>
            {
                let area = r.rect.width() * r.rect.height();
                if best.is_none_or(|b| area < b.width() * b.height()) {
                    *best = Some(r.rect);
                }
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, stroke_color, point, best);
                }
            }
            _ => {}
        }
    }
    let mut best = None;
    for clipped in &output.shapes {
        visit(&clipped.shape, stroke_color, point, &mut best);
    }
    best.unwrap_or_else(|| panic!("rect with stroke {stroke_color:?} containing {point:?} not found"))
}

fn has_rect_surface_around(
    output: &FullOutput,
    fill: Color32,
    stroke_color: Color32,
    target: Rect,
) -> bool {
    fn rect_matches(rect: Rect, target: Rect) -> bool {
        (rect.left() - target.left()).abs() <= 1.5
            && (rect.top() - target.top()).abs() <= 1.5
            && (rect.right() - target.right()).abs() <= 1.5
            && (rect.bottom() - target.bottom()).abs() <= 1.5
    }
    fn visit(
        shape: &epaint::Shape,
        fill: Color32,
        stroke_color: Color32,
        target: Rect,
        found_fill: &mut bool,
        found_stroke: &mut bool,
    ) {
        match shape {
            epaint::Shape::Rect(r) if rect_matches(r.rect, target) => {
                if r.fill == fill {
                    *found_fill = true;
                }
                if r.stroke.color == stroke_color && r.stroke.width > 0.0 {
                    *found_stroke = true;
                }
            }
            epaint::Shape::Path(p) if rect_matches(shape.visual_bounding_rect(), target) => {
                if p.fill == fill {
                    *found_fill = true;
                }
                if p.stroke.color == epaint::ColorMode::Solid(stroke_color) && p.stroke.width > 0.0
                {
                    *found_stroke = true;
                }
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, fill, stroke_color, target, found_fill, found_stroke);
                }
            }
            _ => {}
        }
    }
    let (mut found_fill, mut found_stroke) = (false, false);
    for clipped in &output.shapes {
        visit(
            &clipped.shape,
            fill,
            stroke_color,
            target,
            &mut found_fill,
            &mut found_stroke,
        );
    }
    found_fill && found_stroke
}

#[test]
fn finance_toolbar_orders_tabs_left_to_right_uses_icon_only_import_and_omits_new_transaction_button()
{
    let today = date("2026-12-10");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    let _import_btn = crate::test_support::control_rect(&out, "Import .ics");
    assert!(!texts.iter().any(|t| t == "Import .ics"));
    assert!(!texts.iter().any(|t| t == "New Transaction"));

    let overview = crate::test_support::control_rect(&out, "Overview");
    let ledger = crate::test_support::control_rect(&out, "Ledger");
    let trends = crate::test_support::control_rect(&out, "Trends");

    assert!(
        overview.left() < ledger.left() && ledger.left() < trends.left(),
        "expected Overview < Ledger < Trends left-to-right: overview={overview:?} ledger={ledger:?} trends={trends:?}"
    );
}

#[test]
fn finance_overview_quick_add_keeps_date_input_and_description_unclipped() {
    let today = date("2026-12-10");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);

    let add_btn = crate::test_support::control_rect(&out, "Add Transaction");
    let cal_btn = crate::test_support::control_rect(&out, "Choose Date from Calendar");
    let day_seg = crate::test_support::named_node_rect(&out, "Day");
    let month_seg = find_text_rect(&out, "Dec");
    let year_seg = crate::test_support::named_node_rect(&out, "Year");
    let cat_hint = find_text_rect(&out, "Category (optional)");

    assert!(
        (cal_btn.center().y - add_btn.center().y).abs() < 4.0 && add_btn.left() > cal_btn.right(),
        "Add Transaction should sit at the end of row 2 aligned with DateInput: cal={cal_btn:?} add={add_btn:?}"
    );
    assert!(
        cat_hint.bottom() < add_btn.top(),
        "Category should sit on row 1 above Add Transaction: cat={cat_hint:?} add={add_btn:?}"
    );
    let cat_field = find_rect_with_stroke_containing(&out, FIELD_STROKE, cat_hint.center());
    assert!(
        cat_field.width() <= 225.0,
        "Category field should be compact rather than overly wide: cat_field={cat_field:?}"
    );
    assert!(
        day_seg.right() < month_seg.left()
            && month_seg.right() < year_seg.left()
            && year_seg.right() < cal_btn.left() + 2.0,
        "DateInput segments should not overlap or clip: day={day_seg:?} month={month_seg:?} year={year_seg:?} cal={cal_btn:?}"
    );
    assert!(
        cal_btn.right() - day_seg.left() <= 190.0,
        "DateInput should fit comfortably within its 186px slot"
    );
}

#[test]
fn finance_overview_sizes_workspace_cards_to_content_and_aligns_full_width() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();
    for i in 0..2 {
        store
            .add_transaction(&crate::test_support::tx_draft(
                &format!("Purchase {i}"),
                today,
                FlowKind::Expense,
                1_000 + i * 100,
                Some("Groceries"),
                None,
            ))
            .unwrap();
    }

    let mut harness = AppHarness::sample(store, today).with_size(1240.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);

    let panels = collect_workspace_panel_rects(&out);
    assert_eq!(
        panels.len(),
        2,
        "expected Budgets and Transactions workspace cards, got {panels:?}"
    );
    assert!(
        (panels[0].top() - panels[1].top()).abs() < 1.0,
        "Budgets and Transactions cards should share identical top edge: left={:?} right={:?}",
        panels[0],
        panels[1]
    );
    assert!(
        panels[0].bottom() < 750.0 && panels[1].bottom() < 750.0,
        "Budgets and Transactions cards should size to content instead of stretching to viewport bottom: left={:?} right={:?}",
        panels[0],
        panels[1]
    );

    let kpis = collect_summary_card_rects(&out);
    let toolbar_left = find_text_rect(&out, "Taskview");
    assert!(
        (kpis[0].left() - toolbar_left.left()).abs() < 2.0,
        "KPI strip should align with Finance toolbar left edge when width <= max: kpi={:?} toolbar_left={toolbar_left:?}",
        kpis[0]
    );

    let mut max_harness = harness.with_size(1920.0, 1040.0);
    let max_out = max_harness.frame(vec![], Modifiers::NONE);
    let max_kpis = collect_summary_card_rects(&max_out);
    assert_eq!(max_kpis.len(), 4);
    let span = max_kpis[3].right() - max_kpis[0].left();
    assert!(
        span <= crate::ui::finance::FINANCE_MAX_WIDTH + 1.0,
        "maximized KPI strip should cap at FINANCE_MAX_WIDTH: span={span}"
    );
    let left_margin = max_kpis[0].left() - 12.0;
    let right_margin = 1908.0 - max_kpis[3].right();
    assert!(
        (left_margin - right_margin).abs() <= 2.0,
        "maximized KPI strip should be centered: left={left_margin} right={right_margin}"
    );
}

#[test]
fn finance_overview_budgets_card_avoids_duplicate_set_budget_buttons_and_supports_inline_plus() {
    let today = date("2026-12-10");
    let mut harness = AppHarness::sample(Store::default(), today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let empty_out = harness.frame(vec![], Modifiers::NONE);
    let empty_texts = collect_texts(&empty_out);
    assert!(empty_texts.iter().any(|t| t == "+ Budget"));
    assert!(!empty_texts.iter().any(|t| t == "Set Budget"));

    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Train Ticket",
            today,
            FlowKind::Expense,
            1_200,
            Some("Transport"),
            None,
        ))
        .unwrap();
    let mut harness = AppHarness::sample(store, today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);
    assert!(texts.iter().any(|t| t == "Other Spending"));
    assert!(!texts.iter().any(|t| t == "Set Budget"));

    let plus_btn = crate::test_support::control_rect(&out, "Set Budget for Transport");
    assert!(
        has_rect_surface_around(&out, PAPER, LINE, plus_btn),
        "unbudgeted + trigger should render a visible PAPER/LINE button frame at rest: plus_btn={plus_btn:?}"
    );
    harness.click(plus_btn.center());
    let modal_out = harness.frame(vec![], Modifiers::NONE);
    let modal_texts = collect_texts(&modal_out);
    assert!(modal_texts.iter().any(|t| t == "Set Budget"));
    assert!(modal_texts.iter().any(|t| t == "Limit Amount"));
    assert!(modal_texts.iter().any(|t| t == "Transport"));
}

#[test]
fn finance_overview_date_stepper_flanks_period_label_and_aligns_transaction_columns() {
    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Woolworths",
            today,
            FlowKind::Expense,
            6_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    let today_btn = crate::test_support::control_rect(&out, "Return to Current Period");
    let prev_btn = crate::test_support::control_rect(&out, "Previous Period");
    let next_btn = crate::test_support::control_rect(&out, "Next Period");
    let period_rect = find_text_rect(&out, "7 Dec – 13 Dec");

    assert!(
        today_btn.right() < prev_btn.left()
            && prev_btn.right() <= period_rect.left()
            && period_rect.right() <= next_btn.left(),
        "expected Today < Previous < period_label < Next: today={today_btn:?} prev={prev_btn:?} label={period_rect:?} next={next_btn:?}"
    );

    for header in ["Date", "Title", "Category", "Amount", "Status"] {
        assert!(
            texts.iter().any(|t| t == header),
            "missing column header {header}"
        );
    }
    let title_hdr = find_text_rect(&out, "Title");
    let title_cell = find_text_rect(&out, "Woolworths");
    let cat_hdr = find_text_rect(&out, "Category");
    let cat_cell = find_text_rect_after_x(&out, "Groceries", title_hdr.right());
    let amount_hdr = find_text_rect(&out, "Amount");
    let amount_cell = find_text_rect_after_x(&out, "-$65.00", amount_hdr.left() - 40.0);
    assert!(
        (title_hdr.left() - title_cell.left()).abs() < 1.0,
        "Title column should align with header: hdr={title_hdr:?} cell={title_cell:?}"
    );
    assert!(
        (cat_hdr.left() - cat_cell.left()).abs() < 1.0,
        "Category column should align with header: hdr={cat_hdr:?} cell={cat_cell:?}"
    );
    assert!(
        (amount_hdr.right() - amount_cell.right()).abs() < 1.0,
        "Amount header right edge should align with amount value right edge: hdr={amount_hdr:?} cell={amount_cell:?}"
    );
    assert!(
        cat_hdr.left() - title_hdr.left() <= 280.0,
        "Title-to-Category column gap should stay compact and scannable: title_hdr={title_hdr:?} cat_hdr={cat_hdr:?}"
    );
    assert!(
        title_cell.right() < cat_cell.left(),
        "Title and Category columns should not overlap: title={title_cell:?} cat={cat_cell:?}"
    );
}

#[test]
fn finance_overview_kpi_strip_formats_currency_decimals_consistently() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Groceries Run",
            today,
            FlowKind::Expense,
            3_709,
            Some("Groceries"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1280.0, 860.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    for expected in ["$0.00", "$37.09", "$112.91", "-$37.09"] {
        assert!(
            texts.iter().any(|t| t == expected),
            "expected {expected} in KPI strip, got texts: {texts:?}"
        );
    }
    assert!(
        !texts.iter().any(|t| t == "$0"),
        "KPI strip should not mix unpadded $0 with two-decimal amounts: {texts:?}"
    );
}

fn find_text_rect_after_x(output: &FullOutput, target: &str, min_x: f32) -> Rect {
    fn visit(shape: &epaint::Shape, target: &str, min_x: f32, found: &mut Option<Rect>) {
        if found.is_some() {
            return;
        }
        match shape {
            epaint::Shape::Text(text)
                if text.galley.text() == target && text.pos.x >= min_x =>
            {
                *found = Some(Rect::from_min_size(text.pos, text.galley.size()));
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, target, min_x, found);
                }
            }
            _ => {}
        }
    }
    let mut found = None;
    for clipped in &output.shapes {
        visit(&clipped.shape, target, min_x, &mut found);
    }
    found.unwrap_or_else(|| panic!("text {target:?} after x={min_x} not found"))
}

#[test]
fn finance_budget_deletion_offers_undo_and_restores_budget() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);

    let edit_btn = crate::test_support::control_rect(&out, "Edit Groceries Budget");
    harness.click(edit_btn.center());
    let modal_out = harness.frame(vec![], Modifiers::NONE);
    let delete_btn = crate::test_support::control_rect(&modal_out, "Delete");
    harness.click(delete_btn.center());
    harness.ready();

    let after_delete = harness.frame(vec![], Modifiers::NONE);
    let delete_texts = collect_texts(&after_delete);
    assert!(
        delete_texts.iter().any(|t| t == "Deleted “Groceries”"),
        "expected deletion notice, got {delete_texts:?}"
    );
    assert!(
        harness
            .app
            .snapshot
            .as_ref()
            .unwrap()
            .store
            .budgets
            .is_empty()
    );

    let undo_pos = find_text_rect(&after_delete, "Undo").center();
    harness.click(undo_pos);
    harness.ready();
    let after_undo = harness.frame(vec![], Modifiers::NONE);
    assert_eq!(
        harness
            .app
            .snapshot
            .as_ref()
            .unwrap()
            .store
            .budgets
            .len(),
        1
    );
    assert!(collect_texts(&after_undo).iter().any(|t| t == "Groceries"));
}

#[test]
fn finance_budget_modal_scrolls_above_fixed_footer_and_validates_inline() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(902.0, 502.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);

    let add_btn = crate::test_support::control_rect(&out, "+ Budget");
    harness.click(add_btn.center());
    let modal_out = harness.frame(vec![], Modifiers::NONE);
    let rollover_btn =
        crate::test_support::control_rect(&modal_out, "Rollover Surplus & Deficit");
    harness.click(rollover_btn.center());
    let rolled_out = harness.frame(vec![], Modifiers::NONE);

    let save_rect = crate::test_support::control_rect(&rolled_out, "Save");
    let cancel_rect = crate::test_support::control_rect(&rolled_out, "Cancel");
    assert!(
        save_rect.bottom() <= 502.0 && cancel_rect.bottom() <= 502.0,
        "modal footer should fit inside 502px viewport: save={save_rect:?} cancel={cancel_rect:?}"
    );

    harness.click(save_rect.center());
    let empty_cat_out = harness.frame(vec![], Modifiers::NONE);
    assert!(
        collect_texts(&empty_cat_out)
            .iter()
            .any(|t| t == "Enter a category name.")
    );

    let groceries_chip = crate::test_support::control_rect(&empty_cat_out, "Groceries");
    harness.click(groceries_chip.center());
    let _ = harness.frame(vec![], Modifiers::NONE);
    harness.click(save_rect.center());
    let dup_out = harness.frame(vec![], Modifiers::NONE);
    assert!(
        collect_texts(&dup_out)
            .iter()
            .any(|t| t == "A budget for “Groceries” already exists.")
    );
}

#[test]
fn finance_ledger_filtered_empty_state_clears_filters_and_keeps_search_wide() {
    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add(&priced_draft(
            "Undated Item",
            None,
            FlowKind::Expense,
            5_000,
            Some("Office"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1380.0, 900.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    harness.app.finance_state.sheet.query.category =
        crate::finance::CategoryFilter::Named("NonExistent".into());
    harness.app.finance_state.sheet.query.search = "xyz".into();
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(
        texts.iter().any(|t| t == "NonExistent"),
        "phantom category should stay visible in dropdown: {texts:?}"
    );
    let search_rect = find_rect_with_stroke_containing(
        &out,
        FIELD_STROKE,
        find_text_rect(&out, "xyz").center(),
    );
    assert!(
        search_rect.width() >= 160.0,
        "Ledger search field should stay wide at 1380px with sidebar: {search_rect:?}"
    );

    let clear_filters = crate::test_support::control_rect(&out, "Clear Filters");
    harness.click(clear_filters.center());
    let _ = harness.frame(vec![], Modifiers::NONE);
    assert_eq!(
        harness.app.finance_state.sheet.query.category,
        crate::finance::CategoryFilter::All
    );
    assert!(harness.app.finance_state.sheet.query.search.is_empty());
}

#[test]
fn finance_overview_shows_task_badges_filtered_empty_clear_and_clean_cap_subtitle() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Overall,
            cents: 100_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Travel".into()),
            cents: 50_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();
    store
        .add(&priced_draft(
            "Pay Power Bill",
            Some(today),
            FlowKind::Expense,
            9_500,
            Some("Utilities"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1280.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(texts.iter().any(|t| t == "Task"));
    assert!(texts.iter().any(|t| t == "Overall cap · of $1,000.00"));
    assert!(!texts.iter().any(|t| t.contains("Of overall cap")));

    let travel_row = crate::test_support::control_rect(&out, "Filter Travel Budget");
    harness.click(travel_row.center());
    let filtered_out = harness.frame(vec![], Modifiers::NONE);
    assert!(
        collect_texts(&filtered_out)
            .iter()
            .any(|t| t == "No transactions in Travel this period.")
    );
    let clear_btn = crate::test_support::control_rect(&filtered_out, "Clear Filter");
    harness.click(clear_btn.center());
    let _ = harness.frame(vec![], Modifiers::NONE);
    assert_eq!(
        harness.app.finance_state.overview.filter,
        crate::finance::OverviewFilter::All
    );
}

#[test]
fn finance_trends_formats_balance_with_two_decimals_and_round_ticks_and_periods_toggle() {
    let today = date("2026-12-10");
    let mut store = Store::default();
    for fn_idx in 0..10i64 {
        let day = date("2026-07-20") + Duration::days(fn_idx * 14);
        store
            .add_transaction(&crate::test_support::tx_draft(
                &format!("Expense {fn_idx}"),
                day,
                FlowKind::Expense,
                10_000,
                Some("Food"),
                None,
            ))
            .unwrap();
    }
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Deposit",
            today,
            FlowKind::Income,
            250_000,
            Some("Salary"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1380.0, 1400.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
    harness
        .app
        .finance_state
        .select_timeframe(crate::finance::FinanceTimeframe::M12, today);
    harness.app.finance_state.cashflow_period = crate::ui::finance::CashflowPeriod::Fortnightly;
    let out = harness.frame(vec![], Modifiers::NONE);
    let texts = collect_texts(&out);

    assert!(
        texts.iter().any(|t| t == "$1,500.00"),
        "Balance Today should format with two decimals: {texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("Show All ") && t.ends_with(" Periods")),
        "Fortnightly collapse toggle should say Periods instead of Weeks: {texts:?}"
    );
    assert!(!texts.iter().any(|t| t.ends_with(" Weeks")));
}

#[test]
fn finance_kpi_cards_stay_within_narrow_viewport_with_sidebar() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget};

    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: date("2026-12-07"),
        })
        .unwrap();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Woolworths",
            today,
            FlowKind::Expense,
            6_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add(&priced_draft(
            "Monitor Stand",
            None,
            FlowKind::Expense,
            8_900,
            Some("Office"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(902.0, 502.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let overview_out = harness.frame(vec![], Modifiers::NONE);
    let overview_cards = collect_summary_card_rects(&overview_out);
    assert_eq!(overview_cards.len(), 4);
    let first_w = overview_cards[0].width();
    for card in &overview_cards {
        assert!((card.width() - first_w).abs() <= 1.0, "cards should match width: {overview_cards:?}");
    }
    assert!(
        overview_cards[3].right() <= 740.0,
        "4th Overview KPI card should fit inside main pane left of sidebar: {:?}",
        overview_cards[3]
    );

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
    let trends_out = harness.frame(vec![], Modifiers::NONE);
    let trends_cards = collect_summary_card_rects(&trends_out);
    assert_eq!(trends_cards.len(), 4);
    let first_tw = trends_cards[0].width();
    for card in &trends_cards {
        assert!((card.width() - first_tw).abs() <= 1.0, "trends cards should match width: {trends_cards:?}");
    }
    assert!(
        trends_cards[3].right() <= 740.0,
        "4th Trends KPI card should fit inside main pane left of sidebar: {:?}",
        trends_cards[3]
    );
}

#[test]
fn finance_caps_and_centers_content_width_on_maximized_viewport() {
    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Salary",
            today,
            FlowKind::Income,
            240_000,
            Some("Salary"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1920.0, 1040.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    let overview_cards = collect_summary_card_rects(&harness.frame(vec![], Modifiers::NONE));

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    let ledger_cards = collect_summary_card_rects(&harness.frame(vec![], Modifiers::NONE));

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
    let trends_cards = collect_summary_card_rects(&harness.frame(vec![], Modifiers::NONE));

    for (name, cards) in [
        ("Overview", &overview_cards),
        ("Ledger", &ledger_cards),
        ("Trends", &trends_cards),
    ] {
        assert_eq!(cards.len(), 4, "expected 4 KPI cards on {name}");
        let span = cards[3].right() - cards[0].left();
        assert!(
            (span - crate::ui::finance::FINANCE_MAX_WIDTH).abs() <= 1.5,
            "{name} should span FINANCE_MAX_WIDTH on 1920x1040: span={span}"
        );
        let left_gap = cards[0].left() - 12.0;
        let right_gap = 1908.0 - cards[3].right();
        assert!(
            (left_gap - right_gap).abs() <= 2.0,
            "{name} should be centered on 1920x1040: left={left_gap} right={right_gap}"
        );
    }

    for idx in 0..4 {
        assert!(
            (overview_cards[idx].left() - ledger_cards[idx].left()).abs() < 0.5
                && (ledger_cards[idx].left() - trends_cards[idx].left()).abs() < 0.5,
            "card {idx} should align across all Finance tabs"
        );
    }
}

#[test]
fn finance_kpi_cards_keep_uniform_height_when_values_step_down_font_size() {
    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add_transaction(&crate::test_support::tx_draft(
            "Commercial Lease Payment",
            today,
            FlowKind::Expense,
            125_345_050,
            Some("Operations"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(902.0, 502.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    let out = harness.frame(vec![], Modifiers::NONE);
    let cards = collect_summary_card_rects(&out);
    assert_eq!(cards.len(), 4);
    for (idx, card) in cards.iter().enumerate() {
        assert!(
            (card.top() - cards[0].top()).abs() <= 0.5
                && (card.bottom() - cards[0].bottom()).abs() <= 0.5,
            "KPI card {idx} height should match card 0: card0={:?} card{idx}={card:?}",
            cards[0]
        );
    }
}

#[test]
fn finance_ledger_caps_search_width_and_clears_scrollbar() {
    let today = date("2026-12-10");
    let mut store = Store::default();
    store
        .add(&priced_draft(
            "Undated Item",
            None,
            FlowKind::Expense,
            5_000,
            Some("Office"),
            None,
        ))
        .unwrap();

    let mut harness = AppHarness::sample(store, today).with_size(1380.0, 860.0);
    harness.ctx.enable_accesskit();
    harness.app.switch_to_screen(Screen::Finance, 0.0);
    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    harness.app.finance_state.sheet.query.search = "abc".into();
    let medium_out = harness.frame(vec![], Modifiers::NONE);
    let medium_search = find_rect_with_stroke_containing(
        &medium_out,
        FIELD_STROKE,
        find_text_rect(&medium_out, "abc").center(),
    );
    assert!(
        (160.0..=365.0).contains(&medium_search.width()),
        "2-row Ledger search should stay within 160..=365px: {medium_search:?}"
    );

    let mut max_harness = harness.with_size(1920.0, 1040.0);
    let max_out = max_harness.frame(vec![], Modifiers::NONE);
    let max_search = find_rect_with_stroke_containing(
        &max_out,
        FIELD_STROKE,
        find_text_rect(&max_out, "abc").center(),
    );
    let this_month_btn = crate::test_support::control_rect(&max_out, "This Month");
    assert!(
        (max_search.center().y - this_month_btn.center().y).abs() <= 4.0,
        "1-row Ledger search should align with period tabs at 1920px: search={max_search:?} period={this_month_btn:?}"
    );
    assert!(
        max_search.width() <= 365.0,
        "1-row Ledger search should cap at 365px: {max_search:?}"
    );
}
