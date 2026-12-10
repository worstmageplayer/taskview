use super::*;

#[test]
fn offscreen_selection_and_dense_transition_keep_the_pipeline_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(app.today.year(), 12, 17).unwrap();
    let selected = app.selected;
    let mut store = Store::default();
    for n in 0..10_000 {
        store
            .add(&Draft {
                title: format!("Dense task {n:05}"),
                due: Some(selected),
                ..Draft::default()
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.stage = Stage::Year;
    app.reset_calendar();
    timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    app.set_stage(Stage::Day);
    let start = Instant::now();
    let mut frames = 0;
    let mut saw_month = false;
    let mut warm_time = Wait::ZERO;
    let mut warm_frames = 0;
    let mut slowest = Wait::ZERO;
    for _ in 0..20 {
        let warm = app.stage_zoom.as_ref().is_some_and(|z| z.started.is_some());
        let frame_start = Instant::now();
        let output = timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
        let elapsed = frame_start.elapsed();
        slowest = slowest.max(elapsed);
        if warm {
            warm_time += elapsed;
            warm_frames += 1;
        }
        frames += 1;
        saw_month |= app.stage == Stage::Month;
        assert!(output.shapes.len() < 3000);
        assert!(app.calendar_paint.as_ref().unwrap().elements.len() < 500);
        if let Some(zoom) = &app.stage_zoom {
            assert!(zoom.source.elements.len() < 500);
        }
        if app.stage_zoom.is_none() && app.target_stage.is_none() {
            break;
        }
    }
    eprintln!(
        "10,000-task pipeline: {frames} frames, mean {:?}",
        start.elapsed() / frames
    );
    eprintln!(
        "Prepared animation frames: {warm_frames}, mean {:?}; slowest frame including layout {:?}",
        warm_time / warm_frames.max(1),
        slowest
    );
    assert!(saw_month && app.stage == Stage::Day);
    assert!(app.stage_zoom.is_none() && app.target_stage.is_none());
    assert_eq!(app.selected, selected);
}

#[test]
fn dense_days_only_paint_visible_content() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let mut store = Store::default();
    for n in 0..10_000 {
        store
            .add(&Draft {
                title: format!("Task {n} with a long title that must remain fully readable"),
                due: Some(app.today),
                ..Draft::default()
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));

    app.month_layouts.clear();
    app.reset_calendar();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![], Modifiers::NONE);
    }
    let start = Instant::now();
    for _ in 0..20 {
        let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        assert!(
            output.shapes.len() < 2000,
            "offscreen tasks should not produce paint shapes"
        );
    }
    eprintln!(
        "10,000 tasks on one day, mean cached headless frame: {:?}",
        start.elapsed() / 20
    );
}

#[test]
#[ignore = "manual release performance measurement"]
fn measure_layout_workloads() {
    for size in [100, 1_000, 10_000] {
        for distribution in ["spread", "one date", "undated"] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
            ready(&mut app, &ctx);
            let mut store = Store::default();
            for n in 0..size {
                store
                    .add(&Draft {
                        title: format!(
                            "Task {n:05} with a long title that must remain fully readable"
                        ),
                        notes: "Notes that appear in the expanded day view.".into(),
                        due: match distribution {
                            "undated" => None,
                            "one date" => Some(app.today),
                            _ => Some(app.today + Duration::days(n % 730 - 365)),
                        },
                ..Draft::default()
                    })
                    .unwrap();
            }
            app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
            app.month_layouts.clear();
            app.reset_calendar();
            let start = Instant::now();
            frame(&mut app, &ctx, vec![], Modifiers::NONE);
            let cold = start.elapsed();
            let mut warm = Vec::new();
            for _ in 0..20 {
                let start = Instant::now();
                frame(&mut app, &ctx, vec![], Modifiers::NONE);
                warm.push(start.elapsed());
            }
            warm.sort();
            app.completions
                .pending
                .insert(1, PendingCompletion::default());
            let start = Instant::now();
            frame(&mut app, &ctx, vec![], Modifiers::NONE);
            let pending = start.elapsed();

            let mut store = app.snapshot.as_ref().unwrap().store.clone();
            store.toggle(1).unwrap();
            let (send, receive) = std::sync::mpsc::channel();
            app.worker.receive = receive;
            send.send(crate::worker::Reply {
                saved_change: None,
                preview: false,
                can_undo: false,
                snapshot: Ok(Arc::new(Snapshot::new(store, app.today))),
                mutation: true,
                toggle: Some(1),
                warning: None,
            })
            .unwrap();
            let start = Instant::now();
            frame(&mut app, &ctx, vec![], Modifiers::NONE);
            let toggle = start.elapsed();
            let start = Instant::now();
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1380.0, 900.0))),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            let resize = start.elapsed();
            eprintln!(
                "{size} tasks {distribution}: cold={cold:?}, cached median={:?}, pending={pending:?}, completion reply={toggle:?}, resize={resize:?}",
                warm[10]
            );
        }
    }
}

