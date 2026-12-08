use super::{components::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Actions,
    Text,
    Numbers,
    Dates,
    Choices,
    Calendar,
    Tasks,
    Dialogs,
    Feedback,
}

impl Section {
    const ALL: [Self; 9] = [
        Self::Actions,
        Self::Text,
        Self::Numbers,
        Self::Dates,
        Self::Choices,
        Self::Calendar,
        Self::Tasks,
        Self::Dialogs,
        Self::Feedback,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Actions => "Actions & Icons",
            Self::Text => "Text Inputs",
            Self::Numbers => "Number Inputs",
            Self::Dates => "Date Inputs",
            Self::Choices => "Choices & Navigation",
            Self::Calendar => "Calendar Surfaces",
            Self::Tasks => "Task Cards & Lists",
            Self::Dialogs => "Forms & Dialogs",
            Self::Feedback => "Status & Notifications",
        }
    }
}

fn group(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(BASE)
        .corner_radius(PANEL_RADIUS)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(strong_text(title, 18.0).color(INK));
            ui.add_space(10.0);
            content(ui);
        });
    ui.add_space(8.0);
}

fn caption(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).color(MUTED));
}

struct SampleTasks {
    workshop: Id,
    overdue: Id,
    completed: Id,
    undated: Id,
    later: Id,
    series: Id,
}

fn sample_store(today: Date) -> (Store, SampleTasks) {
    let mut store = Store::default();
    let [workshop, _, overdue, completed, undated, later] = [
        (
            "Prepare the workshop",
            Some(today),
            2,
            "Print the handouts and check the room booking before participants arrive.",
        ),
        ("Review the agenda", Some(today), 5, ""),
        (
            "Book a dentist appointment",
            Some(today - Duration::days(2)),
            5,
            "",
        ),
        (
            "Pick up the new glasses",
            Some(today - Duration::days(1)),
            5,
            "",
        ),
        ("Collect ideas for the next workshop", None, 5, ""),
        (
            "Renew the library card",
            Some(today + Duration::days(8)),
            5,
            "",
        ),
    ]
    .map(|(title, date, priority, notes)| {
        store
            .add(&Draft {
                title: title.into(),
                notes: notes.into(),
                due: date,
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                priority,
                rule: None,
                finance: None,
            })
            .unwrap_or(0)
    });
    let _ = store.toggle(completed);
    let series = store
        .add(&Draft {
            title: "Water the plants".into(),
            notes: "Check the soil before watering.".into(),
            due: Some(today),
            due_time: None,
            timezone: None,
            location: None,
            url: None,
            ics_uid: None,
            priority: 5,
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 4,
                ending: Ending::Count(5),
            }),
            finance: None,
        })
        .unwrap_or(0);
    store.ensure(horizon(today)).unwrap();
    (
        store,
        SampleTasks {
            workshop,
            overdue,
            completed,
            undated,
            later,
            series,
        },
    )
}

pub struct Gallery {
    section: Section,
    preview: bool,
    sample: CalendarApp,
    tasks: SampleTasks,
    text: String,
    notes: String,
    fields: Editor,
    schedule: Editor,
    due: DateInput,
    start: DateInput,
    end: DateInput,
    invalid: DateInput,
    screen: usize,
    screen_animation: Option<(usize, f64)>,
    stage: usize,
    stage_animation: Option<(usize, f64)>,
    list_view: ListView,
    future: bool,
}

impl Gallery {
    pub fn new(ctx: &Context) -> Self {
        configure(ctx);
        let today = Local::now().date_naive();
        let (store, tasks) = sample_store(today);
        let snapshot = Arc::new(Snapshot::new(store.clone(), today));
        let mut sample =
            CalendarApp::with_worker(ctx, today, Worker::start_sample(store, today, ctx.clone()));
        sample.snapshot = Some(snapshot);
        sample.refresh(true);
        let mut fields = Editor::new(None, today);
        fields.form.in_days = 3;
        fields.form.interval = 2;
        fields.form.unit = RepeatUnit::Weeks;
        fields.form.choose_date(DateChoice::Today, today);
        let mut schedule = Editor::new(Some(today), today);
        schedule.form.repeat = true;
        schedule.form.unit = RepeatUnit::Weeks;
        schedule.form.weekdays = [true, false, true, false, true, false, false];
        schedule.form.sync_weekdays();
        Self {
            section: Section::Actions,
            preview: false,
            sample,
            tasks,
            text: String::new(),
            notes: "Print the handouts.\nCheck the room booking.".into(),
            fields,
            schedule,
            due: DateInput::new(today),
            start: DateInput::new(today),
            end: DateInput::new(today + Duration::days(14)),
            invalid: DateInput::invalid_example(),
            screen: 0,
            screen_animation: None,
            stage: 1,
            stage_animation: None,
            list_view: ListView::Tasks,
            future: false,
        }
    }

