//! Sidebar rows use their final layout for scrolling and move within its viewport.
use super::{
    Row, Rows, TaskCompletions, components::draw_flying_task, motion, s_starts_overdue,
    transition::paint_index,
};
use crate::{
    model::{Date, Id},
    worker::Snapshot,
};
use eframe::egui::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Ord, PartialOrd, Eq, PartialEq)]
pub(super) enum Section {
    Overdue,
    Today,
    Undated,
    Later,
}

impl Section {
    const ALL: [Self; 4] = [Self::Overdue, Self::Today, Self::Undated, Self::Later];

    pub(super) fn heading(row: &Row) -> Option<Self> {
        match row {
            Row::Today => Some(Self::Today),
            Row::Undated => Some(Self::Undated),
            Row::Later => Some(Self::Later),
            row if s_starts_overdue(row) => Some(Self::Overdue),
            _ => None,
        }
    }

    fn direction(self) -> f32 {
        if self == Self::Later { 1.0 } else { -1.0 }
    }
}

#[derive(Clone, Copy, Debug, Ord, PartialOrd, Eq, PartialEq)]
pub(super) struct Key {
    pub(super) section: Section,
    pub(super) task: Option<Id>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Target {
    pub(super) key: Key,
    pub(super) rect: Rect,
}

type Sections = BTreeMap<Section, Rect>;

#[derive(Clone)]
struct PaintedRow {
    rect: Rect,
    shapes: Vec<epaint::ClippedShape>,
}

struct Frame {
    rows: Vec<Target>,
    sections: Sections,
    viewport: Rect,
    scroll_top: f32,
    height: f32,
}

#[derive(Clone, Copy)]
struct Move {
    from: Rect,
    to: Rect,
    begin: f32,
    end: f32,
    clip: Option<Rect>,
}

impl Move {
    fn at(self, time: f32) -> Rect {
        let t = motion::ease_out((time - self.begin) / (self.end - self.begin));
        Rect::from_min_max(
            self.from.min.lerp(self.to.min, t),
            self.from.max.lerp(self.to.max, t),
        )
    }
}

struct Animation {
    started: f64,
    duration: f32,
    height: f32,
    entering: BTreeMap<Key, Move>,
    leaving: BTreeMap<Key, (PaintedRow, Move)>,
}

#[derive(Default)]
pub(super) struct SidebarMotion {
    initialized: bool,
    sections: Vec<(Section, usize)>,
    frame: Option<Frame>,
    painted: BTreeMap<Key, PaintedRow>,
    animation: Option<Animation>,
    time: f32,
}

impl SidebarMotion {
    pub(super) fn empty_initialized() -> Self {
        Self {
            initialized: true,
            ..Self::default()
        }
    }

