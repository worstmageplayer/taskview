use super::motion::ease_out;
use super::*;
use std::collections::BTreeSet;
use std::ops::Range;

// Semantic identities are assigned by the view that owns the element. Repeated
// titles, date numbers, and colors never participate in matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ElementId {
    MonthSurface(Date),
    DaySurface(Date),
    TaskSurface(Id),
    TaskBadge(Date),
    TaskCount(Date),
    Highlight(Date),
    Year(i32),
    MonthName(Date),
    Weekday(Date, u32),
    DayNumber(Date),
    TaskTitle(Id),
    TaskPriority(Id),
    TaskStrike(Id),
    TaskEdit(Id),
    TaskDetails(Id),
}

type PaintMark = (ElementId, LayerId, Range<usize>);

#[derive(Clone, Default)]
struct Capture {
    enabled: bool,
    selected: Option<Date>,
    months: BTreeSet<Date>,
    month_sections: BTreeSet<Date>,
    year_cards: BTreeMap<Date, Rect>,
    geometry: BTreeMap<ElementId, VisualElement>,
    task_dates: BTreeMap<Id, Date>,
    added_task: Option<Id>,
    added_task_visible: bool,
    marks: Vec<PaintMark>,
    spans: Vec<(LayerId, Range<usize>)>,
}
fn capture_id() -> egui::Id {
    egui::Id::unique("calendar_transition_capture")
}
pub(super) fn begin_capture(ctx: &Context, selected: Date, required: BTreeSet<Date>) {
    ctx.data_mut(|d| {
        d.insert_temp(
            capture_id(),
            Capture {
                selected: Some(selected),
                months: required.into_iter().chain([month(selected)]).collect(),
                ..Default::default()
            },
        )
    });
}
// Keep complete date geometry for each intersecting month, without painting
// offscreen task cards or registering offscreen input targets.
pub(super) fn month_section(ui: &Ui, date: Date, rect: Rect) {
    if rect.intersects(ui.clip_rect()) {
        ui.ctx().data_mut(|d| {
            let capture = d.get_temp_mut_or_default::<Capture>(capture_id());
            capture.months.insert(date);
            capture.month_sections.insert(date);
        });
    }
}
// Every intersecting month refers to the one pinned weekday row. During
// animation these shared origins separate into their respective Year cards;
// no duplicate weekday labels are painted in the resting Month view.
pub(super) fn month_weekday_geometry(ui: &Ui, header: Rect) {
    let months = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Capture>(capture_id())
            .month_sections
            .clone()
    });
    for date in months {
        for n in 0..WEEKDAYS.len() {
            let shape = month_weekday(ui, header, n);
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<Capture>(capture_id())
                    .geometry
                    .insert(
                        ElementId::Weekday(date, n as u32),
                        VisualElement {
                            bounds: element_bounds(&shape),
                            shapes: vec![epaint::ClippedShape::new(ui.clip_rect(), shape)],
                        },
                    );
            });
        }
    }
}
pub(super) fn year_card_geometry(ui: &Ui, date: Date, rect: Rect) {
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Capture>(capture_id())
            .year_cards
            .insert(date, rect)
    });
}
pub(super) fn date_geometry(ui: &Ui, date: Date, marker: Rect, surface: Option<Rect>, today: Date) {
    let (needed, selected) = ui.ctx().data_mut(|d| {
        let capture = d.get_temp_mut_or_default::<Capture>(capture_id());
        (
            capture.enabled && capture.months.contains(&month(date)),
            capture.selected == Some(date),
        )
    });
    if !needed {
        return;
    }
    let style = if surface.is_some() {
        DateMarker::MONTH
    } else {
        DateMarker::YEAR
    };
    let number = style.number(ui, date, marker, date == today);
    let mut shapes = vec![(ElementId::DayNumber(date), number)];
    if let Some(rect) = surface {
        shapes.push((
            ElementId::DaySurface(date),
            day_surface(rect, month_day_fill(date), Stage::Month),
        ));
    }
    if date == today || surface.is_some() && selected {
        shapes.push((
            ElementId::Highlight(date),
            DateMarker::highlight(marker, date == today),
        ));
    }
    ui.ctx().data_mut(|d| {
        let capture = d.get_temp_mut_or_default::<Capture>(capture_id());
        for (key, shape) in shapes {
            let bounds = element_bounds(&shape);
            capture.geometry.insert(
                key,
                VisualElement {
                    bounds,
                    shapes: vec![epaint::ClippedShape::new(ui.clip_rect(), shape)],
                },
            );
        }
    });
}
pub(super) fn task_date(ui: &Ui, task: &Task, done: bool) {
    ui.ctx().data_mut(|d| {
        let capture = d.get_temp_mut_or_default::<Capture>(capture_id());
        capture.added_task_visible |= capture.added_task == Some(task.id);
        if capture.enabled
            && !done
            && let Some(date) = task.due
        {
            capture.task_dates.insert(task.id, date);
        }
    });
}
pub(super) fn track_added_task(ctx: &Context, task: Option<Id>) {
    if task.is_some() {
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<Capture>(capture_id())
                .added_task = task
        });
    }
}
pub(super) fn added_task_visible(ctx: &Context) -> bool {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Capture>(capture_id())
            .added_task_visible
    })
}
pub(super) fn badge_geometry(ui: &Ui, date: Date, rect: Rect, count: usize, overdue: bool) {
    let needed = ui.ctx().data_mut(|d| {
        let capture = d.get_temp_mut_or_default::<Capture>(capture_id());
        capture.enabled && capture.months.contains(&month(date))
    });
    if !needed {
        return;
    }
    let color = if overdue { RED } else { INK };
    let fill = if overdue { ERROR_FILL } else { TASK_FILL };
    let text = ui.painter().layout_no_wrap(
        count.to_string(),
        FontId::proportional(if count > 999 { 8.0 } else { 10.0 }),
        color,
    );
    let shapes = [
        (
            ElementId::TaskBadge(date),
            Shape::rect_filled(rect, CARD_RADIUS, fill),
        ),
        (
            ElementId::TaskCount(date),
            aligned_galley(rect.center(), Align2::CENTER_CENTER, text, color),
        ),
    ];
    ui.ctx().data_mut(|d| {
        let capture = d.get_temp_mut_or_default::<Capture>(capture_id());
        for (key, shape) in shapes {
            capture.geometry.insert(
                key,
                VisualElement {
                    bounds: element_bounds(&shape),
                    shapes: vec![epaint::ClippedShape::new(ui.clip_rect(), shape)],
                },
            );
        }
    });
}
pub(super) fn capture_enabled(ctx: &Context, enabled: bool) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Capture>(capture_id()).enabled = enabled);
}

