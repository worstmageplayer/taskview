use super::*;
use crate::test_support::AppHarness;

#[test]
fn month_hover_fades_across_days_and_respects_reduced_motion() {
    let mut harness = AppHarness::sample(Store::default(), Local::now().date_naive());
    harness
        .ctx
        .global_style_mut(|s| s.animation_time = motion::FEEDBACK);
    let viewport = harness.app.calendar_paint.as_ref().unwrap().bounds;
    let first = *harness
        .app
        .visible_cards
        .iter()
        .find(|(date, rect)| {
            date.weekday() != chrono::Weekday::Sun
                && date
                    .succ_opt()
                    .is_some_and(|next| next.month() == date.month())
                && viewport.contains_rect(**rect)
        })
        .unwrap()
        .0;
    let second = first.succ_opt().unwrap();
    let a = harness.app.visible_cards[&first].center();
    let b = harness.app.visible_cards[&second].center();
    let fills = |app: &CalendarApp, date| -> Vec<Color32> {
        let element = &app.calendar_paint.as_ref().unwrap().elements[&ElementId::DaySurface(date)];
        element
            .shapes
            .iter()
            .map(|clipped| {
                let Shape::Rect(rect) = &clipped.shape else {
                    panic!("missing cell fill")
                };
                rect.fill
            })
            .collect()
    };
    harness.timed_frame(0.016, vec![Event::PointerMoved(a)], Modifiers::NONE);
    assert_eq!(fills(&harness.app, first), vec![HOVER]);
    harness.timed_frame(0.016, vec![Event::PointerMoved(b)], Modifiers::NONE);
    assert_eq!(fills(&harness.app, second), vec![HOVER]);
    harness.timed_frame(0.06, vec![], Modifiers::NONE);
    let fading = fills(&harness.app, first);
    assert_eq!(fading.len(), 2);
    assert_eq!(fading[0], month_day_fill(first));
    assert!(fading[1].a() > 0 && fading[1].a() < 255);
    assert_eq!(
        fading[1],
        Color32::from_rgba_unmultiplied(HOVER.r(), HOVER.g(), HOVER.b(), fading[1].a())
    );
    assert_eq!(fills(&harness.app, second), vec![HOVER]);
    harness.timed_frame(0.19, vec![], Modifiers::NONE);
    assert_eq!(fills(&harness.app, first), vec![month_day_fill(first)]);
    harness.ctx.global_style_mut(|s| s.animation_time = 0.0);
    harness.timed_frame(0.016, vec![Event::PointerMoved(a)], Modifiers::NONE);
    assert_eq!(fills(&harness.app, second), vec![month_day_fill(second)]);
    assert_eq!(fills(&harness.app, first), vec![HOVER]);
}

#[test]
fn month_view_shades_weekends_distinctly_from_weekdays() {
    let mut harness = AppHarness::sample(Store::default(), Local::now().date_naive());
    let _ = harness.frame(vec![], Modifiers::NONE);
    let elements = &harness.app.calendar_paint.as_ref().unwrap().elements;
    let fill = |date| {
        let Shape::Rect(rect) = &elements[&ElementId::DaySurface(date)].shapes[0].shape else {
            panic!("missing day surface fill")
        };
        rect.fill
    };
    let weekday = *harness
        .app
        .visible_cards
        .keys()
        .find(|d| !matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun))
        .unwrap();
    let weekend = *harness
        .app
        .visible_cards
        .keys()
        .find(|d| matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun))
        .unwrap();
    assert_eq!(fill(weekday), BASE);
    assert_eq!(fill(weekend), WEEKEND);
}

#[test]
fn today_scrolls_month_and_year_into_view() {
    for stage in [Stage::Month, Stage::Year] {
        for distance in [-12, -1, 1, 12] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
            ready(&mut app, &ctx);
            app.stage = stage;
            app.selected = shift_month(
                month(app.today),
                if stage == Stage::Year {
                    12 * distance
                } else {
                    distance
                },
            )
            .unwrap();
            app.reset_calendar();
            ready(&mut app, &ctx);
            let output = timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
            let pos = label_center(&output, "Today");
            timed_frame(
                &mut app,
                &ctx,
                0.02,
                vec![Event::PointerMoved(pos)],
                Modifiers::NONE,
            );
            for pressed in [true, false] {
                timed_frame(
                    &mut app,
                    &ctx,
                    0.02,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                    Modifiers::NONE,
                );
            }

            let offset = |app: &CalendarApp| {
                if stage == Stage::Month {
                    app.month_scroll_top
                } else {
                    app.year_offset.unwrap()
                }
            };
            timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
            assert!(app.calendar_scroll.is_some());
            let start = offset(&app);
            timed_frame(&mut app, &ctx, 0.08, vec![], Modifiers::NONE);
            let middle = offset(&app);
            timed_frame(&mut app, &ctx, 0.30, vec![], Modifiers::NONE);
            let direction = distance.signum() as f32;
            assert!((start - middle) * direction > 0.0);
            assert!((middle - offset(&app)) * direction > 0.0);
            assert!(app.calendar_scroll.is_none());
            assert_eq!(app.selected, app.today);
            let key = if stage == Stage::Year {
                month(app.today)
            } else {
                app.today
            };
            let paint = app.calendar_paint.as_ref().unwrap();
            assert!(paint.bounds.intersects(paint.cards[&key]));
            let marker = if stage == Stage::Year {
                ElementId::MonthName(key)
            } else {
                ElementId::DayNumber(key)
            };
            assert!(paint.bounds.contains_rect(paint.elements[&marker].bounds));
        }
    }
}

#[test]
fn scrolling_interrupts_the_return_to_today() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.navigate(1);
    ready(&mut app, &ctx);
    timed_frame(&mut app, &ctx, 0.35, vec![], Modifiers::NONE);
    app.go_to_today();
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    assert!(app.calendar_scroll.is_some());
    let pos = app.calendar_paint.as_ref().unwrap().bounds.center();
    timed_frame(
        &mut app,
        &ctx,
        0.02,
        vec![Event::PointerMoved(pos)],
        Modifiers::NONE,
    );
    let before = app.month_scroll_top;
    timed_frame(
        &mut app,
        &ctx,
        0.02,
        wheel(pos, Modifiers::NONE),
        Modifiers::NONE,
    );
    for _ in 0..4 {
        timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
    }
    assert!(app.calendar_scroll.is_none());
    assert!(app.month_scroll_top > before);
}

