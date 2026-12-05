use super::super::motion;
use super::super::theme::*;
use super::super::{
    Action, galley,
    transition::{ElementId, element, task_date},
};
use super::focus_radius;
use crate::model::{Date, Event, FlowKind, Reminder, Task, Time, compact_date_parts, label};
use eframe::egui::*;

const CONTENT_INSET: f32 = 10.0;
const MONTH_INSET: f32 = 4.0;
const MONTH_CARD_RADIUS: u8 = 10;
const EDIT_INSET: f32 = 6.0;
const EDIT_SIZE: f32 = 28.0;
const EDIT_CLEARANCE: f32 = 6.0;
const FOOTER_INSET: f32 = 6.0;
const FOOTER_HEIGHT: f32 = 20.0;
const MONTH_FOOTER_HEIGHT: f32 = 16.0;
const FOOTER_GAP: f32 = 4.0;
const TITLE_MIN_HEIGHT: f32 = 20.0;
const DATE_GAP: f32 = 4.0;
const NOTES_GAP: f32 = 6.0;
const EVENT_ACCENT_WIDTH: f32 = 3.0;
const EVENT_ACCENT_GAP: f32 = 5.0;
const REMINDER_ICON_SLOT: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::ui) enum TaskView {
    Month,
    Day,
    List,
    Sidebar,
}

impl TaskView {
    pub(in crate::ui) fn salt(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Day => "day",
            Self::List => "list",
            Self::Sidebar => "sidebar",
        }
    }
}

fn card_radius(view: TaskView) -> u8 {
    if view == TaskView::Month {
        MONTH_CARD_RADIUS
    } else {
        CARD_RADIUS
    }
}

fn title_font_size(view: TaskView) -> f32 {
    if view == TaskView::Month { 13.0 } else { 14.0 }
}

fn view_inset(view: TaskView) -> f32 {
    if view == TaskView::Month {
        MONTH_INSET
    } else {
        CONTENT_INSET
    }
}

fn view_footer_height(view: TaskView) -> f32 {
    if view == TaskView::Month {
        MONTH_FOOTER_HEIGHT
    } else {
        FOOTER_HEIGHT
    }
}

struct CardLayout {
    left_inset: f32,
    text_width: f32,
    inset: f32,
    footer_height: f32,
    edit_in_footer: bool,
    show_edit: bool,
    has_repeat: bool,
    has_extra_footer: bool,
}

impl CardLayout {
    fn for_task(width: f32, task: &Task, view: TaskView) -> Self {
        let show_edit = view != TaskView::Month;
        let has_repeat = task.occurrence.is_some();
        let has_finance = task.finance.is_some();
        let edit_in_footer = show_edit && width < 120.0;
        let inset = view_inset(view);
        let right_inset = if !show_edit || edit_in_footer {
            inset
        } else {
            EDIT_CLEARANCE + EDIT_SIZE + EDIT_INSET
        };
        let footer_height = if edit_in_footer {
            EDIT_SIZE
        } else if has_repeat || has_finance {
            view_footer_height(view)
        } else {
            0.0
        };
        Self {
            left_inset: inset,
            text_width: width - inset - right_inset,
            inset,
            footer_height,
            edit_in_footer,
            show_edit,
            has_repeat,
            has_extra_footer: has_finance,
        }
    }

    fn for_event(width: f32, event: &Event, view: TaskView) -> Self {
        let inset = view_inset(view);
        let left_inset = inset + EVENT_ACCENT_WIDTH + EVENT_ACCENT_GAP;
        let has_repeat = event.occurrence.is_some();
        let has_span = event.is_multi_day();
        let footer_height = if has_repeat || has_span {
            view_footer_height(view)
        } else {
            0.0
        };
        Self {
            left_inset,
            text_width: (width - left_inset - inset).max(15.0),
            inset,
            footer_height,
            edit_in_footer: false,
            show_edit: false,
            has_repeat,
            has_extra_footer: has_span,
        }
    }

    fn for_reminder(width: f32, reminder: &Reminder, details: bool, view: TaskView) -> Self {
        let inset = view_inset(view);
        let left_inset = inset + REMINDER_ICON_SLOT;
        let has_repeat = reminder.occurrence.is_some();
        let has_footer_time = view != TaskView::Month && !details && reminder.time.is_some();
        let footer_height = if has_repeat || has_footer_time {
            view_footer_height(view)
        } else {
            0.0
        };
        Self {
            left_inset,
            text_width: (width - left_inset - inset).max(15.0),
            inset,
            footer_height,
            edit_in_footer: false,
            show_edit: false,
            has_repeat,
            has_extra_footer: has_footer_time,
        }
    }

    fn bottom_inset(&self) -> f32 {
        if self.footer_height > 0.0 {
            FOOTER_GAP + self.footer_height + FOOTER_INSET
        } else {
            self.inset
        }
    }
}