pub(super) fn paint_index(ui: &Ui) -> usize {
    ui.ctx().graphics(|graphics| {
        graphics
            .get(ui.layer_id())
            .map_or(0, |list| list.next_idx().0)
    })
}

pub(super) fn capture_span(ui: &Ui, start: usize) {
    let end = paint_index(ui);
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Capture>(capture_id())
            .spans
            .push((ui.layer_id(), start..end))
    });
}

pub(super) fn element<R>(ui: &mut Ui, key: ElementId, paint: impl FnOnce(&mut Ui) -> R) -> R {
    let enabled = ui
        .ctx()
        .data_mut(|d| d.get_temp_mut_or_default::<Capture>(capture_id()).enabled);
    let start = if enabled { paint_index(ui) } else { 0 };
    let value = paint(ui);
    if enabled {
        let end = paint_index(ui);
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<Capture>(capture_id())
                .marks
                .push((key, ui.layer_id(), start..end))
        });
    }
    value
}
#[derive(Clone)]
pub(super) struct VisualElement {
    pub(super) shapes: Vec<epaint::ClippedShape>,
    pub(super) bounds: Rect,
}
#[derive(Clone)]
pub(super) struct CalendarPaint {
    pub(super) elements: BTreeMap<ElementId, VisualElement>,
    background: Vec<epaint::ClippedShape>,
    raw: Vec<epaint::ClippedShape>,
    pub(super) bounds: Rect,
    pub(super) cards: BTreeMap<Date, Rect>,
    task_dates: BTreeMap<Id, Date>,
    pub(super) month_sections: BTreeSet<Date>,
    year_cards: BTreeMap<Date, Rect>,
}
// Invisible endpoints still carry layout geometry (e.g. today's colored
// marker becomes transparent beside the date in the Day heading).
fn element_bounds(shape: &Shape) -> Rect {
    match shape {
        Shape::Rect(rect) => rect.rect,
        _ => shape.visual_bounding_rect(),
    }
}
impl CalendarPaint {
    #[cfg(test)]
    pub(super) fn background(&self) -> &[epaint::ClippedShape] {
        &self.background
    }

    pub fn capture(ctx: &Context, bounds: Rect, cards: BTreeMap<Date, Rect>) -> Self {
        let capture = ctx.data(|d| d.get_temp::<Capture>(capture_id()).unwrap_or_default());
        let mut elements = BTreeMap::new();
        let mut tagged = std::collections::HashSet::new();
        let mut background = Vec::new();
        let mut raw = Vec::new();
        ctx.graphics(|g| {
            for (key, layer, range) in &capture.marks {
                if let Some(list) = g.get(*layer) {
                    let shapes: Vec<_> = list
                        .all_entries()
                        .enumerate()
                        .skip(range.start)
                        .take(range.len())
                        .filter_map(|(n, s)| {
                            tagged.insert((*layer, n));
                            (!matches!(s.shape, Shape::Noop)
                                && element_bounds(&s.shape).intersects(s.clip_rect))
                            .then(|| s.clone())
                        })
                        .collect();
                    let rect = shapes
                        .iter()
                        .fold(Rect::NOTHING, |r, s| r.union(element_bounds(&s.shape)));
                    if rect.is_finite() && rect.is_positive() {
                        elements.insert(
                            *key,
                            VisualElement {
                                shapes,
                                bounds: rect,
                            },
                        );
                    }
                }
            }
            for (layer, range) in &capture.spans {
                if let Some(list) = g.get(*layer) {
                    raw.extend(
                        list.all_entries()
                            .skip(range.start)
                            .take(range.len())
                            .cloned(),
                    );
                    background.extend(
                        list.all_entries()
                            .enumerate()
                            .skip(range.start)
                            .take(range.len())
                            .filter(|(n, s)| {
                                !tagged.contains(&(*layer, *n)) && !matches!(s.shape, Shape::Noop)
                            })
                            .map(|(_, s)| s.clone()),
                    );
                }
            }
        });
        for (key, geometry) in capture.geometry {
            elements.entry(key).or_insert(geometry);
        }
        Self {
            elements,
            background,
            raw,
            bounds,
            cards,
            task_dates: capture.task_dates,
            month_sections: capture.month_sections,
            year_cards: capture.year_cards,
        }
    }
}