#[test]
fn today_in_day_selects_today_without_scrolling() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.stage = Stage::Day;
    app.selected = app.today + Duration::days(1);
    app.go_to_today();
    assert!(app.calendar_scroll.is_none());
    assert_eq!(app.selected, app.today);
}

#[test]
fn previous_and_next_scroll_month_and_year_with_buttons_and_keys() {
    for stage in [Stage::Month, Stage::Year] {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
        ready(&mut app, &ctx);
        app.stage = stage;
        app.selected = month(app.today);
        app.reset_calendar();
        let original = app.selected;
        let offset = |app: &CalendarApp| match stage {
            Stage::Month => app.month_scroll_top,
            _ => app.year_offset.unwrap(),
        };
        for (input, direction) in [
            (Some("Next · Right Arrow"), 1),
            (None, -1),
            (Some("Previous · Left Arrow"), -1),
            (None, 1),
        ] {
            let destination = shift_month(
                app.selected,
                direction * if stage == Stage::Month { 1 } else { 12 },
            )
            .unwrap();
            if let Some(button) = input {
                click_control(&mut app, &ctx, button);
            } else {
                let key_code = if direction < 0 {
                    Key::ArrowLeft
                } else {
                    Key::ArrowRight
                };
                timed_frame(
                    &mut app,
                    &ctx,
                    0.02,
                    vec![key(key_code, Modifiers::NONE)],
                    Modifiers::NONE,
                );
            }
            assert_eq!(app.selected, destination);
            assert!(app.calendar_scroll.is_some());
            let start = offset(&app);
            timed_frame(&mut app, &ctx, 0.08, vec![], Modifiers::NONE);
            let middle = offset(&app);
            timed_frame(&mut app, &ctx, 0.30, vec![], Modifiers::NONE);
            assert!((middle - start) * direction as f32 > 0.0);
            assert!((offset(&app) - middle) * direction as f32 > 0.0);
            assert!(app.calendar_scroll.is_none());
            let expected = if stage == Stage::Month {
                app.month_heights
                    .iter()
                    .take(months_between(app.month_start, destination) as usize)
                    .sum::<f32>()
            } else {
                app.year_heights
                    .iter()
                    .take((destination.year() - app.year_start) as usize)
                    .sum::<f32>()
            };
            assert!((offset(&app) - expected).abs() < 1.0);
        }
        assert_eq!(app.selected, original);
    }
}

#[test]
fn ordinary_scrolling_works_in_every_view_and_sidebar() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let selected = month(app.today);
    let mut store = Store::default();
    for n in 0..60 {
        for dated in [true, false] {
            store
                .add(&Draft {
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                    title: format!("{} {n:03}", if dated { "Dated" } else { "Undated" }),
                    notes: String::new(),
                    due: dated.then_some(selected),
                    priority: 5,
                    rule: None,
                    finance: None,
                })
                .unwrap();
        }
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.selected = selected;
    for stage in [Stage::Year, Stage::Month, Stage::Day] {
        app.stage = stage;
        app.reset_calendar();
        for _ in 0..3 {
            timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
        }
        let before = app.calendar_paint.as_ref().unwrap().clone();
        let before_timeline_scroll = app.day_timeline.scroll_top;
        let scroll_pos = if stage == Stage::Day {
            pos2(400.0, 450.0)
        } else {
            pos2(400.0, 350.0)
        };
        scroll_view(&mut app, &ctx, scroll_pos);
        let after = app.calendar_paint.as_ref().unwrap();
        if stage == Stage::Day {
            assert!(
                app.day_timeline.scroll_top > before_timeline_scroll + 1.0,
                "calendar did not scroll at stage {}",
                stage as u8
            );
        } else {
            assert!(
                before.elements.iter().any(|(k, v)| !matches!(
                    k,
                    ElementId::MonthSurface(_) | ElementId::DaySurface(_)
                ) && after.elements.get(k).is_some_and(|a| a
                    .bounds
                    .center()
                    .y
                    < v.bounds.center().y - 1.0)),
                "calendar did not scroll at stage {}",
                stage as u8
            );
        }
    }
    app.list = true;
    app.refresh(true);
    let before = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    let after = scroll_view(&mut app, &ctx, pos2(400.0, 350.0));
    let old = text_positions(&before, "Dated");
    let new = text_positions(&after, "Dated");
    assert!(
        old.iter()
            .any(|(k, y)| new.get(k).is_some_and(|n| n < &(y - 1.0))),
        "List did not scroll"
    );
    let dated_top = app.list_state.scroll_top;
    let before = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    let after = scroll_view(&mut app, &ctx, pos2(850.0, 350.0));
    let old = text_positions(&before, "Undated");
    let new = text_positions(&after, "Undated");
    assert!(
        old.iter()
            .any(|(k, y)| new.get(k).is_some_and(|n| n < &(y - 1.0))),
        "Undated sidebar did not scroll"
    );
    click_control(&mut app, &ctx, "Completed");
    assert_eq!(app.list_view, ListView::Completed);
    click_control(&mut app, &ctx, "Completed");
    assert_eq!(app.list_view, ListView::Tasks);
    let restored = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!((app.list_state.scroll_top - dated_top).abs() < 1.0);
    assert!(!text_positions(&restored, "Dated").is_empty());
}

