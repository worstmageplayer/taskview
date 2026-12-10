use super::*;
use crate::{
    model::{
        Ending, Frequency, Index, Rule, format_balance_cents, format_cents, format_signed_cents,
        parse_amount_cents,
    },
    persistence::TaskFile,
    test_support::{date as d, priced_draft, tx_draft},
};

#[test]
fn amount_and_balance_parsing_and_formatting_handle_cents_and_errors() {
    assert_eq!(parse_amount_cents("1800").unwrap(), 180_000);
    assert_eq!(parse_amount_cents("$1,800.5").unwrap(), 180_050);
    assert_eq!(parse_amount_cents("12.50").unwrap(), 1_250);
    assert_eq!(parse_amount_cents("0.99").unwrap(), 99);
    assert!(parse_amount_cents("").is_err());
    assert!(parse_amount_cents("0").is_err());
    assert!(parse_amount_cents("0.00").is_err());
    assert!(parse_amount_cents("-50").is_err());
    assert!(parse_amount_cents("12.345").is_err());

    assert_eq!(format_cents(180_000), "$1,800");
    assert_eq!(format_cents(1_250), "$12.50");
    assert_eq!(format_signed_cents(240_000), "+$2,400");
    assert_eq!(format_signed_cents(-180_000), "-$1,800");
    assert_eq!(format_signed_cents(0), "$0");
    assert_eq!(format_balance_cents(420_000), "$4,200");
    assert_eq!(format_balance_cents(-15_050), "-$150.50");
    assert_eq!(format_balance_cents(0), "$0");
}

#[test]
fn finance_entries_roundtrip_and_trim_category_on_save() {
    let dir = tempfile::tempdir().unwrap();
    let v3_path = dir.path().join("tasks.json");
    let (file, mut store) = TaskFile::open(&v3_path).unwrap();
    let id = store
        .add(&priced_draft(
            "Rent",
            Some(d("2026-12-01")),
            FlowKind::Expense,
            180_000,
            Some(" Housing "),
            None,
        ))
        .unwrap();
    file.save(&store).unwrap();
    drop(file);

    let (_file, loaded) = TaskFile::open(&v3_path).unwrap();
    assert_eq!(loaded.version, 3);
    let finance = loaded.tasks[&id].finance.as_ref().unwrap();
    assert_eq!(finance.kind, FlowKind::Expense);
    assert_eq!(finance.cents, 180_000);
    assert_eq!(finance.category.as_deref(), Some("Housing"));
}

#[test]
fn balance_starts_at_zero_before_earliest_task_and_accumulates_running_balance() {
    let today = d("2026-12-10");
    let mut store = Store::default();

    let past_bill = store
        .add(&priced_draft(
            "Electric Bill",
            Some(d("2026-12-08")),
            FlowKind::Expense,
            20_000,
            Some("Utilities"),
            None,
        ))
        .unwrap();

    store
        .add(&priced_draft(
            "Rent",
            Some(d("2026-12-12")),
            FlowKind::Expense,
            120_000,
            Some("Housing"),
            None,
        ))
        .unwrap();

    store
        .add(&priced_draft(
            "Salary",
            Some(d("2026-12-15")),
            FlowKind::Income,
            250_000,
            Some("Salary"),
            None,
        ))
        .unwrap();

    let viewport = FinanceViewport::new(d("2026-12-07"), 10);
    let report = build_report(&store, today, viewport, &CategoryFilter::All);

    assert_eq!(report.today_balance_cents, -20_000);
    assert_eq!(report.unpaid_due_count, 1);
    assert_eq!(report.unpaid_due_cents, 20_000);

    let bal = |date_str: &str| {
        report
            .points
            .iter()
            .find(|p| p.date == d(date_str))
            .map(|p| p.balance_cents)
            .unwrap()
    };
    assert_eq!(bal("2026-12-07"), 0);
    assert_eq!(bal("2026-12-08"), -20_000);
    assert_eq!(bal("2026-12-10"), -20_000);
    assert_eq!(bal("2026-12-12"), -140_000);
    assert_eq!(bal("2026-12-15"), 110_000);

    assert_eq!(report.ledger.len(), 3);
    assert_eq!(report.ledger[0].status, LedgerStatus::Pending);
    assert_eq!(report.ledger[0].running_balance_cents, -20_000);
    assert_eq!(report.ledger[1].status, LedgerStatus::Scheduled);
    assert_eq!(report.ledger[1].running_balance_cents, -140_000);
    assert_eq!(report.ledger[2].running_balance_cents, 110_000);

    let later_vp = FinanceViewport::new(d("2026-12-11"), 6);
    let later_report = build_report(&store, today, later_vp, &CategoryFilter::All);
    assert_eq!(
        later_report
            .points
            .iter()
            .find(|p| p.date == d("2026-12-12"))
            .unwrap()
            .balance_cents,
        -140_000
    );

    store.toggle(past_bill).unwrap();
    let paid_report = build_report(&store, today, viewport, &CategoryFilter::All);
    assert_eq!(paid_report.unpaid_due_count, 0);
    assert_eq!(paid_report.unpaid_due_cents, 0);
    assert_eq!(paid_report.ledger[0].status, LedgerStatus::Paid);
    assert_eq!(paid_report.today_balance_cents, -20_000);
}