    pub(super) fn has_visible_rows(&self) -> bool {
        !self.painted.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn begin(
        &mut self,
        ui: &Ui,
        rows: Vec<Target>,
        sections: Sections,
        scroll_top: f32,
        height: f32,
        changed_layout: bool,
        settle: bool,
        suppress_leaving: &BTreeSet<Id>,
    ) {
        let viewport = ui.clip_rect();
        let changed_view = self.frame.as_ref().is_some_and(|frame| {
            frame.viewport.min != viewport.min
                || (frame.viewport.height() - viewport.height()).abs() > 0.5
                || (frame.viewport.width() - viewport.width()).abs() > 12.0
                || (frame.scroll_top - scroll_top).abs() > 0.5
        });
        let frame = Frame {
            rows,
            sections,
            viewport,
            scroll_top,
            height,
        };
        let layout_changed = changed_layout
            && self.frame.as_ref().is_none_or(|previous| {
                frame.rows != previous.rows || frame.sections != previous.sections
            });
        if settle || changed_view {
            self.animation = None;
        } else if self.initialized && layout_changed {
            self.animation = self.transition(ui, &frame, suppress_leaving);
        }
        self.frame = Some(frame);
        self.initialized = true;
        self.painted.clear();
        if let Some(animation) = &self.animation {
            let elapsed = ui.input(|input| input.time - animation.started) as f32;
            self.time = (elapsed / animation.duration).clamp(0.0, 1.0);
            if self.time < 1.0 {
                ui.ctx().request_repaint();
            } else {
                self.animation = None;
            }
        }
    }

    fn transition(
        &self,
        ui: &Ui,
        next: &Frame,
        suppress_leaving: &BTreeSet<Id>,
    ) -> Option<Animation> {
        let prior = self.frame.as_ref();
        let previous: BTreeMap<_, _> = prior
            .into_iter()
            .flat_map(|f| &f.rows)
            .map(|row| (row.key, row.rect))
            .collect();
        let following: BTreeMap<_, _> = next.rows.iter().map(|row| (row.key, row.rect)).collect();
        let crossed: BTreeSet<_> = previous
            .keys()
            .filter_map(|key| {
                key.task.filter(|id| {
                    Section::ALL.into_iter().any(|section| {
                        section != key.section
                            && following.contains_key(&Key {
                                section,
                                task: Some(*id),
                            })
                    })
                })
            })
            .collect();
        let previous_sections = prior.map(|frame| &frame.sections);
        let changes_sections =
            previous_sections.is_none_or(|sections| sections.keys().ne(next.sections.keys()));

        let removes_rows = self.painted.keys().any(|key| !following.contains_key(key));
        let mut entering = BTreeMap::new();
        for (&key, &to) in &following {
            let existed = previous.get(&key).copied();
            let painted = self.painted.get(&key).map(|row| row.rect);
            let crosses = key.task.is_some_and(|id| crossed.contains(&id));
            let new_section =
                previous_sections.is_none_or(|sections| !sections.contains_key(&key.section));
            let clip = new_section.then(|| next.sections[&key.section]);
            let from = painted.or(existed).unwrap_or_else(|| {
                let offset = if new_section && !crosses {
                    section_offset(key.section, next.sections[&key.section], next.viewport)
                } else {
                    vec2(next.viewport.right() - to.left() + 1.0, 0.0)
                };
                to.translate(offset)
            });
            if from != to {
                entering.insert(
                    key,
                    Move {
                        from,
                        to,
                        clip,
                        begin: if crosses {
                            0.48
                        } else if existed.is_none() && !new_section {
                            0.11
                        } else if removes_rows && existed.is_some() && from.top() > to.top() {
                            0.16
                        } else {
                            0.0
                        },
                        end: 1.0,
                    },
                );
            }
        }

        let mut leaving = BTreeMap::new();
        for (&key, painted) in &self.painted {
            if following.contains_key(&key)
                || key.task.is_some_and(|id| suppress_leaving.contains(&id))
            {
                continue;
            }
            let crosses = key.task.is_some_and(|id| crossed.contains(&id));
            let old_section = previous_sections
                .and_then(|sections| sections.get(&key.section))
                .copied()
                .filter(|_| !next.sections.contains_key(&key.section));
            let group_exit = old_section.filter(|_| !crosses);
            let offset = group_exit.map_or_else(
                || vec2(next.viewport.right() - painted.rect.left() + 1.0, 0.0),
                |section| section_offset(key.section, section, next.viewport),
            );
            leaving.insert(
                key,
                (
                    painted.clone(),
                    Move {
                        from: painted.rect,
                        to: painted.rect.translate(offset),
                        begin: 0.0,
                        end: if crosses {
                            0.48
                        } else if group_exit.is_some() {
                            1.0
                        } else {
                            0.74
                        },
                        clip: group_exit,
                    },
                ),
            );
        }
        if entering.is_empty() && leaving.is_empty() {
            return None;
        }
        Some(Animation {
            started: ui.input(|input| input.time),
            duration: if changes_sections || !crossed.is_empty() {
                0.18
            } else {
                motion::MOVEMENT
            },
            height: next.height.max(self.content_height()),
            entering,
            leaving,
        })
    }

    pub(super) fn targets(&self) -> &[Target] {
        self.frame
            .as_ref()
            .map(|frame| frame.rows.as_slice())
            .unwrap_or_default()
    }

    fn content_height(&self) -> f32 {
        self.animation.as_ref().map_or_else(
            || self.frame.as_ref().map_or(0.0, |frame| frame.height),
            |animation| animation.height,
        )
    }

    pub(super) fn place(&self, target: Target) -> (Rect, Rect) {
        let viewport = self
            .frame
            .as_ref()
            .map_or(Rect::NOTHING, |frame| frame.viewport);
        let Some(track) = self
            .animation
            .as_ref()
            .and_then(|a| a.entering.get(&target.key))
        else {
            return (target.rect, viewport);
        };
        let clip = track.clip.map_or(viewport, |clip| clip.intersect(viewport));
        (track.at(self.time), clip)
    }

    pub(super) fn record(&mut self, ui: &Ui, key: Key, rect: Rect, start: usize) {
        let end = paint_index(ui);
        if start == end {
            return;
        }
        let shapes = ui.ctx().graphics(|graphics| {
            graphics.get(ui.layer_id()).map_or_else(Vec::new, |list| {
                list.all_entries()
                    .skip(start)
                    .take(end - start)
                    .filter(|entry| !matches!(entry.shape, Shape::Noop))
                    .cloned()
                    .collect()
            })
        });
        if !shapes.is_empty() {
            self.painted.insert(key, PaintedRow { rect, shapes });
        }
    }

    pub(super) fn paint_leaving(&mut self, ui: &Ui) {
        let Some(animation) = &self.animation else {
            return;
        };
        for (&key, (row, track)) in &animation.leaving {
            let rect = track.at(self.time);
            let clip = track
                .clip
                .map_or(ui.clip_rect(), |clip| clip.intersect(ui.clip_rect()));
            if !clip.intersects(rect) {
                continue;
            }
            let offset = rect.min - row.rect.min;
            let mut shapes = Vec::with_capacity(row.shapes.len());
            for entry in &row.shapes {
                let mut entry = entry.clone();
                entry.shape.translate(offset);
                // A saved shape can already be clipped by its row or viewport.
                entry.clip_rect = entry.clip_rect.translate(offset).intersect(clip);
                if entry.clip_rect.is_positive() {
                    ui.painter()
                        .with_clip_rect(entry.clip_rect)
                        .add(entry.shape.clone());
                    shapes.push(entry);
                }
            }
            if !shapes.is_empty() {
                self.painted.insert(key, PaintedRow { rect, shapes });
            }
        }
    }
}

fn section_offset(section: Section, rect: Rect, viewport: Rect) -> Vec2 {
    vec2(
        0.0,
        section.direction() * rect.height().min(viewport.height()).max(1.0),
    )
}

// Only visible blocks need text layout. Block starts index the scroll extent;
// inside an unseen block 38 points is a lower bound on each sidebar row.
const BLOCK_ROWS: usize = 32;
const ESTIMATED_ROW: f32 = 38.0;

#[derive(Default)]
pub(super) struct SidebarHeights {
    len: usize,
    starts: Vec<f32>,
    measured: Vec<Option<Vec<f32>>>,
}
impl SidebarHeights {
    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn row_height(&self, row: usize) -> Option<f32> {
        let block = row / BLOCK_ROWS;
        let local = row % BLOCK_ROWS;
        self.measured
            .get(block)
            .and_then(|b| b.as_ref())
            .map(|offsets| offsets[local + 1] - offsets[local])
    }

