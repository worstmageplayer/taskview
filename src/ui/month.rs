use super::*;

#[derive(Clone)]
pub(super) struct MonthLayout {
    pub(super) rows: Vec<f32>,
    pub(super) days: BTreeMap<Date, Vec<f32>>,
}

impl MonthLayout {
    pub(super) fn height(&self) -> f32 {
        PERIOD_HEADING + self.rows.iter().map(|h| h + MONTH_GAP).sum::<f32>() - MONTH_GAP + 36.0
    }
}

impl CalendarApp {
    pub(super) fn months(&mut self, ui: &mut Ui, snapshot: &Snapshot, actions: &mut Vec<Action>) {
        let width = ui.available_width();
        let (header, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
        let left = header.left();
        let ppp = ui.ctx().pixels_per_point();
        for n in 0..WEEKDAYS.len() {
            element(
                ui,
                ElementId::Weekday(month(self.selected), n as u32),
                |ui| ui.painter().add(month_weekday(ui, header, n)),
            );
        }
        ui.painter().line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0, LINE),
        );
        let anchor = self.calendar_scroll.as_ref().map(|scroll| scroll.anchor);
        let mut shifted = false;
        if self
            .calendar_scroll
            .as_ref()
            .is_some_and(CalendarScroll::starting_period)
            && months_between(self.month_start, month(self.selected)) >= 5
            && let Some(start) = shift_month(self.month_start, 2)
            && self.month_heights.len() >= 2
        {
            let removed = self.month_heights[..2].iter().sum::<f32>();
            let current = self.calendar_offset.unwrap_or(self.month_scroll_top);
            if current >= removed {
                self.month_start = start;
                self.calendar_offset = Some(current - removed);
                shifted = true;
            }
        }
        let grid_changed =
            self.month_width != width || self.month_left != left || self.month_ppp != ppp;
        if shifted || grid_changed || self.month_heights.is_empty() {
            let initial = self.month_heights.is_empty();
            if grid_changed {
                self.month_layouts.clear();
            }
            self.refresh_month_window(ui, snapshot, left, width);
            self.month_width = width;
            self.month_left = left;
            self.month_ppp = ppp;
            if initial {
                let n = months_between(self.month_start, month(self.selected)) as usize;
                let mut offset = self.month_heights.iter().take(n).sum::<f32>();
                if std::mem::take(&mut self.opening_month)
                    || self.reveal_stage.is_some()
                    || self.stage_zoom.is_some()
                {
                    let layout = &self.month_layouts[&month(self.selected)];
                    let row = (month(self.selected).weekday().num_days_from_monday()
                        + self.selected.day()
                        - 1) as usize
                        / 7;
                    let bottom = PERIOD_HEADING
                        + layout
                            .rows
                            .iter()
                            .take(row + 1)
                            .map(|h| h + MONTH_GAP)
                            .sum::<f32>();
                    let top = bottom - layout.rows[row] - MONTH_GAP;
                    offset += (bottom - ui.available_height() + 12.0).max(0.0).min(top);
                }
                self.calendar_offset = Some(offset);
            }
        }
        let mut offsets = Vec::with_capacity(self.month_heights.len() + 1);
        let mut total = 0.0;
        offsets.push(total);
        for &h in &self.month_heights {
            total += h;
            offsets.push(total);
        }
        let mut scroll = ScrollArea::vertical()
            .id_salt("months")
            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, false]);
        let mut offset = self.calendar_offset.take();
        if let Some(anchor) = anchor {
            let start = month(self.selected);
            let n = months_between(self.month_start, start) as usize;
            let goal = if anchor == CalendarAnchor::Period {
                offsets[n]
            } else {
                let layout = &self.month_layouts[&start];
                let row =
                    (start.weekday().num_days_from_monday() + self.selected.day() - 1) as usize / 7;
                let top = offsets[n]
                    + PERIOD_HEADING
                    + layout.rows[..row]
                        .iter()
                        .map(|height| height + MONTH_GAP)
                        .sum::<f32>();
                (top + layout.rows[row] + 12.0 - ui.available_height()).clamp(offsets[n], top)
            };
            offset = Some(self.calendar_scroll_offset(
                ui,
                offset.unwrap_or(self.month_scroll_top),
                goal,
                total,
            ));
        }
        if let Some(offset) = offset {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let result = scroll.show_viewport(ui, |ui, viewport| {
            ui.set_min_height(total);
            let origin = ui.min_rect().min;
            for n in 0..self.month_heights.len() {
                let Some(date) = shift_month(self.month_start, n as i32) else {
                    continue;
                };
                if (offsets[n + 1] < viewport.min.y || offsets[n] > viewport.max.y)
                    && date != month(self.selected)
                {
                    continue;
                }
                let rect = Rect::from_min_size(
                    origin + vec2(0.0, offsets[n]),
                    vec2(width, self.month_heights[n]),
                );
                month_section(ui, date, rect);
                let ppp = ui.ctx().pixels_per_point();
                let col_edges = month_column_edges(rect.left(), width, ppp);
                let row_edges = month_row_edges(
                    rect.top() + PERIOD_HEADING,
                    &self.month_layouts[&date].rows,
                    ppp,
                );
                let offset = date.weekday().num_days_from_monday() as i32;
                for (r, &(row_top, row_bottom)) in row_edges.iter().enumerate() {
                    for (c, &(col_left, col_right)) in col_edges.iter().enumerate() {
                        if let Some(day) = u32::try_from(r as i32 * 7 + c as i32 - offset + 1)
                            .ok()
                            .and_then(|n| date.with_day(n))
                        {
                            let card = Rect::from_min_max(
                                pos2(col_left, row_top),
                                pos2(col_right, row_bottom),
                            );
                            if card.intersects(ui.clip_rect()) {
                                self.visible_cards.insert(day, card);
                            }
                        }
                    }
                }
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    self.draw_month(ui, snapshot, date, &col_edges, &row_edges, actions)
                });
            }
        });
        month_weekday_geometry(ui, header);
        let top = result.state.clamped_offset().y;
        self.month_scroll_top = top;
        if anchor.is_some() {
            return;
        }
        let n = offsets
            .partition_point(|y| *y <= top + 50.0)
            .saturating_sub(1)
            .min(self.month_heights.len() - 1);
        if self.stage_zoom.is_none()
            && let Some(m) = shift_month(self.month_start, n as i32)
        {
            self.selected = m.with_day(self.selected.day()).unwrap_or(m);
        }
        if top < 150.0
            && let Some(start) = shift_month(self.month_start, -2)
        {
            self.month_start = start;
            self.refresh_month_window(ui, snapshot, left, width);
            let extra: f32 = self.month_heights.iter().take(2).sum();
            self.calendar_offset = Some(top + extra);
        } else if top + result.inner_rect.height() > total - 150.0
            && let Some(start) = shift_month(self.month_start, 2)
        {
            self.month_start = start;
            self.refresh_month_window(ui, snapshot, left, width);
            self.calendar_offset = Some((top - offsets[2]).max(0.0));
        }
    }

    fn refresh_month_window(&mut self, ui: &Ui, snapshot: &Snapshot, left: f32, width: f32) {
        self.month_heights = (0..7)
            .filter_map(|n| shift_month(self.month_start, n))
            .map(|m| {
                self.month_layouts
                    .entry(m)
                    .or_insert_with(|| month_layout(ui, snapshot, m, left, width, self.today))
                    .height()
            })
            .collect();
        self.month_layouts
            .retain(|d, _| months_between(self.month_start, *d).abs() <= 9);
    }
}