#[test]
fn monthly_pnl_projects_recurring_without_double_counting() {
    let today = d("2026-12-01");
    let mut store = Store::default();
    store
        .add(&priced_draft(
            "Rent",
            Some(today),
            FlowKind::Expense,
            180_000,
            Some("Housing"),
            Some(Rule {
                frequency: Frequency::Months,
                interval: 1,
                ending: Ending::Never,
            }),
        ))
        .unwrap();
    store.ensure(d("2027-01-31")).unwrap();
    store
        .add(&priced_draft(
            "Salary",
            Some(d("2026-12-15")),
            FlowKind::Income,
            300_000,
            Some("Salary"),
            Some(Rule {
                frequency: Frequency::Months,
                interval: 1,
                ending: Ending::Never,
            }),
        ))
        .unwrap();
    let undated_id = store
        .add(&priced_draft(
            "New Laptop",
            None,
            FlowKind::Expense,
            150_000,
            Some("Tech"),
            None,
        ))
        .unwrap();

    let viewport = FinanceViewport::new(d("2026-12-01"), 90);
    let report = build_report(&store, today, viewport, &CategoryFilter::All);
    assert_eq!(report.months.len(), 3);
    assert_eq!(report.months[0].in_cents, 300_000);
    assert_eq!(report.months[0].out_cents, 180_000);
    assert_eq!(report.months[0].net_cents, 120_000);
    assert_eq!(report.undated_ids, vec![undated_id]);

    let housing = build_report(
        &store,
        today,
        viewport,
        &CategoryFilter::Named("housing".into()),
    );
    assert_eq!(housing.ledger.len(), 3);
    assert_eq!(housing.categories.len(), 2);
}

#[test]
fn viewport_pan_and_zoom_clamp_safely() {
    let today = d("2026-12-01");
    let mut vp = FinanceTimeframe::M1.default_viewport(today);
    assert_eq!(vp.span_days, 30);
    assert_eq!(vp.start, d("2026-11-21"));
    assert_eq!(vp.end(), d("2026-12-20"));

    vp.zoom_around(0.5, 0.1);
    assert_eq!(vp.span_days, MIN_SPAN_DAYS);
    vp.zoom_around(0.5, 1000.0);
    assert_eq!(vp.span_days, MAX_SPAN_DAYS);
    vp.zoom_around(f64::NAN, -1.0);
    assert_eq!(vp.span_days, MAX_SPAN_DAYS);
    vp.pan_days(15);
    assert_eq!(vp.span_days, MAX_SPAN_DAYS);
}

#[test]
fn completed_income_is_received_and_completed_expense_is_paid() {
    let today = d("2026-12-10");
    let mut store = Store::default();
    let income_id = store
        .add(&priced_draft(
            "Salary",
            Some(d("2026-12-08")),
            FlowKind::Income,
            250_000,
            Some("Salary"),
            None,
        ))
        .unwrap();
    let expense_id = store
        .add(&priced_draft(
            "Electric Bill",
            Some(d("2026-12-09")),
            FlowKind::Expense,
            20_000,
            Some("Utilities"),
            None,
        ))
        .unwrap();

    let viewport = FinanceViewport::new(d("2026-12-01"), 30);
    let before = build_report(&store, today, viewport, &CategoryFilter::All);
    assert_eq!(before.ledger[0].status, LedgerStatus::Pending);
    assert_eq!(before.ledger[1].status, LedgerStatus::Pending);

    store.toggle(income_id).unwrap();
    store.toggle(expense_id).unwrap();

    let after = build_report(&store, today, viewport, &CategoryFilter::All);
    assert_eq!(after.ledger[0].status, LedgerStatus::Received);
    assert_eq!(after.ledger[0].status.label(), "Received");
    assert_eq!(after.ledger[1].status, LedgerStatus::Paid);
    assert_eq!(after.ledger[1].status.label(), "Paid");
}

