#[cfg(test)]
use super::ERROR_FILL;
use super::{
    ACCENT, ButtonKind, CONTROL_RADIUS, INK, LINE, MUTED, ON_ACCENT, PICKER_GAP, PeriodAction, RED,
    SELECTION, StepDelta, action, period_action, picker_frame,
    segmented_input::{
        SegmentKeyEvents, SegmentSpec, focus_segment, segment_key_events, segment_stepper,
        segmented_frame, segmented_frame_compact, show_segment, strip_separator_text,
    },
    strong_text, surface,
};
use crate::ui::motion;
use chrono::{Datelike, Duration, Local, Months, NaiveDate};
use eframe::egui::*;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(crate) struct DateInputInlineResponse {
    pub(crate) has_focus: bool,
    pub(crate) lost_focus: bool,
    pub(crate) popup_open: bool,
}

pub(crate) struct DateInput {
    day: String,
    month: String,
    year: String,
    viewed_month: NaiveDate,
}

impl DateInput {
    pub(crate) fn new(date: NaiveDate) -> Self {
        let mut input = Self {
            day: String::new(),
            month: String::new(),
            year: String::new(),
            viewed_month: crate::model::month(date),
        };
        input.set(date);
        input
    }

    pub(crate) fn from_text(text: &str, today: NaiveDate) -> Self {
        if let Ok(date) = NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
            && (1..=9999).contains(&date.year())
        {
            return Self::new(date);
        }
        let mut input = Self::new(today);
        let parts: Vec<_> = text.split('/').collect();
        if parts.len() == 3 {
            input.day = parts[0].into();
            input.month = parts[1].into();
            input.year = parts[2].into();
        } else {
            input.day = text.into();
            input.month.clear();
            input.year.clear();
        }
        input
    }

    pub(crate) fn storage_text(&self) -> String {
        self.value()
            .map(|date| date.to_string())
            .unwrap_or_else(|| format!("{}/{}/{}", self.day, self.month, self.year))
    }

    pub(crate) fn invalid_example() -> Self {
        let mut input = Self::new(Local::now().date_naive());
        input.day = "31".into();
        input.month = "Feb".into();
        input
    }

    pub(crate) fn value(&self) -> Option<NaiveDate> {
        let month = parse_month(&self.month)?;
        let year = parse_year(&self.year)?;
        NaiveDate::from_ymd_opt(year, month, parse_day(&self.day)?)
    }

    pub(crate) fn set(&mut self, date: NaiveDate) {
        self.day = format_day(date.day());
        self.month = format_month(date.month());
        self.year = format_year(date.year());
        self.viewed_month = crate::model::month(date);
    }

    pub(crate) fn focus_day(&self, ui: &Ui, id: &str) {
        let day_id = ui.make_persistent_id(id).with("day");
        focus_segment(ui.ctx(), day_id, &self.day);
    }

    fn resolved_year(&self, today: NaiveDate) -> i32 {
        parse_year(&self.year).unwrap_or_else(|| today.year())
    }

    fn resolved_month(&self, today: NaiveDate) -> u32 {
        parse_month(&self.month).unwrap_or_else(|| today.month())
    }