fn card_date_text(ctx: &Context, due: Date, today: Date, view: TaskView, width: f32) -> String {
    if view == TaskView::Sidebar {
        let (date_part, relative_part) = compact_date_parts(due, today);
        let inline = format!("{date_part} · {relative_part}");
        let fits_one_line = ctx.fonts_mut(|fonts| {
            fonts
                .layout(
                    inline.clone(),
                    FontId::proportional(11.0),
                    Color32::PLACEHOLDER,
                    width.max(15.0),
                )
                .rows
                .len()
                <= 1
        });
        if fits_one_line {
            inline
        } else {
            format!("{date_part}\n{relative_part}")
        }
    } else {
        label(due, today)
    }
}

fn text_height(ctx: &Context, text: String, size: f32, width: f32) -> f32 {
    ctx.fonts_mut(|fonts| {
        fonts
            .layout(
                text,
                FontId::proportional(size),
                Color32::PLACEHOLDER,
                width.max(15.0),
            )
            .size()
            .y
    })
}

fn format_card_details(
    time: Option<String>,
    location: Option<&str>,
    url: Option<&str>,
    notes: &str,
) -> String {
    let mut lines = Vec::new();
    if let Some(time) = time {
        lines.push(time);
    }
    if let Some(loc) = location.map(str::trim).filter(|s| !s.is_empty()) {
        lines.push(loc.to_owned());
    }
    if let Some(url) = url.map(str::trim).filter(|s| !s.is_empty()) {
        lines.push(url.to_owned());
    }
    if !notes.is_empty() {
        lines.push(notes.to_owned());
    }
    lines.join("\n")
}

fn card_height_in_ctx(
    ctx: &Context,
    title: &str,
    due: Option<Date>,
    extra: String,
    layout: &CardLayout,
    today: Date,
    view: TaskView,
) -> f32 {
    let width = layout.text_width;
    let mut h = layout.inset
        + text_height(ctx, title.to_owned(), title_font_size(view), width).max(TITLE_MIN_HEIGHT);
    if let Some(due) = due {
        h += text_height(
            ctx,
            card_date_text(ctx, due, today, view, width),
            11.0,
            width,
        ) + DATE_GAP;
    }
    if !extra.is_empty() {
        h += text_height(ctx, extra, 13.0, width) + NOTES_GAP;
    }
    h + layout.bottom_inset()
}

fn paint_strikethrough(
    painter: &Painter,
    title: &Galley,
    pos: Pos2,
    progress: f32,
    color: Color32,
) {
    if progress <= 0.0 {
        return;
    }
    for row in &title.rows {
        let y = pos.y + row.pos.y + row.size.y * 0.55;
        painter.line_segment(
            [pos2(pos.x, y), pos2(pos.x + row.size.x * progress, y)],
            Stroke::new(1.0, color),
        );
    }
}

fn paint_clipped_details(
    ui: &Ui,
    extra: String,
    pos_x: f32,
    y: f32,
    text_width: f32,
    content_bottom: f32,
) {
    if extra.is_empty() {
        return;
    }
    let y = y + NOTES_GAP;
    let notes = galley(ui, extra, 13.0, Color32::PLACEHOLDER, text_width);
    let bottom = (y + notes.size().y).min(content_bottom);
    let clip = Rect::from_min_max(pos2(pos_x, y), pos2(pos_x + text_width, bottom));
    if clip.is_positive() {
        ui.painter()
            .with_clip_rect(clip)
            .galley(pos2(pos_x, y), notes, MUTED);
    }
}

fn paint_footer_label(
    painter: &Painter,
    text: &str,
    font_size: f32,
    clip_rect: Rect,
    meta_x: f32,
    meta_y: f32,
) {
    let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(font_size), MUTED);
    painter
        .with_clip_rect(clip_rect)
        .galley(pos2(meta_x, meta_y - g.size().y * 0.5), g, MUTED);
}