#[test]
fn monthly_cashflow_trims_leading_and_trailing_zero_months_preserving_interior_zeros() {
    let today = d("2026-12-01");
    let mut store = Store::default();
    let viewport = FinanceViewport::new(d("2026-10-01"), 180);

    let empty_report = build_report(&store, today, viewport, &CategoryFilter::All);
    assert!(empty_report.months.is_empty());

    store
        .add(&priced_draft(
            "November Freelance",
            Some(d("2026-11-15")),
            FlowKind::Income,
            100_000,
            None,
            None,
        ))
        .unwrap();
    store
        .add(&priced_draft(
            "February Rent",
            Some(d("2027-02-01")),
            FlowKind::Expense,
            80_000,
            None,
            None,
        ))
        .unwrap();

    let report = build_report(&store, today, viewport, &CategoryFilter::All);
    let labels: Vec<&str> = report.months.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, vec!["Feb 2027", "Jan 2027", "Dec 2026", "Nov 2026"]);
    assert_eq!(report.months[1].in_cents, 0);
    assert_eq!(report.months[1].out_cents, 0);
    assert_eq!(report.months[2].in_cents, 0);
    assert_eq!(report.months[2].out_cents, 0);
    assert_eq!(report.months[0].expense_categories[0].items.len(), 1);
    assert_eq!(
        report.months[0].expense_categories[0].items[0].title,
        "February Rent"
    );
}