    fn clamped_day(&self, max_day: u32, today: NaiveDate) -> u32 {
        self.day
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&day| day >= 1)
            .unwrap_or_else(|| today.day())
            .min(max_day)
    }

    fn step_day(&mut self, dir: i32, today: NaiveDate) {
        let year = self.resolved_year(today);
        let month = self.resolved_month(today);
        let max_day = days_in_month(year, month);
        let current = self.clamped_day(max_day, today);
        let next = ((current as i32 - 1 + dir).rem_euclid(max_day as i32) + 1) as u32;
        self.day = format_day(next);
        self.month = format_month(month);
        self.year = format_year(year);
    }

    fn step_month(&mut self, dir: i32, today: NaiveDate) {
        let year = self.resolved_year(today);
        let current = self.resolved_month(today);
        let next = ((current as i32 - 1 + dir).rem_euclid(12) + 1) as u32;
        let max_day = days_in_month(year, next);
        self.day = format_day(self.clamped_day(max_day, today));
        self.month = format_month(next);
        self.year = format_year(year);
    }

    fn step_year(&mut self, dir: i32, today: NaiveDate) {
        let current = self.resolved_year(today);
        let next = (current + dir).clamp(1, 9999);
        let month = self.resolved_month(today);
        let max_day = days_in_month(next, month);
        self.day = format_day(self.clamped_day(max_day, today));
        self.month = format_month(month);
        self.year = format_year(next);
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, id: &str, today: NaiveDate) {
        self.show_with_overdue(ui, id, today, true);
    }

    pub(crate) fn show_with_overdue(
        &mut self,
        ui: &mut Ui,
        id: &str,
        today: NaiveDate,
        overdue_past: bool,
    ) {
        self.show_inner(ui, id, today, overdue_past, true);
    }

    pub(crate) fn show_inline(
        &mut self,
        ui: &mut Ui,
        id: &str,
        today: NaiveDate,
    ) -> DateInputInlineResponse {
        self.show_inner(ui, id, today, false, false)
    }

    fn show_inner(
        &mut self,
        ui: &mut Ui,
        id: &str,
        today: NaiveDate,
        overdue_past: bool,
        show_caption: bool,
    ) -> DateInputInlineResponse {
        ui.push_id(id, |ui| {
            let before = self.value();
            let invalid = before.is_none();
            let popup_id = ui.make_persistent_id("calendar_popup");
            let mut has_focus = false;
            let mut lost_focus = false;
            let compact = !show_caption;
            let frame_style = if compact {
                segmented_frame_compact(invalid)
            } else {
                segmented_frame(invalid)
            };
            let (day_w, month_w, year_w) = if compact {
                (26.0, 38.0, 44.0)
            } else {
                (44.0, 64.0, 70.0)
            };
            let frame = frame_style.show(ui, |ui| {
                if compact {
                    ui.spacing_mut().interact_size.y = 32.0;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let day_id = ui.make_persistent_id("day");
                    let month_id = ui.make_persistent_id("month");
                    let year_id = ui.make_persistent_id("year");
                    let focused_before = ui.ctx().memory(|m| m.focused());
                    let SegmentKeyEvents {
                        has_text_input,
                        separator_pressed: slash_pressed,
                        backspace_pressed,
                        ..
                    } = segment_key_events(ui, "/", Key::Slash);
                    let month_was_empty = self.month.is_empty();
                    let year_was_empty = self.year.is_empty();

                    if slash_pressed && focused_before == Some(month_id) {
                        strip_separator_text(ui, "/");
                    }

                    let popup_open = Popup::is_id_open(ui.ctx(), popup_id);
                    let day_response = show_segment(
                        ui,
                        &mut self.day,
                        SegmentSpec {
                            id: day_id,
                            label: "Day",
                            hint: "DD",
                            width: day_w,
                            compact,
                            numeric_only: true,
                            char_limit: None,
                            normalize: normalize_day,
                        },
                    );
                    ui.colored_label(MUTED, "/");
                    let month_response = show_segment(
                        ui,
                        &mut self.month,
                        SegmentSpec {
                            id: month_id,
                            label: "Month",
                            hint: "MMM",
                            width: month_w,
                            compact,
                            numeric_only: false,
                            char_limit: None,
                            normalize: normalize_month,
                        },
                    );
                    ui.colored_label(MUTED, "/");
                    let year_response = show_segment(
                        ui,
                        &mut self.year,
                        SegmentSpec {
                            id: year_id,
                            label: "Year",
                            hint: "YYYY",
                            width: year_w,
                            compact,
                            numeric_only: true,
                            char_limit: None,
                            normalize: normalize_year,
                        },
                    );

                    match segment_stepper(
                        ui,
                        &day_response,
                        true,
                        true,
                        "Increase Day",
                        "Decrease Day",
                        popup_open,
                    ) {
                        StepDelta::Up => self.step_day(1, today),
                        StepDelta::Down => self.step_day(-1, today),
                        StepDelta::None => {}
                    }

                    match segment_stepper(
                        ui,
                        &month_response,
                        true,
                        true,
                        "Increase Month",
                        "Decrease Month",
                        popup_open,
                    ) {
                        StepDelta::Up => self.step_month(1, today),
                        StepDelta::Down => self.step_month(-1, today),
                        StepDelta::None => {}
                    }

                    let resolved_year = self.resolved_year(today);
                    match segment_stepper(
                        ui,
                        &year_response,
                        resolved_year < 9999,
                        resolved_year > 1,
                        "Increase Year",
                        "Decrease Year",
                        popup_open,
                    ) {
                        StepDelta::Up => self.step_year(1, today),
                        StepDelta::Down => self.step_year(-1, today),
                        StepDelta::None => {}
                    }

                    if slash_pressed && focused_before == Some(day_id) && is_valid_day(&self.day) {
                        normalize_day(&mut self.day);
                        focus_segment(ui.ctx(), month_id, &self.month);
                    } else if slash_pressed
                        && focused_before == Some(month_id)
                        && is_valid_month(&self.month)
                    {
                        normalize_month(&mut self.month);
                        focus_segment(ui.ctx(), year_id, &self.year);
                    } else if day_response.changed()
                        && has_text_input
                        && should_advance_day(&self.day)
                    {
                        normalize_day(&mut self.day);
                        focus_segment(ui.ctx(), month_id, &self.month);
                    } else if month_response.changed()
                        && has_text_input
                        && should_advance_month(&self.month)
                    {
                        normalize_month(&mut self.month);
                        focus_segment(ui.ctx(), year_id, &self.year);
                    } else if backspace_pressed && focused_before == Some(year_id) && year_was_empty
                    {
                        focus_segment(ui.ctx(), month_id, &self.month);
                    } else if backspace_pressed
                        && focused_before == Some(month_id)
                        && month_was_empty
                    {
                        focus_segment(ui.ctx(), day_id, &self.day);
                    }

                    let button = if compact {
                        let (btn_rect, resp) =
                            ui.allocate_exact_size(vec2(30.0, 32.0), Sense::click());
                        super::focus_radius(ui.ctx(), resp.id, CONTROL_RADIUS.saturating_sub(3));
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                btn_rect,
                                CONTROL_RADIUS.saturating_sub(3),
                                super::HOVER,
                            );
                        }
                        resp.on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Choose Date from Calendar")
                    } else {
                        action(ui, "  ", ButtonKind::Quiet)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Choose Date from Calendar")
                    };
                    button.widget_info(|| {
                        WidgetInfo::labeled(
                            Role::Button,
                            ui.is_enabled(),
                            "Choose Date from Calendar",
                        )
                    });
                    let icon_color = motion::icon_colour(
                        ui.ctx(),
                        button.id.with("icon"),
                        button.hovered() || button.has_focus(),
                    );
                    super::icons::paint_scaled(
                        ui.painter(),
                        super::Icon::Calendar,
                        button.rect.center(),
                        if compact { 1.15 } else { 1.45 },
                        super::IconWeight::Regular,
                        icon_color,
                    );
                    has_focus = day_response.has_focus()
                        || month_response.has_focus()
                        || year_response.has_focus()
                        || button.has_focus();
                    lost_focus = (day_response.lost_focus()
                        || month_response.lost_focus()
                        || year_response.lost_focus()
                        || button.lost_focus())
                        && !has_focus;
                    button
                })
                .inner
            });
            let button = frame.inner;
            if self.value() != before
                && let Some(date) = self.value()
            {
                self.viewed_month = crate::model::month(date);
            }
            if button.clicked()
                && !Popup::is_id_open(ui.ctx(), popup_id)
                && let Some(date) = self.value()
            {
                self.viewed_month = crate::model::month(date);
            }
            let escape_pressed = ui.input(|input| input.key_pressed(Key::Escape));
            if let Some(popup) = Popup::menu(&button)
                .id(popup_id)
                .anchor(frame.response.rect)
                .gap(PICKER_GAP)
                .frame(picker_frame(ui).stroke(Stroke::new(1.0, LINE)))
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.calendar(ui, today))
            {
                super::keep_popup_above_modal(ui, popup_id);
                if popup.inner || (popup.response.should_close() && escape_pressed) {
                    button.request_focus();
                }
            }
            if show_caption {
                if let Some(date) = self.value() {
                    super::date_caption_with_overdue(ui, date, Some(today), overdue_past);
                } else {
                    super::balanced_label(
                        ui,
                        RichText::new(
                            "Enter a valid day, month and year (1–9999), or choose a date.",
                        )
                        .color(RED),
                    );
                }
            }
            DateInputInlineResponse {
                has_focus,
                lost_focus,
                popup_open: Popup::is_id_open(ui.ctx(), popup_id),
            }
        })
        .inner
    }

    fn calendar(&mut self, ui: &mut Ui, today: NaiveDate) -> bool {
        const GRID_WIDTH: f32 = 7.0 * 40.0 + 6.0 * 4.0;
        let mut picked = false;
        ui.allocate_ui_with_layout(
            vec2(GRID_WIDTH, super::ACTION_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                let previous = self
                    .viewed_month
                    .checked_sub_months(Months::new(1))
                    .filter(|date| date.year() >= 1);
                ui.add_enabled_ui(previous.is_some(), |ui| {
                    if period_action(
                        ui,
                        PeriodAction::Previous,
                        ButtonKind::Quiet,
                        "Previous Month",
                    )
                    .clicked()
                        && let Some(previous) = previous
                    {
                        self.viewed_month = previous;
                    }
                });
                let heading_width = (ui.available_width() - super::ACTION_HEIGHT - 10.0).max(1.0);
                ui.add_sized(
                    [heading_width, super::ACTION_HEIGHT],
                    Label::new(
                        strong_text(self.viewed_month.format("%B %Y").to_string(), 15.0).color(INK),
                    ),
                );
                let next = self
                    .viewed_month
                    .checked_add_months(Months::new(1))
                    .filter(|date| date.year() <= 9999);
                ui.add_enabled_ui(next.is_some(), |ui| {
                    if period_action(ui, PeriodAction::Next, ButtonKind::Quiet, "Next Month")
                        .clicked()
                        && let Some(next) = next
                    {
                        self.viewed_month = next;
                    }
                });
            },
        );
        let selected = self.value();
        let first = self.viewed_month
            - Duration::days(self.viewed_month.weekday().num_days_from_monday() as i64);
        Grid::new("calendar_grid")
            .spacing(vec2(4.0, 4.0))
            .show(ui, |ui| {
                for name in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] {
                    ui.add_sized(
                        [40.0, 26.0],
                        Label::new(RichText::new(name).color(MUTED).size(12.0)),
                    );
                }
                ui.end_row();
                for offset in 0..42 {
                    let date = first + Duration::days(offset);
                    let is_selected = selected == Some(date);
                    let is_today = date == today;
                    let fill = if is_selected {
                        SELECTION
                    } else if is_today {
                        ACCENT
                    } else {
                        Color32::TRANSPARENT
                    };
                    let color = if is_today && !is_selected {
                        ON_ACCENT
                    } else if date.month() == self.viewed_month.month() {
                        INK
                    } else {
                        MUTED
                    };

                    ui.push_id(date, |ui| {
                        ui.add_enabled_ui((1..=9999).contains(&date.year()), |ui| {
                            let response = surface(ui, fill, |ui| {
                                let label = if is_today {
                                    strong_text(date.day().to_string(), 15.0).color(color)
                                } else {
                                    RichText::new(date.day().to_string()).color(color)
                                };
                                ui.add_sized(
                                    [40.0, 36.0],
                                    Button::new(label).fill(Color32::TRANSPARENT),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                            });
                            if is_today && is_selected {
                                ui.painter().rect_stroke(
                                    response.rect,
                                    CONTROL_RADIUS,
                                    Stroke::new(1.5, ACCENT),
                                    StrokeKind::Inside,
                                );
                            }
                            if response.clicked() {
                                self.set(date);
                                picked = true;
                                ui.close();
                            }
                        });
                    });
                    if offset % 7 == 6 {
                        ui.end_row();
                    }
                }
            });
        picked
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|date| date.pred_opt())
        .map(|date| date.day())
        .unwrap_or(31)
}