#[derive(Clone, Copy)]
struct CardDrawSpec {
    rect: Rect,
    today: Date,
    show_date: bool,
    detail_level: DetailLevel,
    view: TaskView,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum TaskCompletion {
    Saved,
    Pending,
    Failed,
}

pub(in crate::ui) fn task_height(
    ui: &Ui,
    t: &Task,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    task_height_in_ctx(ui.ctx(), t, width, today, date, details, view)
}

pub(in crate::ui) fn task_height_in_ctx(
    ctx: &Context,
    t: &Task,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    let layout = CardLayout::for_task(width, t, view);
    let extra = if details {
        task_details(t)
    } else {
        String::new()
    };
    card_height_in_ctx(
        ctx,
        &t.title,
        t.due.filter(|_| date),
        extra,
        &layout,
        today,
        view,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailLevel {
    None,
    TitleOnly,
    Full,
}

fn task_details(t: &Task) -> String {
    format_card_details(
        crate::model::format_task_time_label(t.due_time, t.timezone.as_deref()),
        t.location.as_deref(),
        t.url.as_deref(),
        &t.notes,
    )
}

fn event_details(e: &Event) -> String {
    format_card_details(
        crate::model::format_event_time_label(e.start_time, e.end_time, e.timezone.as_deref()),
        e.location.as_deref(),
        e.url.as_deref(),
        &e.notes,
    )
}

pub(in crate::ui) fn event_height(
    ui: &Ui,
    event: &Event,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    event_height_in_ctx(ui.ctx(), event, width, today, date, details, view)
}

pub(in crate::ui) fn event_height_in_ctx(
    ctx: &Context,
    event: &Event,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    let layout = CardLayout::for_event(width, event, view);
    let extra = if details {
        event_details(event)
    } else {
        String::new()
    };
    card_height_in_ctx(
        ctx,
        &event.title,
        date.then_some(event.start),
        extra,
        &layout,
        today,
        view,
    )
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn draw_event(
    ui: &mut Ui,
    event: &Event,
    rect: Rect,
    display_date: Date,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
    actions: &mut Vec<Action>,
) {
    draw_event_with_detail_level(
        ui,
        event,
        display_date,
        CardDrawSpec {
            rect,
            today,
            show_date: date,
            detail_level: if details {
                DetailLevel::Full
            } else {
                DetailLevel::None
            },
            view,
        },
        actions,
    );
}

pub(in crate::ui) fn draw_timeline_event(
    ui: &mut Ui,
    event: &Event,
    rect: Rect,
    display_date: Date,
    today: Date,
    show_extra: bool,
    actions: &mut Vec<Action>,
) {
    draw_event_with_detail_level(
        ui,
        event,
        display_date,
        CardDrawSpec {
            rect,
            today,
            show_date: false,
            detail_level: if show_extra {
                DetailLevel::Full
            } else {
                DetailLevel::TitleOnly
            },
            view: TaskView::Day,
        },
        actions,
    );
}

fn draw_event_with_detail_level(
    ui: &mut Ui,
    event: &Event,
    display_date: Date,
    spec: CardDrawSpec,
    actions: &mut Vec<Action>,
) {
    let CardDrawSpec {
        rect,
        today,
        show_date: date,
        detail_level,
        view,
    } = spec;
    if !ui.is_rect_visible(rect) {
        return;
    }
    let response = ui
        .interact(
            rect,
            ui.scope_id()
                .with((view.salt(), "event", event.id, display_date)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let radius = card_radius(view);
    if response.has_focus() {
        focus_radius(ui.ctx(), response.id, radius);
    }
    let span_label = if event.is_multi_day() {
        if let Some((day_n, total)) = event.day_index(display_date)
            && !date
        {
            Some(format!("Day {day_n} of {total}"))
        } else {
            Some(format!("{} days", event.span_days()))
        }
    } else {
        None
    };
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            ui.is_enabled(),
            format!(
                "{}; Event{}{}",
                event.title,
                span_label
                    .as_deref()
                    .map_or_else(String::new, |s| format!("; {s}")),
                if event.occurrence.is_some() {
                    "; Repeating"
                } else {
                    ""
                }
            ),
        )
    });
    let (accent, hover, pressed) = event_card_colors(event.color);
    let fill = motion::background(ui, &response, BASE, hover, pressed);
    let border_color = if response.hovered() || response.has_focus() {
        accent
    } else {
        LINE
    };
    fill.paint(ui.painter(), rect, radius);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, border_color),
        StrokeKind::Inside,
    );
    let accent_inset = if view == TaskView::Month { 4.0 } else { 5.0 };
    let strip = Rect::from_min_max(
        pos2(rect.left() + accent_inset, rect.top() + accent_inset),
        pos2(
            rect.left() + accent_inset + EVENT_ACCENT_WIDTH,
            rect.bottom() - accent_inset,
        ),
    );
    if strip.is_positive() {
        ui.painter().rect_filled(strip, 2.0, accent);
    }
    let layout = CardLayout::for_event(rect.width(), event, view);
    let text_width = layout.text_width;
    let title = galley(
        ui,
        event.title.clone(),
        title_font_size(view),
        Color32::PLACEHOLDER,
        text_width,
    );
    let pos = pos2(rect.min.x + layout.left_inset, rect.min.y + layout.inset);
    ui.painter().galley(pos, title.clone(), INK);
    let footer_top = rect.bottom() - FOOTER_INSET - layout.footer_height;
    let content_bottom = rect.bottom() - layout.bottom_inset();
    let mut y = pos.y + title.size().y.max(TITLE_MIN_HEIGHT);
    if date {
        y += DATE_GAP;
        let text = card_date_text(ui.ctx(), event.start, today, view, text_width);
        let g = galley(ui, text, 11.0, Color32::PLACEHOLDER, text_width);
        ui.painter().galley(pos2(pos.x, y), g.clone(), MUTED);
        y += g.size().y;
    }
    if detail_level == DetailLevel::Full {
        paint_clipped_details(
            ui,
            event_details(event),
            pos.x,
            y,
            text_width,
            content_bottom,
        );
    }
    if detail_level != DetailLevel::TitleOnly
        && (layout.has_repeat || layout.has_extra_footer)
        && footer_top >= pos.y + title.size().y.max(TITLE_MIN_HEIGHT)
    {
        let meta_y = footer_top + layout.footer_height / 2.0;
        let mut meta_x = rect.min.x + layout.left_inset;
        let meta_right = rect.right() - layout.inset;
        if layout.has_repeat {
            paint_repeat_icon(ui.painter(), pos2(meta_x + 5.0, meta_y), MUTED);
            meta_x += 16.0;
        }
        if let Some(span_text) = &span_label {
            let font_size = if view == TaskView::Month { 11.0 } else { 11.5 };
            let clip = Rect::from_min_max(
                pos2(meta_x, footer_top),
                pos2(meta_right.max(meta_x), footer_top + layout.footer_height),
            );
            paint_footer_label(ui.painter(), span_text, font_size, clip, meta_x, meta_y);
        }
    }
    if response.clicked() || (response.has_focus() && ui.input(|i| i.key_pressed(Key::F2))) {
        actions.push(Action::EditEvent(event.id));
    }
    let feedback = "Click to edit event";
    let response = response.on_hover_text(feedback);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        let date_desc = if let Some(end) = event.end {
            format!("{} to {}", label(event.start, today), label(end, today))
        } else {
            label(event.start, today)
        };
        node.set_description(format!("{date_desc}. {feedback}"));
    });
}