#[test]
fn day_view_shows_one_date_and_keeps_task_cards_free_of_date_repetition() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let date = app.today + Duration::days(2);
    let mut store = Store::default();
    store
        .add(&Draft {
            title: "Ident Meeting".into(),
            notes: "Bring agenda".into(),
            due: Some(date),
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            priority: 2,
            rule: None,
            finance: None,
        })
        .unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.stage = Stage::Day;
    app.selected = date;
    app.reset_calendar();
    let output = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    let bounds = app.calendar_paint.as_ref().unwrap().bounds;
    let texts: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Text(t) = &s.shape
                && s.shape
                    .visual_bounding_rect()
                    .intersect(s.clip_rect)
                    .intersects(bounds)
            {
                Some(t.galley.text())
            } else {
                None
            }
        })
        .collect();
    let weekday = date.format("%A").to_string();
    assert_eq!(texts.iter().filter(|s| s.starts_with(&weekday)).count(), 0);
    assert_eq!(texts.iter().filter(|s| **s == "In 2 Days").count(), 1);
    assert!(!texts.contains(&label(date, app.today).as_str()));
    assert!(
        texts.contains(&"Ident Meeting")
            && texts.contains(&"Bring agenda")
            && !texts.contains(&"P2")
    );
    assert!(
        output
            .platform_output
            .accesskit_update
            .as_ref()
            .is_some_and(|update| update.nodes.iter().any(|(_, node)| {
                node.label().is_some_and(|name| {
                    name.contains("Ident Meeting") && name.contains("Priority 2")
                })
            }))
    );
    assert!(bounds.contains(edit_button_rect(&output).center()));

    let heading: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Text(t) = &s.shape
                && s.shape.visual_bounding_rect().bottom() < bounds.top()
            {
                Some(t.galley.text())
            } else {
                None
            }
        })
        .collect();
    assert!(heading.contains(&date.format("%A, ").to_string().as_str()));
    assert!(heading.contains(&date.day().to_string().as_str()));
    assert!(heading.contains(&date.format("%B").to_string().as_str()));
    assert!(heading.contains(&date.year().to_string().as_str()));
    app.list = true;
    app.refresh(true);
    let list = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    assert_eq!(
        list.shapes.iter().filter(|shape| matches!(&shape.shape, Shape::Text(t) if t.galley.text() == label(date, app.today))).count(),
        1,
        "date appears only in its List group heading"
    );
    for (offset, expected) in [
        (0, "Today"),
        (1, "Tomorrow"),
        (2, "In 2 Days"),
        (-1, "1 Day Overdue"),
        (-2, "2 Days Overdue"),
    ] {
        assert_eq!(
            relative_label(app.today + Duration::days(offset), app.today),
            expected
        );
    }
}

#[test]
fn day_marker_and_today_highlight_remain_fixed_while_tasks_scroll() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let mut store = Store::default();
    for n in 0..40 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                title: format!("Task {n:03}"),
                notes: String::new(),
                due: Some(app.today),
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.stage = Stage::Day;
    app.reset_calendar();
    app.day_timeline.pinned_expanded = true;
    let before = timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    let geometry = app.calendar_paint.as_ref().unwrap().clone();
    let panel = geometry.elements[&ElementId::DaySurface(app.today)].bounds;
    let marker = geometry.elements[&ElementId::Highlight(app.today)].bounds;
    assert_eq!(marker.min, panel.min + vec2(16.0, 16.0));
    let card = geometry
        .elements
        .iter()
        .find_map(|(key, element)| {
            matches!(key, ElementId::TaskSurface(_)).then_some(element.bounds)
        })
        .unwrap();
    assert_eq!(card.left() - panel.left(), 16.0);
    assert_eq!(panel.right() - card.right(), 16.0);
    assert_eq!(card.top() - marker.bottom(), 12.0);

    let after = scroll_view(&mut app, &ctx, card.center());
    let paint = app.calendar_paint.as_ref().unwrap();
    for key in [
        ElementId::DaySurface(app.today),
        ElementId::DayNumber(app.today),
        ElementId::Highlight(app.today),
    ] {
        assert_eq!(geometry.elements[&key].bounds, paint.elements[&key].bounds);
    }
    let a = text_positions(&before, "Task");
    let b = text_positions(&after, "Task");
    assert!(
        a.iter()
            .any(|(key, y)| b.get(key).is_some_and(|new| new < y))
    );
}

#[test]
fn partial_neighbor_months_keep_all_dates_and_badges_across_year_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    for (month_number, scroll_delta) in [(10, 300.0), (11, -120.0), (12, 300.0), (1, -120.0)] {
        app.stop_transition();
        app.stage = Stage::Month;
        app.selected = Date::from_ymd_opt(2026, month_number, 18).unwrap();
        let mut store = Store::default();
        for offset in [-1, 0, 1] {
            let due = shift_month(month(app.selected), offset).unwrap();
            store
                .add(&Draft {
                    title: "Boundary task".into(),
                    notes: String::new(),
                    due: Some(due),
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                    priority: 5,
                    rule: None,
                    finance: None,
                })
                .unwrap();
        }
        app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
        app.month_layouts.clear();
        app.reset_calendar();
        timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
        app.calendar_offset = Some(if scroll_delta > 0.0 {
            app.month_heights.iter().take(4).sum::<f32>()
                - app.calendar_paint.as_ref().unwrap().bounds.height() * 0.5
        } else {
            app.month_heights.iter().take(3).sum::<f32>() + scroll_delta
        });
        for _ in 0..2 {
            timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
        }
        let source = app.calendar_paint.as_ref().unwrap().clone();
        assert!(
            source.month_sections.len() >= 2,
            "fixture must include partial neighboring months"
        );
        let required = source.month_sections.clone();
        let offscreen = source
            .elements
            .iter()
            .filter(|(key, e)| {
                matches!(key,ElementId::DayNumber(date) if required.contains(&month(*date)))
                    && !e.bounds.intersects(source.bounds)
            })
            .count();
        assert!(offscreen > 0);
        app.set_stage(Stage::Year);
        for _ in 0..3 {
            timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
        }
        let target = app.calendar_paint.as_ref().unwrap();
        for date in &required {
            for day in 1..=31 {
                let Some(date) = date.with_day(day) else {
                    break;
                };
                let key = ElementId::DayNumber(date);
                let from = &source.elements[&key];
                let to = &target.elements[&key];
                for (a, b) in [(from, to), (to, from)] {
                    let painted = interpolate_element(a, b, 0.5, target.bounds);
                    assert_eq!(painted.len(), 1);
                    assert_eq!(painted[0].clip_rect, target.bounds);
                    let Shape::Text(text) = &painted[0].shape else {
                        panic!("date must be text");
                    };
                    assert_eq!(
                        text.opacity_factor, 1.0,
                        "{date} must move rather than fade"
                    );
                }
            }
            for weekday in 0..7 {
                let key = ElementId::Weekday(*date, weekday);
                assert!(source.elements.contains_key(&key));
                assert!(target.elements.contains_key(&key));
            }
            let key = ElementId::TaskBadge(*date);
            assert!(
                target.elements.contains_key(&key),
                "missing badge destination for {date}"
            );
            assert!(
                target
                    .elements
                    .contains_key(&ElementId::MonthSurface(*date))
            );
        }
        if month_number == 12 {
            assert!(required.iter().any(|date| date.year() == 2027));
            let january = Date::from_ymd_opt(2027, 1, 1).unwrap();
            assert!(
                !target.elements[&ElementId::DayNumber(january)]
                    .bounds
                    .intersects(target.bounds),
                "next year's card must be prepared even when fully clipped"
            );
        }
        finish_transition(&mut app, &ctx);
        app.set_stage(Stage::Month);
        for _ in 0..3 {
            timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
        }
        let target = app.calendar_paint.as_ref().unwrap();
        let year = &app.stage_zoom.as_ref().unwrap().source;
        for date in &target.month_sections {
            for day in 1..=31 {
                let Some(date) = date.with_day(day) else {
                    break;
                };
                assert!(
                    year.elements.contains_key(&ElementId::DayNumber(date)),
                    "missing reverse origin for {date}"
                );
            }
        }
        finish_transition(&mut app, &ctx);
    }
}

