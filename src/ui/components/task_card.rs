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

fn card_date_text_with_fonts(
    fonts: &mut epaint::FontsView<'_>,
    due: Date,
    today: Date,
    view: TaskView,
    width: f32,
) -> String {
    if view == TaskView::Sidebar {
        let (date_part, relative_part) = compact_date_parts(due, today);
        let inline = format!("{date_part} · {relative_part}");
        let fits_one_line = fonts
            .layout(
                inline.clone(),
                FontId::proportional(11.0),
                Color32::PLACEHOLDER,
                width.max(15.0),
            )
            .rows
            .len()
            <= 1;
        if fits_one_line {
            inline
        } else {
            format!("{date_part}\n{relative_part}")
        }
    } else {
        label(due, today)
    }
}

fn card_date_text(ctx: &Context, due: Date, today: Date, view: TaskView, width: f32) -> String {
    if view == TaskView::Sidebar {
        ctx.fonts_mut(|fonts| card_date_text_with_fonts(fonts, due, today, view, width))
    } else {
        label(due, today)
    }
}

struct FontMetricsCache {
    size_bits: u32,
    first_row_height: f32,
    row_step: f32,
    empty_height: f32,
    ascii_widths: [f32; 128],
}

pub(in crate::ui) struct TextMeasurer {
    fonts: Vec<FontMetricsCache>,
}

impl TextMeasurer {
    pub(in crate::ui) fn new(_ppp: f32) -> Self {
        Self {
            fonts: Vec::with_capacity(4),
        }
    }

    fn metrics(&mut self, fonts: &mut epaint::FontsView<'_>, size: f32) -> &FontMetricsCache {
        let size_bits = size.to_bits();
        if let Some(pos) = self.fonts.iter().position(|f| f.size_bits == size_bits) {
            return &self.fonts[pos];
        }
        let font_id = FontId::proportional(size);
        let first_row_height = fonts
            .layout(
                "x".into(),
                font_id.clone(),
                Color32::PLACEHOLDER,
                f32::INFINITY,
            )
            .size()
            .y;
        let two_rows_height = fonts
            .layout(
                "x\nx".into(),
                font_id.clone(),
                Color32::PLACEHOLDER,
                f32::INFINITY,
            )
            .size()
            .y;
        let empty_height = fonts
            .layout(String::new(), font_id.clone(), Color32::PLACEHOLDER, f32::INFINITY)
            .size()
            .y;
        let mut ascii_widths = [0.0_f32; 128];
        for code in 0x20_u8..=0x7E_u8 {
            ascii_widths[code as usize] = fonts.glyph_width(&font_id, code as char);
        }
        self.fonts.push(FontMetricsCache {
            size_bits,
            first_row_height,
            row_step: two_rows_height - first_row_height,
            empty_height,
            ascii_widths,
        });
        self.fonts.last().unwrap()
    }

    pub(in crate::ui) fn height(
        &mut self,
        fonts: &mut epaint::FontsView<'_>,
        text: &str,
        size: f32,
        width: f32,
    ) -> f32 {
        let max_width = width.max(15.0);
        if max_width.is_finite() {
            let margin = 3.0_f32;
            let cache = self.metrics(fonts, size);
            if text.is_empty() {
                return cache.empty_height;
            }
            let first = cache.first_row_height;
            let step = cache.row_step;
            if let Some(rows) = simulate_ascii_rows(text, &cache.ascii_widths, max_width, margin) {
                return first + (rows.saturating_sub(1)) as f32 * step;
            }
        }
        fonts
            .layout(
                text.to_owned(),
                FontId::proportional(size),
                Color32::PLACEHOLDER,
                max_width,
            )
            .size()
            .y
    }
}