pub(super) fn months_between(a: Date, b: Date) -> i32 {
    (b.year() - a.year()) * 12 + b.month() as i32 - a.month() as i32
}

fn month_card_width(col_edges: [(f32, f32); 7], col: usize) -> f32 {
    let (col_left, col_right) = col_edges[col];
    Rect::from_min_size(
        pos2(col_left + DAY_PADDING, 0.0),
        vec2((col_right - col_left) - 2.0 * DAY_PADDING, 0.0),
    )
    .width()
}

pub(super) fn month_layout(
    ui: &Ui,
    snapshot: &Snapshot,
    month: Date,
    left: f32,
    width: f32,
    today: Date,
) -> MonthLayout {
    let ppp = ui.ctx().pixels_per_point();
    let col_edges = month_column_edges(left, width, ppp);
    let offset = month.weekday().num_days_from_monday();
    let days = shift_month(month, 1)
        .map(|n| (n - month).num_days() as u32)
        .unwrap_or(31);
    let mut layouts = BTreeMap::new();
    let mut heights = vec![112.0_f32; ((offset + days).div_ceil(7)) as usize];
    let mut measurer = components::TextMeasurer::new(ppp);
    ui.fonts_mut(|fonts| {
        for n in 0..days {
            let day = month + Duration::days(i64::from(n));
            let col = ((offset + n) % 7) as usize;
            let card_width = month_card_width(col_edges, col);
            let day_items = snapshot.index.day_items_on(day);
            let mut offsets = Vec::with_capacity(day_items.len() + 1);
            let mut total = 0.0;
            offsets.push(total);
            for item in day_items {
                match *item {
                    DayItem::Event(id) => {
                        total += components::event_height_with_measurer(
                            &mut measurer,
                            fonts,
                            &snapshot.store.events[&id],
                            card_width,
                            today,
                            false,
                            false,
                            TaskView::Month,
                        ) + TASK_GAP;
                    }
                    DayItem::Reminder(id) => {
                        total += components::reminder_height_with_measurer(
                            &mut measurer,
                            fonts,
                            &snapshot.store.reminders[&id],
                            card_width,
                            today,
                            false,
                            false,
                            TaskView::Month,
                        ) + TASK_GAP;
                    }
                    DayItem::Task(id) => {
                        total += components::task_height_with_measurer(
                            &mut measurer,
                            fonts,
                            &snapshot.store.tasks[&id],
                            card_width,
                            today,
                            false,
                            false,
                            TaskView::Month,
                        ) + TASK_GAP;
                    }
                }
                offsets.push(total);
            }
            let h = MONTH_TASK_TOP + total;
            layouts.insert(day, offsets);
            heights[((offset + n) / 7) as usize] = heights[((offset + n) / 7) as usize].max(h);
        }
    });
    MonthLayout {
        rows: heights,
        days: layouts,
    }
}