    pub fn show(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        if self.preview {
            Panel::top("gallery_preview_bar").show(root, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled_ui(self.sample.editor.is_none(), |ui| {
                            action(ui, "Back to Gallery", ButtonKind::Secondary)
                        })
                        .inner
                        .clicked()
                    {
                        self.preview = false;
                        ctx.request_repaint();
                    }
                    caption(ui, "Live App · Sample Tasks");
                });
            });
            self.sample.show(root);
            return;
        }
        self.sample.poll();
        self.sample.catch_notification(root);
        let blocked = self.sample.editor.is_some();
        Panel::left("gallery_navigation")
            .exact_size(224.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(RAIL).inner_margin(CONTAINER_PADDING))
            .show(root, |ui| {
                if blocked {
                    ui.visuals_mut().disabled_alpha = 1.0;
                    ui.disable();
                }
                ScrollArea::vertical().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(strong_text("Component Gallery", 18.0).color(INK));
                    ui.add_space(12.0);
                    for section in Section::ALL {
                        let selected = self.section == section;
                        if surface(
                            ui,
                            if selected {
                                SELECTION
                            } else {
                                Color32::TRANSPARENT
                            },
                            |ui| {
                                ui.add_sized(
                                    [ui.available_width(), ACTION_HEIGHT],
                                    selection_button(selected, section.title())
                                        .fill(Color32::TRANSPARENT),
                                )
                            },
                        )
                        .clicked()
                        {
                            self.section = section;
                        }
                    }
                    ui.add_space(16.0);
                    if action(ui, "Open Live App", ButtonKind::Primary).clicked() {
                        self.preview = true;
                        ctx.request_repaint();
                    }
                    if action(ui, "Reset Examples", ButtonKind::Secondary).clicked() {
                        let section = self.section;
                        *self = Self::new(&ctx);
                        self.section = section;
                        Popup::close_all(&ctx);
                    }
                });
            });
        CentralPanel::default()
            .frame(Frame::new().fill(PAPER).inner_margin(CONTAINER_PADDING))
            .show(root, |ui| {
                if blocked {
                    ui.visuals_mut().disabled_alpha = 1.0;
                    ui.disable();
                }
                ui.heading(self.section.title());
                ui.add_space(12.0);
                ScrollArea::vertical()
                    .id_salt(("gallery_section", self.section.title()))
                    .show(ui, |ui| match self.section {
                        Section::Actions => self.actions(ui),
                        Section::Text => self.text(ui),
                        Section::Numbers => self.numbers(ui),
                        Section::Dates => self.dates(ui),
                        Section::Choices => self.choices(ui),
                        Section::Calendar => self.calendar(ui),
                        Section::Tasks => self.tasks(ui),
                        Section::Dialogs => self.dialogs(ui),
                        Section::Feedback => self.feedback(ui),
                    });
            });
        if self
            .sample
            .show_notification_banner(&ctx, ctx.content_rect().bottom(), false)
            .is_some()
        {
            self.preview = true;
        }
        self.sample.show_editor(&ctx);
        focus_feedback(&ctx);
    }

    fn actions(&mut self, ui: &mut Ui) {
        group(ui, "Action Styles", |ui| {
            ui.horizontal_wrapped(|ui| {
                action_with_icon(ui, Icon::Plus, "New Task", ButtonKind::Primary);
                for (label, kind) in [
                    ("Cancel", ButtonKind::Secondary),
                    ("Today", ButtonKind::Quiet),
                    ("Delete…", ButtonKind::Danger),
                ] {
                    action(ui, label, kind);
                }
            });
            ui.add_space(8.0);
            caption(ui, "Disabled");
            ui.add_enabled_ui(false, |ui| {
                ui.horizontal_wrapped(|ui| {
                    action(ui, "Add Task", ButtonKind::Primary);
                    action(ui, "Delete…", ButtonKind::Danger);
                });
            });
        });
        group(ui, "Previous, Today and Next", |ui| {
            for (source, kind) in [
                ("Calendar Toolbar", ButtonKind::Secondary),
                ("Date Picker", ButtonKind::Quiet),
            ] {
                ui.horizontal(|ui| {
                    for (period, help) in [
                        (PeriodAction::Previous, "Previous"),
                        (PeriodAction::Today, "Return to Today"),
                        (PeriodAction::Next, "Next"),
                    ] {
                        period_action(ui, period, kind, help);
                    }
                    caption(ui, source);
                });
            }
        });
        self.icons(ui);
    }

    fn text(&mut self, ui: &mut Ui) {
        group(ui, "Shared Text Field", |ui| {
            ui.columns(2, |cols| {
                text_field(
                    &mut cols[0],
                    "Title",
                    &mut self.text,
                    TextField::SingleLine { hint: "Required" },
                );
                if self.text.trim().is_empty() {
                    cols[0].colored_label(RED, "A title is required to save.");
                }
                text_field(
                    &mut cols[1],
                    "Notes",
                    &mut self.notes,
                    TextField::Multiline { rows: 2 },
                );
            });
        });
    }

    fn numbers(&mut self, ui: &mut Ui) {
        let form = &mut self.fields.form;
        let today = self.sample.today;
        group(ui, "Shared Integer Field", |ui| {
            caption(ui, "Click to type a number or drag to adjust it.");
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                caption(&mut cols[0], "Task Priority");
                priority_field(&mut cols[0], &mut form.priority, false);
                caption(&mut cols[1], "Days from Today");
                date_offset_field(&mut cols[1], &mut form.in_days, false);
                date_caption(
                    &mut cols[1],
                    today + Duration::days(i64::from(form.in_days)),
                    Some(today),
                );
            });
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                caption(&mut cols[0], "Repeat Interval");
                repeat_frequency(&mut cols[0], &mut form.interval, &mut form.unit);
                caption(&mut cols[1], "Occurrence Count");
                cols[1].horizontal(|ui| {
                    occurrence_count_field(ui, &mut form.count, Some(&mut form.after_weeks))
                });
            });
        });
    }

    fn dates(&mut self, ui: &mut Ui) {
        let today = self.sample.today;
        group(ui, "Segmented Dates and Calendar Picker", |ui| {
            ui.columns(2, |cols| {
                caption(&mut cols[0], "Due Date");
                self.due.show(&mut cols[0], "gallery_due", today);
                caption(&mut cols[1], "Starts On");
                self.start.show(&mut cols[1], "gallery_start", today);
            });
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                caption(&mut cols[0], "Ends On");
                self.end.show(&mut cols[0], "gallery_end", today);
                caption(&mut cols[1], "Invalid Date");
                self.invalid.show(&mut cols[1], "gallery_invalid", today);
            });
        });
    }

    fn choices(&mut self, ui: &mut Ui) {
        group(ui, "Dropdown Menus", |ui| {
            ui.columns(2, |cols| {
                self.fields
                    .date_controls(&mut cols[0], self.sample.today, false);
                caption(&mut cols[1], "Repeat Unit");
                choice_menu(
                    &mut cols[1],
                    "unit",
                    &mut self.fields.form.unit,
                    RepeatUnit::OPTIONS,
                    128.0,
                );
                caption(&mut cols[1], "Ends");
                choice_menu(
                    &mut cols[1],
                    "ending",
                    &mut self.fields.form.ending,
                    EndChoice::OPTIONS,
                    128.0,
                );
            });
        });
        group(ui, "View and Stage Navigation", |ui| {
            ui.horizontal_wrapped(|ui| {
                selection(
                    ui,
                    &["Calendar", "List"],
                    &mut self.screen,
                    &mut self.screen_animation,
                    |_, _| motion::MOVEMENT,
                );
                let stages = [Stage::Day, Stage::Month, Stage::Year];
                selection(
                    ui,
                    &["Day", "Month", "Year"],
                    &mut self.stage,
                    &mut self.stage_animation,
                    |from, to| StageZoom::duration_between(stages[from], stages[to]) as f32,
                );
            });
        });
        group(ui, "Filters, Repeat and Scope", |ui| {
            ui.horizontal_wrapped(|ui| {
                let completed = self.list_view == ListView::Completed;
                if components::selectable(ui, completed, "Completed").clicked() {
                    self.list_view = if completed {
                        ListView::Tasks
                    } else {
                        ListView::Completed
                    };
                }
            });
            self.schedule.repeat_controls(ui, self.sample.today);
            occurrence_scope(ui, &mut self.future);
            ui.add_space(8.0);
            caption(ui, "Repeat Weekdays");
            self.schedule.form.weekly_controls(ui);
        });
    }

    fn calendar(&mut self, ui: &mut Ui) {
        let today = self.sample.today;
        group(ui, "Date Markers", |ui| {
            ui.columns(3, |cols| {
                for ((label, marker), ui) in [
                    ("Year", DateMarker::YEAR),
                    ("Month", DateMarker::MONTH),
                    ("Day", DateMarker::DAY),
                ]
                .into_iter()
                .zip(cols)
                {
                    caption(ui, label);
                    ui.horizontal(|ui| {
                        for is_today in [false, true] {
                            let (rect, _) = ui.allocate_exact_size(marker.size, Sense::hover());
                            marker.paint(
                                ui,
                                if is_today {
                                    today
                                } else {
                                    today - Duration::days(1)
                                },
                                rect,
                                is_today,
                                false,
                            );
                        }
                    });
                }
            });
        });
        group(ui, "Weekday Row and Day Surfaces", |ui| {
            let (header, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            for i in 0..7 {
                ui.painter().add(month_weekday(ui, header, i));
            }
            ui.columns(2, |cols| {
                for (index, ui) in cols.iter_mut().enumerate() {
                    caption(
                        ui,
                        if index == 0 {
                            "Month Cell"
                        } else {
                            "Selected Day Panel"
                        },
                    );
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
                    ui.painter().add(day_surface(
                        rect,
                        BASE,
                        if index == 0 { Stage::Month } else { Stage::Day },
                    ));
                    let (marker, inset) = if index == 0 {
                        (DateMarker::MONTH, DAY_PADDING)
                    } else {
                        (DateMarker::DAY, 16.0)
                    };
                    marker.paint(
                        ui,
                        today,
                        Rect::from_min_size(rect.min + Vec2::splat(inset), marker.size),
                        true,
                        false,
                    );
                }
            });
        });
        group(ui, "Year Month Card and Unfinished Counts", |ui| {
            let date = month(today);
            let (rect, _) =
                ui.allocate_exact_size(vec2(290.0, year_month_height(date)), Sense::hover());
            let mut actions = Vec::new();
            if let Some(snapshot) = self.sample.snapshot.as_ref() {
                mini_month(
                    ui,
                    &|date| {
                        snapshot
                            .index
                            .counts
                            .get(&date)
                            .copied()
                            .unwrap_or_default()
                    },
                    &|date| {
                        snapshot
                            .index
                            .event_colors_on(&snapshot.store, date)
                            .into_iter()
                            .map(theme::event_color)
                            .collect()
                    },
                    date,
                    today,
                    None,
                    rect,
                    &mut actions,
                );
            }
            if let Some(event) = actions.pop() {
                self.open_preview(false);
                self.sample.act(event);
            }
            if action(ui, "Open Calendar Views", ButtonKind::Secondary).clicked() {
                self.open_preview(false);
            }
        });
    }

    fn tasks(&mut self, ui: &mut Ui) {
        group(ui, "Task-Card Variants", |ui| {
            caption(
                ui,
                "Click a task card to complete or reopen it. Press F2 on a focused card to edit.",
            );
            let Some(snapshot) = self.sample.snapshot.clone() else {
                return;
            };
            let mut events = Vec::new();
            ui.columns(2, |cols| {
                caption(&mut cols[0], "Month · Narrow Column");
                cols[0].allocate_ui(vec2(80.0, 0.0), |ui| {
                    ui.set_width(80.0);
                    if let Some(task) = snapshot.store.tasks.get(&self.tasks.workshop) {
                        draw_card(
                            ui,
                            task,
                            self.sample.today,
                            TaskView::Month,
                            false,
                            false,
                            self.sample.completions.state(task.id),
                            &mut events,
                        );
                    }
                });
                self.card(
                    &mut cols[1],
                    &snapshot,
                    self.tasks.workshop,
                    "Day · High Priority and Notes",
                    TaskView::Day,
                    false,
                    true,
                    &mut events,
                );
            });
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                self.card(
                    &mut cols[0],
                    &snapshot,
                    self.tasks.workshop,
                    "List · Direct Notes",
                    TaskView::List,
                    false,
                    true,
                    &mut events,
                );
                self.card(
                    &mut cols[1],
                    &snapshot,
                    self.tasks.overdue,
                    "Sidebar · Overdue",
                    TaskView::Sidebar,
                    true,
                    false,
                    &mut events,
                );
            });
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                self.card(
                    &mut cols[0],
                    &snapshot,
                    self.tasks.undated,
                    "Sidebar · Undated",
                    TaskView::Sidebar,
                    true,
                    false,
                    &mut events,
                );
                self.card(
                    &mut cols[1],
                    &snapshot,
                    self.tasks.completed,
                    "List · Completed",
                    TaskView::List,
                    false,
                    true,
                    &mut events,
                );
            });
            for event in events {
                self.sample.act(event);
            }
        });
        group(ui, "Priority and Overdue Colors", |ui| {
            caption(
                ui,
                "Continuous OKLCH pastel gradient from blossom peach through buttercream, sage mint, and powder sky toward wisteria mist; overdue cards shift to rose blush.",
            );
            let samples = [
                ("Priority 1 (Peach)", 1, self.sample.today),
                ("Priority 2 (Buttercream)", 2, self.sample.today),
                ("Priority 3 (Sage Mint)", 3, self.sample.today),
                ("Priority 4 (Seafoam)", 4, self.sample.today),
                ("Priority 5 (Default Sky)", 5, self.sample.today),
                ("Priority 12 (Periwinkle)", 12, self.sample.today),
                (
                    "Overdue Priority 1",
                    1,
                    self.sample.today - Duration::days(1),
                ),
                (
                    "Overdue Priority 5",
                    5,
                    self.sample.today - Duration::days(1),
                ),
            ];
            for pair in samples.chunks(2) {
                ui.columns(2, |cols| {
                    for ((label, priority, due), col) in pair.iter().zip(cols) {
                        caption(col, label);
                        let task = Task {
                            id: 10_000
                                + u64::from(*priority)
                                + if *due < self.sample.today { 100 } else { 0 },
                            title: (*label).into(),
                            notes: String::new(),
                            due: Some(*due),
                            due_time: None,
                            timezone: None,
                            location: None,
                            url: None,
                            ics_uid: None,
                            priority: *priority,
                            done: false,
                            occurrence: None,
                            finance: None,
                        };
                        draw_card(
                            col,
                            &task,
                            self.sample.today,
                            TaskView::Sidebar,
                            true,
                            false,
                            TaskCompletion::Saved,
                            &mut Vec::new(),
                        );
                    }
                });
                ui.add_space(8.0);
            }
        });
        group(ui, "Completion Feedback", |ui| {
            ui.columns(2, |cols| {
                for ((label, state), ui) in [
                    ("Saving Completion", TaskCompletion::Pending),
                    ("Completion Failed", TaskCompletion::Failed),
                ]
                .into_iter()
                .zip(cols)
                {
                    caption(ui, label);
                    let task = Task {
                        id: 0,
                        title: "Review the agenda".into(),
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
                    draw_card(
                        ui,
                        &task,
                        self.sample.today,
                        TaskView::Sidebar,
                        false,
                        false,
                        state,
                        &mut Vec::new(),
                    );
                }
            });
        });
        group(ui, "Task Lists and Sidebar Groups", |ui| {
            ui.horizontal_wrapped(|ui| {
                if action(ui, "Open List and History", ButtonKind::Secondary).clicked() {
                    self.open_preview(true);
                }
                if action(ui, "Open Calendar Sidebar", ButtonKind::Secondary).clicked() {
                    self.open_preview(false);
                }
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn card(
        &self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        id: Id,
        label: &str,
        view: TaskView,
        date: bool,
        notes: bool,
        events: &mut Vec<Action>,
    ) {
        caption(ui, label);
        if let Some(task) = snapshot.store.tasks.get(&id) {
            draw_card(
                ui,
                task,
                self.sample.today,
                view,
                date,
                notes,
                self.sample.completions.state(id),
                events,
            );
        }
    }

    fn dialogs(&mut self, ui: &mut Ui) {
        group(ui, "Task Editors", |ui| {
            ui.horizontal_wrapped(|ui| {
                if action(ui, "New Task", ButtonKind::Primary).clicked() {
                    self.sample.editor = Some(Editor::new(None, self.sample.today));
                }
                if action(ui, "Edit Task", ButtonKind::Secondary).clicked() {
                    self.edit_sample(Some(self.tasks.workshop), |_| {});
                }
                if action(ui, "Edit Recurring Task", ButtonKind::Secondary).clicked() {
                    self.edit_sample(self.recurring_task(), |_| {});
                }
                if action(ui, "Repeat Schedule", ButtonKind::Secondary).clicked() {
                    self.edit_sample(self.recurring_task(), |editor| {
                        editor.future = true;
                        if let Some(rule) = &editor.series_rule {
                            editor.form.set_rule(rule);
                        }
                        editor.repeat_panel_open = true;
                    });
                }
            });
        });
        group(ui, "Recurring Delete Confirmation", |ui| {
            if action(ui, "Delete Recurring Task…", ButtonKind::Danger).clicked() {
                self.edit_sample(self.recurring_task(), |editor| editor.delete = true);
            }
        });
    }

    fn feedback(&mut self, ui: &mut Ui) {
        group(ui, "Notification Banners", |ui| {
            caption(
                ui,
                "Open a banner to try its action, timeout, or drag-to-dismiss behavior.",
            );
            ui.horizontal_wrapped(|ui| {
                if action(ui, "Discarded Draft · Undo", ButtonKind::Secondary).clicked() {
                    let mut editor = Editor::new(None, self.sample.today);
                    editor.form.title = "Finish the workshop handouts".into();
                    self.sample.dismiss_editor(ui.ctx(), editor);
                }
                let ready = !self.sample.pending
                    && self
                        .sample
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.store.tasks.contains_key(&self.tasks.workshop));
                ui.add_enabled_ui(ready, |ui| {
                    if action(ui, "Deleted Task · Undo", ButtonKind::Secondary).clicked() {
                        self.sample_task_action(|task| Command::Remove(task.id, false));
                    }
                    if action(ui, "Moved Task · Undo", ButtonKind::Secondary).clicked() {
                        let today = self.sample.today;
                        self.sample_task_action(|task| {
                            let mut draft = Draft::from(task);
                            draft.due = Some(draft.due.unwrap_or(today) + Duration::days(1));
                            Command::Edit(task.id, draft, false)
                        });
                    }
                });
                if action(ui, "Added Task · Show Task", ButtonKind::Secondary).clicked()
                    && let Some(task) = self
                        .sample
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.store.tasks.get(&self.tasks.later))
                {
                    self.sample.task_notice(
                        format!("Added “{}”", notice_title(&task.title)),
                        TaskNoticeAction::ShowTask(task.id),
                        Some(SHOW_TASK_LIFETIME),
                    );
                }
                if action(ui, "Save Failed · Recover Draft", ButtonKind::Secondary).clicked() {
                    let mut editor = Editor::new(None, self.sample.today);
                    editor.form.title = "Finish the workshop handouts".into();
                    self.sample.recoverable_drafts.push(editor);
                    self.sample.error_notice(
                        "Couldn’t Save “Finish the workshop handouts”".into(),
                        TaskNoticeAction::RecoverDraft(self.sample.recoverable_drafts.len() - 1),
                    );
                }
            });
        });
        group(ui, "Persistent Error Notifications", |ui| {
            ui.horizontal_wrapped(|ui| {
                if action(ui, "Calendar Failed · Retry", ButtonKind::Secondary).clicked() {
                    self.sample.error_notice(
                        "Could not save tasks. Permission denied.".into(),
                        TaskNoticeAction::RetryCalendar,
                    );
                }
                if action(ui, "Completion Failed", ButtonKind::Secondary).clicked() {
                    self.sample.error_notice(
                        "Could Not Save Task Completion. Permission denied.".into(),
                        TaskNoticeAction::CompletionError,
                    );
                }
                if action(ui, "Durability Warning", ButtonKind::Secondary).clicked() {
                    self.sample.error_notice(
                        "Saved, but could not confirm that the directory was synced.".into(),
                        TaskNoticeAction::SaveWarning,
                    );
                }
            });
        });
    }

    fn icons(&self, ui: &mut Ui) {
        group(
            ui,
            "Vector Icon Inventory (Style A · Soft Rounded-Stroke)",
            |ui| {
                caption(
                    ui,
                    "Every icon uses typography-matched stroke weights: Caption (1.2 px), Regular (1.4 px), Semibold (1.8 px).",
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    for icon in Icon::ALL {
                        let (weight, color) = match icon {
                            Icon::Repeat => (IconWeight::Caption, MUTED),
                            Icon::ChevronLeft | Icon::ChevronRight => (IconWeight::Semibold, INK),
                            Icon::Plus => (IconWeight::Semibold, ACCENT),
                            Icon::OverdueAlert => (IconWeight::Semibold, RED),
                            Icon::Minus => (IconWeight::Regular, RED),
                            _ => (IconWeight::Regular, INK),
                        };
                        Frame::new()
                            .fill(PAPER)
                            .stroke(Stroke::new(1.0, LINE))
                            .corner_radius(CornerRadius::same(CONTROL_RADIUS))
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_width(126.0);
                                ui.vertical_centered(|ui| {
                                    let (rect_2x, _) =
                                        ui.allocate_exact_size(vec2(36.0, 28.0), Sense::hover());
                                    icons::paint_scaled(
                                        ui.painter(),
                                        icon,
                                        rect_2x.center(),
                                        2.0,
                                        weight,
                                        color,
                                    );
                                    ui.add_space(4.0);
                                    let (rect_1x, _) =
                                        ui.allocate_exact_size(vec2(24.0, 18.0), Sense::hover());
                                    icons::paint(
                                        ui.painter(),
                                        icon,
                                        rect_1x.center(),
                                        weight,
                                        color,
                                    );
                                    ui.add_space(4.0);
                                    ui.label(strong_text(icon.name(), 12.0).color(INK));
                                });
                            });
                    }
                });
            },
        );
    }

    fn sample_task_action(&mut self, command: impl FnOnce(&Task) -> Command) {
        if let Some(task) = self
            .sample
            .snapshot
            .as_ref()
            .and_then(|s| s.store.tasks.get(&self.tasks.workshop))
        {
            self.sample.send(command(task));
        }
    }

    fn open_preview(&mut self, list: bool) {
        let time = self.sample.context.input(|input| input.time);
        self.sample.switch_screen(list, time);
        self.preview = true;
        self.sample.context.request_repaint();
    }

    fn recurring_task(&self) -> Option<Id> {
        self.sample
            .snapshot
            .as_ref()?
            .store
            .tasks
            .values()
            .find_map(|task| {
                task.occurrence
                    .as_ref()
                    .is_some_and(|o| o.series == self.tasks.series)
                    .then_some(task.id)
            })
    }

    fn edit_sample(&mut self, id: Option<Id>, configure: impl FnOnce(&mut Editor)) {
        if let Some(snapshot) = &self.sample.snapshot
            && let Some(id) = id
            && snapshot.store.tasks.contains_key(&id)
        {
            let mut editor = Editor::edit(id, &snapshot.store, self.sample.today);
            configure(&mut editor);
            self.sample.editor = Some(editor);
        }
    }
}