#[test]
fn transactions_stay_out_of_task_index_and_auto_settle_in_finance() {
    let today = d("2026-12-10");
    let mut store = Store::default();

    let tx_groceries = store
        .add_transaction(&tx_draft(
            "Groceries",
            d("2026-12-08"),
            FlowKind::Expense,
            8_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    let tx_salary = store
        .add_transaction(&tx_draft(
            "Salary",
            d("2026-12-10"),
            FlowKind::Income,
            300_000,
            Some("Salary"),
            None,
        ))
        .unwrap();
    let tx_future = store
        .add_transaction(&tx_draft(
            "Netflix",
            d("2026-12-20"),
            FlowKind::Expense,
            1_500,
            Some("Subscriptions"),
            None,
        ))
        .unwrap();
    let bill_task = store
        .add(&priced_draft(
            "Electric Bill",
            Some(d("2026-12-09")),
            FlowKind::Expense,
            14_000,
            Some("Utilities"),
            None,
        ))
        .unwrap();

    let index = Index::new(&store, today);
    assert_eq!(index.unfinished, 1);
    assert_eq!(index.overdue, vec![bill_task]);
    assert!(index.on(d("2026-12-08")).is_empty());
    assert!(index.on(d("2026-12-10")).is_empty());
    assert!(index.on(d("2026-12-20")).is_empty());

    let viewport = FinanceViewport::new(d("2026-12-01"), 30);
    let report = build_report(&store, today, viewport, &CategoryFilter::All);
    assert_eq!(report.ledger.len(), 4);

    assert_eq!(report.unpaid_due_count, 1);
    assert_eq!(report.unpaid_due_cents, 14_000);

    assert_eq!(report.window_in_cents, 300_000);
    assert_eq!(report.window_out_cents, 8_500 + 14_000 + 1_500);

    let status_for = |source: PricedSource| {
        report
            .ledger
            .iter()
            .find(|r| r.item.source == source)
            .unwrap()
            .status
    };
    assert_eq!(
        status_for(PricedSource::Transaction(tx_groceries)),
        LedgerStatus::Paid
    );
    assert_eq!(
        status_for(PricedSource::Task(bill_task)),
        LedgerStatus::Pending
    );
    assert_eq!(
        status_for(PricedSource::Transaction(tx_salary)),
        LedgerStatus::Received
    );
    assert_eq!(
        status_for(PricedSource::Transaction(tx_future)),
        LedgerStatus::Scheduled
    );
    assert!(
        known_categories(&store)
            .iter()
            .any(|c| c == "Subscriptions")
    );
}

#[test]
fn convert_between_task_and_transaction_and_v3_backwards_compat() {
    let today = d("2026-12-10");
    let mut store = Store::default();
    let bill_id = store
        .add(&priced_draft(
            "Internet Bill",
            Some(d("2026-12-09")),
            FlowKind::Expense,
            7_000,
            Some("Utilities"),
            None,
        ))
        .unwrap();
    assert_eq!(Index::new(&store, today).overdue, vec![bill_id]);

    let tx_id = store
        .convert_task_to_transaction(
            bill_id,
            &tx_draft(
                "Internet Auto-Pay",
                d("2026-12-09"),
                FlowKind::Expense,
                7_000,
                Some("Utilities"),
                None,
            ),
            false,
            d("2027-12-31"),
        )
        .unwrap();
    assert!(!store.tasks.contains_key(&bill_id));
    assert!(store.transactions.contains_key(&tx_id));
    assert!(Index::new(&store, today).overdue.is_empty());

    let json = serde_json::to_string(&store).unwrap();
    let reloaded: Store = serde_json::from_str(&json).unwrap();
    reloaded.validate().unwrap();
    assert_eq!(reloaded, store);

    let legacy_v3 = r#"{"version":3,"next_id":1,"tasks":{},"series":{}}"#;
    let legacy: Store = serde_json::from_str(legacy_v3).unwrap();
    legacy.validate().unwrap();
    assert!(legacy.transactions.is_empty());
    assert!(legacy.transaction_series.is_empty());

    let new_task_id = store
        .convert_transaction_to_task(
            tx_id,
            &priced_draft(
                "Internet Bill",
                Some(d("2026-12-09")),
                FlowKind::Expense,
                7_000,
                Some("Utilities"),
                None,
            ),
            false,
            d("2027-12-31"),
        )
        .unwrap();
    assert!(!store.transactions.contains_key(&tx_id));
    assert!(store.tasks.contains_key(&new_task_id));
    assert_eq!(Index::new(&store, today).overdue, vec![new_task_id]);
}

#[test]
fn recurring_transaction_projects_auto_settles_and_supports_edits() {
    let today = d("2026-12-10");
    let mut store = Store::default();
    let series_id = store
        .add_transaction(&tx_draft(
            "Gym",
            d("2026-12-01"),
            FlowKind::Expense,
            5_000,
            Some("Fitness"),
            Some(Rule {
                frequency: Frequency::Months,
                interval: 1,
                ending: Ending::Count(3),
            }),
        ))
        .unwrap();
    store.ensure(d("2026-12-31")).unwrap();
    assert_eq!(store.transactions.len(), 1);
    assert!(Index::new(&store, today).dates.is_empty());

    let viewport = FinanceViewport::new(d("2026-12-01"), 90);
    let report = build_report(&store, today, viewport, &CategoryFilter::All);
    assert_eq!(report.ledger.len(), 3);
    assert_eq!(report.ledger[0].status, LedgerStatus::Paid);
    assert_eq!(report.ledger[1].status, LedgerStatus::Scheduled);
    assert_eq!(report.ledger[2].status, LedgerStatus::Scheduled);
    assert!(matches!(
        report.ledger[1].item.source,
        PricedSource::ProjectedTransaction { series, index: 1 } if series == series_id
    ));

    store.ensure(d("2027-02-28")).unwrap();
    let jan_id = store
        .transactions
        .values()
        .find(|t| t.date == d("2027-01-01"))
        .unwrap()
        .id;
    store
        .edit_transaction(
            jan_id,
            &tx_draft(
                "Gym (Holiday Discount)",
                d("2027-01-02"),
                FlowKind::Expense,
                2_500,
                Some("Fitness"),
                None,
            ),
            false,
            d("2027-02-28"),
        )
        .unwrap();
    assert_eq!(store.transactions[&jan_id].finance.cents, 2_500);
    assert!(
        store.transactions[&jan_id]
            .occurrence
            .as_ref()
            .unwrap()
            .modified
    );
}

#[test]
fn weekly_cashflow_groups_monday_to_sunday_trims_edges_and_orders_newest_first() {
    let today = d("2026-12-09");
    let mut store = Store::default();

    store
        .add_transaction(&tx_draft(
            "Out of window",
            d("2026-11-30"),
            FlowKind::Expense,
            9_900,
            Some("Misc"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Groceries",
            d("2026-12-02"),
            FlowKind::Expense,
            12_000,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Paycheck",
            d("2026-12-04"),
            FlowKind::Income,
            100_000,
            Some("Salary"),
            None,
        ))
        .unwrap();
    store
        .add(&priced_draft(
            "Future Rent",
            Some(d("2026-12-16")),
            FlowKind::Expense,
            50_000,
            Some("Housing"),
            None,
        ))
        .unwrap();

    let viewport = FinanceViewport::new(d("2026-12-01"), 28);
    let report = build_report(
        &store,
        today,
        viewport,
        &CategoryFilter::Named("Groceries".to_owned()),
    );

    assert_eq!(report.weeks.len(), 3);
    assert_eq!(report.weeks[0].week_start, d("2026-12-14"));
    assert_eq!(report.weeks[0].week_end, d("2026-12-20"));
    assert_eq!(report.weeks[0].label, "14 Dec – 20 Dec");
    assert!(report.weeks[0].is_future);
    assert_eq!(report.weeks[0].in_cents, 0);
    assert_eq!(report.weeks[0].out_cents, 50_000);
    assert_eq!(report.weeks[0].net_cents, -50_000);

    assert_eq!(report.weeks[1].week_start, d("2026-12-07"));
    assert!(!report.weeks[1].is_future);
    assert_eq!(report.weeks[1].in_cents, 0);
    assert_eq!(report.weeks[1].out_cents, 0);

    assert_eq!(report.weeks[2].week_start, d("2026-11-30"));
    assert_eq!(report.weeks[2].week_end, d("2026-12-06"));
    assert_eq!(report.weeks[2].label, "30 Nov – 6 Dec");
    assert!(!report.weeks[2].is_future);
    assert_eq!(report.weeks[2].in_cents, 100_000);
    assert_eq!(report.weeks[2].out_cents, 12_000);
    assert_eq!(report.weeks[2].net_cents, 88_000);

    let sum_in: u64 = report.weeks.iter().map(|w| w.in_cents).sum();
    let sum_out: u64 = report.weeks.iter().map(|w| w.out_cents).sum();
    assert_eq!(sum_in, report.window_in_cents);
    assert_eq!(sum_out, report.window_out_cents);

    assert!(report.weeks[0].income_categories.is_empty());
    assert_eq!(report.weeks[0].expense_categories.len(), 1);
    assert_eq!(report.weeks[0].expense_categories[0].label, "Housing");
    assert_eq!(report.weeks[0].expense_categories[0].amount_cents, 50_000);
    assert!(report.weeks[1].income_categories.is_empty());
    assert!(report.weeks[1].expense_categories.is_empty());
    assert_eq!(report.weeks[2].income_categories.len(), 1);
    assert_eq!(report.weeks[2].income_categories[0].label, "Salary");
    assert_eq!(report.weeks[2].income_categories[0].amount_cents, 100_000);
    assert_eq!(report.weeks[2].expense_categories.len(), 1);
    assert_eq!(report.weeks[2].expense_categories[0].label, "Groceries");
    assert_eq!(report.weeks[2].expense_categories[0].amount_cents, 12_000);

    assert_eq!(report.months.len(), 1);
    assert_eq!(report.months[0].income_categories.len(), 1);
    assert_eq!(report.months[0].income_categories[0].label, "Salary");
    assert_eq!(report.months[0].expense_categories.len(), 2);
    assert_eq!(report.months[0].expense_categories[0].label, "Housing");
    assert_eq!(report.months[0].expense_categories[1].label, "Groceries");
}

#[test]
fn sheet_amount_parser_defaults_to_expense_and_evaluates_inline_math() {
    let cases = [
        ("45.50", FlowKind::Expense, 4_550),
        ("-45.50", FlowKind::Expense, 4_550),
        ("$1,200.25", FlowKind::Expense, 120_025),
        ("+2000", FlowKind::Income, 200_000),
        ("+$2,500.50", FlowKind::Income, 250_050),
        ("12.50+4.20", FlowKind::Expense, 1_670),
        ("=12.50 + 4.20", FlowKind::Expense, 1_670),
        ("35*2", FlowKind::Expense, 7_000),
        ("(10+5)*2", FlowKind::Expense, 3_000),
        ("100/4", FlowKind::Expense, 2_500),
        ("=+100*2+50", FlowKind::Income, 25_000),
    ];
    for (input, kind, cents) in cases {
        let parsed = parse_sheet_amount(input).unwrap_or_else(|e| panic!("{input}: {e}"));
        assert_eq!(parsed, (kind, cents), "input={input}");
    }
    assert_eq!(format_sheet_amount(FlowKind::Expense, 4_550), "-$45.50");
    assert_eq!(format_sheet_amount(FlowKind::Income, 200_000), "+$2,000");
    for bad in ["", "0", "10/0", "12+", "(10+5", "abc"] {
        assert!(parse_sheet_amount(bad).is_err(), "expected err for {bad}");
    }
}

#[test]
fn ledger_view_filters_sorts_and_toggles_running_balance() {
    let today = d("2026-12-10");
    let mut store = Store::default();
    store
        .add_transaction(&tx_draft(
            "Coffee",
            d("2026-12-05"),
            FlowKind::Expense,
            600,
            Some("Food"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Salary",
            d("2026-12-08"),
            FlowKind::Income,
            300_000,
            Some("Salary"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Future Rent",
            d("2026-12-20"),
            FlowKind::Expense,
            150_000,
            Some("Housing"),
            None,
        ))
        .unwrap();

    let default_view = build_ledger_view(&store, today, &LedgerQuery::default());
    assert_eq!(default_view.rows.len(), 2);
    assert_eq!(default_view.rows[0].item.title, "Salary");
    assert_eq!(default_view.rows[1].item.title, "Coffee");
    assert_eq!(default_view.hidden_forecast_count, 1);
    assert!(default_view.show_running_balance);
    assert_eq!(default_view.filtered_in_cents, 300_000);
    assert_eq!(default_view.filtered_out_cents, 600);
    assert_eq!(default_view.filtered_net_cents, 299_400);

    let forecast_view = build_ledger_view(
        &store,
        today,
        &LedgerQuery {
            include_forecast: true,
            ..LedgerQuery::default()
        },
    );
    assert_eq!(forecast_view.rows.len(), 3);
    assert_eq!(forecast_view.rows[0].item.title, "Future Rent");
    assert_eq!(forecast_view.hidden_forecast_count, 0);

    let searched_view = build_ledger_view(
        &store,
        today,
        &LedgerQuery {
            search: "cof".to_owned(),
            ..LedgerQuery::default()
        },
    );
    assert_eq!(searched_view.rows.len(), 1);
    assert_eq!(searched_view.rows[0].item.title, "Coffee");
    assert!(!searched_view.show_running_balance);

    let sorted_by_title = build_ledger_view(
        &store,
        today,
        &LedgerQuery {
            sort_column: LedgerSortColumn::Title,
            sort_direction: SortDirection::Asc,
            ..LedgerQuery::default()
        },
    );
    assert_eq!(sorted_by_title.rows[0].item.title, "Coffee");
    assert_eq!(sorted_by_title.rows[1].item.title, "Salary");
    assert!(!sorted_by_title.show_running_balance);
}

#[test]
fn budgets_validate_uniqueness_roundtrip_and_undo_removal() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget, FinancePrefs, OverviewPeriodKind};
    use crate::test_support::{receive, send_command};
    use crate::worker::{Command, SavedChange, Worker};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let mut store = Store::default();
    let groc_id = store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("  Groceries  ".into()),
            cents: 15_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: d("2026-12-01"),
        })
        .unwrap();
    assert_eq!(
        store.budgets[&groc_id].target,
        BudgetTarget::Category("Groceries".into())
    );
    assert!(
        store
            .add_budget(&BudgetDraft {
                target: BudgetTarget::Category("groceries".into()),
                cents: 10_000,
                cadence: BudgetCadence::Weekly,
                rollover: false,
                start_date: d("2026-12-01"),
            })
            .is_err()
    );

    let overall_id = store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Overall,
            cents: 100_000,
            cadence: BudgetCadence::Fortnightly,
            rollover: true,
            start_date: d("2026-12-01"),
        })
        .unwrap();
    assert!(
        store
            .add_budget(&BudgetDraft {
                target: BudgetTarget::Overall,
                cents: 50_000,
                cadence: BudgetCadence::Weekly,
                rollover: false,
                start_date: d("2026-12-01"),
            })
            .is_err()
    );
    store.set_finance_prefs(FinancePrefs {
        overview_period: OverviewPeriodKind::PayCycle,
        pay_cycle_source: None,
    });

    let file = TaskFile::open(&path).unwrap().0;
    file.save(&store).unwrap();
    drop(file);
    let (_file2, loaded) = TaskFile::open(&path).unwrap();
    assert_eq!(loaded.budgets.len(), 2);
    assert!(loaded.budgets[&overall_id].rollover);
    assert_eq!(loaded.finance_prefs.overview_period, OverviewPeriodKind::PayCycle);

    let legacy_json = serde_json::json!({
        "version": 3,
        "next_id": 1,
        "tasks": {},
        "series": {}
    });
    let legacy_store: Store = serde_json::from_value(legacy_json).unwrap();
    legacy_store.validate().unwrap();
    assert!(legacy_store.budgets.is_empty());
    assert_eq!(legacy_store.finance_prefs, FinancePrefs::default());

    let worker_path = dir.path().join("worker_tasks.json");
    let worker = Worker::start(worker_path, d("2026-12-10"), eframe::egui::Context::default());
    let _init = receive(&worker);
    worker
        .send
        .send(Command::AddBudget(BudgetDraft {
            target: BudgetTarget::Category("Food".into()),
            cents: 8_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: d("2026-12-01"),
        }))
        .unwrap();
    let add_reply = receive(&worker);
    let food_id = match add_reply.saved_change {
        Some(SavedChange::Added(id)) => id,
        _ => panic!("expected Added"),
    };
    worker.send.send(Command::RemoveBudget(food_id)).unwrap();
    let rm_reply = receive(&worker);
    let token = match rm_reply.saved_change {
        Some(SavedChange::Removed(tok)) => tok,
        _ => panic!("expected Removed"),
    };
    assert!(rm_reply.snapshot.unwrap().store.budgets.is_empty());
    let undo_snap = send_command(&worker, Command::UndoRemove(token));
    assert_eq!(undo_snap.store.budgets.len(), 1);
}