pub(super) fn month_column_edges(left: f32, width: f32, ppp: f32) -> [(f32, f32); 7] {
    let gap_px = (MONTH_GAP * ppp).round().max(1.0);
    let gap = gap_px / ppp;
    let col = (width - 6.0 * gap) / 7.0;
    let mut div_px = [0.0; 6];
    for (i, px) in div_px.iter_mut().enumerate() {
        *px = ((left + (i + 1) as f32 * (col + gap) - gap) * ppp).round();
    }
    let start = (left * ppp).round() / ppp;
    let end = ((left + width) * ppp).round() / ppp;
    std::array::from_fn(|c| {
        let min_x = if c == 0 {
            start
        } else {
            (div_px[c - 1] + gap_px) / ppp
        };
        let max_x = if c == 6 { end } else { div_px[c] / ppp };
        (min_x, max_x)
    })
}

fn month_row_edges(top: f32, rows: &[f32], ppp: f32) -> Vec<(f32, f32)> {
    let gap_px = (MONTH_GAP * ppp).round().max(1.0);
    let mut edges = Vec::with_capacity(rows.len());
    let mut raw_y = top;
    let mut prev_div_px: Option<f32> = None;
    for (r, &height) in rows.iter().enumerate() {
        let min_y = match prev_div_px {
            None => (raw_y * ppp).round() / ppp,
            Some(div_px) => (div_px + gap_px) / ppp,
        };
        let raw_bottom = raw_y + height;
        let bottom_px = (raw_bottom * ppp).round();
        edges.push((min_y, bottom_px / ppp));
        if r + 1 < rows.len() {
            prev_div_px = Some(bottom_px);
        }
        raw_y = raw_bottom + MONTH_GAP;
    }
    edges
}