pub(crate) fn paint_repeat_icon(painter: &Painter, center: Pos2, color: Color32) {
    super::icons::paint(
        painter,
        super::Icon::Repeat,
        center,
        super::IconWeight::Caption,
        color,
    );
}

fn reminder_details(r: &Reminder) -> String {
    let (_, local_time) = r.effective_local_date_time();
    format_card_details(
        crate::model::format_task_time_label(local_time, r.timezone.as_deref()),
        r.location.as_deref(),
        r.url.as_deref(),
        &r.notes,
    )
}

pub(in crate::ui) fn reminder_height(
    ui: &Ui,
    reminder: &Reminder,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    reminder_height_in_ctx(ui.ctx(), reminder, width, today, date, details, view)
}

pub(in crate::ui) fn reminder_height_in_ctx(
    ctx: &Context,
    reminder: &Reminder,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    let layout = CardLayout::for_reminder(width, reminder, details, view);
    let extra = if details {
        reminder_details(reminder)
    } else {
        String::new()
    };
    card_height_in_ctx(
        ctx,
        &reminder.title,
        date.then_some(reminder.effective_date()),
        extra,
        &layout,
        today,
        view,
    )
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn draw_reminder(
    ui: &mut Ui,
    reminder: &Reminder,
    rect: Rect,
    today: Date,
    now_time: Time,
    date: bool,
    details: bool,
    view: TaskView,
    actions: &mut Vec<Action>,
) {
    draw_reminder_with_detail_level(
        ui,
        reminder,
        now_time,
        CardDrawSpec {
            rect,
            today,
            show_date: date,
            detail_level: if details {
                DetailLevel::Full
            } else {
                DetailLevel::None
            },
            view,
        },
        actions,
    );
}

pub(in crate::ui) fn draw_timeline_reminder(
    ui: &mut Ui,
    reminder: &Reminder,
    rect: Rect,
    today: Date,
    now_time: Time,
    show_extra: bool,
    actions: &mut Vec<Action>,
) {
    draw_reminder_with_detail_level(
        ui,
        reminder,
        now_time,
        CardDrawSpec {
            rect,
            today,
            show_date: false,
            detail_level: if show_extra {
                DetailLevel::Full
            } else {
                DetailLevel::TitleOnly
            },
            view: TaskView::Day,
        },
        actions,
    );
}

fn draw_reminder_with_detail_level(
    ui: &mut Ui,
    reminder: &Reminder,
    now_time: Time,
    spec: CardDrawSpec,
    actions: &mut Vec<Action>,
) {
    let CardDrawSpec {
        rect,
        today,
        show_date: date,
        detail_level,
        view,
    } = spec;
    if !ui.is_rect_visible(rect) {
        return;
    }
    let done = reminder.is_auto_completed(today, now_time);
    let response = ui
        .interact(
            rect,
            ui.scope_id().with((view.salt(), "reminder", reminder.id)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let radius = card_radius(view);
    if response.has_focus() {
        focus_radius(ui.ctx(), response.id, radius);
    }
    let (_, local_time) = reminder.effective_local_date_time();
    let time_label = local_time.map(crate::model::format_time);
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            ui.is_enabled(),
            format!(
                "{}; Reminder{}{}{}",
                reminder.title,
                time_label
                    .as_deref()
                    .map_or_else(String::new, |s| format!("; {s}")),
                if done { "; Auto-completed" } else { "" },
                if reminder.occurrence.is_some() {
                    "; Repeating"
                } else {
                    ""
                }
            ),
        )
    });
    let (rest, hover, pressed) = if done {
        (COMPLETED, COMPLETED_HOVER, COMPLETED_PRESSED)
    } else {
        (BASE, HOVER, PRESSED)
    };
    let fill = motion::background(ui, &response, rest, hover, pressed);
    let border_color = if response.hovered() || response.has_focus() {
        if done { MUTED } else { ACCENT }
    } else {
        LINE
    };
    fill.paint(ui.painter(), rect, radius);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, border_color),
        StrokeKind::Inside,
    );
    let layout = CardLayout::for_reminder(
        rect.width(),
        reminder,
        detail_level != DetailLevel::None,
        view,
    );
    let text_width = layout.text_width;
    let title = galley(
        ui,
        reminder.title.clone(),
        title_font_size(view),
        Color32::PLACEHOLDER,
        text_width,
    );
    let pos = pos2(rect.min.x + layout.left_inset, rect.min.y + layout.inset);
    let first_line_h = title
        .rows
        .first()
        .map_or(TITLE_MIN_HEIGHT, |row| row.size.y);
    let bell_center = pos2(rect.min.x + layout.inset + 5.5, pos.y + first_line_h * 0.52);
    super::icons::paint_scaled(
        ui.painter(),
        super::Icon::Bell,
        bell_center,
        if view == TaskView::Month { 0.85 } else { 0.95 },
        super::IconWeight::Caption,
        if done { MUTED } else { ACCENT },
    );
    let title_color = if done { MUTED } else { INK };
    ui.painter().galley(pos, title.clone(), title_color);
    if done {
        paint_strikethrough(ui.painter(), &title, pos, 1.0, MUTED);
    }
    let footer_top = rect.bottom() - FOOTER_INSET - layout.footer_height;
    let content_bottom = rect.bottom() - layout.bottom_inset();
    let mut y = pos.y + title.size().y.max(TITLE_MIN_HEIGHT);
    if date {
        y += DATE_GAP;
        let text = card_date_text(ui.ctx(), reminder.effective_date(), today, view, text_width);
        let g = galley(ui, text, 11.0, Color32::PLACEHOLDER, text_width);
        ui.painter().galley(pos2(pos.x, y), g.clone(), MUTED);
        y += g.size().y;
    }
    if detail_level == DetailLevel::Full {
        paint_clipped_details(
            ui,
            reminder_details(reminder),
            pos.x,
            y,
            text_width,
            content_bottom,
        );
    }
    if detail_level != DetailLevel::TitleOnly
        && (layout.has_repeat || layout.has_extra_footer)
        && footer_top >= pos.y + title.size().y.max(TITLE_MIN_HEIGHT)
    {
        let meta_y = footer_top + layout.footer_height / 2.0;
        let mut meta_x = rect.min.x + layout.left_inset;
        let meta_right = rect.right() - layout.inset;
        if layout.has_repeat {
            paint_repeat_icon(ui.painter(), pos2(meta_x + 5.0, meta_y), MUTED);
            meta_x += 16.0;
        }
        if layout.has_extra_footer
            && let Some(time_text) = &time_label
        {
            let clip = Rect::from_min_max(
                pos2(meta_x, footer_top),
                pos2(meta_right.max(meta_x), footer_top + layout.footer_height),
            );
            paint_footer_label(ui.painter(), time_text, 11.5, clip, meta_x, meta_y);
        }
    }
    if response.clicked() || (response.has_focus() && ui.input(|i| i.key_pressed(Key::F2))) {
        actions.push(Action::EditReminder(reminder.id));
    }
    let feedback = "Click to edit reminder";
    let response = response.on_hover_text(feedback);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        let date_desc = label(reminder.effective_date(), today);
        node.set_description(format!("{date_desc}. {feedback}"));
    });
}