#[test]
fn visible_digits_are_centered_at_fractional_and_integer_display_scales() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let ctx = Context::default();
        ctx.set_pixels_per_point(scale);
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            for size in [8.0, 10.0, 14.0, 22.0] {
                for number in (1..=31).chain([99, 100, 999, 1000]) {
                    let galley = ui.painter().layout_no_wrap(
                        number.to_string(),
                        FontId::proportional(size),
                        INK,
                    );
                    let center = pos2(125.25, 95.5);
                    let shape = aligned_galley(center, Align2::CENTER_CENTER, galley, INK);
                    assert!(
                        shape.visual_bounding_rect().center().distance(center) < 0.001,
                        "{number} at font {size}, scale {scale}"
                    );
                }
            }

            let galley =
                ui.painter()
                    .layout_no_wrap("November".into(), FontId::proportional(18.0), INK);
            let shape = aligned_galley(pos2(20.0, 40.0), Align2::LEFT_CENTER, galley, INK);
            let bounds = shape.visual_bounding_rect();
            assert!((bounds.left() - 20.0).abs() < 0.001);
            assert!((bounds.center().y - 40.0).abs() < 0.001);
        });
        output.textures_delta.clear();
    }
}

#[test]
fn month_heading_repeats_toolbar_then_scrolls_away_at_next_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(2026, 10, 18).unwrap();
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let paint = app.calendar_paint.as_ref().unwrap();
    let heading = &paint.elements[&ElementId::MonthName(month(app.selected))];
    assert!(paint.bounds.contains_rect(heading.bounds));
    assert!((heading.bounds.left() - paint.bounds.left()).abs() < 1.0);
    let offset = app.month_heights.iter().take(4).sum::<f32>()
        - app.calendar_paint.as_ref().unwrap().bounds.height() * 0.5;
    app.calendar_offset = Some(offset);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let out = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let bounds = app.calendar_paint.as_ref().unwrap().bounds;
    let labels: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Text(t) = &s.shape {
                Some((t.galley.text(), s.shape.visual_bounding_rect(), s.clip_rect))
            } else {
                None
            }
        })
        .collect();
    assert!(
        labels
            .iter()
            .any(|(text, rect, _)| *text == "October" && rect.bottom() < bounds.top())
    );
    assert!(
        !labels
            .iter()
            .any(|(text, rect, clip)| text.starts_with("October")
                && rect.intersect(*clip).intersects(bounds))
    );
    assert!(
        labels
            .iter()
            .any(|(text, rect, clip)| *text == "November"
                && rect.intersect(*clip).intersects(bounds))
    );
}

#[test]
fn month_weekdays_stay_pinned_when_timeline_scrolls() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let paint = app.calendar_paint.as_ref().unwrap();
    for day in 1..=7 {
        let date = month(app.selected).with_day(day).unwrap();
        let weekday = &paint.elements
            [&ElementId::Weekday(month(date), date.weekday().num_days_from_monday())];
        let number = &paint.elements[&ElementId::DayNumber(date)];
        assert!((weekday.bounds.center().x - number.bounds.center().x).abs() < 0.1);
    }
    let mut positions = Vec::new();
    for offset in [800.0, 1200.0, 1600.0] {
        app.calendar_offset = Some(offset);
        let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        let mut row = Vec::new();
        for name in WEEKDAYS {
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let epaint::Shape::Text(text) = &shape.shape
                        && text.galley.job.text == name
                    {
                        assert!(
                            shape
                                .clip_rect
                                .contains_rect(Rect::from_min_size(text.pos, text.galley.size()))
                        );
                        Some(text.pos)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(labels.len(), 1, "weekday should appear once: {name}");
            row.push(labels[0]);
        }
        positions.push(row);
    }
    assert_eq!(positions[0], positions[1]);
    assert_eq!(positions[1], positions[2]);
}

#[test]
fn all_views_and_editor_render_at_minimum_size() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    for stage in [Stage::Year, Stage::Month, Stage::Day] {
        app.stage = stage;
        app.reset_calendar();
        assert!(
            !frame(&mut app, &ctx, vec![], Modifiers::NONE)
                .shapes
                .is_empty()
        );
    }
    app.list = true;
    app.refresh(true);
    assert!(
        !frame(&mut app, &ctx, vec![], Modifiers::NONE)
            .shapes
            .is_empty()
    );
    app.act(Action::New(Some(app.today)));
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.editor.is_some());
}