impl CalendarApp {
    fn draw_month(
        &self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        month: Date,
        col_edges: &[(f32, f32); 7],
        row_edges: &[(f32, f32)],
        actions: &mut Vec<Action>,
    ) {
        let selected = self.selected;
        let today = self.today;
        let now_time = self.now_time;
        let completions = &self.completions;
        let layout = &self.month_layouts[&month];
        let origin = ui.min_rect().min;
        let name =
            ui.painter()
                .layout_no_wrap(month.format("%B").to_string(), strong_font(27.0), INK);
        let heading = origin + vec2(0.0, 27.0);
        element(ui, ElementId::MonthName(month), |ui| {
            ui.painter().add(aligned_galley(
                heading,
                Align2::LEFT_CENTER,
                name.clone(),
                INK,
            ));
        });
        paint_aligned_text(
            ui,
            heading + vec2(name.size().x + 8.0, 0.0),
            Align2::LEFT_CENTER,
            month.year().to_string(),
            strong_font(27.0),
            INK,
        );
        let offset = month.weekday().num_days_from_monday();
        for (r, &(row_top, row_bottom)) in row_edges.iter().enumerate() {
            for (c, &(col_left, col_right)) in col_edges.iter().enumerate() {
                let number = r as i32 * 7 + c as i32 - offset as i32 + 1;
                let Some(day) = u32::try_from(number).ok().and_then(|n| month.with_day(n)) else {
                    continue;
                };
                let rect = Rect::from_min_max(pos2(col_left, row_top), pos2(col_right, row_bottom));
                let date_rect = Rect::from_min_size(
                    rect.min + vec2(DAY_PADDING, DAY_PADDING),
                    DateMarker::MONTH.size,
                );
                date_geometry(ui, day, date_rect, Some(rect), today);
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let response = ui.interact(
                    rect,
                    ui.scope_id().with(("day_background", day)),
                    Sense::click(),
                );
                if response.has_focus() {
                    components::focus_radius(ui.ctx(), response.id, 0);
                }
                response.widget_info(|| {
                    WidgetInfo::labeled(
                        Role::Button,
                        ui.is_enabled(),
                        format!("Add Task on {}", day.format("%A %-d %B %Y")),
                    )
                });
                let fill = motion::background(ui, &response, month_day_fill(day), HOVER, PRESSED);
                element(ui, ElementId::DaySurface(day), |ui| {
                    ui.painter().add(day_surface(rect, fill.base, Stage::Month));
                    if let Some(overlay) = fill.overlay {
                        ui.painter().add(day_surface(rect, overlay, Stage::Month));
                    }
                });
                let date_response = ui
                    .interact(
                        date_rect,
                        ui.scope_id().with(("date_number", day)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if date_response.has_focus() {
                    components::focus_radius(ui.ctx(), date_response.id, DATE_MARKER_RADIUS);
                }
                date_response.widget_info(|| {
                    WidgetInfo::labeled(
                        Role::Button,
                        ui.is_enabled(),
                        format!("Open {}", day.format("%A %-d %B %Y")),
                    )
                });
                if day != today && day != selected {
                    let marker_fill = motion::background(
                        ui,
                        &date_response,
                        Color32::TRANSPARENT,
                        HOVER,
                        PRESSED,
                    );
                    marker_fill.paint(ui.painter(), date_rect, DATE_MARKER_RADIUS);
                }
                DateMarker::MONTH.paint(ui, day, date_rect, day == today, day == selected);
                if date_response.clicked() {
                    actions.push(Action::Day(day));
                }
                let date_response =
                    date_response.on_hover_ui(move |ui| {
                        ui.label(format!("Open {}", day.format("%A, %-d %B")));
                    });
                let task_y = rect.min.y + MONTH_TASK_TOP;
                let mut child_hit = date_response.hovered();
                let offsets = &layout.days[&day];
                let day_items = snapshot.index.day_items_on(day);
                let first = offsets
                    .partition_point(|y| *y + task_y < ui.clip_rect().min.y)
                    .saturating_sub(1);
                for (n, item) in day_items.iter().enumerate().skip(first) {
                    if task_y + offsets[n] > ui.clip_rect().max.y {
                        break;
                    }
                    let h = offsets[n + 1] - offsets[n] - TASK_GAP;
                    let item_rect = Rect::from_min_size(
                        pos2(rect.min.x + DAY_PADDING, task_y + offsets[n]),
                        vec2(rect.width() - 2.0 * DAY_PADDING, h),
                    );
                    child_hit |= ui.input(|i| {
                        i.pointer
                            .interact_pos()
                            .is_some_and(|p| item_rect.contains(p))
                    });
                    match *item {
                        DayItem::Event(id) => {
                            let e = &snapshot.store.events[&id];
                            draw_event(
                                ui,
                                e,
                                item_rect,
                                day,
                                today,
                                false,
                                false,
                                TaskView::Month,
                                actions,
                            );
                        }
                        DayItem::Reminder(id) => {
                            let r = &snapshot.store.reminders[&id];
                            draw_reminder(
                                ui,
                                r,
                                item_rect,
                                today,
                                now_time,
                                false,
                                false,
                                TaskView::Month,
                                actions,
                            );
                        }
                        DayItem::Task(id) => {
                            let t = &snapshot.store.tasks[&id];
                            draw_task(
                                ui,
                                t,
                                item_rect,
                                today,
                                false,
                                false,
                                TaskView::Month,
                                completions.state(id),
                                actions,
                            );
                        }
                    }
                }
                if response.clicked() && !child_hit
                    || response.has_focus()
                        && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space))
                {
                    actions.push(Action::New(Some(day)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_card_height_matches_snapped_column_wrap_width() {
        let ctx = Context::default();
        components::configure(&ctx);
        let today = Date::from_ymd_opt(2026, 11, 8).unwrap();
        let task = Task {
            id: 1,
            title: "Enjoy the day".into(),
            notes: String::new(),
            priority: 3,
            due: Some(today),
            due_time: None,
            timezone: None,
            location: None,
            url: None,
            ics_uid: None,
            done: false,
            occurrence: None,
            finance: None,
        };

        for ppp in [1.0_f32, 1.5_f32] {
            ctx.set_pixels_per_point(ppp);
            let mut hit_boundary = false;
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                let left = 12.0;
                for tenth in 5000..=7500 {
                    let width = tenth as f32 * 0.1;
                    let unrounded_card_width =
                        (width - 6.0 * MONTH_GAP) / 7.0 - 2.0 * DAY_PADDING;
                    let col_edges = month_column_edges(left, width, ppp);
                    for col in 0..7 {
                        let snapped_card_width = month_card_width(col_edges, col);
                        let measured = task_height(
                            ui,
                            &task,
                            snapped_card_width,
                            today,
                            false,
                            false,
                            TaskView::Month,
                        );
                        let painted = galley(
                            ui,
                            task.title.clone(),
                            13.0,
                            Color32::PLACEHOLDER,
                            snapped_card_width - 8.0,
                        );
                        assert!(
                            painted.size().y + 8.0 <= measured + 0.01,
                            "painted title ({}) overflowed card height ({measured}) at ppp={ppp}, width={width}, col={col}",
                            painted.size().y,
                        );

                        let unrounded_measured = task_height(
                            ui,
                            &task,
                            unrounded_card_width,
                            today,
                            false,
                            false,
                            TaskView::Month,
                        );
                        if painted.rows.len() > 1 && unrounded_measured < measured {
                            hit_boundary = true;
                        }
                    }
                }
            });
            output.textures_delta.clear();
            assert!(
                hit_boundary,
                "expected to exercise a column where snapped width wraps while unrounded width did not (ppp={ppp})"
            );
        }
    }
}