fn simulate_ascii_rows(
    text: &str,
    widths: &[f32; 128],
    max_width: f32,
    margin: f32,
) -> Option<usize> {
    if max_width <= margin {
        return None;
    }
    if text.is_empty() {
        return Some(1);
    }
    for &b in text.as_bytes() {
        if b != b'\n' && !(0x20..=0x7E).contains(&b) {
            return None;
        }
    }
    let mut total_rows = 0usize;
    let limit_low = max_width - margin;
    let limit_high = max_width + margin;
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            total_rows += 1;
            continue;
        }
        let bytes = paragraph.as_bytes();
        let total_w: f32 = bytes.iter().map(|&b| widths[b as usize]).sum();
        if total_w <= limit_low {
            total_rows += 1;
            continue;
        }
        let mut line_w = 0.0_f32;
        let mut i = 0;
        while i < bytes.len() {
            let mut space_w = 0.0_f32;
            while i < bytes.len() && bytes[i] == b' ' {
                space_w += widths[b' ' as usize];
                i += 1;
            }
            if i >= bytes.len() {
                if line_w + space_w > limit_low {
                    return None;
                }
                break;
            }
            let mut word_w = 0.0_f32;
            while i < bytes.len() && bytes[i] != b' ' {
                word_w += widths[bytes[i] as usize];
                i += 1;
            }
            if word_w > limit_low {
                return None;
            }
            if line_w == 0.0 {
                line_w = space_w + word_w;
                if line_w > limit_low {
                    return None;
                }
            } else {
                let next_w = line_w + space_w + word_w;
                if next_w <= limit_low {
                    line_w = next_w;
                } else if next_w >= limit_high {
                    total_rows += 1;
                    line_w = word_w;
                    if line_w > limit_low {
                        return None;
                    }
                } else {
                    return None;
                }
            }
        }
        total_rows += 1;
    }
    Some(total_rows)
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

fn card_height_with_measurer(
    measurer: &mut TextMeasurer,
    fonts: &mut epaint::FontsView<'_>,
    title: &str,
    due_text: Option<&str>,
    extra: &str,
    layout: &CardLayout,
    view: TaskView,
) -> f32 {
    let width = layout.text_width;
    let mut h = layout.inset
        + measurer
            .height(fonts, title, title_font_size(view), width)
            .max(TITLE_MIN_HEIGHT);
    if let Some(due) = due_text {
        h += measurer.height(fonts, due, 11.0, width) + DATE_GAP;
    }
    if !extra.is_empty() {
        h += measurer.height(fonts, extra, 13.0, width) + NOTES_GAP;
    }
    h + layout.bottom_inset()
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

pub(in crate::ui) fn task_height_with_measurer(
    measurer: &mut TextMeasurer,
    fonts: &mut epaint::FontsView<'_>,
    t: &Task,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    let layout = CardLayout::for_task(width, t, view);
    let due_text = t
        .due
        .filter(|_| date)
        .map(|due| card_date_text_with_fonts(fonts, due, today, view, layout.text_width));
    let extra = if details {
        task_details(t)
    } else {
        String::new()
    };
    card_height_with_measurer(
        measurer,
        fonts,
        &t.title,
        due_text.as_deref(),
        &extra,
        &layout,
        view,
    )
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

pub(in crate::ui) fn event_height_with_measurer(
    measurer: &mut TextMeasurer,
    fonts: &mut epaint::FontsView<'_>,
    event: &Event,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    let layout = CardLayout::for_event(width, event, view);
    let due_text =
        date.then(|| card_date_text_with_fonts(fonts, event.start, today, view, layout.text_width));
    let extra = if details {
        event_details(event)
    } else {
        String::new()
    };
    card_height_with_measurer(
        measurer,
        fonts,
        &event.title,
        due_text.as_deref(),
        &extra,
        &layout,
        view,
    )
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

struct SimpleCard<'a> {
    id_salt: eframe::egui::Id,
    accessible_label: String,
    date_desc: String,
    feedback: &'static str,
    title: &'a str,
    title_color: Color32,
    strikethrough: bool,
    card_date: Date,
    details: String,
    footer_label: Option<&'a str>,
    footer_font_size: f32,
    layout: CardLayout,
    colors: (Color32, Color32, Color32),
    hover_border: Color32,
    edit_action: Action,
}

fn draw_simple_card(
    ui: &mut Ui,
    spec: CardDrawSpec,
    card: SimpleCard<'_>,
    paint_cue: impl FnOnce(&Painter, Pos2, f32),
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
        .interact(rect, card.id_salt, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let radius = card_radius(view);
    if response.has_focus() {
        focus_radius(ui.ctx(), response.id, radius);
    }
    let accessible_label = card.accessible_label;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), accessible_label.clone()));
    let (rest, hover, pressed) = card.colors;
    let fill = motion::background(ui, &response, rest, hover, pressed);
    let border_color = if response.hovered() || response.has_focus() {
        card.hover_border
    } else {
        LINE
    };
    fill.paint(ui.painter(), rect, radius);
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(1.0, border_color), StrokeKind::Inside);
    let layout = card.layout;
    let text_width = layout.text_width;
    let title = galley(
        ui,
        card.title.to_owned(),
        title_font_size(view),
        Color32::PLACEHOLDER,
        text_width,
    );
    let pos = pos2(rect.min.x + layout.left_inset, rect.min.y + layout.inset);
    let first_line_h = title
        .rows
        .first()
        .map_or(TITLE_MIN_HEIGHT, |row| row.size.y);
    paint_cue(ui.painter(), pos, first_line_h);
    ui.painter().galley(pos, title.clone(), card.title_color);
    if card.strikethrough {
        paint_strikethrough(ui.painter(), &title, pos, 1.0, MUTED);
    }
    let footer_top = rect.bottom() - FOOTER_INSET - layout.footer_height;
    let content_bottom = rect.bottom() - layout.bottom_inset();
    let mut y = pos.y + title.size().y.max(TITLE_MIN_HEIGHT);
    if date {
        y += DATE_GAP;
        let text = card_date_text(ui.ctx(), card.card_date, today, view, text_width);
        let g = galley(ui, text, 11.0, Color32::PLACEHOLDER, text_width);
        ui.painter().galley(pos2(pos.x, y), g.clone(), MUTED);
        y += g.size().y;
    }
    if detail_level == DetailLevel::Full {
        paint_clipped_details(ui, card.details, pos.x, y, text_width, content_bottom);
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
        if let Some(footer_text) = card.footer_label {
            let clip = Rect::from_min_max(
                pos2(meta_x, footer_top),
                pos2(meta_right.max(meta_x), footer_top + layout.footer_height),
            );
            paint_footer_label(
                ui.painter(),
                footer_text,
                card.footer_font_size,
                clip,
                meta_x,
                meta_y,
            );
        }
    }
    if response.clicked() || (response.has_focus() && ui.input(|i| i.key_pressed(Key::F2))) {
        actions.push(card.edit_action);
    }
    let response = response.on_hover_text(card.feedback);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(format!("{}. {}", card.date_desc, card.feedback));
    });
}