fn format_day(day: u32) -> String {
    format!("{day:02}")
}

fn format_month(month: u32) -> String {
    MONTHS[(month - 1) as usize].into()
}

fn format_year(year: i32) -> String {
    format!("{year:04}")
}

fn parse_day(day: &str) -> Option<u32> {
    day.trim()
        .parse::<u32>()
        .ok()
        .filter(|day| (1..=31).contains(day))
}

fn normalize_day(day: &mut String) {
    if let Some(d) = parse_day(day) {
        *day = format_day(d);
    }
}

fn is_valid_day(day: &str) -> bool {
    parse_day(day).is_some()
}

fn should_advance_day(day: &str) -> bool {
    let trimmed = day.trim();
    trimmed.len() == 2 && is_valid_day(trimmed)
}

fn parse_month(month: &str) -> Option<u32> {
    let trimmed = month.trim();
    trimmed
        .parse::<u32>()
        .ok()
        .filter(|month| (1..=12).contains(month))
        .or_else(|| {
            MONTHS
                .iter()
                .position(|name| name.eq_ignore_ascii_case(trimmed))
                .map(|index| index as u32 + 1)
        })
}

fn normalize_month(month: &mut String) {
    if let Some(m) = parse_month(month) {
        *month = format_month(m);
    }
}