#[test]
fn month_task_card_uses_full_width_and_supports_completion_and_keyboard_edit() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Local::now().date_naive();
    let day = month(today);
    let title = "CVEN2303 Submission 2";
    let mut store = Store::default();
    let id = store
        .add(&Draft {
            title: title.into(),
            notes: String::new(),
            due: Some(day),
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    store.toggle(id).unwrap();
    store
        .add(&Draft {
            title: "Sidebar example".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let worker = Worker::start_sample(store, today, ctx.clone());
    let mut app = CalendarApp::with_worker(&ctx, today, worker);
    ready(&mut app, &ctx);

    app.selected = day;
    app.reset_calendar();
    let mut card = Rect::NOTHING;
    for width in [900.0, 1600.0, 900.0] {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 500.0))),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        let day_rect = app.visible_cards[&day];
        assert!(day_rect.width() >= MIN_MONTH_DAY_WIDTH);
        assert_eq!(
            (width - app.month_width - 2.0 * f32::from(OUTER_GUTTER)).round(),
            if width == 900.0 {
                MIN_CALENDAR_SIDEBAR_WIDTH
            } else {
                SIDEBAR_WIDTH
            }
        );
        label_center(&output, "Sidebar example");
        let title = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == title && day_rect.contains(text.pos) => {
                    Some(text)
                }
                _ => None,
            })
            .expect("full Month title");
        assert!(title.galley.rows.len() <= 5);
        let paint = app.calendar_paint.as_ref().unwrap();
        card = paint.elements[&ElementId::TaskSurface(id)].bounds;
        assert!(!paint.elements.contains_key(&ElementId::TaskEdit(id)));
        assert!(edit_button_rect(&output).left() > day_rect.right());
        assert!(card.contains_rect(Rect::from_min_size(title.pos, title.galley.size())));
    }
    for done in [false, true] {
        for pressed in [true, false] {
            frame(
                &mut app,
                &ctx,
                vec![
                    Event::PointerMoved(card.center()),
                    Event::PointerButton {
                        pos: card.center(),
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                Modifiers::NONE,
            );
        }
        ready(&mut app, &ctx);
        assert_eq!(app.snapshot.as_ref().unwrap().store.tasks[&id].done, done);
        assert!(app.editor.is_none());
    }
    let card_focused = || {
        ctx.memory(|memory| memory.focused())
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| response.rect == card)
    };
    for _ in 0..60 {
        if card_focused() {
            break;
        }
        frame(
            &mut app,
            &ctx,
            vec![key(Key::Tab, Modifiers::NONE)],
            Modifiers::NONE,
        );
    }
    assert!(card_focused());
    frame(
        &mut app,
        &ctx,
        vec![key(Key::F2, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert_eq!(app.editor.as_ref().and_then(|editor| editor.id), Some(id));
}

#[test]
fn failed_calendar_expansion_can_retry_the_same_period() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active");
    let moved = dir.path().join("moved");
    let path = active.join("tasks.json");
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, path.clone());
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Monthly".into(),
        notes: String::new(),
        due: Some(app.today),
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: Some(Rule {
            frequency: Frequency::Months,
            interval: 1,
            ending: Ending::Never,
        }),
        finance: None,
    }));
    ready(&mut app, &ctx);
    let initial = app.ensured;
    std::fs::rename(&active, &moved).unwrap();
    let due = shift_month(app.today, 36).unwrap();
    app.scroll_calendar_to(Stage::Day, due, CalendarAnchor::Date);
    ready(&mut app, &ctx);
    assert_eq!(app.ensured, initial);
    assert!(app.error.is_some() && app.failed_range_at == Some(due));
    std::fs::rename(&moved, &active).unwrap();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(!app.pending);
    click_label(&mut app, &ctx, "Retry Calendar");
    ready(&mut app, &ctx);
    assert_eq!(app.ensured, horizon(due));
    assert_eq!(app.snapshot.as_ref().unwrap().index.on(due).len(), 1);
    assert_eq!(
        app.snapshot.as_ref().unwrap().store,
        serde_json::from_slice::<Store>(&std::fs::read(path).unwrap()).unwrap()
    );
}

#[test]
fn midnight_refresh_retries_after_clock_advances() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active");
    let moved = dir.path().join("moved");
    let path = active.join("tasks.json");
    let ctx = Context::default();
    let now = Local::now().date_naive();
    let earlier = now - Duration::days(2);
    let mut app = CalendarApp::with_worker(
        &ctx,
        earlier,
        crate::worker::Worker::start_optimistic(path, earlier, ctx.clone()),
    );
    app.editor = Some(Editor::new(Some(earlier), earlier));
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Sparse midnight".into(),
        notes: String::new(),
        due: Some(earlier),
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: Some(Rule {
            frequency: Frequency::Months,
            interval: 120,
            ending: Ending::Never,
        }),
        finance: None,
    }));
    ready(&mut app, &ctx);
    app.editor = None;
    std::fs::rename(&active, &moved).unwrap();
    ready(&mut app, &ctx);
    assert_eq!(app.today, earlier);
    assert_eq!(app.failed_range_at, Some(earlier));
    assert_eq!(app.failed_range_clock, Some(now));

    std::fs::rename(&moved, &active).unwrap();
    app.failed_range_clock = Some(now - Duration::days(1));
    ready(&mut app, &ctx);
    assert_eq!(app.today, now);
    assert!(app.failed_range_at.is_none());
    assert!(app.failed_range_clock.is_none());
}

#[test]
fn opening_month_names_today_actions_and_exposes_undated_tasks() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Local::now().date_naive();
    let mut store = Store::default();
    store
        .add(&Draft {
            title: "First undated".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let worker = Worker::start_sample(store, today, ctx.clone());
    let mut app = CalendarApp::with_worker(&ctx, today, worker);
    ready(&mut app, &ctx);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let paint = app.calendar_paint.as_ref().unwrap();
    let marker = &paint.elements[&ElementId::DayNumber(today)];
    assert!(paint.bounds.contains_rect(marker.bounds));
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    for verb in ["Add Task on", "Open"] {
        let label = format!("{verb} {}", today.format("%A %-d %B %Y"));
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Button && n.label() == Some(label.as_str()))
        );
    }
    assert!(find_label_center(&output, "Jump to undated").is_none());
    assert!(tree.nodes.iter().any(|(_, node)| {
        node.label()
            .is_some_and(|label| label.starts_with("First undated"))
            && node
                .description()
                .is_some_and(|description| description.contains("Undated"))
    }));
}