fn draw_event_with_detail_level(
    ui: &mut Ui,
    event: &Event,
    display_date: Date,
    spec: CardDrawSpec,
    actions: &mut Vec<Action>,
) {
    if !ui.is_rect_visible(spec.rect) {
        return;
    }
    let span_label = event.is_multi_day().then(|| {
        if let Some((day_n, total)) = event.day_index(display_date)
            && !spec.show_date
        {
            format!("Day {day_n} of {total}")
        } else {
            format!("{} days", event.span_days())
        }
    });
    let (accent, hover, pressed) = event_card_colors(event.color);
    let accent_inset = if spec.view == TaskView::Month { 4.0 } else { 5.0 };
    let rect = spec.rect;
    let date_desc = if let Some(end) = event.end {
        format!(
            "{} to {}",
            label(event.start, spec.today),
            label(end, spec.today)
        )
    } else {
        label(event.start, spec.today)
    };
    let card = SimpleCard {
        id_salt: ui
            .scope_id()
            .with((spec.view.salt(), "event", event.id, display_date)),
        accessible_label: format!(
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
        date_desc,
        feedback: "Click to edit event",
        title: &event.title,
        title_color: INK,
        strikethrough: false,
        card_date: event.start,
        details: if spec.detail_level == DetailLevel::Full {
            event_details(event)
        } else {
            String::new()
        },
        footer_label: span_label.as_deref(),
        footer_font_size: if spec.view == TaskView::Month { 11.0 } else { 11.5 },
        layout: CardLayout::for_event(rect.width(), event, spec.view),
        colors: (BASE, hover, pressed),
        hover_border: accent,
        edit_action: Action::EditEvent(event.id),
    };
    draw_simple_card(
        ui,
        spec,
        card,
        |painter, _, _| {
            let strip = Rect::from_min_max(
                pos2(rect.left() + accent_inset, rect.top() + accent_inset),
                pos2(
                    rect.left() + accent_inset + EVENT_ACCENT_WIDTH,
                    rect.bottom() - accent_inset,
                ),
            );
            if strip.is_positive() {
                painter.rect_filled(strip, 2.0, accent);
            }
        },
        actions,
    );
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

pub(in crate::ui) fn reminder_height_with_measurer(
    measurer: &mut TextMeasurer,
    fonts: &mut epaint::FontsView<'_>,
    reminder: &Reminder,
    width: f32,
    today: Date,
    date: bool,
    details: bool,
    view: TaskView,
) -> f32 {
    let layout = CardLayout::for_reminder(width, reminder, details, view);
    let due_text = date.then(|| {
        card_date_text_with_fonts(
            fonts,
            reminder.effective_date(),
            today,
            view,
            layout.text_width,
        )
    });
    let extra = if details {
        reminder_details(reminder)
    } else {
        String::new()
    };
    card_height_with_measurer(
        measurer,
        fonts,
        &reminder.title,
        due_text.as_deref(),
        &extra,
        &layout,
        view,
    )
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
    if !ui.is_rect_visible(spec.rect) {
        return;
    }
    let done = reminder.is_auto_completed(spec.today, now_time);
    let (_, local_time) = reminder.effective_local_date_time();
    let time_label = local_time.map(crate::model::format_time);
    let layout = CardLayout::for_reminder(
        spec.rect.width(),
        reminder,
        spec.detail_level != DetailLevel::None,
        spec.view,
    );
    let bell_x = spec.rect.min.x + layout.inset + 5.5;
    let bell_scale = if spec.view == TaskView::Month { 0.85 } else { 0.95 };
    let bell_color = if done { MUTED } else { ACCENT };
    let card = SimpleCard {
        id_salt: ui.scope_id().with((spec.view.salt(), "reminder", reminder.id)),
        accessible_label: format!(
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
        date_desc: label(reminder.effective_date(), spec.today),
        feedback: "Click to edit reminder",
        title: &reminder.title,
        title_color: if done { MUTED } else { INK },
        strikethrough: done,
        card_date: reminder.effective_date(),
        details: if spec.detail_level == DetailLevel::Full {
            reminder_details(reminder)
        } else {
            String::new()
        },
        footer_label: layout
            .has_extra_footer
            .then_some(time_label.as_deref())
            .flatten(),
        footer_font_size: 11.5,
        layout,
        colors: if done {
            (COMPLETED, COMPLETED_HOVER, COMPLETED_PRESSED)
        } else {
            (BASE, HOVER, PRESSED)
        },
        hover_border: bell_color,
        edit_action: Action::EditReminder(reminder.id),
    };
    draw_simple_card(
        ui,
        spec,
        card,
        |painter, pos, first_line_h| {
            super::icons::paint_scaled(
                painter,
                super::Icon::Bell,
                pos2(bell_x, pos.y + first_line_h * 0.52),
                bell_scale,
                super::IconWeight::Caption,
                bell_color,
            );
        },
        actions,
    );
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

    #[test]
    fn text_measurer_matches_exact_layout_height_across_widths_and_scales() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let samples = [
            "",
            "Short",
            "Book a dentist appointment",
            "Task 00042 with a long title that must remain fully readable",
            "Task 9999 with a long title that must remain fully readable",
            "AVATAR To Ta Wa Yo V. A. T. W. Y.",
            "Line one\nLine two\n\nLine four with more words that wrap onto multiple lines",
            "Supercalifragilisticexpialidocious and-hyphenated-words-together",
            "Non-ASCII café naïve résumé",
            "Tab\tseparated\tcolumns",
        ];
        for ppp in [1.0_f32, 1.25_f32, 1.5_f32, 2.0_f32] {
            ctx.set_pixels_per_point(ppp);
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                let mut measurer = TextMeasurer::new(ppp);
                ui.fonts_mut(|fonts| {
                    for &size in &[11.0_f32, 13.0, 14.0] {
                        for &width in &[40.0_f32, 90.0, 110.0, 180.0, 260.0, 420.0] {
                            for text in samples {
                                let fast = measurer.height(fonts, text, size, width);
                                let exact = fonts
                                    .layout(
                                        text.to_owned(),
                                        FontId::proportional(size),
                                        Color32::PLACEHOLDER,
                                        width.max(15.0),
                                    )
                                    .size()
                                    .y;
                                assert!(
                                    (fast - exact).abs() < 0.15,
                                    "mismatch for {text:?} at size={size}, width={width}, ppp={ppp}: fast={fast} vs exact={exact}"
                                );
                            }
                        }
                    }
                });
            });
            output.textures_delta.clear();
        }
    }
}