impl CalendarPaint {
    // Complete destination cards even across a year boundary. Layout metadata
    // covers the existing bounded year window; only requested months get shapes.
    pub fn complete_year_months(
        &mut self,
        ui: &Ui,
        months: &BTreeSet<Date>,
        count_on: &impl Fn(Date) -> usize,
        today: Date,
    ) {
        for date in months {
            let Some(rect) = self.year_cards.get(date).copied() else {
                continue;
            };
            let clip = self.bounds;
            let mut put = |key, shape: Shape| {
                self.elements.entry(key).or_insert_with(|| VisualElement {
                    bounds: element_bounds(&shape),
                    shapes: vec![epaint::ClippedShape::new(clip, shape)],
                });
            };
            put(
                ElementId::MonthSurface(*date),
                Shape::rect_filled(rect, PANEL_RADIUS, BASE),
            );
            put(
                ElementId::MonthName(*date),
                year_month_title(ui, rect, *date),
            );
            for column in 0..7 {
                put(
                    ElementId::Weekday(*date, column),
                    year_month_weekday(ui, rect, column),
                );
            }
            for (d, marker) in year_date_markers(rect, *date) {
                put(
                    ElementId::DayNumber(d),
                    DateMarker::YEAR.number(ui, d, marker, d == today),
                );
                if d == today {
                    put(ElementId::Highlight(d), DateMarker::highlight(marker, true));
                }
                let count = count_on(d);
                if count > 0 {
                    let (badge, fill, text) = year_task_badge(ui, marker, count, d < today);
                    put(
                        ElementId::TaskBadge(d),
                        Shape::rect_filled(badge, CARD_RADIUS, fill),
                    );
                    put(ElementId::TaskCount(d), text);
                }
            }
        }
    }
}

pub(super) struct StageZoom {
    pub started: Option<f64>,
    pub prepared_frame: Option<u64>,
    pub source: CalendarPaint,
    pub middle: Option<CalendarPaint>,
    pub from_stage: Stage,
    pub to_stage: Stage,
    pub date: Date,
}
impl StageZoom {
    pub const DURATION: f64 = 0.20;
    pub fn duration(&self) -> f64 {
        Self::duration_between(self.from_stage, self.to_stage)
    }
    pub fn duration_between(from: Stage, to: Stage) -> f64 {
        if (from as u8).abs_diff(to as u8) == 2 {
            0.30
        } else {
            Self::DURATION
        }
    }
    pub fn progress(&self, now: f64) -> f32 {
        Self::progress_at(self.from_stage, self.to_stage, self.started, now)
    }
    pub fn progress_at(from: Stage, to: Stage, started: Option<f64>, now: f64) -> f32 {
        let Some(start) = started else {
            return 0.0;
        };
        ease_out(((now - start) / Self::duration_between(from, to)) as f32)
    }
    pub fn prepare(&mut self, stage: Stage, scene: &CalendarPaint, frame: u64) -> bool {
        if self.prepared_frame.is_some() {
            return false;
        }
        if stage == self.to_stage {
            self.prepared_frame = Some(frame);
            false
        } else {
            self.middle = Some(scene.clone());
            true
        }
    }
    fn scenes<'a>(&'a self, target: &'a CalendarPaint) -> Vec<&'a CalendarPaint> {
        let mut scenes = vec![&self.source];
        if let Some(middle) = &self.middle {
            scenes.push(middle);
        }
        scenes.push(target);
        if (self.from_stage as u8) > (self.to_stage as u8) {
            scenes.reverse();
        }
        scenes
    }
    pub fn scroll_stage(&self, target: &CalendarPaint, now: f64) -> Stage {
        let base = if (self.from_stage as u8) < (self.to_stage as u8) {
            self.from_stage
        } else {
            self.to_stage
        };
        let scenes = self.scenes(target);
        let path = CameraPath::new(&scenes, base, self.date);
        let inward = (self.from_stage as u8) < (self.to_stage as u8);
        let along = if inward {
            self.progress(now)
        } else {
            1.0 - self.progress(now)
        };
        let (leg, _) = path.leg(along * path.distance());
        match base as usize + leg + usize::from(inward) {
            0 => Stage::Year,
            1 => Stage::Month,
            _ => Stage::Day,
        }
    }
    pub fn paint(&self, ui: &Ui, target: &CalendarPaint, now: f64) {
        let ctx = ui.ctx();
        let capture = ctx.data(|d| d.get_temp::<Capture>(capture_id()).unwrap_or_default());
        ctx.graphics_mut(|g| {
            for (layer, range) in &capture.spans {
                if let Some(list) = g.get_mut(*layer) {
                    for n in range.clone() {
                        list.reset_shape(egui::layers::ShapeIdx(n));
                    }
                }
            }
        });
        let clip = target.bounds;
        let progress = self.progress(now);
        let shapes = if progress == 0.0 {
            self.source.raw.clone()
        } else if progress >= 1.0 {
            target.raw.clone()
        } else {
            let scenes = self.scenes(target);
            let base = if (self.from_stage as u8) < (self.to_stage as u8) {
                self.from_stage
            } else {
                self.to_stage
            };
            let path = CameraPath::new(&scenes, base, self.date);
            let along = if (self.from_stage as u8) < (self.to_stage as u8) {
                progress
            } else {
                1.0 - progress
            };
            let distance = along * path.distance();
            let (leg, t) = path.leg(distance);
            let camera = path.camera(distance, clip.center());
            render_leg(
                scenes[leg],
                scenes[leg + 1],
                camera * path.embedding[leg],
                camera * path.embedding[leg + 1],
                t,
                clip,
                self.date,
            )
        };
        let painter = ctx.layer_painter(ui.layer_id());
        for entry in shapes {
            let clip = entry.clip_rect.intersect(clip);
            if clip.is_positive() {
                painter.with_clip_rect(clip).add(entry.shape);
            }
        }
        ctx.request_repaint();
    }
}