fn paint_pencil(painter: &Painter, center: Pos2, color: Color32) {
    super::icons::paint_scaled(
        painter,
        super::Icon::EditPencil,
        center,
        1.45,
        super::IconWeight::Regular,
        color,
    );
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn draw_task(
    ui: &mut Ui,
    t: &Task,
    rect: Rect,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
    completion: TaskCompletion,
    actions: &mut Vec<Action>,
) {
    draw_task_with_detail_level(
        ui,
        t,
        CardDrawSpec {
            rect,
            today,
            show_date: date,
            detail_level: if details {
                DetailLevel::Full
            } else {
                DetailLevel::None
            },
            view,
        },
        completion,
        actions,
    );
}

pub(in crate::ui) fn draw_timeline_task(
    ui: &mut Ui,
    t: &Task,
    rect: Rect,
    today: Date,
    show_extra: bool,
    completion: TaskCompletion,
    actions: &mut Vec<Action>,
) {
    draw_task_with_detail_level(
        ui,
        t,
        CardDrawSpec {
            rect,
            today,
            show_date: false,
            detail_level: if show_extra {
                DetailLevel::Full
            } else {
                DetailLevel::TitleOnly
            },
            view: TaskView::Day,
        },
        completion,
        actions,
    );
}

fn draw_task_with_detail_level(
    ui: &mut Ui,
    t: &Task,
    spec: CardDrawSpec,
    completion: TaskCompletion,
    actions: &mut Vec<Action>,
) {
    let CardDrawSpec {
        rect,
        today,
        show_date: date,
        detail_level,
        view,
    } = spec;
    if !ui.is_rect_visible(rect) {
        return;
    }
    let pending = completion == TaskCompletion::Pending;
    let done = t.done ^ pending;
    let overdue = !done && t.due.is_some_and(|d| d < today);
    task_date(ui, t, done);
    let feedback = match completion {
        TaskCompletion::Saved => "Click to complete or reopen · F2 to edit",
        TaskCompletion::Pending => "Saving Task Completion…",
        TaskCompletion::Failed => "Could not save completion. Click the card to retry.",
    };
    let response = ui
        .interact(
            rect,
            ui.scope_id().with((view.salt(), t.id)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let radius = card_radius(view);
    if response.has_focus() {
        focus_radius(ui.ctx(), response.id, radius);
    }
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            ui.is_enabled(),
            format!(
                "{}; {}; Priority {}{}{}",
                t.title,
                if done { "Completed" } else { "Unfinished" },
                t.priority,
                if t.occurrence.is_some() {
                    "; Repeating"
                } else {
                    ""
                },
                match completion {
                    TaskCompletion::Saved => "",
                    TaskCompletion::Pending => "; Saving",
                    TaskCompletion::Failed => "; Completion Could Not Be Saved",
                }
            ),
        )
    });
    let (rest, hover, pressed) = task_card_colors(t.priority, overdue, done);
    let fill = motion::background(
        ui,
        &response,
        rest,
        hover,
        if pending { hover } else { pressed },
    );
    let completed = motion::toggle(ui, response.id.with("strike"), done);
    element(ui, ElementId::TaskSurface(t.id), |ui| {
        fill.paint(ui.painter(), rect, radius);
        if completion == TaskCompletion::Failed {
            ui.painter()
                .rect_stroke(rect, radius, Stroke::new(1.5, RED), StrokeKind::Inside);
        }
    });
    let color = motion::colour(
        ui,
        response.id.with("title_colour"),
        if done { MUTED } else { INK },
    );
    let layout = CardLayout::for_task(rect.width(), t, view);
    let width = layout.text_width;
    let title = galley(
        ui,
        t.title.clone(),
        title_font_size(view),
        Color32::PLACEHOLDER,
        width,
    );
    let pos = rect.min + Vec2::splat(layout.inset);
    element(ui, ElementId::TaskTitle(t.id), |ui| {
        ui.painter().galley(pos, title.clone(), color);
    });
    element(ui, ElementId::TaskStrike(t.id), |ui| {
        paint_strikethrough(ui.painter(), &title, pos, completed, MUTED);
    });
    let footer_top = rect.bottom() - FOOTER_INSET - layout.footer_height;
    let content_bottom = rect.bottom() - layout.bottom_inset();
    let edit_y = if layout.edit_in_footer {
        footer_top + EDIT_SIZE / 2.0
    } else {
        rect.center().y
    };
    let mut y = pos.y + title.size().y.max(TITLE_MIN_HEIGHT);
    element(ui, ElementId::TaskDetails(t.id), |ui| {
        if let Some(due) = t.due.filter(|_| date) {
            y += DATE_GAP;
            let text = card_date_text(ui.ctx(), due, today, view, width);
            let g = galley(ui, text, 11.0, Color32::PLACEHOLDER, width);
            let date_color = if overdue { RED } else { MUTED };
            ui.painter().galley(pos2(pos.x, y), g.clone(), date_color);
            y += g.size().y;
        }
        if detail_level == DetailLevel::Full {
            paint_clipped_details(ui, task_details(t), pos.x, y, width, content_bottom);
        }
    });
    let edit_rect = layout.show_edit.then(|| {
        Rect::from_center_size(
            pos2(rect.right() - EDIT_INSET - EDIT_SIZE / 2.0, edit_y),
            Vec2::splat(EDIT_SIZE),
        )
    });
    let edit_clicked = edit_rect.is_some_and(|edit_rect| {
        element(ui, ElementId::TaskEdit(t.id), |ui| {
            let edit = ui
                .interact(edit_rect, response.id.with("edit"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            edit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), "Edit Task"));
            let icon_color =
                motion::icon_colour(ui.ctx(), edit.id, edit.hovered() || edit.has_focus());
            paint_pencil(ui.painter(), edit_rect.center(), icon_color);
            edit.on_hover_text("Edit Task · F2")
        })
        .clicked()
    });
    if detail_level != DetailLevel::TitleOnly
        && (layout.has_repeat || layout.has_extra_footer)
        && footer_top >= pos.y + title.size().y.max(TITLE_MIN_HEIGHT)
    {
        let meta_y = footer_top + layout.footer_height / 2.0;
        let mut meta_x = rect.min.x + layout.inset;
        let meta_right = if layout.edit_in_footer {
            rect.right() - EDIT_INSET - EDIT_SIZE - 4.0
        } else if layout.show_edit {
            rect.right() - EDIT_CLEARANCE - EDIT_SIZE - EDIT_INSET
        } else {
            rect.right() - layout.inset
        };
        element(ui, ElementId::TaskPriority(t.id), |ui| {
            if layout.has_repeat {
                paint_repeat_icon(ui.painter(), pos2(meta_x + 5.0, meta_y), MUTED);
                meta_x += 16.0;
            }
            if let Some(finance) = &t.finance {
                let amount_color = if done {
                    MUTED
                } else {
                    match finance.kind {
                        FlowKind::Income => FINANCE_POSITIVE,
                        FlowKind::Expense => RED,
                    }
                };
                let font_size = if view == TaskView::Month { 11.0 } else { 11.5 };
                let amount = ui.painter().layout_no_wrap(
                    finance.format_signed(),
                    strong_font(font_size),
                    amount_color,
                );
                let clip = Rect::from_min_max(
                    pos2(meta_x, footer_top),
                    pos2(meta_right.max(meta_x), footer_top + layout.footer_height),
                );
                let painter = ui.painter().with_clip_rect(clip);
                let amount_w = amount.size().x;
                painter.galley(
                    pos2(meta_x, meta_y - amount.size().y * 0.5),
                    amount,
                    amount_color,
                );
                meta_x += amount_w;
                if view != TaskView::Month
                    && let Some(cat) = finance.category.as_deref()
                    && meta_x + 12.0 < meta_right
                {
                    let cat_galley = painter.layout_no_wrap(
                        format!(" · {cat}"),
                        FontId::proportional(11.0),
                        MUTED,
                    );
                    painter.galley(
                        pos2(meta_x, meta_y - cat_galley.size().y * 0.5),
                        cat_galley,
                        MUTED,
                    );
                }
            }
        });
    }
    if edit_clicked || response.has_focus() && ui.input(|i| i.key_pressed(Key::F2)) {
        actions.push(Action::Edit(t.id));
    } else if !pending && response.clicked() {
        actions.push(Action::Toggle(t.id));
    }
    let response = response.on_hover_text(feedback);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        let date = t
            .due
            .map_or_else(|| "Undated".into(), |date| label(date, today));
        let finance_desc = t.finance.as_ref().map_or_else(String::new, |f| {
            if let Some(cat) = f.category.as_deref() {
                format!(" {} ({cat}).", f.format_signed())
            } else {
                format!(" {}.", f.format_signed())
            }
        });
        node.set_description(format!("{date}.{finance_desc} {feedback}"));
    });
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn draw_flying_task(
    ui: &Ui,
    painter: &Painter,
    t: &Task,
    from: Rect,
    to: Rect,
    rect: Rect,
    today: Date,
    to_day: bool,
    progress: f32,
    surface_opacity: f32,
    completion: TaskCompletion,
) {
    if surface_opacity <= 0.0 || !rect.is_positive() {
        return;
    }
    let done = t.done ^ (completion == TaskCompletion::Pending);
    let overdue = !done && t.due.is_some_and(|d| d < today);
    let fill = task_card_colors(t.priority, overdue, done)
        .0
        .gamma_multiply(surface_opacity);
    painter.rect_filled(rect, CARD_RADIUS, fill);
    if completion == TaskCompletion::Failed {
        painter.rect_stroke(
            rect,
            CARD_RADIUS,
            Stroke::new(1.5, RED.gamma_multiply(surface_opacity)),
            StrokeKind::Inside,
        );
    }

    let (from_view, to_view) = if to_day {
        (TaskView::Sidebar, TaskView::Day)
    } else {
        (TaskView::Day, TaskView::Sidebar)
    };
    let from_layout = CardLayout::for_task(from.width(), t, from_view);
    let to_layout = CardLayout::for_task(to.width(), t, to_view);
    let from_title = galley(
        ui,
        t.title.clone(),
        14.0,
        Color32::PLACEHOLDER,
        from_layout.text_width,
    );
    let to_title = galley(
        ui,
        t.title.clone(),
        14.0,
        Color32::PLACEHOLDER,
        to_layout.text_width,
    );
    let same_wrap = from_title.rows.len() == to_title.rows.len()
        && from_title
            .rows
            .iter()
            .zip(&to_title.rows)
            .all(|(a, b)| a.text() == b.text());

    let use_dest = progress >= 0.5;
    let active_view = if use_dest { to_view } else { from_view };
    let active_layout = if use_dest { &to_layout } else { &from_layout };
    let active_title = if use_dest { &to_title } else { &from_title };
    let title_alpha = if same_wrap {
        surface_opacity
    } else if !use_dest {
        surface_opacity * (1.0 - ((progress - 0.35) / 0.15).clamp(0.0, 1.0))
    } else {
        surface_opacity * (((progress - 0.5) / 0.15).clamp(0.0, 1.0))
    };
    let sub_alpha = if !use_dest {
        surface_opacity * (1.0 - (progress / 0.45).min(1.0))
    } else {
        surface_opacity * (((progress - 0.55) / 0.45).clamp(0.0, 1.0))
    };

    let card_clip = painter.clip_rect().intersect(rect);
    if !card_clip.is_positive() {
        return;
    }
    let card_painter = painter.with_clip_rect(card_clip);
    let pos = rect.min + Vec2::splat(active_layout.inset);
    let title_color = if done { MUTED } else { INK }.gamma_multiply(title_alpha);
    card_painter.galley(pos, active_title.clone(), title_color);
    if done {
        paint_strikethrough(
            &card_painter,
            active_title,
            pos,
            1.0,
            MUTED.gamma_multiply(title_alpha),
        );
    }

    let footer_top = rect.bottom() - FOOTER_INSET - active_layout.footer_height;
    let content_bottom = rect.bottom() - active_layout.bottom_inset();
    let edit_y = if active_layout.edit_in_footer {
        footer_top + EDIT_SIZE / 2.0
    } else {
        rect.center().y
    };
    let mut y = pos.y + active_title.size().y.max(TITLE_MIN_HEIGHT);
    if sub_alpha > 0.01 {
        let show_date = active_view == TaskView::Sidebar && t.due != Some(today);
        if let Some(due) = t.due.filter(|_| show_date) {
            y += DATE_GAP;
            let text = card_date_text(ui.ctx(), due, today, active_view, active_layout.text_width);
            let g = galley(
                ui,
                text,
                11.0,
                Color32::PLACEHOLDER,
                active_layout.text_width,
            );
            let date_color = if overdue { RED } else { MUTED }.gamma_multiply(sub_alpha);
            card_painter.galley(pos2(pos.x, y), g, date_color);
        } else if active_view == TaskView::Day {
            let extra = task_details(t);
            if !extra.is_empty() {
                y += NOTES_GAP;
                let notes = galley(
                    ui,
                    extra,
                    13.0,
                    Color32::PLACEHOLDER,
                    active_layout.text_width,
                );
                let bottom = (y + notes.size().y).min(content_bottom);
                let notes_clip = Rect::from_min_max(
                    pos2(pos.x, y),
                    pos2(pos.x + active_layout.text_width, bottom),
                )
                .intersect(card_clip);
                if notes_clip.is_positive() {
                    painter.with_clip_rect(notes_clip).galley(
                        pos2(pos.x, y),
                        notes,
                        MUTED.gamma_multiply(sub_alpha),
                    );
                }
            }
        }
    }

    let edit_center = pos2(rect.right() - EDIT_INSET - EDIT_SIZE / 2.0, edit_y);
    let pencil_color = INK.gamma_multiply(surface_opacity);
    paint_pencil(&card_painter, edit_center, pencil_color);
    if active_layout.has_repeat {
        let meta_pos = pos2(
            rect.min.x + active_layout.inset,
            footer_top + active_layout.footer_height / 2.0,
        );
        paint_repeat_icon(
            &card_painter,
            pos2(meta_pos.x + 5.0, meta_pos.y),
            MUTED.gamma_multiply(surface_opacity),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_wraps_the_full_title_within_the_card_insets() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let task = Task {
                id: 1,
                title: "Book a dentist appointment".into(),
                notes: String::new(),
                priority: 5,
                due: None,
                due_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                done: false,
                occurrence: None,
                finance: None,
            };
            for day_width in [crate::ui::MIN_MONTH_DAY_WIDTH, 120.0] {
                let card_width = day_width - 2.0 * crate::ui::DAY_PADDING;
                let width = CardLayout::for_task(card_width, &task, TaskView::Month).text_width;
                let title = galley(ui, task.title.clone(), 13.0, INK, width);
                assert!(title.size().x <= width + 1.0);
                let lines: Vec<_> = title.rows.iter().map(|row| row.text()).collect();
                assert_eq!(lines.concat().replace(' ', ""), "Bookadentistappointment");
                assert!(lines.iter().any(|line| line.contains("appointment")));
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn sidebar_date_label_drops_dot_only_when_wrapping() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let today = Date::from_ymd_opt(2026, 11, 28).unwrap();
        let tomorrow = Date::from_ymd_opt(2026, 11, 29).unwrap();
        let mut output = ctx.run_ui(RawInput::default(), |_ui| {
            let wide = card_date_text(&ctx, tomorrow, today, TaskView::Sidebar, 220.0);
            assert_eq!(wide, "Sun, 29 Nov · Tomorrow");
            let narrow = card_date_text(&ctx, tomorrow, today, TaskView::Sidebar, 90.0);
            assert_eq!(narrow, "Sun, 29 Nov\nTomorrow");
        });
        output.textures_delta.clear();
    }
}