#[test]
fn pay_cycle_discovers_income_series_and_computes_windows_with_fallback() {
    use crate::model::{OverviewPeriodKind, PayCycleSource};

    let mut store = Store::default();
    let today = d("2026-12-10");
    assert!(recurring_income_sources(&store).is_empty());
    assert_eq!(resolve_pay_cycle_source(&store, None), None);
    let (_ws, _we, _lbl, active) =
        overview_period_window(&store, today, OverviewPeriodKind::PayCycle, None, 0);
    assert!(!active);

    let pay_rule = Rule {
        frequency: Frequency::Weeks {
            weekdays: BTreeSet::from([2]),
        },
        interval: 2,
        ending: Ending::Never,
    };
    let tx_series_id = store
        .add_transaction(&tx_draft(
            "Salary",
            d("2026-12-02"),
            FlowKind::Income,
            240_000,
            Some("Salary"),
            Some(pay_rule.clone()),
        ))
        .unwrap();

    let sources = recurring_income_sources(&store);
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].source, PayCycleSource::TransactionSeries(tx_series_id));
    assert_eq!(
        resolve_pay_cycle_source(&store, None),
        Some(PayCycleSource::TransactionSeries(tx_series_id))
    );

    let (p_start, p_end, _label, active) =
        overview_period_window(&store, today, OverviewPeriodKind::PayCycle, None, 0);
    assert!(active);
    assert_eq!(p_start, d("2026-12-02"));
    assert_eq!(p_end, d("2026-12-15"));

    let (next_start, next_end, _, _) =
        overview_period_window(&store, today, OverviewPeriodKind::PayCycle, None, 1);
    assert_eq!(next_start, d("2026-12-16"));
    assert_eq!(next_end, d("2026-12-29"));

    let task_series_id = store
        .add(&priced_draft(
            "Side Retainer",
            Some(d("2026-12-01")),
            FlowKind::Income,
            50_000,
            Some("Salary"),
            Some(Rule {
                frequency: Frequency::Months,
                interval: 1,
                ending: Ending::Never,
            }),
        ))
        .unwrap();
    assert_eq!(recurring_income_sources(&store).len(), 2);
    assert_eq!(resolve_pay_cycle_source(&store, None), None);
    assert_eq!(
        resolve_pay_cycle_source(&store, Some(PayCycleSource::TaskSeries(task_series_id))),
        Some(PayCycleSource::TaskSeries(task_series_id))
    );
}