#[test]
fn completion_reuses_layout_but_refreshes_paint_history_and_new_occurrences() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let date = month(app.today);
    app.selected = date;
    let mut store = Store::default();
    let draft = Draft {
        title: "A long task title that wraps onto several lines in a month cell".into(),
        notes: "These notes stay visible in Day".into(),
        due: Some(date),
        ..Draft::default()
    };
    let id = store.add(&draft).unwrap();
    let overdue = store
        .add(&Draft {
            due: Some(date - Duration::days(1)),
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            ..draft.clone()
        })
        .unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store.clone(), app.today)));
    app.month_layouts.clear();
    app.reset_calendar();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![], Modifiers::NONE);
    }
    let (send, receive) = std::sync::mpsc::channel();
    app.worker.receive = receive;
    let publish = |store: &Store, toggle, app: &mut CalendarApp| {
        send.send(crate::worker::Reply {
            saved_change: None,
            preview: false,
            can_undo: false,
            snapshot: Ok(Arc::new(Snapshot::new(store.clone(), app.today))),
            mutation: true,
            toggle,
            warning: None,
        })
        .unwrap();
        app.poll();
    };
    let before = app.calendar_paint.as_ref().unwrap().elements[&ElementId::TaskSurface(id)].bounds;
    let offsets = app.month_layouts[&month(app.today)].days[&date].clone();
    store.toggle(id).unwrap();
    publish(&store, Some(id), &mut app);
    assert!(app.month_width > 0.0 && app.calendar_sidebar.width > 0.0);
    assert_eq!(app.month_layouts[&month(app.today)].days[&date], offsets);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let strike_width = |app: &CalendarApp| {
        let scene = app.calendar_paint.as_ref().unwrap();
        assert_eq!(scene.elements[&ElementId::TaskSurface(id)].bounds, before);
        scene
            .elements
            .get(&ElementId::TaskStrike(id))
            .map_or(0.0, |strike| strike.bounds.width())
    };
    let initial_width = strike_width(&app);
    timed_frame(&mut app, &ctx, 0.04, vec![], Modifiers::NONE);
    let intermediate_width = strike_width(&app);
    timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(initial_width < intermediate_width);
    assert!(intermediate_width < strike_width(&app));
    assert!(
        !app.snapshot
            .as_ref()
            .unwrap()
            .index
            .counts
            .contains_key(&date)
    );

    send.send(crate::worker::Reply {
        saved_change: None,
        preview: false,
        can_undo: false,
        snapshot: Ok(app.snapshot.as_ref().unwrap().clone()),
        mutation: false,
        toggle: None,
        warning: None,
    })
    .unwrap();
    app.poll();
    assert!(app.month_width > 0.0 && app.calendar_sidebar.width > 0.0);

    app.stage = Stage::Day;
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let offsets = app.day_rows.offsets.clone();
    store.toggle(id).unwrap();
    publish(&store, Some(id), &mut app);
    assert!(app.day_rows.width > 0.0);
    assert_eq!(app.day_rows.offsets, offsets);

    store.toggle(overdue).unwrap();
    publish(&store, Some(overdue), &mut app);
    app.list = true;
    app.list_view = ListView::Completed;
    app.refresh(true);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(
        app.list_state
            .groups
            .iter()
            .any(|g| g.items.contains(&DayItem::Task(overdue)))
    );
    store.toggle(overdue).unwrap();
    publish(&store, Some(overdue), &mut app);
    assert!(
        !app.list_state
            .groups
            .iter()
            .any(|g| g.items.contains(&DayItem::Task(overdue)))
    );

    app.list = false;
    app.list_view = ListView::Tasks;
    app.stage = Stage::Month;
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);

    let added = store.add(&draft).unwrap();
    store.toggle(id).unwrap();
    publish(&store, Some(id), &mut app);
    assert!(app.month_layouts.is_empty());
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert_eq!(app.month_layouts[&month(app.today)].days[&date].len(), 3);
    assert!(
        app.snapshot
            .as_ref()
            .unwrap()
            .index
            .on(date)
            .contains(&added)
    );

    store
        .edit(
            added,
            &Draft {
                title: "Changed".into(),
                ..draft
            },
            false,
            horizon(app.today),
        )
        .unwrap();
    publish(&store, None, &mut app);
    assert!(app.month_layouts.is_empty());
}