fn is_valid_month(month: &str) -> bool {
    parse_month(month).is_some()
}

fn should_advance_month(month: &str) -> bool {
    let trimmed = month.trim();
    let is_two_digit_numeric = trimmed.len() == 2
        && trimmed
            .parse::<u32>()
            .ok()
            .is_some_and(|month| (1..=12).contains(&month));
    let is_three_letter_name =
        trimmed.len() == 3 && MONTHS.iter().any(|name| name.eq_ignore_ascii_case(trimmed));
    is_two_digit_numeric || is_three_letter_name
}

fn parse_year(year: &str) -> Option<i32> {
    year.trim()
        .parse::<i32>()
        .ok()
        .filter(|year| (1..=9999).contains(year))
}

fn normalize_year(year: &mut String) {
    if let Some(y) = parse_year(year) {
        *year = format_year(y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(input: &mut DateInput, ctx: &Context, events: Vec<Event>) -> FullOutput {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 650.0))),
                events,
                ..Default::default()
            },
            |ui| {
                input.show(
                    ui,
                    "test_date",
                    NaiveDate::from_ymd_opt(2026, 11, 18).unwrap(),
                )
            },
        );
        output.textures_delta.clear();
        output
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn date_segments_validate_without_changing_invalid_text() {
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        input.day = "29".into();
        input.month = "02".into();
        assert!(input.value().is_none());
        input.year = "2028".into();
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 29));
        input.month = "fEb".into();
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 29));
        for (day, month, year) in [
            ("31", "Feb", "2028"),
            ("311", "Nov", "2026"),
            ("20", "Nov", "10000"),
            ("", "Nov", "2026"),
            ("1", "13", "2026"),
            ("1", "Jan", "0"),
        ] {
            input.day = day.into();
            input.month = month.into();
            input.year = year.into();
            assert!(input.value().is_none());
            assert_eq!(
                (&*input.day, &*input.month, &*input.year),
                (day, month, year)
            );
        }
    }

    #[test]
    fn typing_and_calendar_selection_share_one_date() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        for (text, rejected) in [("20", Some("29d")), ("Feb", None), ("2028", Some("202x"))] {
            if let Some(rejected) = rejected {
                frame(&mut input, &ctx, vec![Event::Paste(rejected.into())]);
                assert!(input.value().is_some());
            }
            frame(&mut input, &ctx, vec![Event::Text(text.into())]);
            frame(&mut input, &ctx, vec![]);
        }
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 20));
        assert_eq!(
            input.viewed_month,
            NaiveDate::from_ymd_opt(2028, 2, 1).unwrap()
        );
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![key(Key::Enter)]);
        for _ in 0..20 {
            frame(&mut input, &ctx, vec![]);
        }
        let output = frame(&mut input, &ctx, vec![]);
        fn text_center(shape: &Shape, label: &str) -> Option<Pos2> {
            match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_center(shape, label)),
                _ => None,
            }
        }
        let pos = output
            .shapes
            .iter()
            .find_map(|clipped| text_center(&clipped.shape, "29"))
            .expect("calendar should show February's leap day");
        assert!(
            output
                .shapes
                .iter()
                .all(|clipped| text_center(&clipped.shape, "Today").is_none()),
            "calendar popup should not show a Today button"
        );
        frame(&mut input, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                &mut input,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 29));
        assert_eq!(
            (&*input.day, &*input.month, &*input.year),
            ("29", "Feb", "2028")
        );
    }

    #[test]
    fn calendar_popup_returns_focus_to_trigger_on_escape_and_selection() {
        fn text_center(shape: &Shape, label: &str) -> Option<Pos2> {
            match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_center(shape, label)),
                _ => None,
            }
        }

        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        for _ in 0..4 {
            frame(&mut input, &ctx, vec![key(Key::Tab)]);
        }
        let button_id = ctx
            .memory(|m| m.focused())
            .expect("calendar trigger button should be focused");

        frame(&mut input, &ctx, vec![key(Key::Enter)]);
        frame(&mut input, &ctx, vec![]);
        assert!(Popup::is_any_open(&ctx));
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        assert_ne!(ctx.memory(|m| m.focused()), Some(button_id));

        frame(&mut input, &ctx, vec![key(Key::Escape)]);
        frame(&mut input, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert_eq!(ctx.memory(|m| m.focused()), Some(button_id));

        frame(&mut input, &ctx, vec![key(Key::Enter)]);
        frame(&mut input, &ctx, vec![]);
        let output = frame(&mut input, &ctx, vec![]);
        assert!(Popup::is_any_open(&ctx));
        let pos = output
            .shapes
            .iter()
            .find_map(|clipped| text_center(&clipped.shape, "15"))
            .expect("calendar should show day 15");
        frame(&mut input, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                &mut input,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        frame(&mut input, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 11, 15));
        assert_eq!(ctx.memory(|m| m.focused()), Some(button_id));
    }

    #[test]
    fn auto_advance_requires_two_digits_or_three_letter_month_and_stays_in_year() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).expect("day should be focused");

        frame(&mut input, &ctx, vec![Event::Text("2".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));

        frame(&mut input, &ctx, vec![Event::Text("4".into())]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx
            .memory(|m| m.focused())
            .expect("month should be focused");
        assert_ne!(month_id, day_id);
        assert_eq!(input.day, "24");

        frame(&mut input, &ctx, vec![Event::Text("0".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![Event::Text("5".into())]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).expect("year should be focused");
        assert_ne!(year_id, month_id);
        assert_eq!(input.month, "May");

        frame(&mut input, &ctx, vec![Event::Text("2029".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(year_id));
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2029, 5, 24));
    }

    #[test]
    fn slash_advances_valid_single_digit_segments_without_inserting_slash() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).expect("day should be focused");

        frame(&mut input, &ctx, vec![Event::Text("4".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));

        frame(&mut input, &ctx, vec![Event::Text("/".into())]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx
            .memory(|m| m.focused())
            .expect("month should be focused");
        assert_ne!(month_id, day_id);
        assert_eq!(input.day, "04");

        frame(&mut input, &ctx, vec![Event::Text("2".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![Event::Text("/".into())]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).expect("year should be focused");
        assert_ne!(year_id, month_id);
        assert_eq!(input.month, "Feb");
    }

    #[test]
    fn invalid_segments_do_not_advance_and_have_no_rail_boxes() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).expect("day should be focused");

        frame(&mut input, &ctx, vec![Event::Text("32".into())]);
        let output = frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));
        assert!(input.value().is_none());

        frame(&mut input, &ctx, vec![Event::Text("/".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));

        fn has_rect_fill(shape: &Shape, fill: Color32) -> bool {
            match shape {
                Shape::Rect(rect) => rect.fill == fill,
                Shape::Vec(shapes) => shapes.iter().any(|s| has_rect_fill(s, fill)),
                _ => false,
            }
        }
        assert!(
            output
                .shapes
                .iter()
                .any(|c| has_rect_fill(&c.shape, ERROR_FILL)),
            "invalid date input should render ERROR_FILL container"
        );
        assert!(
            output
                .shapes
                .iter()
                .all(|c| !has_rect_fill(&c.shape, super::super::RAIL)),
            "invalid date input should not render inner RAIL text-edit boxes"
        );
    }

    #[test]
    fn backspace_on_empty_segment_moves_focus_backward() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).unwrap();
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx.memory(|m| m.focused()).unwrap();
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).unwrap();

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(input.year, "");
        assert_eq!(ctx.memory(|m| m.focused()), Some(year_id));

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(input.month, "");
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));
    }

    #[test]
    fn pasting_complete_valid_segment_auto_advances() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).unwrap();

        frame(&mut input, &ctx, vec![Event::Paste("24".into())]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx.memory(|m| m.focused()).unwrap();
        assert_ne!(month_id, day_id);

        frame(&mut input, &ctx, vec![Event::Paste("Mar".into())]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).unwrap();
        assert_ne!(year_id, month_id);
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 3, 24));
    }

    #[test]
    fn date_input_hover_steppers_wrap_and_clamp_per_segment_and_hide_during_popup() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        super::super::configure(&ctx);
        let today = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        let mut input = DateInput::new(today);
        let run = |input: &mut DateInput, events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(480.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add_space(32.0);
                    input.show(ui, "date", today);
                },
            );
            output.textures_delta.clear();
            output
        };

        let output = run(&mut input, vec![]);
        let day_rect = crate::test_support::named_node_rect(&output, "Day");
        let month_rect = crate::test_support::named_node_rect(&output, "Month");
        let year_rect = crate::test_support::named_node_rect(&output, "Year");
        let cal_rect = crate::test_support::control_rect(&output, "Choose Date from Calendar");

        let output = run(&mut input, vec![Event::PointerMoved(day_rect.center())]);
        let inc_day = crate::test_support::control_rect(&output, "Increase Day");
        assert!(crate::test_support::find_control_rect(&output, "Increase Month").is_none());

        run(
            &mut input,
            vec![
                Event::PointerMoved(inc_day.center()),
                Event::PointerButton {
                    pos: inc_day.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: inc_day.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 1, 1));

        input.set(NaiveDate::from_ymd_opt(2026, 1, 31).unwrap());
        let output = run(&mut input, vec![Event::PointerMoved(month_rect.center())]);
        let inc_month = crate::test_support::control_rect(&output, "Increase Month");
        run(
            &mut input,
            vec![
                Event::PointerMoved(inc_month.center()),
                Event::PointerButton {
                    pos: inc_month.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: inc_month.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 2, 28));

        input.set(NaiveDate::from_ymd_opt(2024, 2, 29).unwrap());
        let output = run(&mut input, vec![Event::PointerMoved(year_rect.center())]);
        let inc_year = crate::test_support::control_rect(&output, "Increase Year");
        run(
            &mut input,
            vec![
                Event::PointerMoved(inc_year.center()),
                Event::PointerButton {
                    pos: inc_year.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: inc_year.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2025, 2, 28));

        run(&mut input, vec![Event::PointerMoved(cal_rect.center())]);
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: cal_rect.center(),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: cal_rect.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(Popup::is_any_open(&ctx));
        let output = run(&mut input, vec![Event::PointerMoved(day_rect.center())]);
        assert!(crate::test_support::find_control_rect(&output, "Increase Day").is_none());
    }

    #[test]
    fn date_input_invalid_day_clamps_consistently_and_keyboard_arrows_ignore_modifiers() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let today = NaiveDate::from_ymd_opt(2026, 5, 10).unwrap();
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 2, 15).unwrap());
        input.day = "31".into();
        input.step_day(1, today);
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 2, 1));

        let key_event = |key: Key, modifiers: Modifiers| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let run = |input: &mut DateInput, events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(480.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    input.show(ui, "date_kb", today);
                },
            );
            output.textures_delta.clear();
        };

        run(&mut input, vec![]);
        run(&mut input, vec![key_event(Key::Tab, Modifiers::NONE)]);
        run(&mut input, vec![]);
        run(&mut input, vec![key_event(Key::ArrowUp, Modifiers::SHIFT)]);
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 2, 1));

        run(&mut input, vec![key_event(Key::ArrowUp, Modifiers::NONE)]);
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 2, 2));
        assert_eq!(input.day, "02");
    }

    #[test]
    fn date_segments_normalize_valid_values_on_blur_and_keep_invalid_text() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 3, 5).unwrap());
        assert_eq!(
            (&*input.day, &*input.month, &*input.year),
            ("05", "Mar", "2026")
        );

        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![Event::Text("7".into())]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(input.day, "07");

        frame(&mut input, &ctx, vec![Event::Text("4".into())]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(input.month, "Apr");

        frame(&mut input, &ctx, vec![Event::Text("9".into())]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(input.year, "0009");

        input.day = "35".into();
        input.month = "13".into();
        input.year = "0".into();
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(
            (&*input.day, &*input.month, &*input.year),
            ("35", "13", "0")
        );
    }
}