#[test]
fn budget_progress_scales_cadences_splits_scheduled_and_applies_rollover() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget, OverviewPeriodKind};

    let mut store = Store::default();
    let today = d("2026-12-10");

    assert_eq!(
        scaled_budget_cents(15_000, BudgetCadence::Weekly, d("2026-12-07"), d("2026-12-13")),
        15_000
    );
    assert_eq!(
        scaled_budget_cents(15_000, BudgetCadence::Weekly, d("2026-12-07"), d("2026-12-20")),
        30_000
    );
    assert_eq!(
        scaled_budget_cents(90_000, BudgetCadence::Fortnightly, d("2026-12-07"), d("2026-12-13")),
        45_000
    );

    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 10_000,
            cadence: BudgetCadence::Weekly,
            rollover: true,
            start_date: d("2026-11-30"),
        })
        .unwrap();
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Food".into()),
            cents: 10_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: d("2026-12-07"),
        })
        .unwrap();

    store
        .add_transaction(&tx_draft(
            "Last Week Groceries",
            d("2026-12-02"),
            FlowKind::Expense,
            7_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Midweek Groceries",
            d("2026-12-09"),
            FlowKind::Expense,
            6_000,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Weekend Groceries",
            d("2026-12-12"),
            FlowKind::Expense,
            4_500,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Lunch",
            d("2026-12-08"),
            FlowKind::Expense,
            8_500,
            Some("Food"),
            None,
        ))
        .unwrap();

    let report = build_overview_report(
        &store,
        today,
        OverviewPeriodKind::Week,
        None,
        0,
        &OverviewFilter::All,
    );
    let groc = report
        .category_budgets
        .iter()
        .find(|b| b.budget.target == BudgetTarget::Category("Groceries".into()))
        .unwrap();
    assert_eq!(groc.carried_cents, 2_500);
    assert_eq!(groc.effective_limit_cents, 12_500);
    assert_eq!(groc.actual_cents, 6_000);
    assert_eq!(groc.scheduled_cents, 4_500);
    assert_eq!(groc.total_spent_cents, 10_500);
    assert_eq!(groc.status, BudgetStatus::Nearing);

    let food = report
        .category_budgets
        .iter()
        .find(|b| b.budget.target == BudgetTarget::Category("Food".into()))
        .unwrap();
    assert_eq!(food.carried_cents, 0);
    assert_eq!(food.effective_limit_cents, 10_000);
    assert_eq!(food.status, BudgetStatus::Nearing);

    store
        .add_transaction(&tx_draft(
            "Dinner",
            d("2026-12-10"),
            FlowKind::Expense,
            2_000,
            Some("Food"),
            None,
        ))
        .unwrap();
    let report_over = build_overview_report(
        &store,
        today,
        OverviewPeriodKind::Week,
        None,
        0,
        &OverviewFilter::All,
    );
    let food_over = report_over
        .category_budgets
        .iter()
        .find(|b| b.budget.target == BudgetTarget::Category("Food".into()))
        .unwrap();
    assert_eq!(food_over.status, BudgetStatus::Over);
    assert_eq!(food_over.remaining_cents, -500);
}