fn selection(
    ui: &mut Ui,
    labels: &[&str],
    selected: &mut usize,
    animation: &mut Option<(usize, f64)>,
    duration: impl Fn(usize, usize) -> f32,
) {
    let now = ui.input(|input| input.time);
    let (from, progress) = animation.map_or((*selected, 1.0), |(from, start)| {
        (
            from,
            motion::progress(ui.ctx(), start, duration(from, *selected)),
        )
    });
    if progress >= 1.0 {
        *animation = None;
    }
    ui.horizontal(|ui| {
        for (index, response) in animated_selection(ui, labels, from, *selected, progress)
            .into_iter()
            .enumerate()
        {
            if response.clicked() && *selected != index {
                *animation = Some((*selected, now));
                *selected = index;
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    ui: &mut Ui,
    task: &Task,
    today: Date,
    view: TaskView,
    date: bool,
    notes: bool,
    completion: TaskCompletion,
    events: &mut Vec<Action>,
) {
    let width = ui.available_width();
    let height = task_height(ui, task, width, today, date, notes, view);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    draw_task(ui, task, rect, today, date, notes, view, completion, events);
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_rect(shape: &Shape, label: &str) -> Option<Rect> {
        match shape {
            Shape::Text(text) if text.galley.text() == label => {
                Some(Rect::from_min_size(text.pos, text.galley.size()))
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, label)),
            _ => None,
        }
    }

    fn render(gallery: &mut Gallery, ctx: &Context, events: Vec<Event>) -> FullOutput {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                events,
                ..Default::default()
            },
            |ui| gallery.show(ui),
        );
        output.textures_delta.clear();
        output
    }

    fn visible_label(output: &FullOutput, label: &str) -> Rect {
        output
            .shapes
            .iter()
            .find_map(|clipped| {
                text_rect(&clipped.shape, label)
                    .filter(|rect| clipped.clip_rect.expand(1.0).contains_rect(*rect))
            })
            .unwrap_or_else(|| panic!("{label} is missing or clipped"))
    }

    fn click_label(gallery: &mut Gallery, ctx: &Context, label: &str) -> FullOutput {
        let pos = visible_label(&render(gallery, ctx, vec![]), label).center();
        for pressed in [true, false] {
            render(
                gallery,
                ctx,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        render(gallery, ctx, vec![])
    }

    #[test]
    fn every_gallery_section_renders_at_the_minimum_window_size() {
        let ctx = Context::default();
        let mut gallery = Gallery::new(&ctx);
        for (section, specimen) in [
            (Section::Actions, "Action Styles"),
            (Section::Text, "A title is required to save."),
            (Section::Numbers, "Occurrence Count"),
            (Section::Dates, "Invalid Date"),
            (Section::Choices, "View and Stage Navigation"),
            (Section::Calendar, "Weekday Row and Day Surfaces"),
            (Section::Tasks, "List · Direct Notes"),
            (Section::Dialogs, "Delete Recurring Task…"),
            (Section::Feedback, "Notification Banners"),
        ] {
            gallery.section = section;
            render(&mut gallery, &ctx, vec![]);
            visible_label(&render(&mut gallery, &ctx, vec![]), specimen);
        }
        gallery.section = Section::Numbers;
        let output = render(&mut gallery, &ctx, vec![]);
        visible_label(&output, "Reset Examples");
        for (left, right) in [
            ("Task Priority", "Days from Today"),
            ("Repeat Interval", "Occurrence Count"),
        ] {
            let left = visible_label(&output, left);
            let right = visible_label(&output, right);
            assert!((left.top() - right.top()).abs() < 1.0);
            assert!(left.right() < right.left());
        }
    }

    #[test]
    fn recurrence_examples_open_the_live_editor_and_confirmation() {
        let ctx = Context::default();
        let mut gallery = Gallery::new(&ctx);
        gallery.section = Section::Dialogs;
        render(&mut gallery, &ctx, vec![]);
        click_label(&mut gallery, &ctx, "Repeat Schedule");
        let output = render(&mut gallery, &ctx, vec![Event::PointerGone]);
        visible_label(&output, "Edit Task");
        visible_label(&output, "Upcoming");
        visible_label(&output, "Turn Off");
        visible_label(&output, "Done");
        gallery.sample.editor = None;
        Popup::close_all(&ctx);
        render(&mut gallery, &ctx, vec![]);
        click_label(&mut gallery, &ctx, "Delete Recurring Task…");
        let output = render(&mut gallery, &ctx, vec![Event::PointerGone]);
        visible_label(&output, "Only This Occurrence");
        visible_label(&output, "This and Future Occurrences");
        visible_label(&output, "Delete");
        click_label(&mut gallery, &ctx, "This and Future Occurrences");
        assert!(gallery.sample.editor.as_ref().unwrap().delete_future);
        assert!(!gallery.sample.pending);
        click_label(&mut gallery, &ctx, "Cancel");
        assert!(!gallery.sample.editor.as_ref().unwrap().delete);
        assert!(!gallery.sample.editor.as_ref().unwrap().future);
    }

    #[test]
    fn live_preview_uses_an_editable_sample_store_and_returns_to_the_same_section() {
        let ctx = Context::default();
        let mut gallery = Gallery::new(&ctx);
        gallery.section = Section::Tasks;
        render(&mut gallery, &ctx, vec![]);
        click_label(&mut gallery, &ctx, "Open Live App");
        assert!(gallery.preview);
        click_label(&mut gallery, &ctx, "Today");
        let output = render(&mut gallery, &ctx, vec![]);
        visible_label(&output, "Calendar");
        visible_label(&output, "List");
        gallery.sample.act(Action::Toggle(gallery.tasks.workshop));
        let reply = gallery
            .sample
            .worker
            .receive
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        assert!(reply.snapshot.unwrap().store.tasks[&gallery.tasks.workshop].done);
        click_label(&mut gallery, &ctx, "Back to Gallery");
        assert!(!gallery.preview);
        assert_eq!(gallery.section, Section::Tasks);
    }

    #[test]
    fn show_task_banner_opens_the_sample_task_in_context() {
        let ctx = Context::default();
        let mut gallery = Gallery::new(&ctx);
        gallery.section = Section::Feedback;
        render(&mut gallery, &ctx, vec![]);
        click_label(&mut gallery, &ctx, "Added Task · Show Task");
        let due = gallery.sample.snapshot.as_ref().unwrap().store.tasks[&gallery.tasks.later].due;
        for _ in 0..12 {
            render(&mut gallery, &ctx, vec![]);
        }
        click_label(&mut gallery, &ctx, "Show Task");
        assert!(gallery.preview);
        assert_eq!(Some(gallery.sample.selected), due);
        assert!(gallery.sample.stage == Stage::Day);
    }
    #[test]
    fn proposed_action_supports_pointer_and_keyboard_without_resizing() {
        let ctx = Context::default();
        configure(&ctx);
        let render = |events: Vec<Event>, focus: bool| {
            let mut result = (Rect::NOTHING, false);
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = action(ui, "Save sample", ButtonKind::Primary);
                    if focus {
                        response.request_focus();
                    }
                    result = (response.rect, response.clicked());
                },
            );
            output.textures_delta.clear();
            result
        };
        let (bounds, _) = render(vec![], false);
        let pos = bounds.center();
        render(vec![Event::PointerMoved(pos)], false);
        let (hover, _) = render(vec![Event::PointerMoved(pos)], false);
        assert_eq!(bounds, hover);
        let (pressed, _) = render(
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            false,
        );
        assert_eq!(bounds, pressed);
        let (_, clicked) = render(
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            false,
        );
        assert!(clicked);
        render(vec![Event::PointerGone], true);
        let (_, activated) = render(
            vec![Event::Key {
                key: Key::Enter,
                physical_key: Some(Key::Enter),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            false,
        );
        assert!(activated);
    }
    #[test]
    fn keyboard_outline_matches_the_full_hitbox_without_changing_layout() {
        let ctx = Context::default();
        configure(&ctx);
        let render = |focus: bool| {
            let mut bounds = Rect::NOTHING;
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                let response = action(ui, "Save sample", ButtonKind::Primary);
                bounds = response.rect;
                if focus {
                    response.request_focus();
                    paint_focus(ui.ctx());
                }
            });
            let rings: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect) if rect.stroke.color == FOCUS && rect.stroke.width > 0.0 => {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect();
            output.textures_delta.clear();
            (bounds, rings)
        };
        let (idle, idle_rings) = render(false);
        assert!(idle_rings.is_empty());
        let (focused, focused_rings) = render(true);
        assert_eq!(idle, focused);
        assert_eq!(focused_rings, vec![focused]);
    }
    #[test]
    fn dropdown_gap_rows_selection_and_keyboard_dismissal() {
        let ctx = Context::default();
        configure(&ctx);
        let mut selected = 1;
        let mut render = |events: Vec<Event>| {
            let mut button = None;
            let mut rows = Vec::new();
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 650.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = menu(
                        ui,
                        "test_menu",
                        &mut selected,
                        &["No Date", "Today", "On a Date", "Days from Today…"],
                    );
                    button = Some(response.response);
                    rows = response
                        .inner
                        .unwrap_or_default()
                        .iter()
                        .map(|row| row.rect)
                        .collect();
                },
            );
            fn popup_surface(shape: &Shape, rows: &[Rect]) -> Option<Rect> {
                match shape {
                    Shape::Rect(rect)
                        if rect.fill == PAPER
                            && !rows.is_empty()
                            && rows.iter().all(|row| rect.rect.contains_rect(*row)) =>
                    {
                        Some(rect.rect)
                    }
                    Shape::Vec(shapes) => {
                        shapes.iter().find_map(|shape| popup_surface(shape, rows))
                    }
                    _ => None,
                }
            }
            let surface = output
                .shapes
                .iter()
                .find_map(|clipped| popup_surface(&clipped.shape, &rows));
            output.textures_delta.clear();
            (button.unwrap(), rows, surface, selected)
        };
        let (button, _, _, _) = render(vec![]);
        let click = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let pos = button.rect.center();
        render(vec![Event::PointerMoved(pos)]);
        render(vec![click(pos, true)]);
        render(vec![click(pos, false)]);
        for _ in 0..20 {
            render(vec![]);
        }
        let (button, baseline, surface, _) = render(vec![]);
        assert_eq!(baseline.len(), 4);
        let surface = surface.expect("Mantle popup surface should surround all rows");
        assert!((surface.top() - button.rect.bottom() - 6.0).abs() < 0.1);
        assert!((surface.width() - button.rect.width()).abs() < 0.1);
        assert!(baseline.iter().all(|row| row.height() >= 32.0));
        let pos = baseline[3].center();
        let (_, hovered, _, _) = render(vec![Event::PointerMoved(pos)]);
        assert_eq!(hovered, baseline);
        render(vec![click(pos, true)]);
        let (_, _, _, selection) = render(vec![click(pos, false)]);
        assert_eq!(selection, 3);
        let (button, closed, _, _) = render(vec![]);
        assert!(closed.is_empty());
        ctx.memory_mut(|memory| memory.request_focus(button.id));
        let key = |key| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        render(vec![key(Key::ArrowDown)]);
        let (_, reopened, _, _) = render(vec![]);
        assert_eq!(reopened.len(), 4);
        render(vec![key(Key::ArrowUp)]);
        let (_, _, _, selection) = render(vec![key(Key::Enter)]);
        assert_eq!(selection, 2);
        let (button, closed, _, _) = render(vec![]);
        assert!(closed.is_empty());
        ctx.memory_mut(|memory| memory.request_focus(button.id));
        render(vec![key(Key::ArrowDown)]);
        let (_, reopened, _, _) = render(vec![]);
        assert_eq!(reopened.len(), 4);
        render(vec![key(Key::Escape)]);
        let (_, dismissed, _, _) = render(vec![]);
        assert!(dismissed.is_empty());
    }
    #[test]
    fn neutral_controls_render_the_same_palette_hover_and_pressed_colors() {
        for target in 0..5 {
            let ctx = Context::default();
            configure(&ctx);
            let render = |events| {
                let mut bounds = Vec::new();
                let mut output = ctx.run_ui(
                    RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        bounds.push(
                            ui.scope(|ui| {
                                eframe::egui::containers::menu::menu_style(ui.style_mut());
                                ui.add(Button::selectable(false, "Dropdown row")).rect
                            })
                            .inner,
                        );
                        bounds.push(
                            surface(ui, Color32::TRANSPARENT, |ui| {
                                ui.add(Button::new("Calendar cell").fill(Color32::TRANSPARENT))
                            })
                            .rect,
                        );
                        bounds.push(
                            surface(ui, TASK_FILL, |ui| {
                                ui.add(Button::new("Task card").fill(Color32::TRANSPARENT))
                            })
                            .rect,
                        );
                        bounds.push(action(ui, "Secondary", ButtonKind::Secondary).rect);
                        bounds.push(action(ui, "Quiet", ButtonKind::Quiet).rect);
                    },
                );
                let fills: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        Shape::Rect(rect) => Some((rect.rect, rect.fill)),
                        _ => None,
                    })
                    .collect();
                output.textures_delta.clear();
                (bounds, fills)
            };
            let (bounds, _) = render(vec![]);
            let pos = bounds[target].center();
            render(vec![Event::PointerMoved(pos)]);
            for _ in 0..10 {
                render(vec![]);
            }
            let (hover_bounds, fills) = render(vec![Event::PointerMoved(pos)]);
            assert!(
                fills.contains(&(hover_bounds[target], HOVER)),
                "control {target} did not use palette hover"
            );
            render(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }]);
            for _ in 0..10 {
                render(vec![]);
            }
            let (pressed_bounds, fills) = render(vec![]);
            assert!(
                fills.contains(&(pressed_bounds[target], PRESSED)),
                "control {target} did not use palette pressed"
            );
        }
    }
}