#[test]
fn pending_completion_only_changes_its_card_and_rolls_back_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let date = month(app.today);
    app.selected = date;
    let mut store = Store::default();
    let draft = Draft {
        title: "Calendar task".into(),
        notes: String::new(),
        due: Some(date),
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    let id = store.add(&draft).unwrap();
    let other = store
        .add(&Draft {
            title: "Sidebar task".into(),
            due: None,
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            ..draft
        })
        .unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store.clone(), app.today)));
    app.reset_calendar();
    let (send, commands) = std::sync::mpsc::channel();
    let (replies, receive) = std::sync::mpsc::channel();
    app.worker = Worker { send, receive };

    let click = |app: &mut CalendarApp, pos| {
        frame(app, &ctx, vec![Event::PointerMoved(pos)], Modifiers::NONE);
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
                Modifiers::NONE,
            );
        }
    };
    let paint =
        |app: &CalendarApp, element| app.calendar_paint.as_ref().unwrap().elements[&element].bounds;
    let strike = |app: &CalendarApp| {
        app.calendar_paint
            .as_ref()
            .unwrap()
            .elements
            .contains_key(&ElementId::TaskStrike(id))
    };
    let publish = |snapshot, toggle| {
        replies
            .send(crate::worker::Reply {
                saved_change: None,
                preview: false,
                can_undo: false,
                snapshot,
                mutation: true,
                toggle: Some(toggle),
                warning: None,
            })
            .unwrap();
    };

    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let card = paint(&app, ElementId::TaskSurface(id));
    let scroll = app.month_scroll_top;
    let bounds = app.calendar_paint.as_ref().unwrap().bounds;
    click(&mut app, card.center());
    assert!(matches!(commands.try_recv(), Ok(Command::Toggle(task)) if task == id));
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(strike(&app));
    assert!(!app.snapshot.as_ref().unwrap().store.tasks[&id].done);
    assert_eq!(paint(&app, ElementId::TaskSurface(id)), card);
    assert_eq!(app.month_scroll_top, scroll);
    assert_eq!(app.calendar_paint.as_ref().unwrap().bounds, bounds);
    for label in ["Taskview", "Sidebar task", "New Task"] {
        assert!(
            output.shapes.iter().any(|s| matches!(
                &s.shape, Shape::Text(t) if t.galley.text() == label && t.opacity_factor == 1.0
            )),
            "{label} was dimmed or missing"
        );
    }
    click(&mut app, card.center());
    assert!(commands.try_recv().is_err());

    click_label(&mut app, &ctx, "Sidebar task");
    assert!(matches!(commands.try_recv(), Ok(Command::Toggle(task)) if task == other));
    publish(Err("Disk is full".into()), id);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(!strike(&app));
    assert_eq!(paint(&app, ElementId::TaskSurface(id)), card);
    assert!(output.shapes.iter().any(|s| matches!(
        &s.shape, Shape::Rect(r) if r.rect == card && r.stroke.color == RED
    )));
    label_center(&output, "Could Not Save Task Completion. Disk is full");
    assert!(app.completions.state(other) == TaskCompletion::Pending);

    click(&mut app, card.center());
    assert!(matches!(commands.try_recv(), Ok(Command::Toggle(task)) if task == id));
    frame(
        &mut app,
        &ctx,
        wheel(bounds.center(), Modifiers::NONE),
        Modifiers::NONE,
    );
    timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(app.month_scroll_top > scroll);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    click(&mut app, label_center(&output, "List"));
    assert!(app.list);
    assert_eq!(app.completions.pending.len(), 2);

    store.toggle(other).unwrap();
    publish(Ok(Arc::new(Snapshot::new(store.clone(), app.today))), other);
    store.toggle(id).unwrap();
    publish(Ok(Arc::new(Snapshot::new(store, app.today))), id);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.completions.pending.is_empty() && app.completions.failed.is_empty());
    let store = &app.snapshot.as_ref().unwrap().store;
    assert!(store.tasks[&id].done && store.tasks[&other].done);
}

#[test]
fn task_card_and_edit_button_have_separate_pointer_actions() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.enable_accesskit();
    let task = Task {
        id: 1,
        title: "Test task".into(),
        notes: String::new(),
        due: None,
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
        priority: 5,
        done: false,
        occurrence: None,
        finance: None,
    };
    let today = Local::now().date_naive();
    let render = |events| {
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 300.0))),
                events,
                ..Default::default()
            },
            |ui| {
                draw_task(
                    ui,
                    &task,
                    Rect::from_min_size(pos2(20.0, 20.0), vec2(250.0, 100.0)),
                    today,
                    true,
                    false,
                    TaskView::Sidebar,
                    TaskCompletion::Saved,
                    &mut actions,
                );
            },
        );
        output.textures_delta.clear();
        (actions, output)
    };
    let (_, output) = render(vec![]);
    let edit_rect = edit_button_rect(&output);
    assert_eq!(edit_rect.size(), Vec2::splat(28.0));
    assert_eq!(edit_rect.center().y, 70.0);
    assert_eq!(270.0 - edit_rect.right(), 6.0);
    assert!(find_label_center(&output, "Edit").is_none());
    render(vec![key(Key::Tab, Modifiers::NONE)]);
    for key_code in [Key::Space, Key::Enter] {
        let (actions, _) = render(vec![key(key_code, Modifiers::NONE)]);
        assert!(matches!(actions.as_slice(), [Action::Toggle(1)]));
    }
    let (actions, _) = render(vec![key(Key::F2, Modifiers::NONE)]);
    assert!(matches!(actions.as_slice(), [Action::Edit(1)]));
    render(vec![key(Key::Tab, Modifiers::NONE)]);
    let (actions, _) = render(vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(matches!(actions.as_slice(), [Action::Edit(1)]));
    for (pos, edit) in [
        (pos2(70.0, 40.0), false),
        (edit_rect.center(), true),
        (edit_rect.left_center() + vec2(1.0, 0.0), true),
        (edit_rect.left_center() - vec2(1.0, 0.0), false),
        (edit_rect.right_center() - vec2(1.0, 0.0), true),
        (edit_rect.right_center() + vec2(1.0, 0.0), false),
        (edit_rect.center_top() - vec2(0.0, 1.0), false),
    ] {
        render(vec![Event::PointerMoved(pos)]);
        render(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        let (actions, _) = render(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(actions.len(), 1);
        assert!(if edit {
            matches!(actions[0], Action::Edit(1))
        } else {
            matches!(actions[0], Action::Toggle(1))
        });
    }
}

#[test]
fn year_cards_and_badges_stay_inside_their_reserved_space() {
    for width in [650.0, 1030.0, 1650.0, 2500.0] {
        for year in [2026, 2027, 2028] {
            let layout = YearLayout::new(year, width);
            assert_eq!(layout.cards.len(), 12);
            for (n, rect) in layout.cards.iter().enumerate() {
                assert!(rect.left() >= 0.0 && rect.right() <= width);
                assert!(rect.width() <= 300.0);
                let date = Date::from_ymd_opt(year, n as u32 + 1, 1).unwrap();
                assert!(rect.height() >= year_month_height(date));
                let markers: Vec<_> = year_date_markers(*rect, date).collect();
                assert_eq!(markers[0].1.center().y - rect.top(), 74.0);
                assert!(rect.bottom() - markers.last().unwrap().1.center().y >= 39.0);
                for (index, (_, marker)) in markers.iter().enumerate() {
                    assert!(rect.contains_rect(*marker));
                    if let Some((_, next_marker)) = markers.get(index + 7) {
                        assert_eq!(next_marker.center().x, marker.center().x);
                        assert_eq!(next_marker.center().y - marker.center().y, 37.0);
                    }
                }
                assert!(rect.bottom() + 36.0 <= layout.height);
                for other in layout.cards.iter().skip(n + 1) {
                    assert!(!rect.intersects(*other));
                    if rect.top() == other.top() {
                        assert_eq!(rect.bottom(), other.bottom());
                    }
                }
            }
        }
    }
    let narrow = YearLayout::new(2026, 650.0);
    let wide = YearLayout::new(2026, 1650.0);
    assert_eq!(narrow.cards[0].top(), narrow.cards[2].top());
    assert!(narrow.cards[3].top() > narrow.cards[0].top());
    assert_eq!(wide.cards[0].top(), wide.cards[3].top());
    assert!(wide.height < narrow.height);
}

#[test]
fn year_resize_keeps_the_visible_year_and_toolbar_in_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(2026, 7, 1).unwrap();
    app.reset_calendar();
    frame(
        &mut app,
        &ctx,
        vec![key(Key::ArrowUp, Modifiers::ALT)],
        Modifiers::ALT,
    );
    assert!(app.stage == Stage::Year);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    for width in [1000.0, 2000.0, 1000.0] {
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 900.0))),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            for required in ["Year", "Month", "Day", "Today"] {
                let shapes: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        epaint::Shape::Text(text) if text.galley.job.text == required => {
                            Some((clipped.clip_rect, text))
                        }
                        _ => None,
                    })
                    .collect();
                assert!(!shapes.is_empty(), "missing control: {required}");
                for (clip, text) in shapes {
                    let bounds = Rect::from_min_size(text.pos, text.galley.size());
                    assert!(
                        bounds.left() >= 0.0 && bounds.right() <= width,
                        "clipped control: {required}"
                    );
                    assert!(
                        clip.expand(1.0).contains_rect(bounds),
                        "control outside its panel: {required}"
                    );
                }
            }
            output.textures_delta.clear();
            assert_eq!(app.selected.year(), 2026);
        }

        let before = app.year_heights.clone();
        let offset = before.iter().take(2).sum::<f32>() + before[2] * 0.35;
        app.year_offset = Some(offset);
    }
}