#[test]
fn overview_report_filters_categories_and_aggregates_unbudgeted_spending() {
    use crate::model::{BudgetCadence, BudgetDraft, BudgetTarget, OverviewPeriodKind};

    let mut store = Store::default();
    let today = d("2026-12-10");
    store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Category("Groceries".into()),
            cents: 20_000,
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: d("2026-12-07"),
        })
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Market",
            d("2026-12-09"),
            FlowKind::Expense,
            5_000,
            Some("Groceries"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Bus Pass",
            d("2026-12-09"),
            FlowKind::Expense,
            3_000,
            Some("Transport"),
            None,
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Misc",
            d("2026-12-10"),
            FlowKind::Expense,
            1_200,
            None,
            None,
        ))
        .unwrap();

    let all_rep = build_overview_report(
        &store,
        today,
        OverviewPeriodKind::Week,
        None,
        0,
        &OverviewFilter::All,
    );
    assert_eq!(all_rep.other_spending_total_cents, 4_200);
    assert_eq!(all_rep.other_spending.len(), 2);
    assert_eq!(all_rep.transactions.len(), 3);

    let groc_rep = build_overview_report(
        &store,
        today,
        OverviewPeriodKind::Week,
        None,
        0,
        &OverviewFilter::Category("groceries".into()),
    );
    assert_eq!(groc_rep.transactions.len(), 1);
    assert_eq!(groc_rep.transactions[0].item.title, "Market");

    let other_rep = build_overview_report(
        &store,
        today,
        OverviewPeriodKind::Week,
        None,
        0,
        &OverviewFilter::OtherUnbudgeted,
    );
    assert_eq!(other_rep.transactions.len(), 2);
}

