//! Task editor modal, recurrence schedule form, and recurring delete confirmation.
use super::*;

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
}

impl RepeatUnit {
    pub(super) const OPTIONS: [(&'static str, Self); 3] = [
        ("Days", Self::Days),
        ("Weeks", Self::Weeks),
        ("Months", Self::Months),
    ];

    fn summary(self, interval: u32) -> String {
        let unit = match self {
            Self::Days => "Day",
            Self::Weeks => "Week",
            Self::Months => "Month",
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
    pub(super) date_choice: DateChoice,
    pub(super) in_days: u32,
    pub(super) title: String,
    pub(super) notes: String,
    pub(super) due: String,
    pub(super) priority: u32,
    pub(super) repeat: bool,
    pub(super) unit: RepeatUnit,
    pub(super) interval: u32,
    pub(super) weekdays: [bool; 7],
    pub(super) ending: EndChoice,
    pub(super) count: u32,
    pub(super) after_weeks: bool,
    pub(super) until: String,
    pub(super) finance_enabled: bool,
    pub(super) finance_kind: FlowKind,
    pub(super) finance_amount: String,
    pub(super) finance_category: String,
}

impl Form {
    pub(super) fn new(due: Option<Date>, today: Date) -> Self {
        Self {
            date_choice: if due.is_some() {
                DateChoice::Date
            } else {
                DateChoice::None
            },
            in_days: 1,
            title: String::new(),
            notes: String::new(),
            due: due.map(|d| d.to_string()).unwrap_or_default(),
            priority: 5,
            repeat: false,
            unit: RepeatUnit::Days,
            interval: 1,
            weekdays: std::array::from_fn(|n| {
                n == due.unwrap_or(today).weekday().num_days_from_monday() as usize
            }),
            ending: EndChoice::Never,
            count: 5,
            after_weeks: false,
            until: today.to_string(),
            finance_enabled: false,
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
        self.unit = match &rule.frequency {
            Frequency::Days => RepeatUnit::Days,
            Frequency::Weeks { weekdays } => {
                self.weekdays = std::array::from_fn(|n| weekdays.contains(&(n as u32)));
                RepeatUnit::Weeks
            }
            Frequency::Months => RepeatUnit::Months,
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
        let rule = (self.repeat && allow_rule)
            .then(|| self.repeat_rule())
            .transpose()?;
        let finance = if self.finance_enabled {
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
            priority: self.priority,
            rule,
            finance,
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
    pub(super) form: Form,
    pub(super) original: Form,
    pub(super) series_rule: Option<Rule>,
    pub(super) future: bool,
    pub(super) focus: bool,
    pub(super) delete: bool,
    pub(super) delete_future: bool,
    pub(super) error: Option<String>,
    pub(super) due_input: components::DateInput,
    pub(super) until_input: components::DateInput,
    pub(super) repeat_panel_open: bool,
    pub(super) schedule_draft: Option<Form>,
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
        form.finance_enabled = expand_finance;
        let due_input = components::DateInput::from_text(&form.due, today);
        let until_input = components::DateInput::from_text(&form.until, today);
        Self {
            id: None,
            original: form.clone(),
            form,
            series_rule: None,
            future: false,
            focus: true,
            delete: false,
            delete_future: false,
            error: None,
            due_input,
            until_input,
            repeat_panel_open: false,
            schedule_draft: None,
        }
    }

    pub(super) fn edit(id: Id, store: &Store, today: Date) -> Self {
        let task = &store.tasks[&id];
        let mut e = Self::new(task.due, today);
        e.form = Form::new(task.due, today);
        e.id = Some(id);
        e.form.title = task.title.clone();
        e.form.notes = task.notes.clone();
        e.form.priority = task.priority;
        if let Some(finance) = &task.finance {
            e.form.finance_enabled = true;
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

    pub(super) fn changed(&self) -> bool {
        let mut baseline = self.original.clone();
        if self.future
            && let Some(series_rule) = &self.series_rule
        {
            baseline.set_rule(series_rule);
        }
        let allow_rule = self.series_rule.is_none() || self.future;
        let common_same = self.form.date_choice == baseline.date_choice
            && (self.form.date_choice != DateChoice::Offset
                || self.form.in_days == baseline.in_days)
            && self.form.title == baseline.title
            && self.form.notes == baseline.notes
            && self.form.due == baseline.due
            && self.form.priority == baseline.priority
            && self.form.finance_enabled == baseline.finance_enabled
            && (!self.form.finance_enabled
                || (self.form.finance_kind == baseline.finance_kind
                    && self.form.finance_amount == baseline.finance_amount
                    && self.form.finance_category == baseline.finance_category));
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
        components::field_label(
            ui,
            if self.form.repeat && allow_rule {
                "Starts On"
            } else {
                "Due Date"
            },
        );
        let mut index = DateChoice::ALL
            .iter()
            .position(|choice| *choice == self.form.date_choice)
            .unwrap_or(0);
        components::menu(
            ui,
            "due_choice",
            &mut index,
            &DateChoice::ALL.map(DateChoice::label),
        );
        let choice = DateChoice::ALL[index];
        if choice != self.form.date_choice {
            self.form.choose_date(choice, today);
        }
        match choice {
            DateChoice::Date => {
                if self.due_input.storage_text() != self.form.due {
                    self.due_input = components::DateInput::from_text(&self.form.due, today);
                }
                self.due_input.show(ui, "due_date", today);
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
            components::date_caption(ui, date, (choice == DateChoice::Offset).then_some(today));
        }
    }

    fn show_delete_scope(&mut self, ui: &mut Ui, pending: bool, command: &mut Option<Command>) {
        use components::{ButtonKind, action};
        ui.heading("Delete Recurring Task");
        let (_, footer) = components::scroll_dialog_body(ui, "confirmation", |ui| {
            components::balanced_label(
                ui,
                "Choose which occurrences to delete. Future deletion preserves completed and individually edited later occurrences.",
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
                    *command = Some(Command::Remove(id, self.delete_future));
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

    fn finance_controls(&mut self, ui: &mut Ui, categories: &[String]) {
        if !self.form.finance_enabled {
            return;
        }
        ui.horizontal(|ui| {
            components::field_label(ui, "Amount");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::action(ui, "Remove Amount", components::ButtonKind::Secondary)
                    .clicked()
                {
                    self.form.finance_enabled = false;
                    self.form.finance_amount.clear();
                    self.form.finance_category.clear();
                }
            });
        });
        if !self.form.finance_enabled {
            return;
        }
        ui.horizontal(|ui| {
            if components::selectable_with_icon(
                ui,
                self.form.finance_kind == FlowKind::Expense,
                components::Icon::Minus,
                RED,
                "Expense",
            )
            .clicked()
            {
                self.form.finance_kind = FlowKind::Expense;
            }
            if components::selectable_with_icon(
                ui,
                self.form.finance_kind == FlowKind::Income,
                components::Icon::Plus,
                FINANCE_POSITIVE,
                "Income",
            )
            .clicked()
            {
                self.form.finance_kind = FlowKind::Income;
            }
            ui.add_space(6.0);
            ui.label(strong_text("$", 14.0).color(MUTED));
            let resp = ui.add(
                TextEdit::singleline(&mut self.form.finance_amount)
                    .hint_text("0.00")
                    .desired_width(120.0)
                    .margin(vec2(12.0, 11.0)),
            );
            components::focus_radius(ui.ctx(), resp.id, CONTROL_RADIUS);
        });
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
        if self.form.title.trim().is_empty() && self.error.as_deref() == Some("Enter a task title.")
        {
            ui.colored_label(RED, "A title is required to save.");
        }
        let allow_rule = self.series_rule.is_none() || self.future;
        self.date_controls(ui, today, allow_rule);
        if allow_rule {
            self.repeat_controls(ui, today);
        } else {
            self.repeat_panel_open = false;
        }
        let overdue = parse_date(&self.form.due).is_ok_and(|date| date < today);
        ui.horizontal(|ui| {
            components::priority_field(ui, &mut self.form.priority, overdue);
            if !self.form.finance_enabled {
                ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                    if components::action_with_icon(
                        ui,
                        components::Icon::Plus,
                        "Add Amount",
                        components::ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        self.form.finance_enabled = true;
                    }
                });
            }
        });
        self.finance_controls(ui, categories);
        components::text_field(
            ui,
            "Notes",
            &mut self.form.notes,
            components::TextField::Multiline { rows: 2 },
        );
        if let Some(error) = &self.error {
            let invalid_date = (self.form.date_choice == DateChoice::Date
                && self.due_input.value().is_none())
                || (self.form.repeat
                    && self.form.ending == EndChoice::Date
                    && self.until_input.value().is_none());
            if error != "Enter a task title."
                && !(invalid_date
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
            ui.heading(if self.id.is_some() {
                "Edit Task"
            } else {
                "New Task"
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
                    let label = if self.id.is_some() {
                        "Save Changes"
                    } else {
                        "Add Task"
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
                                    *command = Some(Command::Remove(id, false));
                                }
                            }
                        });
                    }
                });
            });
            if cancel {
                *close = true;
            } else if save && command.is_none() && !self.delete {
                match self.form.draft(self.series_rule.is_none() || self.future) {
                    Ok(draft) => {
                        *command = Some(if let Some(id) = self.id {
                            Command::Edit(id, draft, self.future)
                        } else {
                            Command::Add(draft)
                        });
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
            let recover = !matches!(command, Command::Remove(..)) || editor.changed();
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

        // Render one frame with the Repeat popup open, then press Ctrl+Enter.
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

        // Once the Repeat popup is closed, Ctrl+Enter saves as expected.
        editor.repeat_panel_open = false;
        editor.schedule_draft = None;
        let _ = run(&mut editor, vec![]);
        let (close, command) = run(&mut editor, vec![ctrl_enter]);
        assert!(!close);
        assert!(matches!(command, Some(Command::Add(_))));
    }

    #[test]
    fn weekly_weekdays_smart_swap_and_lock_starts_on_day() {
        // 2026-11-24 is Tuesday (index 1); 2026-11-26 is Thursday (index 3).
        let tue = Date::from_ymd_opt(2026, 11, 24).unwrap();
        let thu = Date::from_ymd_opt(2026, 11, 26).unwrap();

        // Changing due date before enabling repeat swaps the seeded weekday.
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

        // With repeat active and only one weekday selected, changing Starts On swaps it.
        form.repeat = true;
        form.unit = RepeatUnit::Weeks;
        form.choose_date(DateChoice::Today, tue);
        assert_eq!(
            form.weekdays,
            [false, true, false, false, false, false, false]
        );

        // With multiple weekdays selected, changing Starts On keeps old days and adds new day.
        form.weekdays[4] = true; // Tue + Fri
        form.in_days = 2; // Thu
        form.choose_date(DateChoice::Offset, tue);
        assert_eq!(
            form.weekdays,
            [false, true, false, true, true, false, false]
        );
    }

    #[test]
    fn weekly_after_weeks_summary_draft_and_edit_remaining_weeks() {
        // 2026-11-26 is Thursday (index 3).
        let thu = Date::from_ymd_opt(2026, 11, 26).unwrap();
        let mut form = Form::new(Some(thu), thu);
        form.title = "Gym".into();
        form.repeat = true;
        form.unit = RepeatUnit::Weeks;
        form.weekdays = [true, false, false, true, false, false, false]; // Mon, Thu
        form.ending = EndChoice::Count;
        form.count = 3;
        form.after_weeks = true;

        assert_eq!(form.schedule_summary(), "Mon, Thu · 3 weeks");
        let draft = form.draft(true).unwrap();
        assert_eq!(draft.rule.as_ref().unwrap().ending, Ending::Weeks(3));

        // Verify Editor::edit computes remaining weeks when editing a later occurrence.
        let mut store = Store::default();
        store.add(&draft).unwrap();
        store
            .ensure(Date::from_ymd_opt(2026, 12, 31).unwrap())
            .unwrap();
        let mut occs: Vec<_> = store.tasks.values().collect();
        occs.sort_by_key(|t| t.occurrence.as_ref().unwrap().index);
        // Week 0: Thu Nov 26 (idx 0); Week 1: Mon Nov 30 (idx 1), Thu Dec 3 (idx 2);
        // Week 2: Mon Dec 7 (idx 3), Thu Dec 10 (idx 4).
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
        // 2026-11-24 is Tuesday (weekday); 2026-11-28 is Saturday (weekend).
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
        // Clicking locked Tue must not uncheck it.
        click(&mut form, label_pos(&out, "Tue"));
        assert!(form.weekdays[1]);
        // Clicking disabled Weekends must not change weekdays.
        click(&mut form, label_pos(&out, "Weekends"));
        assert_eq!(
            form.weekdays,
            [false, true, false, false, false, false, false]
        );
        // Clicking enabled Weekdays selects Mon–Fri.
        click(&mut form, label_pos(&out, "Weekdays"));
        assert_eq!(form.weekdays, [true, true, true, true, true, false, false]);

        // On a Saturday start, Weekdays is disabled and Weekends works.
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
        // Tue is locked, Wed is selected and toggleable, Thu is unselected.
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

        // Hovering a selected day must darken via PRIMARY_HOVER, never lighten to HOVER.
        render(vec![Event::PointerMoved(wed)]);
        let wed_hovered = render(vec![]);
        assert_eq!(button_fills(&wed_hovered, wed), vec![PRIMARY_HOVER]);

        // Pressing a selected day uses PRIMARY_PRESSED.
        render(vec![Event::PointerButton {
            pos: wed,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        let wed_pressed = render(vec![]);
        assert_eq!(button_fills(&wed_pressed, wed), vec![PRIMARY_PRESSED]);

        // Release pointer on Wed, then move to unselected Thu -> HOVER.
        render(vec![Event::PointerButton {
            pos: wed,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        render(vec![Event::PointerMoved(thu)]);
        let thu_hovered = render(vec![]);
        assert_eq!(button_fills(&thu_hovered, thu), vec![HOVER]);

        // Hovering locked Tue keeps ACCENT.
        render(vec![Event::PointerMoved(tue_pos)]);
        let tue_hovered = render(vec![]);
        assert_eq!(button_fills(&tue_hovered, tue_pos), vec![ACCENT]);
    }
}