#[test]
fn floating_new_task_shows_feedback_and_receives_clicks_over_a_calendar_cell() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(2025, 6, 1).unwrap();
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let pos = label_center(&output, "New Task");
    let button = |output: &FullOutput| {
        output
            .shapes
            .iter()
            .rev()
            .find_map(|painted| match &painted.shape {
                Shape::Rect(shape)
                    if shape.rect.contains(pos)
                        && shape.rect.height() == components::ACTION_HEIGHT
                        && shape.fill != Color32::TRANSPARENT =>
                {
                    Some((shape.rect, shape.fill))
                }
                _ => None,
            })
            .unwrap()
    };
    let (bounds, rest) = button(&output);
    assert_eq!(rest, ACCENT);
    let (&covered, _) = app
        .visible_cards
        .iter()
        .find(|(_, card)| card.contains(pos))
        .unwrap();
    assert_ne!(covered, app.today);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(pos)],
        Modifiers::NONE,
    );
    let hovered = timed_frame(&mut app, &ctx, 0.12, vec![], Modifiers::NONE);
    assert_eq!(button(&hovered), (bounds, PRIMARY_HOVER));
    let pointer = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    timed_frame(&mut app, &ctx, 0.02, vec![pointer(true)], Modifiers::NONE);
    let pressed = timed_frame(&mut app, &ctx, 0.12, vec![], Modifiers::NONE);
    assert_eq!(button(&pressed), (bounds, PRIMARY_PRESSED));
    timed_frame(&mut app, &ctx, 0.02, vec![pointer(false)], Modifiers::NONE);
    assert!(app.editor.as_ref().unwrap().form.date_choice == DateChoice::Today);
}

#[test]
fn previous_and_next_change_dates_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.stage = Stage::Day;
    app.selected = app.today - Duration::days(1);
    app.go_to_today();
    app.navigate(1);
    assert_eq!(app.selected, app.today + Duration::days(1));
    app.navigate(-1);
    assert_eq!(app.selected, app.today);
}

#[test]
fn task_cards_use_priority_and_overdue_tints_with_ink_titles_and_no_priority_footer() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    let today = app.today;
    let overdue_date = today - Duration::days(1);
    let mut store = Store::default();
    for (title, due, priority) in [
        ("Alpha", Some(today), 1),
        ("Bravo", Some(today), 3),
        ("Charlie", Some(today), 5),
        ("Delta", Some(today), 6),
        ("Echo", Some(overdue_date), 1),
        ("Foxtrot", Some(overdue_date), 5),
    ] {
        store
            .add(&Draft {
                title: title.into(),
                notes: String::new(),
                due,
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                priority,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, today)));
    app.selected = today;
    app.reset_calendar();
    app.calendar_scroll = Some(CalendarScroll {
        anchor: CalendarAnchor::Date,
        motion: motion::Scroll::Requested { approach: None },
    });
    let mut output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    for _ in 0..20 {
        output = timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
    }

    let find_text = |needle: &str| {
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == needle => {
                    Some((t.pos, t.override_text_color.unwrap_or(t.fallback_color)))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text {needle}"))
    };
    let card_fill_under = |pos: Pos2| {
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Rect(r) if r.rect.contains(pos) && r.fill != Color32::TRANSPARENT => {
                    Some((r.rect.area(), r.fill))
                }
                Shape::Path(p)
                    if p.visual_bounding_rect().contains(pos) && p.fill != Color32::TRANSPARENT =>
                {
                    Some((p.visual_bounding_rect().area(), p.fill))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, fill)| fill)
            .expect("card shape under text")
    };

    for (title, expected_fill) in [
        ("Alpha", task_card_colors(1, false, false).0),
        ("Bravo", task_card_colors(3, false, false).0),
        ("Charlie", task_card_colors(5, false, false).0),
        ("Delta", task_card_colors(6, false, false).0),
        ("Echo", task_card_colors(1, true, false).0),
        ("Foxtrot", task_card_colors(5, true, false).0),
    ] {
        let (pos, color) = find_text(title);
        assert_eq!(
            card_fill_under(pos),
            expected_fill,
            "fill mismatch for {title}"
        );
        assert_eq!(color, INK, "title color mismatch for {title}");
    }

    for tag in ["P1", "P3", "P6"] {
        assert!(
            text_positions(&output, tag).is_empty(),
            "unexpected priority footer text {tag}"
        );
    }
}