#[test]
#[ignore = "manual release performance measurement"]
fn measure_full_program_workloads() {
    use crate::finance::{
        CategoryFilter, FinanceTimeframe, LedgerPeriod, LedgerQuery, LedgerSortColumn,
        SortDirection, build_ledger_view, build_overview_report, build_report,
    };
    use crate::ics::{DuplicateMode, ParsedEvent, ParsedTask, apply_import, count_duplicates};
    use crate::test_support::AppHarness;
    use std::collections::BTreeSet;

    let today = Date::from_ymd_opt(2026, 6, 15).unwrap();

    let mut model_store = Store::default();
    for n in 0..10_000 {
        model_store
            .add(&Draft {
                title: format!("Spread task {n:05} alpha"),
                due: Some(today + Duration::days(n % 730 - 365)),
                ..Draft::default()
            })
            .unwrap();
    }
    for n in 0..1_000 {
        model_store
            .add_event(&EventDraft {
                title: format!("Event {n:04}"),
                notes: String::new(),
                start: today + Duration::days(n % 365 - 180),
                end: None,
                start_time: Some(Time::from_hms_opt(9 + (n % 8) as u32, 0, 0).unwrap()),
                end_time: Some(Time::from_hms_opt(10 + (n % 8) as u32, 0, 0).unwrap()),
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                color: EventColor::Lavender,
                rule: None,
            })
            .unwrap();
        model_store
            .add_reminder(&ReminderDraft {
                title: format!("Reminder {n:04}"),
                notes: String::new(),
                date: today + Duration::days(n % 365 - 180),
                time: Some(Time::from_hms_opt(8 + (n % 10) as u32, 30, 0).unwrap()),
                timezone: None,
                location: None,
                url: None,
                rule: None,
            })
            .unwrap();
    }

    let t = Instant::now();
    let idx_spread = Index::new(&model_store, today);
    let idx_spread_dur = t.elapsed();

    let toggle_id = *model_store.tasks.keys().next().unwrap();
    model_store.toggle(toggle_id).unwrap();
    let t = Instant::now();
    let _idx_toggle = idx_spread.after_toggle(&model_store, toggle_id, today);
    let idx_toggle_dur = t.elapsed();

    let t = Instant::now();
    model_store.validate().unwrap();
    let validate_dur = t.elapsed();

    let t = Instant::now();
    let json_bytes = serde_json::to_vec(&model_store).unwrap();
    let ser_dur = t.elapsed();
    let t = Instant::now();
    let _deser: Store = serde_json::from_slice(&json_bytes).unwrap();
    let deser_dur = t.elapsed();

    let mut one_date_store = Store::default();
    for n in 0..10_000 {
        one_date_store
            .add(&Draft {
                title: format!("Same day task {n:05}"),
                due: Some(today),
                ..Draft::default()
            })
            .unwrap();
    }
    let t = Instant::now();
    let _idx_one = Index::new(&one_date_store, today);
    let idx_one_dur = t.elapsed();

    let mut series_store = Store::default();
    let weekdays: BTreeSet<u32> = [0, 2, 4].into_iter().collect();
    for n in 0..4 {
        series_store
            .add(&Draft {
                title: format!("Daily {n}"),
                due: Some(today),
                rule: Some(Rule {
                    frequency: Frequency::Days,
                    interval: 3,
                    ending: Ending::Never,
                }),
                ..Draft::default()
            })
            .unwrap();
        series_store
            .add(&Draft {
                title: format!("Weekly {n}"),
                due: Some(today),
                rule: Some(Rule {
                    frequency: Frequency::Weeks {
                        weekdays: weekdays.clone(),
                    },
                    interval: 1,
                    ending: Ending::Never,
                }),
                ..Draft::default()
            })
            .unwrap();
        series_store
            .add(&Draft {
                title: format!("Monthly {n}"),
                due: Some(today),
                rule: Some(Rule {
                    frequency: Frequency::Months,
                    interval: 1,
                    ending: Ending::Never,
                }),
                ..Draft::default()
            })
            .unwrap();
        series_store
            .add(&Draft {
                title: format!("Yearly {n}"),
                due: Some(today),
                rule: Some(Rule {
                    frequency: Frequency::Years,
                    interval: 1,
                    ending: Ending::Never,
                }),
                ..Draft::default()
            })
            .unwrap();
        series_store
            .add(&Draft {
                title: format!("RRule {n}"),
                due: Some(today),
                rule: Some(Rule {
                    frequency: Frequency::RRule {
                        rrule: "FREQ=WEEKLY;BYDAY=MO,WE,FR".into(),
                        exdates: vec![],
                    },
                    interval: 1,
                    ending: Ending::Never,
                }),
                ..Draft::default()
            })
            .unwrap();
    }
    let ensure_end = today + Duration::days(730);
    let t = Instant::now();
    series_store.ensure(ensure_end).unwrap();
    let ensure_dur = t.elapsed();

    eprintln!(
        "model: index_spread={idx_spread_dur:?}, index_one_date={idx_one_dur:?}, after_toggle={idx_toggle_dur:?}, validate={validate_dur:?}, ensure_20_series_2y={ensure_dur:?}, json_ser={ser_dur:?}, json_deser={deser_dur:?}"
    );

    let mut fin_store = Store::default();
    let cats = ["Groceries", "Food", "Rent", "Utilities", "Transport", "Tech"];
    for n in 0..2_500_i64 {
        let cat = cats[(n as usize) % cats.len()];
        fin_store
            .add_transaction(&TransactionDraft {
                title: format!("Tx {n:04} {cat}"),
                notes: String::new(),
                date: today + Duration::days(n % 730 - 365),
                rule: None,
                finance: FinanceEntry {
                    kind: if n % 15 == 0 {
                        FlowKind::Income
                    } else {
                        FlowKind::Expense
                    },
                    cents: 1_500 + ((n as u64 * 137) % 18_000),
                    category: Some(cat.into()),
                },
            })
            .unwrap();
    }
    for n in 0..100_i64 {
        fin_store
            .add(&Draft {
                title: format!("Priced task {n:03}"),
                due: Some(today + Duration::days(n % 120 - 60)),
                finance: Some(FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 4_200,
                    category: Some(cats[(n as usize) % cats.len()].into()),
                }),
                ..Draft::default()
            })
            .unwrap();
    }
    for n in 0..20 {
        fin_store
            .add(&Draft {
                title: format!("Undated priced {n:02}"),
                due: None,
                finance: Some(FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 2_500,
                    category: Some("Tech".into()),
                }),
                ..Draft::default()
            })
            .unwrap();
    }
    let salary_id = fin_store
        .add_transaction(&TransactionDraft {
            title: "Salary".into(),
            notes: String::new(),
            date: today - Duration::days(180),
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 14,
                ending: Ending::Never,
            }),
            finance: FinanceEntry {
                kind: FlowKind::Income,
                cents: 280_000,
                category: Some("Salary".into()),
            },
        })
        .unwrap();
    for n in 0..4_i64 {
        fin_store
            .add_transaction(&TransactionDraft {
                title: format!("Subscription {n}"),
                notes: String::new(),
                date: today - Duration::days(90 + n),
                rule: Some(Rule {
                    frequency: Frequency::Months,
                    interval: 1,
                    ending: Ending::Never,
                }),
                finance: FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 2_000,
                    category: Some("Utilities".into()),
                },
            })
            .unwrap();
    }
    fin_store.ensure(today + Duration::days(365)).unwrap();
    fin_store.set_finance_prefs(FinancePrefs {
        overview_period: OverviewPeriodKind::Month,
        pay_cycle_source: Some(PayCycleSource::TransactionSeries(salary_id)),
    });
    for (idx, &cat) in cats.iter().enumerate() {
        fin_store
            .add_budget(&BudgetDraft {
                target: BudgetTarget::Category(cat.into()),
                cents: 50_000,
                cadence: BudgetCadence::Monthly,
                rollover: true,
                start_date: today - Duration::days(180),
            })
            .unwrap();
        if idx < 5 {
            fin_store
                .add_budget(&BudgetDraft {
                    target: BudgetTarget::Category(format!("ExtraCat{idx}")),
                    cents: 25_000,
                    cadence: BudgetCadence::Weekly,
                    rollover: false,
                    start_date: today - Duration::days(90),
                })
                .unwrap();
        }
    }
    fin_store
        .add_budget(&BudgetDraft {
            target: BudgetTarget::Overall,
            cents: 300_000,
            cadence: BudgetCadence::Monthly,
            rollover: false,
            start_date: today - Duration::days(90),
        })
        .unwrap();

    let vp12 = FinanceTimeframe::M12.default_viewport(today);
    let t = Instant::now();
    let _rep = build_report(&fin_store, today, vp12, &CategoryFilter::All);
    let report_dur = t.elapsed();

    let q_all = LedgerQuery {
        period: LedgerPeriod::All,
        include_forecast: true,
        ..LedgerQuery::default()
    };
    let t = Instant::now();
    let _l_desc = build_ledger_view(&fin_store, today, &q_all);
    let ledger_desc_dur = t.elapsed();

    let q_title = LedgerQuery {
        sort_column: LedgerSortColumn::Title,
        sort_direction: SortDirection::Asc,
        ..q_all.clone()
    };
    let t = Instant::now();
    let _l_title = build_ledger_view(&fin_store, today, &q_title);
    let ledger_title_dur = t.elapsed();

    let q_cat = LedgerQuery {
        sort_column: LedgerSortColumn::Category,
        sort_direction: SortDirection::Asc,
        ..q_all.clone()
    };
    let t = Instant::now();
    let _l_cat = build_ledger_view(&fin_store, today, &q_cat);
    let ledger_cat_dur = t.elapsed();

    let q_search = LedgerQuery {
        search: "Groceries".into(),
        ..q_all
    };
    let t = Instant::now();
    let _l_search = build_ledger_view(&fin_store, today, &q_search);
    let ledger_search_dur = t.elapsed();

    let t = Instant::now();
    let _ov_month = build_overview_report(
        &fin_store,
        today,
        OverviewPeriodKind::Month,
        Some(PayCycleSource::TransactionSeries(salary_id)),
        0,
        &crate::finance::OverviewFilter::All,
    );
    let ov_month_dur = t.elapsed();

    let t = Instant::now();
    let _ov_pay = build_overview_report(
        &fin_store,
        today,
        OverviewPeriodKind::PayCycle,
        Some(PayCycleSource::TransactionSeries(salary_id)),
        0,
        &crate::finance::OverviewFilter::All,
    );
    let ov_pay_dur = t.elapsed();

    eprintln!(
        "finance_engine: report_12m={report_dur:?}, ledger_desc={ledger_desc_dur:?}, ledger_title={ledger_title_dur:?}, ledger_cat={ledger_cat_dur:?}, ledger_search={ledger_search_dur:?}, overview_month={ov_month_dur:?}, overview_pay={ov_pay_dur:?}"
    );

    let mut harness = AppHarness::sample(fin_store.clone(), today).with_size(1400.0, 900.0);
    harness.app.switch_to_screen(Screen::Finance, 0.0);

    let t = Instant::now();
    harness.frame(vec![], Modifiers::NONE);
    let ov_cold = t.elapsed();
    let mut ov_warm = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        harness.frame(vec![], Modifiers::NONE);
        ov_warm.push(t.elapsed());
    }
    ov_warm.sort();

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Ledger;
    harness.app.finance_state.sheet.query.period = LedgerPeriod::All;
    harness.app.finance_state.sheet.query.include_forecast = true;
    let t = Instant::now();
    let ledger_out = harness.frame(vec![], Modifiers::NONE);
    let ledger_cold = t.elapsed();
    let ledger_shapes = ledger_out.shapes.len();
    let mut ledger_warm = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        harness.frame(vec![], Modifiers::NONE);
        ledger_warm.push(t.elapsed());
    }
    ledger_warm.sort();

    harness.app.finance_state.tab = crate::ui::finance::FinanceTab::Trends;
    harness
        .app
        .finance_state
        .select_timeframe(FinanceTimeframe::M12, today);
    let t = Instant::now();
    harness.frame(vec![], Modifiers::NONE);
    let trends_cold = t.elapsed();
    let mut trends_warm = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        harness.frame(vec![], Modifiers::NONE);
        trends_warm.push(t.elapsed());
    }
    trends_warm.sort();

    eprintln!(
        "finance_ui: overview_cold={ov_cold:?} median={:?}, ledger_cold={ledger_cold:?} median={:?} shapes={ledger_shapes}, trends_cold={trends_cold:?} median={:?}",
        ov_warm[10], ledger_warm[10], trends_warm[10]
    );

    let mut list_store = Store::default();
    for n in 0..5_000 {
        list_store
            .add(&Draft {
                title: format!("List task {n:04}"),
                due: Some(today + Duration::days(n % 365 - 180)),
                ..Draft::default()
            })
            .unwrap();
    }
    let mut list_harness = AppHarness::sample(list_store, today).with_size(1400.0, 900.0);
    list_harness.app.switch_to_screen(Screen::List, 0.0);
    let t = Instant::now();
    list_harness.app.rebuild_list();
    let rebuild_list_dur = t.elapsed();
    let t = Instant::now();
    list_harness.frame(vec![], Modifiers::NONE);
    let list_cold = t.elapsed();
    let mut list_warm = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        list_harness.frame(vec![], Modifiers::NONE);
        list_warm.push(t.elapsed());
    }
    list_warm.sort();

    let mut year_store = Store::default();
    for n in 0..10_000 {
        year_store
            .add(&Draft {
                title: format!("Year task {n:05}"),
                due: Some(today + Duration::days(n % 365 - 180)),
                ..Draft::default()
            })
            .unwrap();
    }
    let mut year_harness = AppHarness::sample(year_store, today).with_size(1400.0, 900.0);
    year_harness.app.stage = Stage::Year;
    year_harness.app.reset_calendar();
    let t = Instant::now();
    year_harness.frame(vec![], Modifiers::NONE);
    let year_cold = t.elapsed();
    let mut year_warm = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        year_harness.frame(vec![], Modifiers::NONE);
        year_warm.push(t.elapsed());
    }
    year_warm.sort();

    eprintln!(
        "ui_views: list_rebuild={rebuild_list_dur:?} list_cold={list_cold:?} list_median={:?}, year_cold={year_cold:?} year_median={:?}",
        list_warm[10], year_warm[10]
    );

    let mut ics_store = Store::default();
    for n in 0..2_000 {
        ics_store
            .add_event(&EventDraft {
                title: format!("Existing Event {n:04}"),
                notes: String::new(),
                start: today + Duration::days(n % 365),
                end: None,
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: Some(format!("ev-uid-{n:04}")),
                color: EventColor::Lavender,
                rule: None,
            })
            .unwrap();
        ics_store
            .add(&Draft {
                title: format!("Existing Task {n:04}"),
                due: Some(today + Duration::days(n % 365)),
                ics_uid: Some(format!("task-uid-{n:04}")),
                ..Draft::default()
            })
            .unwrap();
    }
    let mut preview_events = Vec::with_capacity(300);
    let mut preview_tasks = Vec::with_capacity(300);
    for n in 0..300 {
        let uid_ev = if n < 150 {
            format!("ev-uid-{n:04}")
        } else {
            format!("new-ev-uid-{n:04}")
        };
        preview_events.push(ParsedEvent {
            draft: EventDraft {
                title: format!("Import Event {n:04}"),
                notes: String::new(),
                start: today + Duration::days(n % 180),
                end: None,
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: Some(uid_ev),
                color: EventColor::Sky,
                rule: None,
            },
            recurrence_id: None,
        });
        let uid_task = if n < 150 {
            format!("task-uid-{n:04}")
        } else {
            format!("new-task-uid-{n:04}")
        };
        preview_tasks.push(ParsedTask {
            draft: Draft {
                title: format!("Import Task {n:04}"),
                due: Some(today + Duration::days(n % 180)),
                ics_uid: Some(uid_task),
                ..Draft::default()
            },
            done: false,
        });
    }
    let preview = crate::ics::IcsPreview {
        file_name: "bench.ics".into(),
        events: preview_events,
        tasks: preview_tasks,
        cancelled_skipped: 0,
        warnings: vec![],
    };

    let t = Instant::now();
    let dups = count_duplicates(&ics_store, &preview);
    let count_dups_dur = t.elapsed();
    assert_eq!(dups, 300);

    let mut skip_store = ics_store.clone();
    let t = Instant::now();
    apply_import(
        &mut skip_store,
        &preview,
        DuplicateMode::Skip,
        EventColor::Sky,
        today + Duration::days(365),
    )
    .unwrap();
    let ics_skip_dur = t.elapsed();

    let mut update_store = ics_store;
    let t = Instant::now();
    apply_import(
        &mut update_store,
        &preview,
        DuplicateMode::Update,
        EventColor::Sky,
        today + Duration::days(365),
    )
    .unwrap();
    let ics_update_dur = t.elapsed();

    eprintln!(
        "ics: count_duplicates={count_dups_dur:?}, apply_skip={ics_skip_dur:?}, apply_update={ics_update_dur:?}"
    );
}


