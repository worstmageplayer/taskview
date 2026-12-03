use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditorKind {
    Task,
    Event,
    Transaction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DateChoice {
    None,
    Today,
    Tomorrow,
    Date,
    Offset,
}

impl DateChoice {
    pub(super) const ALL: [Self; 5] = [
        Self::None,
        Self::Today,
        Self::Tomorrow,
        Self::Date,
        Self::Offset,
    ];

    pub(super) const DATED_ONLY: [Self; 4] =
        [Self::Today, Self::Tomorrow, Self::Date, Self::Offset];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::None => "No Date",
            Self::Today => "Today",
            Self::Tomorrow => "Tomorrow",
            Self::Date => "On a Date",
            Self::Offset => "Days from Today…",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RepeatUnit {
    Days,
    Weeks,
    Months,
    Years,
}

impl RepeatUnit {
    pub(super) const OPTIONS: [(&'static str, Self); 4] = [
        ("Days", Self::Days),
        ("Weeks", Self::Weeks),
        ("Months", Self::Months),
        ("Years", Self::Years),
    ];

    fn summary(self, interval: u32) -> String {
        let unit = match self {
            Self::Days => "Day",
            Self::Weeks => "Week",
            Self::Months => "Month",
            Self::Years => "Year",
        };
        if interval == 1 {
            format!("Every {unit}")
        } else {
            format!("Every {interval} {unit}s")
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EndChoice {
    Never,
    Count,
    Date,
}

impl EndChoice {
    pub(super) const OPTIONS: [(&'static str, Self); 3] = [
        ("Never", Self::Never),
        ("After", Self::Count),
        ("On a Date", Self::Date),
    ];
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Form {
    pub(super) kind: EditorKind,
    pub(super) date_choice: DateChoice,
    pub(super) in_days: u32,
    pub(super) title: String,
    pub(super) notes: String,
    pub(super) due: String,
    pub(super) start_time: String,
    pub(super) end_time: String,
    pub(super) timezone: String,
    pub(super) location: String,
    pub(super) url: String,
    pub(super) ics_uid: Option<String>,
    pub(super) multi_day: bool,
    pub(super) event_end: String,
    pub(super) event_color: EventColor,
    pub(super) priority: u32,
    pub(super) repeat: bool,
    pub(super) custom_rrule: Option<(String, Vec<Date>)>,
    pub(super) unit: RepeatUnit,
    pub(super) interval: u32,
    pub(super) weekdays: [bool; 7],
    pub(super) ending: EndChoice,
    pub(super) count: u32,
    pub(super) after_weeks: bool,
    pub(super) until: String,
    pub(super) finance_kind: FlowKind,
    pub(super) finance_amount: String,
    pub(super) finance_category: String,
}

impl Form {
    pub(super) fn new(due: Option<Date>, today: Date) -> Self {
        Self {
            kind: EditorKind::Task,
            date_choice: if due.is_some() {
                DateChoice::Date
            } else {
                DateChoice::None
            },
            in_days: 1,
            title: String::new(),
            notes: String::new(),
            due: due.map(|d| d.to_string()).unwrap_or_default(),
            start_time: String::new(),
            end_time: String::new(),
            timezone: String::new(),
            location: String::new(),
            url: String::new(),
            ics_uid: None,
            multi_day: false,
            event_end: due.unwrap_or(today).to_string(),
            event_color: EventColor::default(),
            priority: 5,
            repeat: false,
            custom_rrule: None,
            unit: RepeatUnit::Days,
            interval: 1,
            weekdays: std::array::from_fn(|n| {
                n == due.unwrap_or(today).weekday().num_days_from_monday() as usize
            }),
            ending: EndChoice::Never,
            count: 5,
            after_weeks: false,
            until: today.to_string(),
            finance_kind: FlowKind::Expense,
            finance_amount: String::new(),
            finance_category: String::new(),
        }
    }

    pub(super) fn locked_weekday(&self) -> Option<usize> {
        self.due_date()
            .ok()
            .flatten()
            .map(|date| date.weekday().num_days_from_monday() as usize)
    }

    pub(super) fn sync_weekdays(&mut self) {
        let Some(anchor) = self.locked_weekday() else {
            return;
        };
        let selected_count = self.weekdays.iter().filter(|&&selected| selected).count();
        if !self.repeat || selected_count <= 1 {
            self.weekdays = std::array::from_fn(|n| n == anchor);
        } else {
            self.weekdays[anchor] = true;
        }
    }

    pub(super) fn schedule_summary(&self) -> String {
        let mut label = self.unit.summary(self.interval);
        if self.unit == RepeatUnit::Weeks {
            let days = WEEKDAYS
                .into_iter()
                .zip(self.weekdays)
                .filter_map(|(day, included)| included.then_some(day))
                .collect::<Vec<_>>()
                .join(", ");
            if self.interval == 1 {
                label = days;
            } else {
                label.push_str(&format!(" · {days}"));
            }
        }
        match self.ending {
            EndChoice::Never => {}
            EndChoice::Count => {
                if self.unit == RepeatUnit::Weeks && self.after_weeks {
                    label.push_str(&format!(
                        " · {} {}",
                        self.count,
                        if self.count == 1 { "week" } else { "weeks" }
                    ));
                } else {
                    label.push_str(&format!(
                        " · {} {}",
                        self.count,
                        if self.count == 1 {
                            "occurrence"
                        } else {
                            "occurrences"
                        }
                    ));
                }
            }
            EndChoice::Date => {
                if let Ok(date) = parse_date(&self.until) {
                    label.push_str(&format!(" · until {}", date.format("%-d %b %Y")));
                }
            }
        }
        label
    }

    pub(super) fn schedule_controls(
        &mut self,
        ui: &mut Ui,
        until_input: &mut components::DateInput,
        today: Date,
    ) -> Vec<Date> {
        let previous_unit = self.unit;
        components::repeat_frequency(ui, &mut self.interval, &mut self.unit);
        if self.unit == RepeatUnit::Weeks && previous_unit != RepeatUnit::Weeks {
            self.sync_weekdays();
        }
        if self.unit == RepeatUnit::Weeks {
            self.weekly_controls(ui);
        }
        ui.horizontal_wrapped(|ui| {
            components::repeat_row_label(ui, "Ends");
            components::choice_menu(ui, "ending", &mut self.ending, EndChoice::OPTIONS, 128.0);
            if self.ending == EndChoice::Count {
                components::occurrence_count_field(
                    ui,
                    &mut self.count,
                    (self.unit == RepeatUnit::Weeks).then_some(&mut self.after_weeks),
                );
            }
        });
        if self.ending == EndChoice::Date {
            if until_input.storage_text() != self.until {
                *until_input = components::DateInput::from_text(&self.until, today);
            }
            until_input.show(ui, "recurrence_end", today);
            self.until = until_input.storage_text();
        }
        match self.repeat_preview() {
            Ok((rule, start)) => {
                if matches!(rule.frequency, Frequency::Months) && start.day() > 28 {
                    ui.label(
                        RichText::new("Short months use their last day.")
                            .size(12.0)
                            .color(MUTED),
                    );
                } else if matches!(rule.frequency, Frequency::Years)
                    && start.month() == 2
                    && start.day() == 29
                {
                    ui.label(
                        RichText::new("Non-leap years use 28 Feb.")
                            .size(12.0)
                            .color(MUTED),
                    );
                }
                rule.preview(start)
            }
            Err(error) => {
                components::balanced_label(ui, RichText::new(error).color(RED));
                Vec::new()
            }
        }
    }

    pub(super) fn weekly_controls(&mut self, ui: &mut Ui) {
        let locked = self.locked_weekday();
        if let Some(anchor) = locked {
            self.weekdays[anchor] = true;
        }
        Frame::new()
            .fill(PAPER)
            .corner_radius(CARD_RADIUS)
            .inner_margin(3)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.spacing_mut().button_padding.x = 6.0;
                    for (index, (selected, name)) in
                        self.weekdays.iter_mut().zip(WEEKDAYS).enumerate()
                    {
                        let is_locked = locked == Some(index);
                        let is_selected = *selected || is_locked;
                        let fill = if is_selected {
                            ACCENT
                        } else {
                            Color32::TRANSPARENT
                        };
                        let label = if is_selected {
                            strong_text(name, 15.0).color(ON_ACCENT)
                        } else {
                            RichText::new(name)
                        };
                        let day = ui
                            .scope(|ui| {
                                if is_locked {
                                    ui.visuals_mut().disabled_alpha = 1.0;
                                }
                                ui.add_enabled_ui(!is_locked, |ui| {
                                    components::surface(ui, fill, |ui| {
                                        let button = ui.add_sized(
                                            [44.0, components::ACTION_HEIGHT],
                                            components::selection_button(is_selected, label)
                                                .fill(Color32::TRANSPARENT),
                                        );
                                        if is_locked {
                                            button
                                        } else {
                                            button.on_hover_cursor(CursorIcon::PointingHand)
                                        }
                                    })
                                })
                                .inner
                            })
                            .inner
                            .on_disabled_hover_text(
                                "Included automatically because the task starts on this day.",
                            );
                        if !is_locked && day.clicked() {
                            *selected = !*selected;
                        }
                    }
                });
            });
        let allow_weekdays = locked.is_none_or(|day| day < 5);
        let allow_weekends = locked.is_none_or(|day| day >= 5);
        ui.horizontal(|ui| {
            let weekdays_btn = ui
                .add_enabled_ui(allow_weekdays, |ui| {
                    components::action(ui, "Weekdays", components::ButtonKind::Secondary)
                })
                .inner
                .on_disabled_hover_text(
                    "Change Starts On to a weekday (Mon–Fri) to use this preset.",
                );
            if weekdays_btn.clicked() {
                self.weekdays = [true, true, true, true, true, false, false];
            }
            let weekends_btn = ui
                .add_enabled_ui(allow_weekends, |ui| {
                    components::action(ui, "Weekends", components::ButtonKind::Secondary)
                })
                .inner
                .on_disabled_hover_text(
                    "Change Starts On to a weekend (Sat–Sun) to use this preset.",
                );
            if weekends_btn.clicked() {
                self.weekdays = [false, false, false, false, false, true, true];
            }
        });
    }

    pub(super) fn choose_date(&mut self, choice: DateChoice, today: Date) {
        self.date_choice = choice;
        match choice {
            DateChoice::None => self.due.clear(),
            DateChoice::Today => self.due = today.to_string(),
            DateChoice::Tomorrow => {
                self.due = today
                    .succ_opt()
                    .map(|date| date.to_string())
                    .unwrap_or_default()
            }
            DateChoice::Offset => {
                self.due = today
                    .checked_add_signed(Duration::days(i64::from(self.in_days)))
                    .map(|d| d.to_string())
                    .unwrap_or_default()
            }
            DateChoice::Date => {}
        }
        self.sync_weekdays();
    }

    pub(super) fn set_rule(&mut self, rule: &Rule) {
        self.repeat = true;
        self.interval = rule.interval;
        self.after_weeks = false;
        self.custom_rrule = None;
        self.unit = match &rule.frequency {
            Frequency::Days => RepeatUnit::Days,
            Frequency::Weeks { weekdays } => {
                self.weekdays = std::array::from_fn(|n| weekdays.contains(&(n as u32)));
                RepeatUnit::Weeks
            }
            Frequency::Months => RepeatUnit::Months,
            Frequency::Years => RepeatUnit::Years,
            Frequency::RRule { rrule, exdates } => {
                self.custom_rrule = Some((rrule.clone(), exdates.clone()));
                RepeatUnit::Days
            }
        };
        match rule.ending {
            Ending::Never => self.ending = EndChoice::Never,
            Ending::Count(n) => {
                self.ending = EndChoice::Count;
                self.count = n;
            }
            Ending::Weeks(w) => {
                self.ending = EndChoice::Count;
                self.count = w;
                self.after_weeks = true;
            }
            Ending::Until(d) => {
                self.ending = EndChoice::Date;
                self.until = d.to_string();
            }
        }
        self.sync_weekdays();
    }

    fn due_date(&self) -> Result<Option<Date>> {
        (self.date_choice != DateChoice::None)
            .then(|| parse_date(&self.due))
            .transpose()
    }

    fn repeat_rule(&self) -> Result<Rule> {
        if let Some((rrule, exdates)) = &self.custom_rrule {
            return Ok(Rule {
                frequency: Frequency::RRule {
                    rrule: rrule.clone(),
                    exdates: exdates.clone(),
                },
                interval: 1,
                ending: Ending::Never,
            });
        }
        Ok(Rule {
            frequency: match self.unit {
                RepeatUnit::Days => Frequency::Days,
                RepeatUnit::Weeks => Frequency::Weeks {
                    weekdays: self
                        .weekdays
                        .iter()
                        .enumerate()
                        .filter_map(|(day, enabled)| enabled.then_some(day as u32))
                        .collect(),
                },
                RepeatUnit::Months => Frequency::Months,
                RepeatUnit::Years => Frequency::Years,
            },
            interval: self.interval,
            ending: match self.ending {
                EndChoice::Never => Ending::Never,
                EndChoice::Count => {
                    if self.unit == RepeatUnit::Weeks && self.after_weeks {
                        Ending::Weeks(self.count)
                    } else {
                        Ending::Count(self.count)
                    }
                }
                EndChoice::Date => Ending::Until(parse_date(&self.until)?),
            },
        })
    }

    pub(super) fn repeat_preview(&self) -> Result<(Rule, Date)> {
        let due = self.due_date()?;
        let rule = self.repeat_rule()?;
        let start = due.ok_or("Recurring tasks need a start date.")?;
        rule.validate(start)?;
        Ok((rule, start))
    }

    pub(super) fn draft(&self, allow_rule: bool) -> Result<Draft> {
        let due = self.due_date()?;
        let due_time = if self.start_time.trim().is_empty() {
            None
        } else {
            Some(parse_time(&self.start_time)?)
        };
        let timezone = if self.timezone.trim().is_empty() {
            None
        } else {
            validate_tzid(&self.timezone)?;
            Some(self.timezone.trim().to_owned())
        };
        let url = (!self.url.trim().is_empty()).then(|| self.url.trim().to_owned());
        let rule = (self.repeat && allow_rule)
            .then(|| self.repeat_rule())
            .transpose()?;
        let finance = if !self.finance_amount.trim().is_empty() {
            let cents = parse_amount_cents(&self.finance_amount)?;
            let category = self.finance_category.trim();
            Some(FinanceEntry {
                kind: self.finance_kind,
                cents,
                category: (!category.is_empty()).then(|| category.to_owned()),
            })
        } else {
            None
        };
        let draft = Draft {
            title: self.title.clone(),
            notes: self.notes.clone(),
            due,
            due_time,
            timezone,
            url,
            ics_uid: self.ics_uid.clone(),
            priority: self.priority,
            rule,
            finance,
        };
        draft.validate()?;
        Ok(draft)
    }

    pub(super) fn transaction_draft(&self, allow_rule: bool) -> Result<TransactionDraft> {
        let date = self.due_date()?.ok_or("Transactions require a date.")?;
        let rule = (self.repeat && allow_rule)
            .then(|| self.repeat_rule())
            .transpose()?;
        let cents = parse_amount_cents(&self.finance_amount)?;
        let category = self.finance_category.trim();
        let draft = TransactionDraft {
            title: self.title.clone(),
            notes: self.notes.clone(),
            date,
            rule,
            finance: FinanceEntry {
                kind: self.finance_kind,
                cents,
                category: (!category.is_empty()).then(|| category.to_owned()),
            },
        };
        draft.validate()?;
        Ok(draft)
    }

    pub(super) fn event_draft(&self, allow_rule: bool) -> Result<EventDraft> {
        let start = self.due_date()?.ok_or("Events require a start date.")?;
        let end = if self.multi_day {
            Some(parse_date(&self.event_end)?)
        } else {
            None
        };
        let start_time = if self.start_time.trim().is_empty() {
            None
        } else {
            Some(parse_time(&self.start_time)?)
        };
        let end_time = if self.end_time.trim().is_empty() {
            None
        } else {
            Some(parse_time(&self.end_time)?)
        };
        let timezone = if self.timezone.trim().is_empty() {
            None
        } else {
            validate_tzid(&self.timezone)?;
            Some(self.timezone.trim().to_owned())
        };
        let location = (!self.location.trim().is_empty()).then(|| self.location.trim().to_owned());
        let url = (!self.url.trim().is_empty()).then(|| self.url.trim().to_owned());
        let rule = (self.repeat && allow_rule)
            .then(|| self.repeat_rule())
            .transpose()?;
        let draft = EventDraft {
            title: self.title.clone(),
            notes: self.notes.clone(),
            start,
            end,
            start_time,
            end_time,
            timezone,
            location,
            url,
            ics_uid: self.ics_uid.clone(),
            color: self.event_color,
            rule,
        };
        draft.validate()?;
        Ok(draft)
    }
}

pub(super) fn parse_date(text: &str) -> Result<Date> {
    Date::parse_from_str(text.trim(), "%Y-%m-%d")
        .ok()
        .filter(|d| (1..=9999).contains(&d.year()))
        .ok_or_else(|| "Enter a valid day, month and year, or choose a date.".into())
}

pub(super) struct Editor {
    pub(super) id: Option<Id>,
    pub(super) original_kind: EditorKind,
    pub(super) form: Form,
    pub(super) original: Form,
    pub(super) series_rule: Option<Rule>,
    pub(super) future: bool,
    pub(super) focus: bool,
    pub(super) delete: bool,
    pub(super) delete_future: bool,
    pub(super) error: Option<String>,
    pub(super) due_input: components::DateInput,
    pub(super) event_end_input: components::DateInput,
    pub(super) until_input: components::DateInput,
    pub(super) repeat_panel_open: bool,
    pub(super) schedule_draft: Option<Form>,
    pub(super) finance_expanded: bool,
}

impl Editor {
    pub(super) fn new(due: Option<Date>, today: Date) -> Self {
        Self::new_with_finance(due, today, false)
    }

    pub(super) fn new_with_finance(due: Option<Date>, today: Date, expand_finance: bool) -> Self {
        let mut form = Form::new(due, today);
        if due.is_none() {
            form.choose_date(DateChoice::Today, today);
        }
        let due_input = components::DateInput::from_text(&form.due, today);
        let event_end_input = components::DateInput::from_text(&form.event_end, today);
        let until_input = components::DateInput::from_text(&form.until, today);
        Self {
            id: None,
            original_kind: EditorKind::Task,
            original: form.clone(),
            form,
            series_rule: None,
            future: false,
            focus: true,
            delete: false,
            delete_future: false,
            error: None,
            due_input,
            event_end_input,
            until_input,
            repeat_panel_open: false,
            schedule_draft: None,
            finance_expanded: expand_finance,
        }
    }

    pub(super) fn new_transaction(date: Date, today: Date) -> Self {
        let mut form = Form::new(Some(date), today);
        form.kind = EditorKind::Transaction;
        if date == today {
            form.choose_date(DateChoice::Today, today);
        }
        let due_input = components::DateInput::from_text(&form.due, today);
        let event_end_input = components::DateInput::from_text(&form.event_end, today);
        let until_input = components::DateInput::from_text(&form.until, today);
        Self {
            id: None,
            original_kind: EditorKind::Transaction,
            original: form.clone(),
            form,
            series_rule: None,
            future: false,
            focus: true,
            delete: false,
            delete_future: false,
            error: None,
            due_input,
            event_end_input,
            until_input,
            repeat_panel_open: false,
            schedule_draft: None,
            finance_expanded: true,
        }
    }

    pub(super) fn edit(id: Id, store: &Store, today: Date) -> Self {
        let task = &store.tasks[&id];
        let mut e = Self::new(task.due, today);
        e.form = Form::new(task.due, today);
        e.id = Some(id);
        e.original_kind = EditorKind::Task;
        e.form.title = task.title.clone();
        e.form.notes = task.notes.clone();
        e.form.start_time = task.due_time.map(format_time).unwrap_or_default();
        e.form.timezone = task.timezone.clone().unwrap_or_default();
        e.form.url = task.url.clone().unwrap_or_default();
        e.form.ics_uid = task.ics_uid.clone();
        e.form.priority = task.priority;
        if let Some(finance) = &task.finance {
            e.form.finance_kind = finance.kind;
            e.form.finance_amount = format_amount_input(finance.cents);
            e.form.finance_category = finance.category.clone().unwrap_or_default();
        }
        if let Some(o) = &task.occurrence {
            let series = &store.series[&o.series];
            let mut rule = series.rule.clone();
            rule.ending = rule.remaining_ending(series.start, o.index);
            e.series_rule = Some(rule);
        }
        e.original = e.form.clone();
        e
    }

    pub(super) fn edit_transaction(id: Id, store: &Store, today: Date) -> Self {
        let tx = &store.transactions[&id];
        let mut e = Self::new_transaction(tx.date, today);
        e.form = Form::new(Some(tx.date), today);
        e.form.kind = EditorKind::Transaction;
        e.id = Some(id);
        e.original_kind = EditorKind::Transaction;
        e.form.title = tx.title.clone();
        e.form.notes = tx.notes.clone();
        e.form.finance_kind = tx.finance.kind;
        e.form.finance_amount = format_amount_input(tx.finance.cents);
        e.form.finance_category = tx.finance.category.clone().unwrap_or_default();
        if let Some(o) = &tx.occurrence {
            let series = &store.transaction_series[&o.series];
            let mut rule = series.rule.clone();
            rule.ending = rule.remaining_ending(series.start, o.index);
            e.series_rule = Some(rule);
        }
        e.due_input = components::DateInput::from_text(&e.form.due, today);
        e.original = e.form.clone();
        e
    }

    pub(super) fn edit_event(id: Id, store: &Store, today: Date) -> Self {
        let ev = &store.events[&id];
        let mut e = Self::new(Some(ev.start), today);
        e.form = Form::new(Some(ev.start), today);
        e.form.kind = EditorKind::Event;
        e.id = Some(id);
        e.original_kind = EditorKind::Event;
        e.form.title = ev.title.clone();
        e.form.notes = ev.notes.clone();
        e.form.start_time = ev.start_time.map(format_time).unwrap_or_default();
        e.form.end_time = ev.end_time.map(format_time).unwrap_or_default();
        e.form.timezone = ev.timezone.clone().unwrap_or_default();
        e.form.location = ev.location.clone().unwrap_or_default();
        e.form.url = ev.url.clone().unwrap_or_default();
        e.form.ics_uid = ev.ics_uid.clone();
        e.form.multi_day = ev.end.is_some();
        e.form.event_end = ev.end.unwrap_or(ev.start).to_string();
        e.form.event_color = ev.color;
        if let Some(o) = &ev.occurrence {
            let series = &store.event_series[&o.series];
            let mut rule = series.rule.clone();
            rule.ending = rule.remaining_ending(series.start, o.index);
            e.series_rule = Some(rule);
        }
        e.due_input = components::DateInput::from_text(&e.form.due, today);
        e.event_end_input = components::DateInput::from_text(&e.form.event_end, today);
        e.original = e.form.clone();
        e
    }

    pub(super) fn changed(&self) -> bool {
        let mut baseline = self.original.clone();
        if self.future
            && let Some(series_rule) = &self.series_rule
        {
            baseline.set_rule(series_rule);
        }
        let allow_rule = self.series_rule.is_none() || self.future;
        let has_amount = !self.form.finance_amount.trim().is_empty();
        let baseline_has_amount = !baseline.finance_amount.trim().is_empty();
        let finance_same = self.form.kind == EditorKind::Event
            || (has_amount == baseline_has_amount
                && (!has_amount
                    || (self.form.finance_kind == baseline.finance_kind
                        && self.form.finance_amount == baseline.finance_amount
                        && self.form.finance_category == baseline.finance_category)));
        let event_end_same = self.form.kind != EditorKind::Event
            || (self.form.multi_day == baseline.multi_day
                && (!self.form.multi_day || self.form.event_end == baseline.event_end)
                && self.form.event_color == baseline.event_color);
        let common_same = self.form.kind == baseline.kind
            && self.form.date_choice == baseline.date_choice
            && (self.form.date_choice != DateChoice::Offset
                || self.form.in_days == baseline.in_days)
            && self.form.title == baseline.title
            && self.form.notes == baseline.notes
            && self.form.due == baseline.due
            && (self.form.kind != EditorKind::Task || self.form.priority == baseline.priority)
            && finance_same
            && event_end_same;
        if !common_same {
            return true;
        }
        if !allow_rule {
            return false;
        }
        if self.form.repeat != baseline.repeat {
            return true;
        }
        if !self.form.repeat {
            return false;
        }
        !(self.form.unit == baseline.unit
            && self.form.interval == baseline.interval
            && (self.form.unit != RepeatUnit::Weeks || self.form.weekdays == baseline.weekdays)
            && self.form.ending == baseline.ending
            && (self.form.ending != EndChoice::Count
                || (self.form.count == baseline.count
                    && (self.form.unit != RepeatUnit::Weeks
                        || self.form.after_weeks == baseline.after_weeks)))
            && (self.form.ending != EndChoice::Date || self.form.until == baseline.until))
    }

    pub(super) fn date_controls(&mut self, ui: &mut Ui, today: Date, allow_rule: bool) {
        let is_tx = self.form.kind == EditorKind::Transaction;
        let is_event = self.form.kind == EditorKind::Event;
        let dated_only = is_tx || is_event;
        components::field_label(
            ui,
            if self.form.repeat && allow_rule {
                "Starts On"
            } else if is_event {
                "Start Date"
            } else if is_tx {
                "Date"
            } else {
                "Due Date"
            },
        );
        let choice = if dated_only {
            let mut index = DateChoice::DATED_ONLY
                .iter()
                .position(|c| *c == self.form.date_choice)
                .unwrap_or(0);
            components::menu(
                ui,
                "due_choice",
                &mut index,
                &DateChoice::DATED_ONLY.map(DateChoice::label),
            );
            DateChoice::DATED_ONLY[index]
        } else {
            let mut index = DateChoice::ALL
                .iter()
                .position(|c| *c == self.form.date_choice)
                .unwrap_or(0);
            components::menu(
                ui,
                "due_choice",
                &mut index,
                &DateChoice::ALL.map(DateChoice::label),
            );
            DateChoice::ALL[index]
        };
        if choice != self.form.date_choice {
            self.form.choose_date(choice, today);
        }
        match choice {
            DateChoice::Date => {
                if self.due_input.storage_text() != self.form.due {
                    self.due_input = components::DateInput::from_text(&self.form.due, today);
                }
                self.due_input
                    .show_with_overdue(ui, "due_date", today, !dated_only);
                self.form.due = self.due_input.storage_text();
                self.form.sync_weekdays();
            }
            DateChoice::Offset
                if components::date_offset_field(ui, &mut self.form.in_days, self.form.repeat) =>
            {
                self.form.choose_date(DateChoice::Offset, today);
            }
            _ => {}
        }
        if matches!(
            choice,
            DateChoice::Today | DateChoice::Tomorrow | DateChoice::Offset
        ) && let Ok(date) = parse_date(&self.form.due)
        {
            components::date_caption_with_overdue(
                ui,
                date,
                (choice == DateChoice::Offset).then_some(today),
                !dated_only,
            );
        }
        if is_event {
            components::field_label(ui, "Duration");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if components::selectable(ui, !self.form.multi_day, "Single Day").clicked() {
                    self.form.multi_day = false;
                }
                if components::selectable(ui, self.form.multi_day, "Multi-day").clicked() {
                    self.form.multi_day = true;
                    if let Ok(start) = parse_date(&self.form.due) {
                        let needs_default = parse_date(&self.form.event_end)
                            .map_or(true, |end| end <= start);
                        if needs_default {
                            let next = start.succ_opt().unwrap_or(start);
                            self.form.event_end = next.to_string();
                            self.event_end_input =
                                components::DateInput::from_text(&self.form.event_end, today);
                        }
                    }
                }
            });
            if self.form.multi_day {
                components::field_label(ui, "End Date");
                if self.event_end_input.storage_text() != self.form.event_end {
                    self.event_end_input =
                        components::DateInput::from_text(&self.form.event_end, today);
                }
                self.event_end_input
                    .show_with_overdue(ui, "event_end_date", today, false);
                self.form.event_end = self.event_end_input.storage_text();
                if let (Ok(start), Ok(end)) =
                    (parse_date(&self.form.due), parse_date(&self.form.event_end))
                    && end >= start
                {
                    let days = (end - start).num_days() + 1;
                    ui.label(
                        RichText::new(if days == 1 {
                            "1 day".to_owned()
                        } else {
                            format!("{days} days")
                        })
                        .size(12.0)
                        .color(MUTED),
                    );
                }
            }
        }
    }

    fn show_delete_scope(&mut self, ui: &mut Ui, pending: bool, command: &mut Option<Command>) {
        use components::{ButtonKind, action};
        ui.heading(match self.original_kind {
            EditorKind::Transaction => "Delete Recurring Transaction",
            EditorKind::Event => "Delete Recurring Event",
            EditorKind::Task => "Delete Recurring Task",
        });
        let (_, footer) = components::scroll_dialog_body(ui, "confirmation", |ui| {
            components::balanced_label(
                ui,
                match self.original_kind {
                    EditorKind::Transaction | EditorKind::Event => {
                        "Choose which occurrences to delete. Future deletion preserves individually edited later occurrences."
                    }
                    EditorKind::Task => {
                        "Choose which occurrences to delete. Future deletion preserves completed and individually edited later occurrences."
                    }
                },
            );
            occurrence_scope(ui, &mut self.delete_future);
        });
        let escape = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        ui.scope_builder(UiBuilder::new().max_rect(footer), |ui| {
            ui.horizontal(|ui| {
                if let Some(id) = self.id
                    && ui
                        .add_enabled_ui(!pending, |ui| action(ui, "Delete", ButtonKind::Danger))
                        .inner
                        .clicked()
                {
                    *command = Some(match self.original_kind {
                        EditorKind::Transaction => {
                            Command::RemoveTransaction(id, self.delete_future)
                        }
                        EditorKind::Event => Command::RemoveEvent(id, self.delete_future),
                        EditorKind::Task => Command::Remove(id, self.delete_future),
                    });
                    return;
                }
                if action(ui, "Cancel", ButtonKind::Secondary).clicked() || escape {
                    self.delete = false;
                }
            });
        });
    }

    pub(super) fn repeat_controls(&mut self, ui: &mut Ui, today: Date) {
        let summary = self.form.repeat.then(|| self.form.schedule_summary());
        let result =
            components::repeat_panel(ui, &mut self.repeat_panel_open, summary.as_deref(), |ui| {
                let draft = self.schedule_draft.get_or_insert_with(|| self.form.clone());
                draft.schedule_controls(ui, &mut self.until_input, today)
            });
        if !self.repeat_panel_open
            && let Some(draft) = self.schedule_draft.take()
        {
            match result {
                Some(components::RepeatAction::Done) => {
                    self.form.repeat = true;
                    self.form.unit = draft.unit;
                    self.form.weekdays = draft.weekdays;
                    self.form.interval = draft.interval;
                    self.form.ending = draft.ending;
                    self.form.count = draft.count;
                    self.form.after_weeks = draft.after_weeks;
                    self.form.until = draft.until;
                }
                Some(components::RepeatAction::TurnOff) => self.form.repeat = false,
                None => {}
            }
        }
    }

    fn event_color_controls(&mut self, ui: &mut Ui) {
        let _ = components::field_label(ui, "Color");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for color in EventColor::ALL {
                let selected = self.form.event_color == color;
                let (rect, response) =
                    ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                let response = response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(color.label());
                if response.has_focus() {
                    components::focus_radius(ui.ctx(), response.id, 13);
                }
                response.widget_info(|| {
                    WidgetInfo::selected(
                        Role::RadioButton,
                        ui.is_enabled(),
                        selected,
                        color.label(),
                    )
                });
                let fill = theme::event_color(color);
                let center = rect.center();
                if selected {
                    ui.painter().circle_stroke(center, 12.0, Stroke::new(2.0, fill));
                    ui.painter().circle_filled(center, 9.0, fill);
                } else {
                    if response.hovered() {
                        ui.painter()
                            .circle_stroke(center, 11.5, Stroke::new(1.5, LINE));
                    }
                    ui.painter().circle_filled(center, 9.5, fill);
                }
                if response.clicked() {
                    self.form.event_color = color;
                }
            }
        });
    }

    fn finance_controls(&mut self, ui: &mut Ui, categories: &[String]) {
        let label = components::field_label(ui, "Amount");
        ui.horizontal(|ui| {
            let amount_hint = if self.form.kind == EditorKind::Transaction {
                "Required"
            } else {
                "Optional"
            };
            let amount_id = egui::Id::unique("task_editor_finance_amount");
            filter_amount_input(
                ui,
                amount_id,
                &self.form.finance_amount,
                &mut self.form.finance_kind,
            );
            components::inline_text_input_with_prefix_and_id(
                ui,
                amount_id,
                "$",
                &mut self.form.finance_amount,
                components::TextField::SingleLine { hint: amount_hint },
                136.0,
            )
            .labelled_by(label.id);
            ui.add_space(6.0);
            let kind_width = components::icon_button_width(
                ui,
                &["Expense", "Income"],
                components::ButtonKind::Secondary,
            );
            let (kind_icon, kind_color, kind_label) = match self.form.finance_kind {
                FlowKind::Expense => (components::Icon::Minus, RED, "Expense"),
                FlowKind::Income => (components::Icon::Plus, FINANCE_POSITIVE, "Income"),
            };
            if components::action_with_icon_colored(
                ui,
                kind_icon,
                kind_color,
                kind_label,
                kind_color,
                components::ButtonKind::Secondary,
                kind_width,
            )
            .clicked()
            {
                self.form.finance_kind = match self.form.finance_kind {
                    FlowKind::Expense => FlowKind::Income,
                    FlowKind::Income => FlowKind::Expense,
                };
            }
        });
        if self.form.kind != EditorKind::Transaction
            && !self.finance_expanded
            && self.form.finance_amount.trim().is_empty()
        {
            return;
        }
        components::text_field(
            ui,
            "Category",
            &mut self.form.finance_category,
            components::TextField::SingleLine {
                hint: "Optional (e.g. Housing)",
            },
        );
        if !categories.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for suggestion in categories.iter().take(8) {
                    let selected = self
                        .form
                        .finance_category
                        .trim()
                        .eq_ignore_ascii_case(suggestion);
                    if components::selectable(ui, selected, suggestion.as_str()).clicked() {
                        self.form.finance_category = if selected {
                            String::new()
                        } else {
                            suggestion.clone()
                        };
                    }
                }
            });
        }
    }

    fn show_fields(&mut self, ui: &mut Ui, today: Date, categories: &[String]) -> bool {
        if let Some(series_rule) = &self.series_rule {
            let old = self.future;
            occurrence_scope(ui, &mut self.future);
            if self.future != old {
                if self.future {
                    self.form.set_rule(series_rule);
                } else {
                    self.form.repeat = false;
                }
            }
        }
        let title = components::text_field(
            ui,
            "Title",
            &mut self.form.title,
            components::TextField::SingleLine { hint: "Required" },
        );
        if self.focus {
            title.request_focus();
            self.focus = false;
        }
        let missing_title = self.form.title.trim().is_empty()
            && matches!(
                self.error.as_deref(),
                Some("Enter a task title." | "Enter an event title." | "Enter a transaction title.")
            );
        if missing_title {
            ui.colored_label(RED, "A title is required to save.");
        }
        let allow_rule = self.series_rule.is_none() || self.future;
        self.date_controls(ui, today, allow_rule);
        if allow_rule {
            self.repeat_controls(ui, today);
        } else {
            self.repeat_panel_open = false;
        }
        if self.form.kind == EditorKind::Task {
            let overdue = parse_date(&self.form.due).is_ok_and(|date| date < today);
            components::priority_field(ui, &mut self.form.priority, overdue);
        }
        if self.form.kind == EditorKind::Event {
            self.event_color_controls(ui);
        }
        if self.form.kind != EditorKind::Event {
            self.finance_controls(ui, categories);
        }
        components::text_field(
            ui,
            "Notes",
            &mut self.form.notes,
            components::TextField::Multiline { rows: 2 },
        );
        if self.form.kind != EditorKind::Transaction {
            let has_details = !self.form.start_time.is_empty()
                || !self.form.end_time.is_empty()
                || !self.form.timezone.is_empty()
                || !self.form.location.is_empty()
                || !self.form.url.is_empty();
            if has_details {
                if self.form.kind == EditorKind::Event {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(140.0);
                            components::text_field(
                                ui,
                                "Start Time",
                                &mut self.form.start_time,
                                components::TextField::SingleLine { hint: "HH:MM" },
                            );
                        });
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.set_width(140.0);
                            components::text_field(
                                ui,
                                "End Time",
                                &mut self.form.end_time,
                                components::TextField::SingleLine { hint: "HH:MM" },
                            );
                        });
                    });
                    components::text_field(
                        ui,
                        "Timezone",
                        &mut self.form.timezone,
                        components::TextField::SingleLine {
                            hint: "e.g. America/New_York",
                        },
                    );
                    components::text_field(
                        ui,
                        "Location",
                        &mut self.form.location,
                        components::TextField::SingleLine {
                            hint: "Address or meeting link",
                        },
                    );
                    components::text_field(
                        ui,
                        "URL",
                        &mut self.form.url,
                        components::TextField::SingleLine { hint: "https://…" },
                    );
                } else {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(140.0);
                            components::text_field(
                                ui,
                                "Due Time",
                                &mut self.form.start_time,
                                components::TextField::SingleLine { hint: "HH:MM" },
                            );
                        });
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.set_width(210.0);
                            components::text_field(
                                ui,
                                "Timezone",
                                &mut self.form.timezone,
                                components::TextField::SingleLine {
                                    hint: "e.g. America/New_York",
                                },
                            );
                        });
                    });
                    components::text_field(
                        ui,
                        "URL",
                        &mut self.form.url,
                        components::TextField::SingleLine { hint: "https://…" },
                    );
                }
            }
        }
        if let Some(error) = &self.error {
            let invalid_date = (self.form.date_choice == DateChoice::Date
                && self.due_input.value().is_none())
                || (self.form.kind == EditorKind::Event
                    && self.form.multi_day
                    && self.event_end_input.value().is_none())
                || (self.form.repeat
                    && self.form.ending == EndChoice::Date
                    && self.until_input.value().is_none());
            if !matches!(
                error.as_str(),
                "Enter a task title." | "Enter an event title." | "Enter a transaction title."
            ) && !(invalid_date
                && error == "Enter a valid day, month and year, or choose a date.")
            {
                components::balanced_label(ui, RichText::new(error).color(RED));
            }
        }
        title.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
    }

    pub(super) fn show(
        &mut self,
        ctx: &Context,
        today: Date,
        categories: &[String],
        pending: bool,
        close: &mut bool,
        command: &mut Option<Command>,
    ) {
        use components::{ButtonKind, action};
        let popup_was_open = self.repeat_panel_open || Popup::is_any_open(ctx);
        components::dialog(ctx, "task_editor").show(ctx, |ui| {
            ui.set_width(500.0_f32.min(ctx.content_rect().width() - 96.0));
            if self.delete {
                self.repeat_panel_open = false;
                self.show_delete_scope(ui, pending, command);
                return;
            }
            ui.horizontal(|ui| {
                ui.heading(match (self.id.is_some(), self.form.kind) {
                    (true, EditorKind::Transaction) => "Edit Transaction",
                    (false, EditorKind::Transaction) => "New Transaction",
                    (true, EditorKind::Event) => "Edit Event",
                    (false, EditorKind::Event) => "New Event",
                    (true, EditorKind::Task) => "Edit Task",
                    (false, EditorKind::Task) => "New Task",
                });
                let finance_mode = self.original_kind == EditorKind::Transaction
                    || self.form.kind == EditorKind::Transaction
                    || self.finance_expanded;
                let show_tx_option = finance_mode
                    || (self.original_kind == EditorKind::Task
                        && !self.form.finance_amount.trim().is_empty());
                let show_event_option =
                    self.original_kind != EditorKind::Transaction && !self.finance_expanded;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if show_event_option
                        && components::selectable(ui, self.form.kind == EditorKind::Event, "Event")
                            .clicked()
                        && self.form.kind != EditorKind::Event
                    {
                        self.form.kind = EditorKind::Event;
                        if self.form.date_choice == DateChoice::None {
                            self.form.choose_date(DateChoice::Today, today);
                            self.due_input =
                                components::DateInput::from_text(&self.form.due, today);
                        }
                        if self.form.event_end.is_empty() {
                            self.form.event_end = self.form.due.clone();
                            self.event_end_input =
                                components::DateInput::from_text(&self.form.event_end, today);
                        }
                    }
                    if components::selectable(ui, self.form.kind == EditorKind::Task, "Task")
                        .clicked()
                        && self.form.kind != EditorKind::Task
                    {
                        self.form.kind = EditorKind::Task;
                    }
                    if show_tx_option
                        && components::selectable(
                            ui,
                            self.form.kind == EditorKind::Transaction,
                            "Transaction",
                        )
                        .clicked()
                        && self.form.kind != EditorKind::Transaction
                    {
                        self.form.kind = EditorKind::Transaction;
                        if self.form.date_choice == DateChoice::None {
                            self.form.choose_date(DateChoice::Today, today);
                            self.due_input =
                                components::DateInput::from_text(&self.form.due, today);
                        }
                    }
                });
            });
            let mut title_enter = false;
            let (_, footer) = components::scroll_dialog_body(ui, "editor_fields", |ui| {
                title_enter = self.show_fields(ui, today, categories);
            });
            let shortcut_save = !popup_was_open
                && !self.repeat_panel_open
                && !Popup::is_any_open(ctx)
                && ui.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::Enter));
            let mut save = !pending && (title_enter || shortcut_save);
            let mut cancel = !popup_was_open
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
            ui.scope_builder(UiBuilder::new().max_rect(footer), |ui| {
                ui.horizontal(|ui| {
                    let label = match (self.id.is_some(), self.form.kind) {
                        (true, _) => "Save Changes",
                        (false, EditorKind::Transaction) => "Add Transaction",
                        (false, EditorKind::Event) => "Add Event",
                        (false, EditorKind::Task) => "Add Task",
                    };
                    save |= ui
                        .add_enabled_ui(!pending, |ui| primary(ui, label))
                        .inner
                        .clicked();
                    cancel |= action(ui, "Cancel", ButtonKind::Secondary).clicked();
                    if let Some(id) = self.id {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let recurring = self.series_rule.is_some();
                            let label = if recurring { "Delete…" } else { "Delete" };
                            let delete = ui.add_enabled_ui(!pending, |ui| {
                                action(ui, label, ButtonKind::Danger)
                            });
                            if delete.inner.clicked() {
                                if recurring {
                                    self.delete_future = false;
                                    self.delete = true;
                                } else {
                                    *command = Some(match self.original_kind {
                                        EditorKind::Transaction => {
                                            Command::RemoveTransaction(id, false)
                                        }
                                        EditorKind::Event => Command::RemoveEvent(id, false),
                                        EditorKind::Task => Command::Remove(id, false),
                                    });
                                }
                            }
                        });
                    }
                });
            });
            if cancel {
                *close = true;
            } else if save && command.is_none() && !self.delete {
                let allow_rule = self.series_rule.is_none() || self.future;
                let result = match (self.id, self.original_kind, self.form.kind) {
                    (None, _, EditorKind::Task) => self.form.draft(allow_rule).map(Command::Add),
                    (None, _, EditorKind::Event) => {
                        self.form.event_draft(allow_rule).map(Command::AddEvent)
                    }
                    (None, _, EditorKind::Transaction) => self
                        .form
                        .transaction_draft(allow_rule)
                        .map(Command::AddTransaction),
                    (Some(id), EditorKind::Task, EditorKind::Task) => self
                        .form
                        .draft(allow_rule)
                        .map(|d| Command::Edit(id, d, self.future)),
                    (Some(id), EditorKind::Event, EditorKind::Event) => self
                        .form
                        .event_draft(allow_rule)
                        .map(|d| Command::EditEvent(id, d, self.future)),
                    (Some(id), EditorKind::Transaction, EditorKind::Transaction) => self
                        .form
                        .transaction_draft(allow_rule)
                        .map(|d| Command::EditTransaction(id, d, self.future)),
                    (Some(id), EditorKind::Task, EditorKind::Event) => self
                        .form
                        .event_draft(allow_rule)
                        .map(|d| Command::ConvertTaskToEvent(id, d, self.future)),
                    (Some(id), EditorKind::Event, EditorKind::Task) => self
                        .form
                        .draft(allow_rule)
                        .map(|d| Command::ConvertEventToTask(id, d, self.future)),
                    (Some(id), EditorKind::Task, EditorKind::Transaction) => self
                        .form
                        .transaction_draft(allow_rule)
                        .map(|d| Command::ConvertTaskToTransaction(id, d, self.future)),
                    (Some(id), EditorKind::Transaction, EditorKind::Task) => self
                        .form
                        .draft(allow_rule)
                        .map(|d| Command::ConvertTransactionToTask(id, d, self.future)),
                    (Some(_), EditorKind::Event, EditorKind::Transaction)
                    | (Some(_), EditorKind::Transaction, EditorKind::Event) => {
                        Err("Convert to Task first to change between Event and Transaction.".into())
                    }
                };
                match result {
                    Ok(cmd) => {
                        *command = Some(cmd);
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
        });
    }
}