    fn reset(&mut self, len: usize) {
        self.len = len;
        let count = len.div_ceil(BLOCK_ROWS);
        self.starts = (0..=count)
            .map(|i| (i * BLOCK_ROWS).min(len) as f32 * ESTIMATED_ROW)
            .collect();
        self.measured = vec![None; count];
    }

    pub(super) fn top(&self, row: usize) -> f32 {
        if row == self.len {
            return self.starts.last().copied().unwrap_or(0.0);
        }
        let block = row / BLOCK_ROWS;
        let local = row % BLOCK_ROWS;
        self.starts[block]
            + self.measured[block]
                .as_ref()
                .map_or(local as f32 * ESTIMATED_ROW, |offsets| offsets[local])
    }

    fn row_at(&self, position: f32) -> usize {
        let block = self
            .starts
            .partition_point(|y| *y <= position)
            .saturating_sub(1);
        if block == self.measured.len() {
            return self.len;
        }
        let y = (position - self.starts[block]).max(0.0);
        let local = self.measured[block].as_ref().map_or_else(
            || (y / ESTIMATED_ROW) as usize,
            |offsets| offsets.partition_point(|v| *v <= y).saturating_sub(1),
        );
        (block * BLOCK_ROWS + local).min(self.len)
    }

    pub(super) fn prepare(&mut self, top: f32, bottom: f32, height: &impl Fn(usize) -> f32) {
        let first = self.row_at(top) / BLOCK_ROWS;
        for block in first..self.measured.len() {
            if self.starts[block] > bottom {
                break;
            }
            if self.measured[block].is_some() {
                continue;
            }
            let start = block * BLOCK_ROWS;
            let end = (start + BLOCK_ROWS).min(self.len);
            let mut offsets = Vec::with_capacity(end - start + 1);
            let mut total = 0.0;
            offsets.push(total);
            for row in start..end {
                total += height(row);
                offsets.push(total);
            }
            let delta = total - (self.starts[block + 1] - self.starts[block]);
            self.measured[block] = Some(offsets);
            for y in &mut self.starts[block + 1..] {
                *y += delta;
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    ui: &mut Ui,
    rows: &mut super::Rows,
    snapshot: &crate::worker::Snapshot,
    today: crate::model::Date,
    overdue: usize,
    undated: usize,
    completions: &super::TaskCompletions,
    actions: &mut Vec<super::Action>,
    width: f32,
) {
    let heights = &mut rows.sidebar_heights;
    let changed_layout = heights.starts.is_empty()
        || heights.len != rows.values.len()
        || (rows.width - width).abs() >= 0.5;
    let motion = rows.sidebar_motion.get_or_insert_with(Box::default);
    let anchor = changed_layout
        .then(|| {
            let frame = motion.frame.as_ref()?;
            if heights.len <= BLOCK_ROWS || rows.scroll_top <= 0.0 {
                return None;
            }
            let row = frame
                .rows
                .iter()
                .find(|r| r.rect.bottom() >= frame.viewport.top() && r.key.task.is_some())?;
            Some((row.key.task?, frame.viewport.top() - row.rect.top()))
        })
        .flatten();
    if changed_layout {
        heights.reset(rows.values.len());
        rows.width = width;
    }
    if changed_layout || motion.sections.is_empty() && !rows.values.is_empty() {
        motion.sections.clear();
        motion.sections.extend(
            rows.values
                .iter()
                .enumerate()
                .filter_map(|(index, row)| Section::heading(row).map(|section| (section, index))),
        );
    }
    let manual_scroll =
        ui.rect_contains_pointer(ui.max_rect()) && super::motion::wheel_moved(ui.ctx());
    let viewport_height = ui.available_height();
    let height = |ui: &Ui, i: usize| {
        rows.values[i].height(ui, snapshot, width, today, false, super::TaskView::Sidebar)
    };
    // Resolve the target block before computing the destination of a keyboard jump.
    let anchor_row = anchor.and_then(|(id, inset)| {
        rows.values
            .iter()
            .position(|r| *r == Row::Task(id))
            .map(|i| (i, inset))
    });
    if let Some(target) = &mut rows.reveal
        && target
            .index
            .is_none_or(|i| rows.values.get(i) != Some(&Row::Task(target.id)))
    {
        target.index = rows.values.iter().position(|r| *r == Row::Task(target.id));
    }
    if let Some(index) = rows
        .reveal
        .as_ref()
        .and_then(|r| r.index)
        .filter(|&i| i < heights.len)
        .or(anchor_row.map(|(i, _)| i))
    {
        let top = heights.top(index);
        heights.prepare(top - viewport_height, top, &|i| height(ui, i));
        let top = heights.top(index);
        heights.prepare(top, top + viewport_height, &|i| height(ui, i));
    }
    let reveal = super::TaskReveal::offset(
        &mut rows.reveal,
        ui,
        &rows.values,
        rows.scroll_top,
        heights.top(heights.len),
        |index| {
            if index > 0 && rows.values[index - 1] == Row::Undated {
                heights.top(index - 1)
            } else {
                heights.top(index)
            }
        },
    );
    let mut scroll = ScrollArea::vertical()
        .id_salt("sidebar")
        .auto_shrink([false, false]);
    if let Some(offset) = reveal
        .map(|(offset, _)| offset)
        .or_else(|| anchor_row.map(|(i, inset)| heights.top(i) + inset))
    {
        // A jump can expand the measured extent beyond last frame's bounds.
        // Let the reveal own the offset without starting a rubber-band rebound.
        let kinetic = &mut ui.spacing_mut().scroll.kinetic;
        kinetic.rubber_band = false;
        kinetic.decay_time = 0.0;
        scroll = scroll.vertical_scroll_offset(offset);
    }
    let result = scroll.show_viewport(ui, |ui, view| {
        let origin = ui.min_rect().min;
        rows.origin = origin;
        let working = view.expand(view.height() * 0.5);
        heights.prepare(working.top(), working.bottom(), &|i| height(ui, i));
        let first = heights.row_at(working.top());
        let last = (heights.row_at(working.bottom()) + 1).min(heights.len);
        let mut sections = BTreeMap::new();
        let mut candidates = Vec::new();
        let mut indices = Vec::new();
        for (segment, &(section, start)) in motion.sections.iter().enumerate() {
            let end = motion
                .sections
                .get(segment + 1)
                .map_or(rows.values.len(), |&(_, index)| index);
            let rect = |top, bottom| {
                Rect::from_min_max(
                    origin + vec2(0.0, heights.top(top)),
                    origin + vec2(width, heights.top(bottom)),
                )
            };
            sections.insert(section, rect(start, end));
            for (index, row) in rows
                .values
                .iter()
                .enumerate()
                .take(last.min(end))
                .skip(first.max(start))
            {
                let task = match row {
                    Row::Task(id) => Some(*id),
                    _ => None,
                };
                let rect = rect(index, index + 1)
                    .with_max_y(origin.y + heights.top(index + 1) - super::TASK_GAP);
                candidates.push(Target {
                    key: Key { section, task },
                    rect,
                });
                indices.push(index);
            }
        }
        motion.begin(
            ui,
            candidates,
            sections,
            view.top(),
            heights.top(heights.len),
            changed_layout,
            reveal.is_some() || manual_scroll || super::motion::reduced(ui.ctx()),
            &rows.suppress_leaving,
        );
        // Keep the old scroll extent until exits finish so near-bottom rows
        // can slide out before the scrollbar clamps to the shorter list.
        ui.set_min_height(motion.content_height());
        // Outgoing rows carry their old paint only. All interaction is on the
        // new row geometry, including while it is moving.
        motion.paint_leaving(ui);
        for (position, index) in indices.into_iter().enumerate() {
            let target = motion.targets()[position];
            let (rect, clip) = motion.place(target);
            if let Some(task) = target.key.task.and_then(|id| snapshot.store.tasks.get(&id))
                && ui.is_rect_visible(target.rect)
            {
                super::transition::task_date(ui, task, completions.done(task));
            }
            if target.key.task.is_some_and(|id| rows.hidden.contains(&id)) {
                continue;
            }
            let clip = clip.intersect(rect);
            if !clip.is_positive() {
                continue;
            }
            let start = paint_index(ui);
            let old_clip = ui.clip_rect();
            ui.set_clip_rect(clip);
            super::draw_row(
                ui,
                &rows.values[index],
                rect,
                snapshot,
                today,
                overdue,
                undated,
                true,
                false,
                super::TaskView::Sidebar,
                reveal.and_then(|(_, focus)| focus),
                completions,
                actions,
            );
            ui.set_clip_rect(old_clip);
            motion.record(ui, target.key, rect, start);
        }
    });
    super::components::paint_scroll_edge_fades(
        ui.painter(),
        result.inner_rect,
        super::RAIL,
        true,
        false,
        result.state.clamped_offset().y,
        result.content_size.y,
    );
    rows.record_scroll(ui, result.state, reveal);
}

const DAY_FLIGHT_DURATION: f32 = 0.18;
const MAX_DAY_FLIGHTS: usize = 32;

pub(super) struct BoundaryFlight {
    pub(super) id: Id,
    pub(super) from: Rect,
    pub(super) to: Rect,
    pub(super) last_rect: Rect,
    pub(super) to_day: bool,
    pub(super) started: f64,
    pub(super) duration: f32,
}

impl BoundaryFlight {
    fn raw_progress(&self, now: f64) -> f32 {
        ((now - self.started).max(0.0) as f32 / self.duration).clamp(0.0, 1.0)
    }
}

struct PendingFlight {
    id: Id,
    from: Rect,
    to_day: bool,
}

#[derive(Default)]
pub(super) struct DaySidebarFlights {
    pub(super) active: Vec<BoundaryFlight>,
    pending: Vec<PendingFlight>,
    last_day_active: bool,
}

impl DaySidebarFlights {
    pub(super) fn settle(&mut self, day_active: bool) {
        self.active.clear();
        self.pending.clear();
        self.last_day_active = day_active;
    }

    fn take_active_rect(&mut self, id: Id) -> Option<Rect> {
        let idx = self.active.iter().position(|f| f.id == id)?;
        Some(self.active.swap_remove(idx).last_rect)
    }

    fn push_pending(&mut self, item: PendingFlight) {
        self.pending.retain(|existing| existing.id != item.id);
        if self.pending.len() < MAX_DAY_FLIGHTS {
            self.pending.push(item);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_refresh(
        &mut self,
        ctx: &Context,
        snapshot: &Snapshot,
        today: Date,
        old_sidebar: &mut Rows,
        new_sidebar_values: Option<&[Row]>,
        old_day: &Rows,
        new_day_values: &[Row],
        is_day: bool,
    ) {
        let was_day = self.last_day_active;
        self.last_day_active = is_day;
        if motion::reduced(ctx) || !was_day || !is_day {
            self.active.clear();
            self.pending.clear();
            return;
        }
        let sidebar_unchanged = new_sidebar_values.is_none();
        let next_sidebar = new_sidebar_values.unwrap_or(&old_sidebar.values);
        let old_day_ids: BTreeSet<Id> = old_day
            .values
            .iter()
            .filter_map(|row| match row {
                Row::Task(id) => Some(*id),
                _ => None,
            })
            .take(MAX_DAY_FLIGHTS)
            .collect();
        let new_day_ids: BTreeSet<Id> = new_day_values
            .iter()
            .filter_map(|row| match row {
                Row::Task(id) => Some(*id),
                _ => None,
            })
            .take(MAX_DAY_FLIGHTS)
            .collect();

        let mut to_sidebar_candidates: BTreeSet<Id> =
            old_day_ids.difference(&new_day_ids).copied().collect();
        if !to_sidebar_candidates.is_empty() {
            for row in next_sidebar {
                if let Row::Task(id) = row
                    && to_sidebar_candidates.remove(id)
                {
                    let from = self
                        .take_active_rect(*id)
                        .or_else(|| old_day.day_task_rect(*id));
                    if let Some(from) = from {
                        self.push_pending(PendingFlight {
                            id: *id,
                            from,
                            to_day: false,
                        });
                    }
                    if to_sidebar_candidates.is_empty() {
                        break;
                    }
                }
            }
        }

        let mut to_day_candidates: BTreeSet<Id> =
            new_day_ids.difference(&old_day_ids).copied().collect();
        if !to_day_candidates.is_empty() && !sidebar_unchanged {
            let mut in_old_sidebar = Vec::new();
            for row in &old_sidebar.values {
                if let Row::Task(id) = row
                    && to_day_candidates.remove(id)
                {
                    in_old_sidebar.push(*id);
                    if to_day_candidates.is_empty() {
                        break;
                    }
                }
            }
            if !in_old_sidebar.is_empty() {
                let mut still_in_new_sidebar = BTreeSet::new();
                let mut remaining: BTreeSet<Id> = in_old_sidebar.iter().copied().collect();
                for row in next_sidebar {
                    if let Row::Task(id) = row
                        && remaining.remove(id)
                    {
                        still_in_new_sidebar.insert(*id);
                        if remaining.is_empty() {
                            break;
                        }
                    }
                }
                for id in in_old_sidebar {
                    if !still_in_new_sidebar.contains(&id) {
                        let from = self
                            .take_active_rect(id)
                            .or_else(|| old_sidebar.sidebar_task_rect(ctx, snapshot, today, id));
                        if let Some(from) = from {
                            self.push_pending(PendingFlight {
                                id,
                                from,
                                to_day: true,
                            });
                        }
                    }
                }
            }
        }
    }

    pub(super) fn begin_frame(
        &mut self,
        now: f64,
        sidebar: &mut Rows,
        day: &mut Rows,
        reduced: bool,
    ) {
        sidebar.hidden.clear();
        sidebar.suppress_leaving.clear();
        day.hidden.clear();
        if reduced {
            self.active.clear();
            self.pending.clear();
            return;
        }
        self.active.retain(|flight| flight.raw_progress(now) < 1.0);

        for pending in &self.pending {
            if pending.to_day {
                sidebar.suppress_leaving.insert(pending.id);
                day.hidden.insert(pending.id);
            } else {
                sidebar.hidden.insert(pending.id);
            }
        }
        for flight in &self.active {
            if flight.to_day {
                day.hidden.insert(flight.id);
            } else {
                sidebar.hidden.insert(flight.id);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn finish_frame(
        &mut self,
        ui: &Ui,
        ctx: &Context,
        snapshot: &Snapshot,
        today: Date,
        now: f64,
        sidebar: &mut Rows,
        day: &Rows,
        completions: &TaskCompletions,
    ) {
        for pending in self.pending.drain(..) {
            let to = if pending.to_day {
                day.day_task_rect(pending.id)
            } else {
                sidebar.sidebar_task_rect(ctx, snapshot, today, pending.id)
            };
            if let Some(to) = to
                && pending.from != to
            {
                self.active.retain(|f| f.id != pending.id);
                self.active.push(BoundaryFlight {
                    id: pending.id,
                    from: pending.from,
                    to,
                    last_rect: pending.from,
                    to_day: pending.to_day,
                    started: now,
                    duration: DAY_FLIGHT_DURATION,
                });
            }
        }

        if self.active.is_empty() {
            return;
        }
        let layer = LayerId::new(
            Order::Foreground,
            eframe::egui::Id::unique("day_sidebar_flights"),
        );
        let painter = ctx.layer_painter(layer);
        let screen = ctx.content_rect();
        let expanded = screen.expand(240.0);
        for flight in &mut self.active {
            let raw = flight.raw_progress(now);
            let u = motion::ease_out(raw);
            let arc_y = if (flight.to.center().x - flight.from.center().x).abs() > 40.0 {
                -16.0 * (4.0 * u * (1.0 - u))
            } else {
                0.0
            };
            let arc = vec2(0.0, arc_y);
            let rect = Rect::from_min_max(
                flight.from.min.lerp(flight.to.min, u) + arc,
                flight.from.max.lerp(flight.to.max, u) + arc,
            );
            flight.last_rect = rect;
            if !rect.intersects(expanded) {
                continue;
            }
            let Some(task) = snapshot.store.tasks.get(&flight.id) else {
                continue;
            };
            draw_flying_task(
                ui,
                &painter.with_clip_rect(screen),
                task,
                flight.from,
                flight.to,
                rect,
                today,
                flight.to_day,
                u,
                1.0,
                completions.state(flight.id),
            );
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Date, Draft, Store};
    use crate::ui::{Action, Rows, TaskCompletions, components, render_rows};
    use crate::worker::Snapshot;
    use chrono::Duration;

    #[test]
    fn sidebar_measures_only_requested_blocks_and_reuses_them() {
        let mut heights = SidebarHeights::default();
        heights.reset(10_000);
        let calls = std::cell::Cell::new(0);
        let measure = |i: usize| {
            calls.set(calls.get() + 1);
            if i.is_multiple_of(2) { 48.0 } else { 120.0 }
        };
        heights.prepare(0.0, 650.0, &measure);
        assert_eq!(calls.get(), BLOCK_ROWS);
        let target = 9_990;
        let y = heights.top(target);
        heights.prepare(y, y + 650.0, &measure);
        assert!(calls.get() <= 2 * BLOCK_ROWS);
        for row in [0, 1, 12, target, target + 1, heights.len - 1] {
            assert_eq!(heights.row_at(heights.top(row)), row);
        }
        let count = calls.get();
        heights.prepare(0.0, 650.0, &measure);
        assert_eq!(calls.get(), count);
        heights.reset(0);
        assert_eq!(heights.row_at(0.0), 0);
        assert_eq!(heights.top(0), 0.0);
    }

    struct Fixture {
        ctx: Context,
        rows: Rows,
        snapshot: Snapshot,
        now: f64,
        today: Date,
        first: Id,
        second: Id,
        third: Id,
    }

    impl Fixture {
        fn new() -> Self {
            let ctx = Context::default();
            components::configure(&ctx);
            let today = Date::from_ymd_opt(2026, 11, 22).unwrap();
            let mut store = Store::default();
            let draft = Draft {
                title: "First task".into(),
                notes: String::new(),
                due: None,
                priority: 1,
                rule: None,
                finance: None,
            };
            let first = store.add(&draft).unwrap();
            let second = store
                .add(&Draft {
                    title: "Second task".into(),
                    priority: 2,
                    ..draft.clone()
                })
                .unwrap();
            let third = store
                .add(&Draft {
                    title: "Third task".into(),
                    due: Some(today + Duration::days(1)),
                    ..draft
                })
                .unwrap();
            Self {
                ctx,
                rows: Rows::default(),
                snapshot: Snapshot::new(store, today),
                now: 0.0,
                today,
                first,
                second,
                third,
            }
        }

        fn draw(&mut self, seconds: f64, events: Vec<Event>) -> (FullOutput, Vec<Action>) {
            self.now += seconds;
            let mut actions = Vec::new();
            let mut output = self.ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 460.0))),
                    time: Some(self.now),
                    events,
                    ..Default::default()
                },
                |ui| {
                    render_rows(
                        ui,
                        crate::ui::TaskView::Sidebar,
                        &mut self.rows,
                        &self.snapshot,
                        self.today,
                        false,
                        0,
                        2,
                        &TaskCompletions::default(),
                        &mut actions,
                    );
                },
            );
            output.textures_delta.clear();
            (output, actions)
        }

        fn location(output: &FullOutput, label: &str) -> Option<Pos2> {
            output.shapes.iter().find_map(|entry| match &entry.shape {
                Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                _ => None,
            })
        }
    }

    #[test]
    fn insertion_shifts_the_other_row_and_the_live_hitbox_follows_the_card() {
        let mut f = Fixture::new();
        f.rows.set(vec![Row::Undated, Row::Task(f.second)]);
        let rest = f.draw(0.01, vec![]).0;
        let before = Fixture::location(&rest, "Second task").unwrap();
        f.rows
            .set(vec![Row::Undated, Row::Task(f.first), Row::Task(f.second)]);
        let start = f.draw(0.01, vec![]).0;
        assert!(Fixture::location(&start, "First task").is_none());
        let middle = f.draw(0.045, vec![]).0;
        let moving = Fixture::location(&middle, "First task").unwrap();
        let displaced = Fixture::location(&middle, "Second task").unwrap();
        assert!(moving.x > before.x);
        assert!(displaced.y > before.y);

        let pos = moving + vec2(12.0, 8.0);
        f.draw(0.001, vec![Event::PointerMoved(pos)]);
        let click = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        f.draw(0.001, vec![click(true)]);
        let (_, actions) = f.draw(0.001, vec![click(false)]);
        assert!(matches!(actions.as_slice(), [Action::Toggle(id)] if *id == f.first));

        let settled = f.draw(0.2, vec![]).0;
        assert_eq!(Fixture::location(&settled, "First task"), Some(before));
        assert!(Fixture::location(&settled, "Second task").unwrap().y > displaced.y);
    }

    #[test]
    fn a_card_moved_between_sections_exits_before_it_reenters() {
        let mut f = Fixture::new();
        f.rows.set(vec![
            Row::Undated,
            Row::Task(f.first),
            Row::Later,
            Row::Task(f.third),
        ]);
        let rest = f.draw(0.01, vec![]).0;
        let before = Fixture::location(&rest, "First task").unwrap();
        f.rows
            .set(vec![Row::Later, Row::Task(f.third), Row::Task(f.first)]);
        f.draw(0.01, vec![]);
        let exiting = f.draw(0.02, vec![]).0;
        let exit_pos = Fixture::location(&exiting, "First task").unwrap();
        assert!(exit_pos.x > before.x && exit_pos.y == before.y);
        let entering = f.draw(0.10, vec![]).0;
        let entry_pos = Fixture::location(&entering, "First task").unwrap();
        assert!(entry_pos.x > before.x && entry_pos.y > exit_pos.y);
        let settled = f.draw(0.15, vec![]).0;
        assert_eq!(
            Fixture::location(&settled, "First task").unwrap().x,
            before.x
        );
    }

    #[test]
    fn section_motion_is_vertical_and_can_reverse_from_its_current_position() {
        let mut f = Fixture::new();
        f.rows.set(vec![Row::Later, Row::Task(f.third)]);
        let rest = f.draw(0.01, vec![]).0;
        let later = Fixture::location(&rest, "Third task").unwrap();
        let populated = vec![
            Row::Undated,
            Row::Task(f.first),
            Row::Later,
            Row::Task(f.third),
        ];
        f.rows.set(populated.clone());
        let start = f.draw(0.01, vec![]).0;
        assert!(Fixture::location(&start, "First task").is_none());
        let halfway = f.draw(0.065, vec![]).0;
        let entering = Fixture::location(&halfway, "First task").unwrap();
        let settled = f.draw(0.2, vec![]).0;
        let full = Fixture::location(&settled, "First task").unwrap();
        assert_eq!(entering.x, full.x);
        assert!(entering.y < full.y);
        assert!(Fixture::location(&settled, "Third task").unwrap().y > later.y);

        f.rows.set(vec![Row::Later, Row::Task(f.third)]);
        f.draw(0.01, vec![]);
        let exiting = f.draw(0.02, vec![]).0;
        let outgoing = Fixture::location(&exiting, "First task").unwrap();
        assert!(outgoing.y < full.y);

        f.rows.set(populated);
        let rollback = f.draw(0.01, vec![]).0;
        assert!((Fixture::location(&rollback, "First task").unwrap() - outgoing).length() < 1.0);
        let restored = f.draw(0.2, vec![]).0;
        assert_eq!(Fixture::location(&restored, "First task"), Some(full));
    }
}