// Put all layouts into one nested world. A single camera moves through that
// world; matching velocity at Month does not depend on restarting a leg timer.
pub(super) struct CameraPath {
    pub embedding: Vec<emath::TSTransform>,
    pub distance: Vec<f32>,
    translations: Vec<Vec2>,
}
impl CameraPath {
    pub fn new(scenes: &[&CalendarPaint], base: Stage, date: Date) -> Self {
        let mut embedding = vec![emath::TSTransform::IDENTITY];
        let mut distance = vec![0.0];
        let mut translations = vec![Vec2::ZERO];
        for i in 1..scenes.len() {
            let key = if base == Stage::Year && i == 1 {
                month(date)
            } else {
                date
            };
            let card = scenes[i - 1]
                .cards
                .get(&key)
                .copied()
                .unwrap_or(scenes[i - 1].bounds)
                .intersect(scenes[i - 1].bounds);
            let card = if card.is_positive() {
                card
            } else {
                scenes[i - 1].bounds
            };
            let view = scenes[i].bounds;
            let scale = (card.width() / view.width())
                .min(card.height() / view.height())
                .clamp(0.02, 0.95);
            let fit =
                emath::TSTransform::new(card.min.to_vec2() - view.min.to_vec2() * scale, scale);
            let transform = embedding[i - 1] * fit;
            embedding.push(transform);
            distance.push(-transform.scaling.ln());
            translations.push(transform.inverse().translation);
        }
        Self {
            embedding,
            distance,
            translations,
        }
    }
    pub fn distance(&self) -> f32 {
        *self.distance.last().unwrap()
    }
    pub fn leg(&self, distance: f32) -> (usize, f32) {
        let i = self
            .distance
            .partition_point(|d| *d <= distance)
            .saturating_sub(1)
            .min(self.distance.len() - 2);
        (
            i,
            ((distance - self.distance[i]) / (self.distance[i + 1] - self.distance[i]))
                .clamp(0.0, 1.0),
        )
    }
    pub fn camera(&self, distance: f32, _screen_center: Pos2) -> emath::TSTransform {
        let (i, _) = self.leg(distance);
        let scale = distance.exp();
        let s0 = self.distance[i].exp();
        let s1 = self.distance[i + 1].exp();
        let t = ((scale - s0) / (s1 - s0)).clamp(0.0, 1.0);
        let tangent = |n: usize| {
            let a = n.saturating_sub(1);
            let b = (n + 1).min(self.translations.len() - 1);
            (self.translations[b] - self.translations[a])
                / (self.distance[b].exp() - self.distance[a].exp())
        };
        let t2 = t * t;
        let t3 = t2 * t;
        let translation = self.translations[i] * (2.0 * t3 - 3.0 * t2 + 1.0)
            + tangent(i) * (s1 - s0) * (t3 - 2.0 * t2 + t)
            + self.translations[i + 1] * (-2.0 * t3 + 3.0 * t2)
            + tangent(i + 1) * (s1 - s0) * (t3 - t2);
        emath::TSTransform::new(translation, scale)
    }
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn window(t: f32, start: f32, end: f32) -> f32 {
    smooth((t - start) / (end - start))
}
fn surface(key: &ElementId) -> bool {
    matches!(
        key,
        ElementId::MonthSurface(_)
            | ElementId::DaySurface(_)
            | ElementId::TaskSurface(_)
            | ElementId::Highlight(_)
    )
}
#[allow(clippy::too_many_arguments)]
fn render_leg(
    a: &CalendarPaint,
    b: &CalendarPaint,
    at: emath::TSTransform,
    bt: emath::TSTransform,
    t: f32,
    clip: Rect,
    focus: Date,
) -> Vec<epaint::ClippedShape> {
    let year_month = !a.year_cards.is_empty() && b.year_cards.is_empty();
    let focused_month = month(focus);
    let layout = window(t, 0.20, 0.92);
    let outgoing = 1.0 - window(t, 0.28, 0.60);
    let incoming = window(t, 0.50, 0.90);
    let keys: BTreeSet<_> = a
        .elements
        .keys()
        .chain(b.elements.keys())
        .copied()
        .collect();
    let (task_groups, grouped) = badge_tasks(
        a,
        b,
        at,
        bt,
        layout,
        clip,
        year_month.then_some(focused_month),
    );
    let mut shapes = Vec::new();
    for surfaces in [true, false] {
        if !surfaces {
            shapes.extend(task_groups.clone());
            shapes.extend(transformed(&a.background, at, clip, outgoing));
            shapes.extend(transformed(&b.background, bt, clip, incoming));
        }
        for key in &keys {
            if grouped.contains(key) || surface(key) != surfaces {
                continue;
            }
            if year_month && element_month(key, a, b).is_some_and(|date| date != focused_month) {
                // Neighbor layouts stay on their respective camera planes. They
                // never travel diagonally from a timeline section to a grid slot.
                // The focus zoom hides the change of surrounding arrangement.
                if let Some(old) = a.elements.get(key) {
                    shapes.extend(transformed(
                        &old.shapes,
                        at,
                        clip,
                        1.0 - window(t, 0.30, 0.60),
                    ));
                }
                if !matches!(key, ElementId::Weekday(..))
                    && let Some(new) = b.elements.get(key)
                {
                    shapes.extend(transformed(&new.shapes, bt, clip, window(t, 0.65, 0.95)));
                }
                continue;
            }
            match (a.elements.get(key), b.elements.get(key)) {
                (Some(old), Some(new)) => {
                    let old = transform_element(old, at);
                    let new = transform_element(new, bt);
                    let clip = match key {
                        ElementId::TaskTitle(id) | ElementId::TaskStrike(id) => {
                            let card = ElementId::TaskSurface(*id);
                            match (a.elements.get(&card), b.elements.get(&card)) {
                                (Some(from), Some(to)) => clip.intersect(blend_rect(
                                    at * from.bounds,
                                    bt * to.bounds,
                                    layout,
                                )),
                                _ => clip,
                            }
                        }
                        _ => clip,
                    };
                    shapes.extend(interpolate_element(&old, &new, layout, clip));
                }
                (Some(old), None) => shapes.extend(transformed(&old.shapes, at, clip, outgoing)),
                (None, Some(new)) => {
                    if let ElementId::TaskDetails(id) | ElementId::TaskEdit(id) = key
                        && let (Some(old_card), Some(new_card)) = (
                            a.elements.get(&ElementId::TaskSurface(*id)),
                            b.elements.get(&ElementId::TaskSurface(*id)),
                        )
                    {
                        let from = at * old_card.bounds;
                        let to = bt * new_card.bounds;
                        let card = blend_rect(from, to, layout);
                        let follow = emath::TSTransform::from_translation(card.min - to.min) * bt;
                        shapes.extend(transformed(
                            &new.shapes,
                            follow,
                            clip.intersect(card),
                            window(layout, 0.82, 1.0),
                        ));
                    } else {
                        shapes.extend(transformed(&new.shapes, bt, clip, incoming));
                    }
                }
                _ => {}
            }
        }
    }
    shapes
}
fn element_month(key: &ElementId, a: &CalendarPaint, b: &CalendarPaint) -> Option<Date> {
    match key {
        ElementId::MonthSurface(date)
        | ElementId::MonthName(date)
        | ElementId::Weekday(date, _) => Some(month(*date)),
        ElementId::DaySurface(date)
        | ElementId::Highlight(date)
        | ElementId::DayNumber(date)
        | ElementId::TaskBadge(date)
        | ElementId::TaskCount(date) => Some(month(*date)),
        ElementId::TaskSurface(id)
        | ElementId::TaskTitle(id)
        | ElementId::TaskPriority(id)
        | ElementId::TaskStrike(id)
        | ElementId::TaskEdit(id)
        | ElementId::TaskDetails(id) => b
            .task_dates
            .get(id)
            .or_else(|| a.task_dates.get(id))
            .map(|date| month(*date))
            .or_else(|| {
                // Completed cards have no badge membership, but still belong to
                // their month for camera routing.
                [b, a].into_iter().find_map(|scene| {
                    let card = scene.elements.get(&ElementId::TaskSurface(*id))?;
                    scene.elements.iter().find_map(|(key, cell)| {
                        if let ElementId::DaySurface(date) = key {
                            cell.bounds
                                .contains(card.bounds.center())
                                .then_some(month(*date))
                        } else {
                            None
                        }
                    })
                })
            }),
        ElementId::Year(_) => None,
    }
}
// Each date's one Year badge opens into a bounded group of visible unfinished
// Month cards. Completed tasks are excluded because Year counts exclude them.
#[allow(clippy::too_many_arguments)]
fn badge_tasks(
    a: &CalendarPaint,
    b: &CalendarPaint,
    at: emath::TSTransform,
    bt: emath::TSTransform,
    t: f32,
    clip: Rect,
    focused_month: Option<Date>,
) -> (Vec<epaint::ClippedShape>, BTreeSet<ElementId>) {
    let mut groups: BTreeMap<Date, Vec<Id>> = BTreeMap::new();
    for (id, date) in &b.task_dates {
        if focused_month.is_none_or(|focus| month(*date) == focus)
            && a.elements.contains_key(&ElementId::TaskBadge(*date))
            && b.elements.contains_key(&ElementId::TaskSurface(*id))
        {
            groups.entry(*date).or_default().push(*id);
        }
    }
    let mut shapes = Vec::new();
    let mut handled = BTreeSet::new();
    for (date, ids) in groups {
        let badge_key = ElementId::TaskBadge(date);
        let count_key = ElementId::TaskCount(date);
        let badge = transform_element(&a.elements[&badge_key], at);
        let region = ids.iter().fold(Rect::NOTHING, |rect, id| {
            rect.union(bt * b.elements[&ElementId::TaskSurface(*id)].bounds)
        });
        let area = blend_rect(badge.bounds, region, window(t, 0.0, 0.85));
        let split = window(t, 0.45, 0.85);
        let mut surface = badge.shapes[0].clone();
        if let Shape::Rect(rect) = &mut surface.shape {
            rect.rect = area;
        }
        surface.clip_rect = clip;
        if split < 1.0 {
            epaint::shape_transform::adjust_colors(&mut surface.shape, move |c| {
                *c = c.gamma_multiply(1.0 - split)
            });
            shapes.push(surface);
        }
        handled.insert(badge_key);
        handled.insert(count_key);
        if let Some(count) = a.elements.get(&count_key) {
            let count = transform_element(count, at);
            let pos = area.center() - count.bounds.center();
            shapes.extend(transformed(
                &count.shapes,
                emath::TSTransform::from_translation(pos),
                clip.intersect(area),
                1.0 - window(t, 0.18, 0.48),
            ));
        }
        let map = emath::RectTransform::from_to(region, area);
        for id in ids {
            let card_key = ElementId::TaskSurface(id);
            let target = transform_element(&b.elements[&card_key], bt);
            let card = map.transform_rect(target.bounds);
            let mut surface = target.shapes[0].clone();
            if let Shape::Rect(rect) = &mut surface.shape {
                rect.rect = card;
            }
            surface.clip_rect = clip;
            if split > 0.0 {
                epaint::shape_transform::adjust_colors(&mut surface.shape, move |c| {
                    *c = c.gamma_multiply(split)
                });
                shapes.push(surface);
            }
            handled.insert(card_key);
            for key in [
                ElementId::TaskTitle(id),
                ElementId::TaskPriority(id),
                ElementId::TaskEdit(id),
                ElementId::TaskDetails(id),
                ElementId::TaskStrike(id),
            ] {
                if let Some(element) = b.elements.get(&key) {
                    let element = transform_element(element, bt);
                    let scale = (card.width() / target.bounds.width())
                        .min(card.height() / target.bounds.height());
                    let follow = emath::TSTransform::new(
                        card.min.to_vec2() - target.bounds.min.to_vec2() * scale,
                        scale,
                    );
                    shapes.extend(transformed(
                        &element.shapes,
                        follow,
                        clip.intersect(card),
                        window(t, 0.48, 0.95),
                    ));
                    handled.insert(key);
                }
            }
        }
    }
    (shapes, handled)
}

fn transformed(
    shapes: &[epaint::ClippedShape],
    transform: emath::TSTransform,
    clip: Rect,
    opacity: f32,
) -> Vec<epaint::ClippedShape> {
    if opacity <= 0.0 {
        return Vec::new();
    }
    shapes
        .iter()
        .filter_map(|entry| {
            let clip_rect = (transform * entry.clip_rect).intersect(clip);
            if !clip_rect.is_positive() {
                return None;
            }
            let mut shape = entry.shape.clone();
            shape.transform(transform);
            if opacity < 1.0 {
                if let Shape::Text(text) = &mut shape {
                    text.opacity_factor *= opacity;
                } else {
                    epaint::shape_transform::adjust_colors(&mut shape, move |c| {
                        if *c != Color32::PLACEHOLDER {
                            *c = c.gamma_multiply(opacity);
                        }
                    });
                }
            }
            Some(epaint::ClippedShape::new(clip_rect, shape))
        })
        .collect()
}
fn transform_element(element: &VisualElement, transform: emath::TSTransform) -> VisualElement {
    VisualElement {
        shapes: transformed(&element.shapes, transform, Rect::EVERYTHING, 1.0),
        bounds: transform * element.bounds,
    }
}
pub(super) fn interpolate_element(
    old: &VisualElement,
    new: &VisualElement,
    t: f32,
    clip: Rect,
) -> Vec<epaint::ClippedShape> {
    if old.shapes.len() == 1 && new.shapes.len() == 1 {
        match (&old.shapes[0].shape, &new.shapes[0].shape) {
            (Shape::Text(a), Shape::Text(b)) if a.galley.text() == b.galley.text() => {
                return text_block(a, b, t, clip);
            }
            (Shape::Rect(a), Shape::Rect(b)) => {
                let mut rect = b.clone();
                rect.rect = blend_rect(a.rect, b.rect, t);
                rect.fill = blend_color(a.fill, b.fill, t);
                rect.stroke.color = blend_color(a.stroke.color, b.stroke.color, t);
                rect.stroke.width = egui::lerp(a.stroke.width..=b.stroke.width, t);
                let radius = |a: u8, b: u8| egui::lerp(a as f32..=b as f32, t).round() as u8;
                rect.corner_radius = CornerRadius {
                    nw: radius(a.corner_radius.nw, b.corner_radius.nw),
                    ne: radius(a.corner_radius.ne, b.corner_radius.ne),
                    sw: radius(a.corner_radius.sw, b.corner_radius.sw),
                    se: radius(a.corner_radius.se, b.corner_radius.se),
                };
                return vec![epaint::ClippedShape::new(clip, Shape::Rect(rect))];
            }
            _ => {}
        }
    }
    // Whole visual groups reposition together. Layout changes are local blends,
    // never per-letter mesh edits or a dissolve between complete view images.
    let bounds = blend_rect(old.bounds, new.bounds, t);
    let fit = |from: Rect| {
        let scale = (bounds.width() / from.width()).min(bounds.height() / from.height());
        emath::TSTransform::new(bounds.min.to_vec2() - from.min.to_vec2() * scale, scale)
    };
    let blend = window(t, 0.72, 1.0);
    let mut shapes = transformed(&old.shapes, fit(old.bounds), clip, 1.0 - blend);
    shapes.extend(transformed(&new.shapes, fit(new.bounds), clip, blend));
    shapes
}
fn text_block(
    a: &epaint::TextShape,
    b: &epaint::TextShape,
    t: f32,
    clip: Rect,
) -> Vec<epaint::ClippedShape> {
    let font =
        |text: &epaint::TextShape| text.galley.rows.first().map_or(14.0, |r| r.size.y).max(0.1);
    let size = egui::lerp(font(a)..=font(b), t);
    let pos = a.pos.lerp(b.pos, t);
    let same_lines = a.galley.rows.len() == b.galley.rows.len()
        && a.galley
            .rows
            .iter()
            .zip(&b.galley.rows)
            .all(|(a, b)| a.text() == b.text());
    let text = if t >= 1.0 || !same_lines && t >= 0.86 {
        b
    } else {
        a
    };
    let scale = size / font(text);
    let mut shape = Shape::Text(text.clone());
    shape.transform(emath::TSTransform::new(
        pos.to_vec2() - text.pos.to_vec2() * scale,
        scale,
    ));
    let color = |text: &epaint::TextShape| {
        text.override_text_color.unwrap_or_else(|| {
            text.galley
                .job
                .sections
                .first()
                .map_or(text.fallback_color, |s| {
                    if s.format.color == Color32::PLACEHOLDER {
                        text.fallback_color
                    } else {
                        s.format.color
                    }
                })
        })
    };
    if let Shape::Text(text) = &mut shape {
        text.override_text_color = Some(blend_color(color(a), color(b), t));
    }
    vec![epaint::ClippedShape::new(clip, shape)]
}
fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from(egui::lerp(Rgba::from(a)..=Rgba::from(b), t))
}
fn blend_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_min_max(a.min.lerp(b.min, t), a.max.lerp(b.max, t))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(bounds: Rect, cards: BTreeMap<Date, Rect>) -> CalendarPaint {
        CalendarPaint {
            elements: BTreeMap::new(),
            background: Vec::new(),
            raw: Vec::new(),
            bounds,
            cards,
            task_dates: BTreeMap::new(),
            month_sections: BTreeSet::new(),
            year_cards: BTreeMap::new(),
        }
    }
    #[test]
    fn neighboring_months_follow_camera_planes_instead_of_crossing_between_layouts() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let clip = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0));
            let focus = Date::from_ymd_opt(2026, 11, 18).unwrap();
            let neighbor = Date::from_ymd_opt(2026, 12, 1).unwrap();
            let mut year = scene(clip, BTreeMap::new());
            let mut timeline = scene(clip, BTreeMap::new());
            year.year_cards.insert(month(focus), clip);
            timeline.month_sections.insert(neighbor);
            let make = |name: &str, pos: Pos2| {
                let galley =
                    ui.painter()
                        .layout_no_wrap(name.into(), FontId::proportional(18.0), INK);
                let shape = Shape::galley(pos, galley, INK);
                VisualElement {
                    bounds: element_bounds(&shape),
                    shapes: vec![epaint::ClippedShape::new(clip, shape)],
                }
            };
            year.elements.insert(
                ElementId::MonthName(neighbor),
                make("December", pos2(400.0, 100.0)),
            );
            timeline.elements.insert(
                ElementId::MonthName(neighbor),
                make("December", pos2(50.0, 500.0)),
            );
            let at = emath::TSTransform::new(vec2(-20.0, -10.0), 1.1);
            let bt = emath::TSTransform::new(vec2(100.0, 0.0), 0.8);
            let source = at * pos2(400.0, 100.0);
            let target = bt * pos2(50.0, 500.0);
            for progress in [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 0.8, 0.6, 0.4, 0.2, 0.0] {
                let rendered = render_leg(&year, &timeline, at, bt, progress, clip, focus);
                let labels: Vec<_> = rendered
                    .iter()
                    .filter_map(|s| {
                        if let Shape::Text(t) = &s.shape {
                            Some(t)
                        } else {
                            None
                        }
                    })
                    .collect();
                assert!(
                    labels.len() <= 1,
                    "surrounding arrangements must not crossfade over each other"
                );
                for label in labels {
                    assert!(
                        label.pos.distance(source) < 0.01 || label.pos.distance(target) < 0.01,
                        "neighbor took an interpolated crossing route: {:?}",
                        label.pos
                    );
                }
            }
            // Unfinished tasks of another month must not start a badge-to-card
            // morph across the focused month either.
            let badge = Rect::from_min_size(pos2(420.0, 140.0), vec2(18.0, 14.0));
            let shape = Shape::rect_filled(badge, CARD_RADIUS, TASK_FILL);
            year.elements.insert(
                ElementId::TaskBadge(neighbor),
                VisualElement {
                    bounds: badge,
                    shapes: vec![epaint::ClippedShape::new(clip, shape)],
                },
            );
            timeline.elements.insert(
                ElementId::TaskSurface(1),
                make("Neighbor task", pos2(60.0, 540.0)),
            );
            timeline.task_dates.insert(1, neighbor);
            let (_, handled) = badge_tasks(&year, &timeline, at, bt, 0.5, clip, Some(month(focus)));
            assert!(!handled.contains(&ElementId::TaskSurface(1)));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn badge_expands_into_several_cards_and_gathers_at_the_same_anchor() {
        let date = Date::from_ymd_opt(2026, 11, 18).unwrap();
        let clip = Rect::from_min_size(Pos2::ZERO, vec2(700.0, 600.0));
        let mut year = scene(clip, BTreeMap::new());
        let mut month = scene(clip, BTreeMap::new());
        let visual = |rect: Rect| VisualElement {
            bounds: rect,
            shapes: vec![epaint::ClippedShape::new(
                clip,
                Shape::rect_filled(rect, CARD_RADIUS, TASK_FILL),
            )],
        };
        let badge = Rect::from_min_size(pos2(300.0, 300.0), vec2(18.0, 14.0));
        year.elements
            .insert(ElementId::TaskBadge(date), visual(badge));
        let first = Rect::from_min_size(pos2(100.0, 160.0), vec2(150.0, 55.0));
        let second = Rect::from_min_size(pos2(100.0, 220.0), vec2(150.0, 85.0));
        for (id, rect) in [(1, first), (2, second)] {
            month
                .elements
                .insert(ElementId::TaskSurface(id), visual(rect));
            month.task_dates.insert(id, date);
        }
        // A completed card has no entry in task_dates, matching capture policy.
        month.elements.insert(
            ElementId::TaskSurface(3),
            visual(Rect::from_min_size(pos2(100.0, 310.0), vec2(150.0, 55.0))),
        );
        let identity = emath::TSTransform::IDENTITY;
        let (initial, handled) = badge_tasks(&year, &month, identity, identity, 0.0, clip, None);
        assert_eq!(initial.len(), 1);
        let Shape::Rect(rect) = &initial[0].shape else {
            panic!("expected badge");
        };
        assert_eq!(rect.rect, badge);
        assert!(handled.contains(&ElementId::TaskBadge(date)));
        assert!(handled.contains(&ElementId::TaskSurface(1)));
        assert!(handled.contains(&ElementId::TaskSurface(2)));
        assert!(!handled.contains(&ElementId::TaskSurface(3)));
        let (middle, _) = badge_tasks(&year, &month, identity, identity, 0.4, clip, None);
        let Shape::Rect(rect) = &middle[0].shape else {
            panic!("expected expanding group");
        };
        assert!(rect.rect.width() > badge.width() && rect.rect.width() < first.width());
        let (opened, _) = badge_tasks(&year, &month, identity, identity, 1.0, clip, None);
        assert_eq!(opened.len(), 2);
        for (shape, expected) in opened.iter().zip([first, second]) {
            let Shape::Rect(rect) = &shape.shape else {
                panic!("expected card");
            };
            assert_eq!(rect.rect, expected);
            assert_eq!(rect.fill, TASK_FILL);
            assert_eq!(shape.clip_rect, clip);
        }
        // Both directions evaluate this same path; reducing progress gathers
        // the card group at the exact original badge rather than fading it away.
        let mut last = first.union(second).width();
        for progress in [0.8, 0.6, 0.4, 0.2, 0.0] {
            let (shapes, _) = badge_tasks(&year, &month, identity, identity, progress, clip, None);
            let bounds = shapes
                .iter()
                .fold(Rect::NOTHING, |r, s| r.union(element_bounds(&s.shape)));
            assert!(bounds.width() <= last + 0.01);
            last = bounds.width();
        }
        assert!((last - badge.width()).abs() < 0.01);
    }

    #[test]
    fn camera_passes_through_month_with_continuous_nonzero_velocity() {
        let date = Date::from_ymd_opt(2026, 1, 17).unwrap();
        let view = Rect::from_min_size(pos2(24.0, 140.0), vec2(650.0, 460.0));
        let year = scene(
            view,
            BTreeMap::from([(
                month(date),
                Rect::from_min_size(pos2(250.0, 240.0), vec2(200.0, 220.0)),
            )]),
        );
        let month_scene = scene(
            view,
            BTreeMap::from([(
                date,
                Rect::from_min_size(pos2(220.0, 300.0), vec2(85.0, 140.0)),
            )]),
        );
        let day = scene(view, BTreeMap::new());
        let path = CameraPath::new(&[&year, &month_scene, &day], Stage::Year, date);
        let join = path.distance[1];
        let at = path.camera(join, view.center());
        let identity = at * path.embedding[1];
        assert!((identity.scaling - 1.0).abs() < 0.0001);
        assert!(identity.translation.length() < 0.001);
        let point = pos2(300.0, 280.0);
        let epsilon = 0.001;
        let position = at * point;
        let before = path.camera(join - epsilon, view.center()) * point;
        let after = path.camera(join + epsilon, view.center()) * point;
        let incoming = (position - before) / epsilon;
        let outgoing = (after - position) / epsilon;
        assert!(
            incoming.length() > 1.0 && outgoing.length() > 1.0,
            "must not stop at Month"
        );
        assert!(
            (incoming - outgoing).length() / incoming.length() < 0.02,
            "velocity must be continuous: {incoming:?} vs {outgoing:?}"
        );
        // A single global easing curve has nonzero slope at the internal stage.
        let u = join / path.distance();
        assert!((ease_out(u + 0.0001) - ease_out(u - 0.0001)) / 0.0002 > 0.1);
        let end = path.camera(path.distance(), view.center()) * path.embedding[2];
        assert!((end.scaling - 1.0).abs() < 0.0001);
        assert!(end.translation.length() < 0.001);
    }
    #[test]
    fn wrapping_changes_blend_whole_blocks_without_rearranging_letters() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let title = "Review the first chapter with notes";
            let old = epaint::TextShape::new(
                pos2(150.0, 300.0),
                ui.painter()
                    .layout(title.into(), FontId::proportional(14.0), INK, 80.0),
                INK,
            );
            let new = epaint::TextShape::new(
                pos2(30.0, 200.0),
                ui.painter()
                    .layout(title.into(), FontId::proportional(14.0), INK, 600.0),
                INK,
            );
            assert!(old.galley.rows.len() > new.galley.rows.len());
            let moving = text_block(&old, &new, 0.6, ui.clip_rect());
            assert_eq!(moving.len(), 1);
            let Shape::Text(text) = &moving[0].shape else {
                panic!("expected whole text block");
            };
            assert_eq!(text.galley.rows.len(), old.galley.rows.len());
            assert_eq!(text.galley.job, old.galley.job);
            for (actual, original) in text.galley.rows.iter().zip(&old.galley.rows) {
                assert_eq!(actual.visuals.mesh.vertices, original.visuals.mesh.vertices);
            }
            let blend = text_block(&old, &new, 0.9, ui.clip_rect());
            assert_eq!(blend.len(), 1);
            let done = text_block(&old, &new, 1.0, ui.clip_rect());
            let Shape::Text(text) = &done[0].shape else {
                panic!("expected whole text block");
            };
            assert_eq!(text.galley.rows.len(), new.galley.rows.len());
        });
        output.textures_delta.clear();
    }
}