impl CalendarApp {
    pub(super) fn show_editor(&mut self, ctx: &Context) {
        let Some(mut editor) = self.editor.take() else {
            return;
        };
        let mut close = false;
        let mut command = None;
        let categories = self
            .snapshot
            .as_ref()
            .map(|s| crate::finance::known_categories(&s.store))
            .unwrap_or_default();
        editor.show(
            ctx,
            self.today,
            &categories,
            self.pending,
            &mut close,
            &mut command,
        );
        if let Some(command) = command {
            let recover = !matches!(
                command,
                Command::Remove(..) | Command::RemoveEvent(..) | Command::RemoveTransaction(..)
            ) || editor.changed();
            if self.send(command) {
                if recover {
                    self.submitted_editor = Some(editor);
                }
                if let Some(id) = self.return_focus.take() {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
                return;
            }
            editor.error = self.error.clone();
            editor.delete = false;
        }
        if close {
            self.dismiss_editor(ctx, editor);
        } else {
            self.editor = Some(editor);
        }
    }

    pub(super) fn dismiss_editor(&mut self, ctx: &Context, editor: Editor) {
        let focus = self.return_focus.take();
        if let Some(id) = focus {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        if editor.changed() {
            let notice = self.undo_notice("Draft Discarded");
            self.cancelled_draft = Some(CancelledDraft {
                editor,
                focus,
                notice,
            });
            ctx.request_repaint();
        }
    }
}

fn filter_amount_input(ui: &Ui, id: egui::Id, amount: &str, kind: &mut FlowKind) {
    if !ui.memory(|m| m.has_focus(id)) {
        return;
    }
    let has_selection = egui::TextEdit::load_state(ui.ctx(), id)
        .and_then(|s| s.cursor.char_range())
        .is_some_and(|r| r.primary.index != r.secondary.index);
    let mut has_dot = !has_selection && amount.contains('.');
    ui.input_mut(|input| {
        input.events.retain_mut(|event| match event {
            egui::Event::Text(text) => {
                if text == "+" {
                    *kind = FlowKind::Income;
                    return false;
                }
                if text == "-" {
                    *kind = FlowKind::Expense;
                    return false;
                }
                accept_amount_text(text, &mut has_dot)
            }
            egui::Event::Paste(text) => {
                let trimmed = text.trim();
                let rest = if let Some(rest) = trimmed.strip_prefix('+') {
                    *kind = FlowKind::Income;
                    rest
                } else if let Some(rest) = trimmed.strip_prefix('-') {
                    *kind = FlowKind::Expense;
                    rest
                } else {
                    trimmed
                };
                if accept_amount_text(rest, &mut has_dot) {
                    *text = rest.to_owned();
                    true
                } else {
                    false
                }
            }
            egui::Event::Ime(
                egui::ImeEvent::Preedit { text, .. } | egui::ImeEvent::Commit(text),
            ) => accept_amount_text(text, &mut has_dot),
            _ => true,
        });
    });
}

fn accept_amount_text(text: &str, has_dot: &mut bool) -> bool {
    let mut dots = usize::from(*has_dot);
    for ch in text.chars() {
        if ch == '.' {
            dots += 1;
            if dots > 1 {
                return false;
            }
        } else if !ch.is_ascii_digit() {
            return false;
        }
    }
    *has_dot = dots > 0;
    !text.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recurring_scope_switch_without_edits_does_not_mark_draft_changed() {
        let today = Date::from_ymd_opt(2026, 11, 25).unwrap();
        let mut store = Store::default();
        store
            .add(&Draft {
                title: "Standup".into(),
                notes: "Team sync".into(),
                due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                priority: 3,
                rule: Some(Rule {
                    frequency: Frequency::Weeks {
                        weekdays: std::collections::BTreeSet::from([0, 2]),
                    },
                    interval: 2,
                    ending: Ending::Count(4),
                }),
                finance: None,
            })
            .unwrap();
        store.ensure(today).unwrap();
        let id = *store.tasks.keys().next().unwrap();

        let mut editor = Editor::edit(id, &store, today);
        assert!(!editor.changed());

        editor.future = true;
        editor.form.set_rule(editor.series_rule.as_ref().unwrap());
        assert!(!editor.changed());

        editor.future = false;
        editor.form.repeat = false;
        assert!(!editor.changed());

        editor.future = true;
        editor.form.set_rule(editor.series_rule.as_ref().unwrap());
        editor.form.interval = 3;
        assert!(editor.changed());

        editor.form.repeat = false;
        assert!(editor.changed());

        let mut one_off = Editor::new(Some(today), today);
        assert!(!one_off.changed());
        one_off.form.repeat = true;
        one_off.form.interval = 3;
        assert!(one_off.changed());
        one_off.form.repeat = false;
        assert!(!one_off.changed());
    }

    #[test]
    fn ctrl_enter_does_not_save_while_repeat_popup_is_open() {
        let ctx = Context::default();
        components::configure(&ctx);
        let today = Date::from_ymd_opt(2026, 11, 25).unwrap();
        let mut editor = Editor::new(Some(today), today);
        editor.form.title = "Weekly review".into();
        editor.repeat_panel_open = true;
        let mut schedule = editor.form.clone();
        schedule.interval = 3;
        editor.schedule_draft = Some(schedule);

        let ctrl_enter = Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        };

        let run = |editor: &mut Editor, events: Vec<Event>| {
            let mut close = false;
            let mut command = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 650.0))),
                    events,
                    ..Default::default()
                },
                |_ui| {
                    editor.show(&ctx, today, &[], false, &mut close, &mut command);
                },
            );
            output.textures_delta.clear();
            (close, command)
        };

        let (close, command) = run(&mut editor, vec![]);
        assert!(!close && command.is_none());
        let (close, command) = run(&mut editor, vec![ctrl_enter.clone()]);
        assert!(!close);
        assert!(command.is_none());
        assert!(editor.repeat_panel_open);
        assert_eq!(
            editor.schedule_draft.as_ref().map(|draft| draft.interval),
            Some(3)
        );

        editor.repeat_panel_open = false;
        editor.schedule_draft = None;
        let _ = run(&mut editor, vec![]);
        let (close, command) = run(&mut editor, vec![ctrl_enter]);
        assert!(!close);
        assert!(matches!(command, Some(Command::Add(_))));
    }

    #[test]
    fn weekly_weekdays_smart_swap_and_lock_starts_on_day() {
        let tue = Date::from_ymd_opt(2026, 11, 24).unwrap();
        let thu = Date::from_ymd_opt(2026, 11, 26).unwrap();

        let mut form = Form::new(Some(tue), tue);
        assert_eq!(
            form.weekdays,
            [false, true, false, false, false, false, false]
        );
        form.choose_date(DateChoice::Date, tue);
        form.due = thu.to_string();
        form.sync_weekdays();
        assert_eq!(
            form.weekdays,
            [false, false, false, true, false, false, false]
        );

        form.repeat = true;
        form.unit = RepeatUnit::Weeks;
        form.choose_date(DateChoice::Today, tue);
        assert_eq!(
            form.weekdays,
            [false, true, false, false, false, false, false]
        );

        form.weekdays[4] = true;
        form.in_days = 2;
        form.choose_date(DateChoice::Offset, tue);
        assert_eq!(
            form.weekdays,
            [false, true, false, true, true, false, false]
        );
    }

    #[test]
    fn weekly_after_weeks_summary_draft_and_edit_remaining_weeks() {
        let thu = Date::from_ymd_opt(2026, 11, 26).unwrap();
        let mut form = Form::new(Some(thu), thu);
        form.title = "Gym".into();
        form.repeat = true;
        form.unit = RepeatUnit::Weeks;
        form.weekdays = [true, false, false, true, false, false, false];
        form.ending = EndChoice::Count;
        form.count = 3;
        form.after_weeks = true;

        assert_eq!(form.schedule_summary(), "Mon, Thu · 3 weeks");
        let draft = form.draft(true).unwrap();
        assert_eq!(draft.rule.as_ref().unwrap().ending, Ending::Weeks(3));

        let mut store = Store::default();
        store.add(&draft).unwrap();
        store
            .ensure(Date::from_ymd_opt(2026, 12, 31).unwrap())
            .unwrap();
        let mut occs: Vec<_> = store.tasks.values().collect();
        occs.sort_by_key(|t| t.occurrence.as_ref().unwrap().index);

        assert_eq!(occs.len(), 5);

        let mut editor = Editor::edit(occs[1].id, &store, thu);
        editor.future = true;
        editor.form.set_rule(editor.series_rule.as_ref().unwrap());
        assert!(editor.form.after_weeks);
        assert_eq!(editor.form.count, 2);
        assert!(!editor.changed());
    }

    #[test]
    fn weekly_controls_lock_start_weekday_and_disable_conflicting_preset() {
        let ctx = Context::default();
        components::configure(&ctx);

        let tue = Date::from_ymd_opt(2026, 11, 24).unwrap();
        let sat = Date::from_ymd_opt(2026, 11, 28).unwrap();

        let mut form = Form::new(Some(tue), tue);
        form.repeat = true;
        form.unit = RepeatUnit::Weeks;
        form.weekdays = [false, true, false, false, false, false, false];

        let render = |form: &mut Form, events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    form.weekly_controls(ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        let label_pos = |output: &FullOutput, label: &str| {
            output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos + text.galley.size() / 2.0)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label {label}"))
        };
        let click = |form: &mut Form, pos: Pos2| {
            render(form, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    form,
                    vec![Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };

        let out = render(&mut form, vec![]);

        click(&mut form, label_pos(&out, "Tue"));
        assert!(form.weekdays[1]);

        click(&mut form, label_pos(&out, "Weekends"));
        assert_eq!(
            form.weekdays,
            [false, true, false, false, false, false, false]
        );

        click(&mut form, label_pos(&out, "Weekdays"));
        assert_eq!(form.weekdays, [true, true, true, true, true, false, false]);

        form.choose_date(DateChoice::Date, sat);
        form.due = sat.to_string();
        form.weekdays = [false, false, false, false, false, true, false];
        let out = render(&mut form, vec![]);
        click(&mut form, label_pos(&out, "Weekdays"));
        assert_eq!(
            form.weekdays,
            [false, false, false, false, false, true, false]
        );
        click(&mut form, label_pos(&out, "Weekends"));
        assert_eq!(
            form.weekdays,
            [false, false, false, false, false, true, true]
        );
    }

    #[test]
    fn weekly_controls_keep_high_contrast_fills_across_rest_hover_and_press() {
        let ctx = Context::default();
        components::configure(&ctx);
        let tue = Date::from_ymd_opt(2026, 11, 24).unwrap();
        let mut form = Form::new(Some(tue), tue);
        form.repeat = true;
        form.unit = RepeatUnit::Weeks;

        form.weekdays = [false, true, true, false, false, false, false];

        let mut time = 0.0;
        let mut render = |events: Vec<Event>| {
            time += 0.2;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    form.weekly_controls(ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        let label_pos = |output: &FullOutput, label: &str| {
            output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos + text.galley.size() / 2.0)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label {label}"))
        };
        let button_fills = |output: &FullOutput, pos: Pos2| -> Vec<Color32> {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect)
                        if rect.rect.contains(pos)
                            && (rect.rect.height() - components::ACTION_HEIGHT).abs() < 1.0
                            && rect.fill != Color32::TRANSPARENT =>
                    {
                        Some(rect.fill)
                    }
                    _ => None,
                })
                .collect()
        };

        let rest = render(vec![]);
        let wed = label_pos(&rest, "Wed");
        let thu = label_pos(&rest, "Thu");
        let tue_pos = label_pos(&rest, "Tue");

        assert_eq!(button_fills(&rest, wed), vec![ACCENT]);
        assert_eq!(button_fills(&rest, tue_pos), vec![ACCENT]);
        assert!(button_fills(&rest, thu).is_empty());

        render(vec![Event::PointerMoved(wed)]);
        let wed_hovered = render(vec![]);
        assert_eq!(button_fills(&wed_hovered, wed), vec![PRIMARY_HOVER]);

        render(vec![Event::PointerButton {
            pos: wed,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        let wed_pressed = render(vec![]);
        assert_eq!(button_fills(&wed_pressed, wed), vec![PRIMARY_PRESSED]);

        render(vec![Event::PointerButton {
            pos: wed,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        render(vec![Event::PointerMoved(thu)]);
        let thu_hovered = render(vec![]);
        assert_eq!(button_fills(&thu_hovered, thu), vec![HOVER]);

        render(vec![Event::PointerMoved(tue_pos)]);
        let tue_hovered = render(vec![]);
        assert_eq!(button_fills(&tue_hovered, tue_pos), vec![ACCENT]);
    }

    #[test]
    fn transaction_editor_requires_amount_hides_priority_and_switches_kind() {
        let today: Date = "2026-12-03".parse().unwrap();
        let mut editor = Editor::new_transaction(today, today);
        editor.form.title = "Coffee".into();

        assert!(editor.form.transaction_draft(true).is_err());

        editor.form.finance_amount = "5.50".into();
        let tx_draft = editor.form.transaction_draft(true).unwrap();
        assert_eq!(tx_draft.title, "Coffee");
        assert_eq!(tx_draft.date, today);
        assert_eq!(tx_draft.finance.cents, 550);
        assert_eq!(tx_draft.finance.kind, FlowKind::Expense);

        let ctx = Context::default();
        components::configure(&ctx);
        let mut close = false;
        let mut command = None;
        let categories = vec!["Groceries".to_owned()];

        fn collect_texts(shape: &Shape, out: &mut Vec<String>) {
            match shape {
                Shape::Text(t) => out.push(t.galley.text().to_owned()),
                Shape::Vec(items) => {
                    for item in items {
                        collect_texts(item, out);
                    }
                }
                _ => {}
            }
        }

        let mut run_frame = |editor: &mut Editor| {
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 720.0))),
                    ..Default::default()
                },
                |ui| {
                    editor.show(
                        ui.ctx(),
                        today,
                        &categories,
                        false,
                        &mut close,
                        &mut command,
                    );
                },
            );
            out.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &out.shapes {
                collect_texts(&clipped.shape, &mut texts);
            }
            texts
        };

        let _ = run_frame(&mut editor);
        let tx_texts = run_frame(&mut editor);
        assert!(tx_texts.iter().any(|t| t == "New Transaction"));
        assert!(tx_texts.iter().any(|t| t == "Add Transaction"));
        assert!(!tx_texts.iter().any(|t| t == "Priority"));

        editor.form.kind = EditorKind::Task;
        let _ = run_frame(&mut editor);
        let task_texts = run_frame(&mut editor);
        assert!(task_texts.iter().any(|t| t == "New Task"));
        assert!(task_texts.iter().any(|t| t == "Add Task"));
        assert!(task_texts.iter().any(|t| t == "Priority"));

        let past: Date = "2026-12-01".parse().unwrap();
        let mut past_editor = Editor::new_transaction(past, today);
        let _ = run_frame(&mut past_editor);
        let past_tx_texts = run_frame(&mut past_editor);
        assert!(past_tx_texts.iter().any(|t| t.contains("2 Days Ago")));
        assert!(!past_tx_texts.iter().any(|t| t.contains("Overdue")));

        past_editor.form.kind = EditorKind::Task;
        let _ = run_frame(&mut past_editor);
        let past_task_texts = run_frame(&mut past_editor);
        assert!(past_task_texts.iter().any(|t| t.contains("2 Days Overdue")));
    }

    #[test]
    fn event_editor_supports_multi_day_yearly_repeat_and_hides_priority_and_finance() {
        let today: Date = "2026-12-03".parse().unwrap();
        let mut editor = Editor::new(Some(today), today);
        editor.form.kind = EditorKind::Event;
        editor.form.title = "Chinese New Year".into();
        editor.form.multi_day = true;
        editor.form.event_end = "2026-12-07".into();
        editor.form.repeat = true;
        editor.form.unit = RepeatUnit::Years;
        editor.form.interval = 1;

        let ev_draft = editor.form.event_draft(true).unwrap();
        assert_eq!(ev_draft.title, "Chinese New Year");
        assert_eq!(ev_draft.start, today);
        assert_eq!(ev_draft.end, Some("2026-12-07".parse().unwrap()));
        assert_eq!(
            ev_draft.rule.as_ref().map(|r| &r.frequency),
            Some(&Frequency::Years)
        );
        assert_eq!(editor.form.schedule_summary(), "Every Year");

        let ctx = Context::default();
        components::configure(&ctx);
        let run_frame = |editor: &mut Editor| -> Vec<String> {
            let mut close = false;
            let mut command = None;
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 760.0))),
                    ..Default::default()
                },
                |_ui| editor.show(&ctx, today, &[], false, &mut close, &mut command),
            );
            out.textures_delta.clear();
            let mut texts = Vec::new();
            fn collect_texts(shape: &Shape, out: &mut Vec<String>) {
                match shape {
                    Shape::Text(text) => out.push(text.galley.job.text.clone()),
                    Shape::Vec(shapes) => {
                        for child in shapes {
                            collect_texts(child, out);
                        }
                    }
                    _ => {}
                }
            }
            for clipped in &out.shapes {
                collect_texts(&clipped.shape, &mut texts);
            }
            texts
        };

        let _ = run_frame(&mut editor);
        let texts = run_frame(&mut editor);
        assert!(texts.iter().any(|t| t == "New Event"));
        assert!(texts.iter().any(|t| t == "Add Event"));
        assert!(texts.iter().any(|t| t == "Multi-day"));
        assert!(texts.iter().any(|t| t == "End Date"));
        assert!(texts.iter().any(|t| t == "5 days"));
        assert!(!texts.iter().any(|t| t == "Priority"));
        assert!(!texts.iter().any(|t| t == "Amount"));
    }
}