#[test]
fn window_too_small_replaces_calendar_content() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = CalendarApp::new(&cc, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    for (w, h) in [(256.0, 256.0), (899.0, 500.0), (900.0, 499.0)] {
        let mut small_output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        small_output.textures_delta.clear();
        let texts: Vec<String> = small_output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "Window Too Small"));
        assert!(texts.iter().any(|t| t == &format!("{w:.0} × {h:.0}")));
        let corner_brackets = small_output
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape, Shape::Path(p) if p.points.len() == 3))
            .count();
        assert_eq!(corner_brackets, 4);
    }

    let mut min_output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1]),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    min_output.textures_delta.clear();
    let has_small_msg_normal = min_output.shapes.iter().any(
        |s| matches!(&s.shape, Shape::Text(t) if t.galley.text().contains("Window Too Small")),
    );
    assert!(!has_small_msg_normal);

    let mut prev = super::corner_push_pose(0.0);
    let mut max_rebound = 0.0_f32;
    for step in 1..=460 {
        let cur = super::corner_push_pose(step as f64 * 0.005);
        assert!(
            (cur.0 - prev.0).abs() < 1.25,
            "gap jumped from {} to {} at step {step}",
            prev.0,
            cur.0
        );
        assert!(
            (cur.1 - prev.1).abs() < 0.25,
            "squish jumped from {} to {} at step {step}",
            prev.1,
            cur.1
        );
        if (0.90..=1.30).contains(&(step as f64 * 0.005)) {
            max_rebound = max_rebound.max(cur.0);
        }
        prev = cur;
    }
    assert!(max_rebound > 3.0 && max_rebound <= 5.0);

    let green = Color32::from_rgb(30, 122, 75);
    let min_col = super::hot_cold_color(256.0, 256.0, 900.0);
    assert_eq!(min_col, Color32::from_rgb(178, 48, 68));
    let almost_col = super::hot_cold_color(899.0, 256.0, 900.0);
    assert!(
        almost_col.r() > almost_col.g(),
        "below target should remain warm amber, got {almost_col:?}"
    );
    assert_ne!(almost_col, green);
    assert_eq!(super::hot_cold_color(900.0, 256.0, 900.0), green);
    assert_eq!(super::hot_cold_color(1000.0, 256.0, 900.0), green);
}

#[test]
fn month_grid_dividers_are_pixel_aligned_and_uniform() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for i in 0..5 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                title: format!("Task {i} with a longer title to grow row height"),
                notes: String::new(),
                due: Some(today),
                priority: 3,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    let (file, _) = crate::persistence::TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);

    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        for width in [1000.0_f32, 1003.0, 1137.0] {
            let ctx = Context::default();
            ctx.set_pixels_per_point(scale);
            let mut app = CalendarApp::from_context(&ctx, path.clone());
            let until = Instant::now() + Wait::from_secs(5);
            let out = loop {
                let mut out = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 720.0))),
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                out.textures_delta.clear();
                if app.snapshot.is_some() && !app.pending && app.completions.pending.is_empty() {
                    break out;
                }
                assert!(Instant::now() < until, "worker timed out: {:?}", app.error);
                std::thread::sleep(Wait::from_millis(5));
            };

            let paint = app.calendar_paint.as_ref().unwrap();
            let bounds = paint.bounds;
            let expected_px = (MONTH_GAP * scale).round().max(1.0);
            let is_pixel_aligned = |v: f32| (v * scale - (v * scale).round()).abs() < 1e-3;

            for clipped in &out.shapes {
                let Shape::Rect(rect_shape) = &clipped.shape else {
                    continue;
                };
                if rect_shape.fill == LINE
                    && rect_shape.corner_radius == CornerRadius::ZERO
                    && bounds.intersects(rect_shape.rect)
                {
                    let r = rect_shape.rect;
                    assert!(
                        !(r.height() <= 2.5 && r.width() > 10.0)
                            && !(r.width() <= 2.5 && r.height() > 10.0),
                        "unexpected LINE divider {r:?} at scale={scale}, width={width}"
                    );
                }
            }

            let mut surfaces = BTreeMap::new();
            for (date, card) in &app.visible_cards {
                if let Some(el) = paint.elements.get(&ElementId::DaySurface(*date)) {
                    let Shape::Rect(rect_shape) = &el.shapes[0].shape else {
                        panic!("missing day surface rect for {date}");
                    };
                    let r = rect_shape.rect;
                    assert!(
                        is_pixel_aligned(r.min.x)
                            && is_pixel_aligned(r.max.x)
                            && is_pixel_aligned(r.min.y)
                            && is_pixel_aligned(r.max.y),
                        "day surface {date} {r:?} not pixel-aligned at scale={scale}, width={width}"
                    );
                    assert_eq!(
                        *card, r,
                        "visible_cards[{date}] drifted from drawn DaySurface at scale={scale}, width={width}"
                    );
                    surfaces.insert(*date, r);
                }
            }

            let mut h_gaps = 0;
            let mut v_gaps = 0;
            for (&date, &rect) in &surfaces {
                if let Some(next_day) = date.succ_opt()
                    && next_day.month() == date.month()
                    && date.weekday() != chrono::Weekday::Sun
                    && let Some(&right_rect) = surfaces.get(&next_day)
                {
                    v_gaps += 1;
                    let gap_px = ((right_rect.min.x - rect.max.x) * scale).round();
                    assert_eq!(
                        gap_px, expected_px,
                        "vertical gap between {date} and {next_day} is {gap_px}px != {expected_px}px at scale={scale}, width={width}"
                    );
                }
                let next_week = date + Duration::days(7);
                if next_week.month() == date.month()
                    && let Some(&below_rect) = surfaces.get(&next_week)
                {
                    h_gaps += 1;
                    let gap_px = ((below_rect.min.y - rect.max.y) * scale).round();
                    assert_eq!(
                        gap_px, expected_px,
                        "horizontal gap between {date} and {next_week} is {gap_px}px != {expected_px}px at scale={scale}, width={width}"
                    );
                }
            }
            assert!(
                h_gaps > 0,
                "expected horizontal gaps at scale={scale}, width={width}"
            );
            assert!(
                v_gaps > 0,
                "expected vertical gaps at scale={scale}, width={width}"
            );
        }
    }
}