#[test]
fn ledger_and_trends_support_weekly_fortnightly_and_pay_cycle_periods() {
    let mut store = Store::default();
    let today = d("2026-12-10");
    let pay_rule = Rule {
        frequency: Frequency::Weeks {
            weekdays: BTreeSet::from([2]),
        },
        interval: 2,
        ending: Ending::Never,
    };
    store
        .add_transaction(&tx_draft(
            "Pay",
            d("2026-12-02"),
            FlowKind::Income,
            200_000,
            Some("Salary"),
            Some(pay_rule),
        ))
        .unwrap();
    store
        .add_transaction(&tx_draft(
            "Groceries",
            d("2026-12-09"),
            FlowKind::Expense,
            12_000,
            Some("Groceries"),
            None,
        ))
        .unwrap();

    let week_ledger = build_ledger_view(
        &store,
        today,
        &LedgerQuery {
            period: LedgerPeriod::ThisWeek,
            ..LedgerQuery::default()
        },
    );
    assert_eq!(week_ledger.period_start, d("2026-12-07"));
    assert!(week_ledger.pay_cycle_active);
    assert_eq!(week_ledger.rows.len(), 1);

    let pay_ledger = build_ledger_view(
        &store,
        today,
        &LedgerQuery {
            period: LedgerPeriod::PayCycle,
            include_forecast: true,
            ..LedgerQuery::default()
        },
    );
    assert_eq!(pay_ledger.period_start, d("2026-12-02"));
    assert_eq!(pay_ledger.period_end, d("2026-12-15"));
    assert_eq!(pay_ledger.rows.len(), 2);

    let trends = build_report(
        &store,
        today,
        FinanceViewport::new(d("2026-11-18"), 42),
        &CategoryFilter::All,
    );
    assert_eq!(trends.pay_cycle_cashflow_label, "Pay Cycle");
    assert!(!trends.fortnights.is_empty());
}
