use super::*;
use crate::finance::{
    CategoryFilter, LedgerPeriod, LedgerQuery, LedgerRow, LedgerSortColumn, LedgerStatus,
    LedgerViewReport, PricedSource, SortDirection, format_sheet_amount, format_sheet_date,
    parse_sheet_amount,
};
use finance::{
    KpiCardSpec, ellipsized_galley, finance_content_rect, finance_panel_frame,
    finance_section_gaps, flow_color, format_balance_currency_cents, format_currency_cents,
    format_signed_currency_cents, paint_item_title_with_badges, paint_rounded_rect,
    render_category_suggestions_popup, render_empty_state, render_kpi_strip, signed_color,
};

const ROW_HEIGHT: f32 = 38.0;
const ENTRY_ROW_HEIGHT: f32 = 50.0;
const CELL_PAD_X: f32 = 10.0;
const SCROLLBAR_RESERVE: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SheetCol {
    Date,
    Title,
    Category,
    Amount,
}

impl SheetCol {
    fn prev(self) -> Option<Self> {
        match self {
            Self::Date => None,
            Self::Title => Some(Self::Date),
            Self::Category => Some(Self::Title),
            Self::Amount => Some(Self::Category),
        }
    }

    fn next(self) -> Option<Self> {
        match self {
            Self::Date => Some(Self::Title),
            Self::Title => Some(Self::Category),
            Self::Category => Some(Self::Amount),
            Self::Amount => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SheetRowKey {
    Entry,
    Row(PricedSource),
}

#[derive(Default)]
struct EntryRowState {
    date: Option<components::DateInput>,
    title: String,
    category: String,
    amount: String,
    last_date: Option<Date>,
    error: Option<String>,
    invalid_title: bool,
    invalid_amount: bool,
}

impl EntryRowState {
    fn ensure_init(&mut self, today: Date) {
        if self.date.is_none() {
            self.date = Some(components::DateInput::new(self.last_date.unwrap_or(today)));
        }
    }

    fn reset_after_add(&mut self, date: Date) {
        self.last_date = Some(date);
        if let Some(input) = &mut self.date {
            input.set(date);
        } else {
            self.date = Some(components::DateInput::new(date));
        }
        self.title.clear();
        self.category.clear();
        self.amount.clear();
        self.error = None;
        self.invalid_title = false;
        self.invalid_amount = false;
    }
}

struct ActiveCellEdit {
    source: PricedSource,
    col: SheetCol,
    buffer: String,
    original: String,
    date_input: Option<components::DateInput>,
    error: Option<String>,
    just_started: bool,
}

#[derive(Clone, Debug)]
enum PendingRecurringKind {
    InlineUpdate {
        title: String,
        date: Date,
        finance: FinanceEntry,
    },
    Delete,
}

#[derive(Clone, Debug)]
struct PendingRecurringAction {
    source: PricedSource,
    orig_date: Date,
    title_label: String,
    kind: PendingRecurringKind,
}

#[derive(Default)]
pub(super) struct LedgerSheetState {
    pub(super) query: LedgerQuery,
    entry: EntryRowState,
    selected: Option<(SheetRowKey, SheetCol)>,
    editing: Option<ActiveCellEdit>,
    focus_request: Option<(SheetRowKey, SheetCol)>,
    pending_recurring: Option<PendingRecurringAction>,
    last_suggestion_rect: Option<Rect>,
}

impl LedgerSheetState {
    pub(super) fn apply_external_filter(
        &mut self,
        period: LedgerPeriod,
        category: CategoryFilter,
    ) {
        self.query.period = period;
        self.query.category = category;
        if matches!(period, LedgerPeriod::ThisWeek | LedgerPeriod::PayCycle) {
            self.query.include_forecast = true;
        }
    }

    pub(super) fn focus_entry_row(&mut self, today: Date) {
        self.entry.ensure_init(today);
        self.editing = None;
        self.selected = Some((SheetRowKey::Entry, SheetCol::Title));
        self.focus_request = Some((SheetRowKey::Entry, SheetCol::Title));
    }

    pub(super) fn has_modal(&self) -> bool {
        self.pending_recurring.is_some()
    }

    pub(super) fn render(
        &mut self,
        ui: &mut Ui,
        report: &LedgerViewReport,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        self.entry.ensure_init(today);
        let outer_rect = ui.available_rect_before_wrap();
        let inner_rect = finance_content_rect(outer_rect);
        let (kpi_gap, bar_gap) = finance_section_gaps(outer_rect.height());
        let entry_row_h = if outer_rect.height() < 460.0 {
            46.0
        } else {
            ENTRY_ROW_HEIGHT
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        let width = inner_rect.width().max(200.0);
        child.set_width(width);

        render_ledger_summary_strip(&mut child, width, report, self.query.period);
        child.add_space(kpi_gap);
        self.render_filter_bar(&mut child, width, report);
        child.add_space(bar_gap);
        self.render_grid(
            &mut child,
            width,
            entry_row_h,
            report,
            today,
            can_submit,
            out_actions,
        );

        self.show_recurring_modal(ui.ctx(), out_actions);
    }

    fn render_filter_bar(&mut self, ui: &mut Ui, width: f32, report: &LedgerViewReport) {
        let mut cat_options: Vec<String> = Vec::with_capacity(report.categories.len() + 3);
        cat_options.push("All Categories".to_owned());
        cat_options.extend(report.categories.iter().cloned());
        if let CategoryFilter::Named(name) = &self.query.category
            && !report
                .categories
                .iter()
                .any(|c| c.eq_ignore_ascii_case(name))
        {
            cat_options.push(name.clone());
        }
        cat_options.push("Uncategorized".to_owned());
        let cat_refs: Vec<&str> = cat_options.iter().map(String::as_str).collect();
        let mut selected_idx = match &self.query.category {
            CategoryFilter::All => 0,
            CategoryFilter::Named(name) => cat_options
                .iter()
                .skip(1)
                .take(cat_options.len().saturating_sub(2))
                .position(|c| c.eq_ignore_ascii_case(name))
                .map_or(0, |i| i + 1),
            CategoryFilter::Uncategorized => cat_options.len() - 1,
        };
        let prev_idx = selected_idx;

        let render_periods = |query: &mut LedgerQuery, ui: &mut Ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for period in LedgerPeriod::ALL {
                let selected = query.period == period;
                if components::selectable(
                    ui,
                    selected,
                    period.label_for(report.pay_cycle_active),
                )
                .clicked()
                {
                    query.period = period;
                }
            }
        };

        let render_cat = |ui: &mut Ui, selected_idx: &mut usize, menu_w: f32| {
            components::menu_with_width(
                ui,
                "ledger_category_filter",
                selected_idx,
                &cat_refs,
                menu_w,
            );
        };

        let render_search = |query: &mut LedgerQuery, ui: &mut Ui| {
            let clear_reserve = if query.search.is_empty() { 0.0 } else { 68.0 };
            let search_w = (ui.available_width() - clear_reserve).clamp(120.0, 360.0);
            components::inline_text_input(
                ui,
                &mut query.search,
                components::TextField::SingleLine {
                    hint: "Search transactions…",
                },
                search_w,
            );
            if !query.search.is_empty()
                && components::action(ui, "Clear", components::ButtonKind::Secondary).clicked()
            {
                query.search.clear();
            }
        };

        if width >= 1140.0 {
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_periods(&mut self.query, ui);
                    ui.add_space(4.0);
                    components::toggle_button(
                        ui,
                        &mut self.query.include_forecast,
                        "Include Forecast",
                        "Hide Forecast",
                    );
                    ui.add_space(4.0);
                    render_cat(ui, &mut selected_idx, 164.0);
                    ui.add_space(4.0);
                    render_search(&mut self.query, ui);
                },
            );
        } else if width >= 740.0 {
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_periods(&mut self.query, ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        components::toggle_button(
                            ui,
                            &mut self.query.include_forecast,
                            "Include Forecast",
                            "Hide Forecast",
                        );
                    });
                },
            );
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    render_cat(ui, &mut selected_idx, 172.0);
                    render_search(&mut self.query, ui);
                },
            );
        } else {
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_periods(&mut self.query, ui);
                },
            );
            ui.add_space(8.0);
            if width >= 520.0 {
                ui.allocate_ui_with_layout(
                    vec2(width, components::ACTION_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        components::toggle_button(
                            ui,
                            &mut self.query.include_forecast,
                            "Include Forecast",
                            "Hide Forecast",
                        );
                        render_cat(ui, &mut selected_idx, 148.0);
                        render_search(&mut self.query, ui);
                    },
                );
            } else {
                ui.allocate_ui_with_layout(
                    vec2(width, components::ACTION_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        components::toggle_button(
                            ui,
                            &mut self.query.include_forecast,
                            "Include Forecast",
                            "Hide Forecast",
                        );
                        render_cat(ui, &mut selected_idx, 148.0);
                    },
                );
                ui.add_space(8.0);
                ui.allocate_ui_with_layout(
                    vec2(width, components::ACTION_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        render_search(&mut self.query, ui);
                    },
                );
            }
        }

        if selected_idx != prev_idx {
            self.query.category = if selected_idx == 0 {
                CategoryFilter::All
            } else if selected_idx + 1 == cat_options.len() {
                CategoryFilter::Uncategorized
            } else {
                CategoryFilter::Named(cat_options[selected_idx].clone())
            };
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_grid(
        &mut self,
        ui: &mut Ui,
        width: f32,
        entry_row_h: f32,
        report: &LedgerViewReport,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let panel_margin = if width >= 760.0 {
            Margin::symmetric(16, 12)
        } else {
            Margin::symmetric(12, 10)
        };
        let inner_w =
            (width - f32::from(panel_margin.left + panel_margin.right) - 2.0).max(240.0);
        let cols = compute_sheet_columns(
            (inner_w - SCROLLBAR_RESERVE).max(240.0),
            report.show_running_balance,
        );

        let modal_open = self.pending_recurring.is_some();
        if !modal_open {
            self.handle_grid_keyboard(ui, report, today, out_actions);
        }

        let mut suggestion_anchor: Option<(Rect, String, bool)> = None;
        let mut date_edit_anchor: Option<(Rect, usize)> = None;
        let frame_resp = finance_panel_frame(panel_margin).show(ui, |ui| {
            let needs_h_scroll = cols.total_width > inner_w - SCROLLBAR_RESERVE;
            let content_w = cols.total_width;
            ui.set_width(inner_w);

            let mut render_sheet_contents = |ui: &mut Ui| {
                ui.set_width(content_w);
                self.render_header_row(ui, &cols);
                paint_divider(ui, content_w);
                ui.add_space(4.0);

                if let Some(anchor) = self.render_entry_row(
                    ui,
                    &cols,
                    entry_row_h,
                    today,
                    report,
                    can_submit,
                    out_actions,
                ) {
                    suggestion_anchor = Some((anchor, self.entry.category.clone(), true));
                }
                if let Some(err) = &self.entry.error {
                    ui.add_space(2.0);
                    ui.label(RichText::new(err).size(12.0).color(RED));
                }
                ui.add_space(4.0);
                paint_divider(ui, content_w);

                let scroll_viewport = ui.available_rect_before_wrap();
                let scroll = ScrollArea::vertical()
                    .id_salt("finance_sheet_rows_scroll")
                    .auto_shrink([false, false])
                    .show_viewport(ui, |ui, viewport| {
                        ui.set_width(content_w);
                        if report.rows.is_empty() {
                            ui.add_space(20.0);
                            if report.hidden_forecast_count > 0 {
                                let noun = if report.hidden_forecast_count == 1 {
                                    "scheduled item"
                                } else {
                                    "scheduled items"
                                };
                                let msg = format!(
                                    "No transactions in this period. {} future {} hidden.",
                                    report.hidden_forecast_count, noun
                                );
                                if render_empty_state(ui, &msg, Some("Include Forecast")) {
                                    self.query.include_forecast = true;
                                }
                            } else if !self.query.search.trim().is_empty()
                                || self.query.category != CategoryFilter::All
                            {
                                if render_empty_state(
                                    ui,
                                    "No matching transactions. Clear filters or add one above.",
                                    Some("Clear Filters"),
                                ) {
                                    self.query.search.clear();
                                    self.query.category = CategoryFilter::All;
                                }
                            } else {
                                render_empty_state(
                                    ui,
                                    "No transactions yet. Type in the row above and press Enter.",
                                    None,
                                );
                            }
                            ui.add_space(20.0);
                            return;
                        }

                        let row_pitch = ROW_HEIGHT + 1.0;
                        let total_h = (report.rows.len() as f32 * row_pitch - 1.0).max(0.0) + 16.0;
                        ui.set_min_height(total_h);
                        let origin = ui.min_rect().min;
                        let first = ((viewport.min.y / row_pitch).floor().max(0.0) as usize)
                            .min(report.rows.len());
                        let last = (((viewport.max.y / row_pitch).ceil().max(0.0) as usize) + 1)
                            .min(report.rows.len());

                        for idx in first..last {
                            let row = &report.rows[idx];
                            let row_rect = Rect::from_min_size(
                                origin + vec2(0.0, idx as f32 * row_pitch),
                                vec2(content_w, ROW_HEIGHT),
                            );
                            let (cat_anchor, date_anchor) = ui
                                .scope_builder(UiBuilder::new().max_rect(row_rect), |ui| {
                                    self.render_data_row(ui, &cols, row, today, out_actions)
                                })
                                .inner;
                            if let Some(anchor) = cat_anchor {
                                let text = self
                                    .editing
                                    .as_ref()
                                    .map(|e| e.buffer.clone())
                                    .unwrap_or_default();
                                suggestion_anchor = Some((anchor, text, false));
                            }
                            if let Some(anchor) = date_anchor {
                                date_edit_anchor = Some((anchor, idx));
                            }
                            if idx + 1 < report.rows.len() {
                                let sep_y = row_rect.bottom() + 0.5;
                                ui.painter().line_segment(
                                    [pos2(origin.x, sep_y), pos2(origin.x + content_w, sep_y)],
                                    Stroke::new(1.0, LINE),
                                );
                            }
                        }
                    });

                components::paint_scroll_edge_fades(
                    ui.painter(),
                    scroll_viewport,
                    BASE,
                    false,
                    true,
                    scroll.state.clamped_offset().y,
                    scroll.content_size.y,
                );
            };

            if needs_h_scroll {
                ScrollArea::horizontal()
                    .id_salt("finance_sheet_h_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| render_sheet_contents(ui));
            } else {
                render_sheet_contents(ui);
            }
        });
        let _ = frame_resp;

        if let Some((anchor, query_text, is_entry)) = suggestion_anchor {
            let (chosen, rect) = render_category_suggestions_popup(
                ui.ctx(),
                "finance_category_suggestions",
                anchor,
                &query_text,
                &report.categories,
            );
            self.last_suggestion_rect = rect;
            if let Some(cat) = chosen {
                if is_entry {
                    self.entry.category = cat;
                    self.focus_request = Some((SheetRowKey::Entry, SheetCol::Amount));
                } else if let Some(edit) = &mut self.editing {
                    edit.buffer = cat;
                }
            }
        } else {
            self.last_suggestion_rect = None;
        }

        if let Some((anchor, row_idx)) = date_edit_anchor
            && let Some(row) = report.rows.get(row_idx)
        {
            self.render_date_edit_popover(ui.ctx(), anchor, row, today, out_actions);
        }
    }

    fn render_header_row(&mut self, ui: &mut Ui, cols: &SheetColumns) {
        let (rect, _) = ui.allocate_exact_size(vec2(cols.total_width, 28.0), Sense::hover());
        let headers: [(f32, f32, &str, Align2, Option<LedgerSortColumn>); 6] = [
            (
                cols.date_x,
                cols.date_w,
                "Date",
                Align2::LEFT_CENTER,
                Some(LedgerSortColumn::Date),
            ),
            (
                cols.title_x,
                cols.title_w,
                "Title",
                Align2::LEFT_CENTER,
                Some(LedgerSortColumn::Title),
            ),
            (
                cols.cat_x,
                cols.cat_w,
                "Category",
                Align2::LEFT_CENTER,
                Some(LedgerSortColumn::Category),
            ),
            (
                cols.amount_x,
                cols.amount_w,
                "Amount",
                Align2::RIGHT_CENTER,
                Some(LedgerSortColumn::Amount),
            ),
            (
                cols.status_x,
                cols.status_w,
                "Status",
                Align2::CENTER_CENTER,
                Some(LedgerSortColumn::Status),
            ),
            (
                cols.balance_x,
                cols.balance_w,
                "Balance",
                Align2::RIGHT_CENTER,
                None,
            ),
        ];

        for (x, w, label, align, sort_col) in headers {
            if w <= 0.0 {
                continue;
            }
            let cell = Rect::from_min_size(pos2(rect.left() + x, rect.top()), vec2(w, rect.height()));
            let is_sorted = sort_col.is_some_and(|c| c == self.query.sort_column);
            let mut hovered = false;

            if let Some(col) = sort_col {
                let resp = ui.interact(cell, ui.scope_id().with(("sheet_hdr", label)), Sense::click());
                hovered = resp.hovered();
                if hovered {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    if self.query.sort_column == col {
                        self.query.sort_direction = self.query.sort_direction.toggle();
                    } else {
                        self.query.sort_column = col;
                        self.query.sort_direction = match col {
                            LedgerSortColumn::Date => SortDirection::Desc,
                            _ => SortDirection::Asc,
                        };
                    }
                }
            }
            let color = if is_sorted || hovered { INK } else { MUTED };

            let painter = ui.painter();
            let galley = painter.layout_no_wrap(label.to_owned(), strong_font(12.0), color);
            let text_w = galley.size().x;
            let text_h = galley.size().y;
            let cy = cell.center().y;
            let icon_gap = 6.0;
            let icon_w = 10.0;
            let (text_x, icon_cx) = match align {
                Align2::LEFT_CENTER => (
                    cell.left() + CELL_PAD_X,
                    cell.left() + CELL_PAD_X + text_w + icon_gap + icon_w * 0.5,
                ),
                Align2::RIGHT_CENTER => {
                    if is_sorted {
                        let ix = cell.right() - CELL_PAD_X - icon_w * 0.5;
                        (ix - icon_w * 0.5 - icon_gap - text_w, ix)
                    } else {
                        (cell.right() - CELL_PAD_X - text_w, 0.0)
                    }
                }
                _ => {
                    let total = if is_sorted {
                        text_w + icon_gap + icon_w
                    } else {
                        text_w
                    };
                    let tx = cell.center().x - total * 0.5;
                    (tx, tx + text_w + icon_gap + icon_w * 0.5)
                }
            };
            painter.galley(pos2(text_x, cy - text_h * 0.5), galley, color);
            if is_sorted {
                let icon = match self.query.sort_direction {
                    SortDirection::Desc => components::Icon::ChevronDown,
                    SortDirection::Asc => components::Icon::ChevronUp,
                };
                components::icons::paint_scaled(
                    painter,
                    icon,
                    pos2(icon_cx, cy),
                    0.72,
                    components::IconWeight::Semibold,
                    INK,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_entry_row(
        &mut self,
        ui: &mut Ui,
        cols: &SheetColumns,
        entry_row_h: f32,
        today: Date,
        report: &LedgerViewReport,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) -> Option<Rect> {
        let (row_rect, _) =
            ui.allocate_exact_size(vec2(cols.total_width, entry_row_h), Sense::hover());
        paint_rounded_rect(ui.painter(), row_rect, CARD_RADIUS, WEEKEND, None);

        let title_id = entry_cell_id(SheetCol::Title);
        let cat_id = entry_cell_id(SheetCol::Category);
        let amount_id = entry_cell_id(SheetCol::Amount);

        if let Some((SheetRowKey::Entry, col)) = self.focus_request {
            if col == SheetCol::Date {
                if let Some(date_input) = &self.entry.date {
                    date_input.focus_day(ui, "finance_entry_date");
                }
            } else {
                components::focus_input(ui.ctx(), entry_cell_id(col));
            }
            self.focus_request = None;
        }

        let mut submitted = false;
        let mut cat_anchor = None;

        let date_rect = cell_rect(row_rect, cols.date_x, cols.date_w);
        let date_resp = ui
            .scope_builder(UiBuilder::new().max_rect(date_rect), |ui| {
                self.entry
                    .date
                    .as_mut()
                    .unwrap()
                    .show_inline(ui, "finance_entry_date", today)
            })
            .inner;
        if self.entry.error.as_deref() == Some("Enter a valid date.")
            && self
                .entry
                .date
                .as_ref()
                .and_then(components::DateInput::value)
                .is_some()
        {
            self.entry.error = None;
        }
        if date_resp.has_focus {
            self.selected = Some((SheetRowKey::Entry, SheetCol::Date));
            self.editing = None;
        }
        if date_resp.has_focus && !date_resp.popup_open && ui.input(|i| i.key_pressed(Key::Enter)) {
            submitted = true;
        }

        let title_rect = cell_rect(row_rect, cols.title_x, cols.title_w);
        let title_resp = ui
            .scope_builder(UiBuilder::new().max_rect(title_rect), |ui| {
                components::sheet_cell_input(
                    ui,
                    &mut self.entry.title,
                    components::SheetCellInputSpec {
                        id: title_id,
                        hint: "Description (e.g. Groceries)",
                        size: title_rect.size(),
                        invalid: self.entry.invalid_title,
                        align_right: false,
                        font_size: None,
                    },
                )
            })
            .inner;
        if title_resp.has_focus() {
            self.selected = Some((SheetRowKey::Entry, SheetCol::Title));
            self.editing = None;
        }
        if title_resp.changed() {
            self.entry.invalid_title = false;
            self.entry.error = None;
        }
        if title_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submitted = true;
        }

        let cat_rect = cell_rect(row_rect, cols.cat_x, cols.cat_w);
        let cat_resp = ui
            .scope_builder(UiBuilder::new().max_rect(cat_rect), |ui| {
                components::sheet_cell_input(
                    ui,
                    &mut self.entry.category,
                    components::SheetCellInputSpec {
                        id: cat_id,
                        hint: "Optional",
                        size: cat_rect.size(),
                        invalid: false,
                        align_right: false,
                        font_size: None,
                    },
                )
            })
            .inner;
        let pointer_over_suggestions = self.last_suggestion_rect.is_some_and(|r| {
            ui.input(|i| i.pointer.hover_pos().is_some_and(|p| r.contains(p)))
        });
        if cat_resp.has_focus() || pointer_over_suggestions {
            self.selected = Some((SheetRowKey::Entry, SheetCol::Category));
            if cat_resp.has_focus() {
                self.editing = None;
            }
            cat_anchor = Some(cat_resp.rect);
        }
        if cat_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submitted = true;
        }

        let amount_rect = cell_rect(row_rect, cols.amount_x, cols.amount_w);
        let amount_resp = ui
            .scope_builder(UiBuilder::new().max_rect(amount_rect), |ui| {
                components::sheet_cell_input(
                    ui,
                    &mut self.entry.amount,
                    components::SheetCellInputSpec {
                        id: amount_id,
                        hint: "0.00",
                        size: amount_rect.size(),
                        invalid: self.entry.invalid_amount,
                        align_right: true,
                        font_size: None,
                    },
                )
            })
            .inner
            .on_hover_text("Expense by default · prefix + for income · supports math (e.g. 12+4.5)");
        if amount_resp.has_focus() {
            self.selected = Some((SheetRowKey::Entry, SheetCol::Amount));
            self.editing = None;
        }
        if amount_resp.changed() {
            self.entry.invalid_amount = false;
            self.entry.error = None;
        }
        if amount_resp.lost_focus() {
            if let Ok((kind, cents)) = parse_sheet_amount(&self.entry.amount) {
                self.entry.amount = format_sheet_amount(kind, cents);
                self.entry.invalid_amount = false;
            } else if !self.entry.amount.trim().is_empty() {
                self.entry.invalid_amount = true;
            }
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                submitted = true;
            }
        }

        let add_rect = cell_rect(row_rect, cols.status_x, cols.status_w);
        let add_resp = ui.interact(
            add_rect,
            ui.scope_id().with("sheet_entry_add_btn"),
            Sense::click(),
        );
        components::focus_radius(ui.ctx(), add_resp.id, CONTROL_RADIUS);
        add_resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Add Transaction"));
        let add_fill = if add_resp.is_pointer_button_down_on() {
            PRIMARY_PRESSED
        } else if add_resp.hovered() {
            PRIMARY_HOVER
        } else {
            ACCENT
        };
        paint_rounded_rect(ui.painter(), add_rect, CONTROL_RADIUS, add_fill, None);
        ui.painter().text(
            add_rect.center(),
            Align2::CENTER_CENTER,
            "Add",
            strong_font(13.0),
            ON_ACCENT,
        );
        if add_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let add_clicked = add_resp.clicked();

        let any_entry_focused =
            title_resp.has_focus() || cat_resp.has_focus() || amount_resp.has_focus();

        if any_entry_focused
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown))
            && let Some(first) = report.rows.first()
        {
            let col = self
                .selected
                .map(|(_, c)| c)
                .unwrap_or(SheetCol::Title);
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.selected = Some((SheetRowKey::Row(first.item.source), col));
        }

        if submitted || add_clicked {
            self.submit_entry_row(today, report, can_submit, out_actions);
        }

        cat_anchor
    }

    fn submit_entry_row(
        &mut self,
        today: Date,
        report: &LedgerViewReport,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        if !can_submit {
            return;
        }
        let parsed_date = self.entry.date.as_ref().and_then(components::DateInput::value);
        let title_trimmed = self.entry.title.trim().to_owned();
        let parsed_amount = parse_sheet_amount(&self.entry.amount);

        self.entry.invalid_title = title_trimmed.is_empty();
        self.entry.invalid_amount = parsed_amount.is_err();

        let Some(date) = parsed_date else {
            self.entry.error = Some("Enter a valid date.".to_owned());
            self.focus_request = Some((SheetRowKey::Entry, SheetCol::Date));
            return;
        };
        if title_trimmed.is_empty() {
            self.entry.error = Some("Enter a title.".to_owned());
            self.focus_request = Some((SheetRowKey::Entry, SheetCol::Title));
            return;
        }
        let (kind, cents) = match parsed_amount {
            Ok(v) => v,
            Err(err) => {
                self.entry.error = Some(err.to_owned());
                self.focus_request = Some((SheetRowKey::Entry, SheetCol::Amount));
                return;
            }
        };
        let category = {
            let trimmed = self.entry.category.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        };
        let finance = FinanceEntry {
            kind,
            cents,
            category,
        };
        if date > today {
            self.query.include_forecast = true;
        }
        if date < report.period_start || date > report.period_end && date <= today {
            self.query.period = LedgerPeriod::All;
        }
        out_actions.push(FinanceAction::QuickAddTransaction {
            title: title_trimmed,
            date,
            finance,
        });
        self.entry.reset_after_add(date);
        self.selected = Some((SheetRowKey::Entry, SheetCol::Title));
        self.focus_request = Some((SheetRowKey::Entry, SheetCol::Title));
    }

    fn render_data_row(
        &mut self,
        ui: &mut Ui,
        cols: &SheetColumns,
        row: &LedgerRow,
        _today: Date,
        out_actions: &mut Vec<FinanceAction>,
    ) -> (Option<Rect>, Option<Rect>) {
        let (row_rect, _row_resp) =
            ui.allocate_exact_size(vec2(cols.total_width, ROW_HEIGHT), Sense::hover());
        let is_row_selected = self
            .selected
            .is_some_and(|(key, _)| key == SheetRowKey::Row(row.item.source));
        let row_hovered = ui.rect_contains_pointer(row_rect) && self.pending_recurring.is_none();

        if row_hovered || is_row_selected {
            paint_rounded_rect(
                ui.painter(),
                row_rect,
                CARD_RADIUS,
                if is_row_selected { WEEKEND } else { HOVER },
                None,
            );
        }

        let mut cat_anchor = None;
        let mut date_anchor = None;
        let editable_cols = [
            (SheetCol::Date, cols.date_x, cols.date_w),
            (SheetCol::Title, cols.title_x, cols.title_w),
            (SheetCol::Category, cols.cat_x, cols.cat_w),
            (SheetCol::Amount, cols.amount_x, cols.amount_w),
        ];

        for (col, x, w) in editable_cols {
            let rect = cell_rect(row_rect, x, w);
            let is_editing = self
                .editing
                .as_ref()
                .is_some_and(|e| e.source == row.item.source && e.col == col);
            let is_selected = self.selected == Some((SheetRowKey::Row(row.item.source), col));

            if is_editing && col == SheetCol::Date {
                ui.painter().rect_stroke(
                    rect,
                    CONTROL_RADIUS,
                    Stroke::new(1.5, FOCUS),
                    StrokeKind::Inside,
                );
                paint_cell_display(ui.painter(), rect, row, col);
                date_anchor = Some(rect);
            } else if is_editing {
                if let Some(anchor) = self.render_editing_cell(ui, rect, row, col, out_actions) {
                    cat_anchor = Some(anchor);
                }
            } else {
                let cell_id = ui.scope_id().with(("sheet_cell", row.item.source, col));
                let mut cell_resp = ui.interact(rect, cell_id, Sense::click());
                if cell_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::Text);
                }
                if cell_resp.clicked() {
                    self.selected = Some((SheetRowKey::Row(row.item.source), col));
                    self.start_editing(row, col, None);
                }
                if is_selected {
                    ui.painter().rect_stroke(
                        rect,
                        CONTROL_RADIUS,
                        Stroke::new(1.5, FOCUS),
                        StrokeKind::Inside,
                    );
                }
                let elided = paint_cell_display(ui.painter(), rect, row, col);
                if elided {
                    match col {
                        SheetCol::Title => {
                            cell_resp = cell_resp.on_hover_text(&row.item.title);
                        }
                        SheetCol::Category => {
                            if let Some(cat) = row.item.finance.category.as_deref() {
                                cell_resp = cell_resp.on_hover_text(cat);
                            }
                        }
                        _ => {}
                    }
                }
                let _ = cell_resp;
            }
        }

        let status_rect = Rect::from_center_size(
            pos2(row_rect.left() + cols.status_x + cols.status_w * 0.5, row_rect.center().y),
            vec2(76.0, 22.0),
        );
        let status_interactive = matches!(row.item.source, PricedSource::Task(_))
            && matches!(
                row.status,
                LedgerStatus::Paid | LedgerStatus::Received | LedgerStatus::Pending
            );
        let status_resp = if status_interactive {
            Some(ui.interact(
                status_rect,
                ui.scope_id().with(("sheet_status", row.item.source)),
                Sense::click(),
            ))
        } else {
            None
        };
        let status_hovered = status_resp.as_ref().is_some_and(Response::hovered);
        let status_color = match row.status {
            LedgerStatus::Paid | LedgerStatus::Received => FINANCE_POSITIVE,
            LedgerStatus::Pending => RED,
            LedgerStatus::Scheduled => MUTED,
        };
        let pill_fill = if status_hovered {
            HOVER
        } else if status_interactive {
            PAPER
        } else {
            Color32::TRANSPARENT
        };
        if pill_fill != Color32::TRANSPARENT {
            paint_rounded_rect(
                ui.painter(),
                status_rect,
                CONTROL_RADIUS,
                pill_fill,
                Some(Stroke::new(1.0, LINE)),
            );
        }
        ui.painter().text(
            status_rect.center(),
            Align2::CENTER_CENTER,
            row.status.label(),
            strong_font(11.0),
            status_color,
        );
        if status_hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if status_resp.as_ref().is_some_and(Response::clicked)
            && let PricedSource::Task(id) = row.item.source
        {
            out_actions.push(FinanceAction::ToggleTask(id));
        }

        if cols.balance_w > 0.0 {
            let bal_text = format_balance_currency_cents(row.running_balance_cents);
            let bal_color = if row.running_balance_cents < 0 {
                RED
            } else {
                INK
            };
            let bal_max_w = (cols.balance_w - CELL_PAD_X * 1.5).max(24.0);
            let bal_size = [13.0, 11.5, 10.5]
                .into_iter()
                .find(|&sz| {
                    ui.painter()
                        .layout_no_wrap(bal_text.clone(), FontId::proportional(sz), bal_color)
                        .size()
                        .x
                        <= bal_max_w
                })
                .unwrap_or(10.5);
            let bal_galley = ellipsized_galley(
                ui.painter(),
                bal_text,
                FontId::proportional(bal_size),
                bal_color,
                bal_max_w,
            );
            ui.painter().galley(
                pos2(
                    row_rect.left() + cols.balance_x + cols.balance_w - CELL_PAD_X - bal_galley.size().x,
                    row_rect.center().y - bal_galley.size().y * 0.5,
                ),
                bal_galley,
                bal_color,
            );
        }

        let actions_x = row_rect.left() + cols.actions_x;
        let edit_rect = Rect::from_center_size(
            pos2(actions_x + 14.0, row_rect.center().y),
            vec2(24.0, 24.0),
        );
        let del_rect = Rect::from_center_size(
            pos2(actions_x + 40.0, row_rect.center().y),
            vec2(24.0, 24.0),
        );
        let edit_resp = ui.interact(
            edit_rect,
            ui.scope_id().with(("sheet_edit_btn", row.item.source)),
            Sense::click(),
        );
        let del_resp = ui.interact(
            del_rect,
            ui.scope_id().with(("sheet_del_btn", row.item.source)),
            Sense::click(),
        );
        components::focus_radius(ui.ctx(), edit_resp.id, CONTROL_RADIUS);
        components::focus_radius(ui.ctx(), del_resp.id, CONTROL_RADIUS);
        edit_resp.widget_info(|| {
            WidgetInfo::labeled(Role::Button, true, format!("Edit {}", row.item.title))
        });
        del_resp.widget_info(|| {
            WidgetInfo::labeled(Role::Button, true, format!("Delete {}", row.item.title))
        });
        let show_actions =
            row_hovered || is_row_selected || edit_resp.hovered() || del_resp.hovered();
        if show_actions {
            let edit_pressed = edit_resp.is_pointer_button_down_on();
            if edit_pressed {
                paint_rounded_rect(ui.painter(), edit_rect, CONTROL_RADIUS, PRESSED, None);
            } else if edit_resp.hovered() {
                paint_rounded_rect(ui.painter(), edit_rect, CONTROL_RADIUS, HOVER, None);
            }
            if edit_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            components::icons::paint_scaled(
                ui.painter(),
                components::Icon::EditPencil,
                edit_rect.center(),
                0.78,
                components::IconWeight::Regular,
                if edit_resp.hovered() || edit_pressed {
                    INK
                } else {
                    MUTED
                },
            );
            let del_pressed = del_resp.is_pointer_button_down_on();
            if del_pressed {
                paint_rounded_rect(ui.painter(), del_rect, CONTROL_RADIUS, ERROR_PRESSED, None);
            } else if del_resp.hovered() {
                paint_rounded_rect(ui.painter(), del_rect, CONTROL_RADIUS, ERROR_FILL, None);
            }
            if del_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            components::icons::paint_scaled(
                ui.painter(),
                components::Icon::Dismiss,
                del_rect.center(),
                0.78,
                components::IconWeight::Regular,
                if del_resp.hovered() || del_pressed {
                    RED
                } else {
                    MUTED
                },
            );
        }
        if edit_resp.on_hover_text("Edit in dialog (F2)").clicked() {
            emit_open_full_editor(row, out_actions);
        }
        if del_resp.on_hover_text("Delete (Del)").clicked() {
            self.request_delete_row(row, out_actions);
        }

        (cat_anchor, date_anchor)
    }

    fn render_date_edit_popover(
        &mut self,
        ctx: &Context,
        anchor: Rect,
        row: &LedgerRow,
        today: Date,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let (just_started, has_error) = {
            let Some(edit) = self.editing.as_mut() else {
                return;
            };
            if edit.source != row.item.source || edit.col != SheetCol::Date {
                return;
            }
            let js = edit.just_started;
            edit.just_started = false;
            (js, edit.error.is_some())
        };

        let viewport = ctx.content_rect();
        let est_h = if has_error { 74.0 } else { 56.0 };
        let pos_y = if anchor.bottom() + 4.0 + est_h <= viewport.bottom() - 8.0 {
            anchor.bottom() + 4.0
        } else {
            (anchor.top() - 4.0 - est_h).max(viewport.top() + 8.0)
        };
        let pos_x = anchor
            .left()
            .clamp(viewport.left() + 8.0, (viewport.right() - 210.0).max(viewport.left() + 8.0));

        let mut date_resp = None;
        let area_resp = Area::new(egui::Id::unique("finance_date_edit_popover"))
            .order(Order::Foreground)
            .fixed_pos(pos2(pos_x, pos_y))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .fill(BASE)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(CARD_RADIUS))
                    .inner_margin(Margin::symmetric(8, 8))
                    .show(ui, |ui| {
                        let edit = self.editing.as_mut().unwrap();
                        let date_input = edit
                            .date_input
                            .get_or_insert_with(|| components::DateInput::new(row.item.date));
                        if just_started {
                            date_input.focus_day(ui, "finance_cell_date");
                        }
                        date_resp = Some(date_input.show_inline(ui, "finance_cell_date", today));
                        if let Some(err) = edit.error.as_deref() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(err).size(11.5).color(RED));
                        }
                    });
            });

        let Some(date_resp) = date_resp else {
            return;
        };
        if date_resp.popup_open {
            return;
        }

        let popover_rect = area_resp.response.rect;
        let (clicked_outside, clicked_inside, pressed_escape, pressed_enter) = ctx.input(|i| {
            let click_pos = i.pointer.any_click().then(|| i.pointer.interact_pos()).flatten();
            let inside = click_pos.is_some_and(|p| popover_rect.contains(p) || anchor.contains(p));
            let outside = click_pos.is_some_and(|p| !popover_rect.contains(p) && !anchor.contains(p));
            (
                outside,
                inside,
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
            )
        });

        if pressed_escape {
            self.editing = None;
            return;
        }
        if pressed_enter
            || (!just_started && (clicked_outside || (date_resp.lost_focus && !clicked_inside)))
        {
            let _ = self.try_commit_active_edit(row, out_actions);
        }
    }

    fn render_editing_cell(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        row: &LedgerRow,
        col: SheetCol,
        out_actions: &mut Vec<FinanceAction>,
    ) -> Option<Rect> {
        let input_id = ui
            .scope_id()
            .with(("sheet_edit_input", row.item.source, col));
        let (just_started, invalid) = {
            let edit = self.editing.as_mut()?;
            let js = edit.just_started;
            edit.just_started = false;
            (js, edit.error.is_some())
        };
        if just_started {
            components::focus_input(ui.ctx(), input_id);
        }

        let hint = match col {
            SheetCol::Date => "",
            SheetCol::Title => "Description",
            SheetCol::Category => "Optional",
            SheetCol::Amount => "0.00",
        };
        let align_right = col == SheetCol::Amount;
        let resp = {
            let edit = self.editing.as_mut()?;
            let mut cell_ui = ui.new_child(UiBuilder::new().max_rect(rect));
            components::sheet_cell_input(
                &mut cell_ui,
                &mut edit.buffer,
                components::SheetCellInputSpec {
                    id: input_id,
                    hint,
                    size: rect.size(),
                    invalid,
                    align_right,
                    font_size: Some(13.0),
                },
            )
        };

        if resp.changed()
            && let Some(edit) = &mut self.editing
        {
            edit.error = None;
        }

        let clicked_suggestion = self.last_suggestion_rect.is_some_and(|r| {
            ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|pos| r.contains(pos))
            })
        });

        let pressed_escape = ui.input(|i| i.key_pressed(Key::Escape));
        let pressed_enter = ui.input(|i| i.key_pressed(Key::Enter));
        let pressed_tab = ui.input(|i| i.key_pressed(Key::Tab));
        let shift_held = ui.input(|i| i.modifiers.shift);

        if pressed_escape {
            self.editing = None;
            return None;
        }

        if (pressed_enter || pressed_tab || (resp.lost_focus() && !just_started && !clicked_suggestion))
            && let Some(commit_ok) = self.try_commit_active_edit(row, out_actions)
        {
            if commit_ok {
                if pressed_tab {
                    let next_col = if shift_held { col.prev() } else { col.next() };
                    if let Some(nc) = next_col {
                        self.selected = Some((SheetRowKey::Row(row.item.source), nc));
                    }
                }
                return None;
            } else {
                components::focus_input(ui.ctx(), input_id);
            }
        }

        if let Some(err) = self.editing.as_ref().and_then(|e| e.error.as_deref()) {
            let viewport = ui.ctx().content_rect();
            let msg = format!("{err} Press Esc to cancel.");
            let tip_y = if rect.bottom() + 36.0 <= viewport.bottom() - 8.0 {
                rect.bottom() + 4.0
            } else {
                (rect.top() - 32.0).max(viewport.top() + 8.0)
            };
            let tip_x = rect.left().clamp(
                viewport.left() + 8.0,
                (viewport.right() - 260.0).max(viewport.left() + 8.0),
            );
            Area::new(egui::Id::unique(("sheet_cell_err", row.item.source, col)))
                .order(Order::Foreground)
                .fixed_pos(pos2(tip_x, tip_y))
                .show(ui.ctx(), |ui| {
                    Frame::popup(ui.style())
                        .fill(ERROR_FILL)
                        .stroke(Stroke::new(1.0, RED))
                        .corner_radius(CornerRadius::same(CARD_RADIUS))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).size(11.5).color(RED));
                        });
                });
        }

        if col == SheetCol::Category && resp.has_focus() {
            Some(resp.rect)
        } else {
            None
        }
    }

    fn start_editing(&mut self, row: &LedgerRow, col: SheetCol, initial_text: Option<String>) {
        let original = cell_edit_text(row, col);
        let buffer = initial_text.unwrap_or_else(|| original.clone());
        let date_input = (col == SheetCol::Date).then(|| components::DateInput::new(row.item.date));
        self.editing = Some(ActiveCellEdit {
            source: row.item.source,
            col,
            buffer,
            original,
            date_input,
            error: None,
            just_started: true,
        });
    }

    fn try_commit_active_edit(
        &mut self,
        row: &LedgerRow,
        out_actions: &mut Vec<FinanceAction>,
    ) -> Option<bool> {
        let edit = self.editing.as_mut()?;
        if edit.source != row.item.source {
            return None;
        }
        let col = edit.col;
        let raw = edit.buffer.clone();
        let original = edit.original.clone();

        let mut new_date = row.item.date;
        let mut new_title = row.item.title.clone();
        let mut new_finance = row.item.finance.clone();

        match col {
            SheetCol::Date => {
                let Some(parsed) = edit
                    .date_input
                    .as_ref()
                    .and_then(components::DateInput::value)
                else {
                    edit.error = Some("Enter a valid date.".to_owned());
                    return Some(false);
                };
                new_date = parsed;
            }
            SheetCol::Title => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    edit.error = Some("Enter a title.".to_owned());
                    return Some(false);
                }
                new_title = trimmed.to_owned();
            }
            SheetCol::Category => {
                let trimmed = raw.trim();
                new_finance.category = (!trimmed.is_empty()).then(|| trimmed.to_owned());
            }
            SheetCol::Amount => match parse_sheet_amount(&raw) {
                Ok((kind, cents)) => {
                    edit.buffer = format_sheet_amount(kind, cents);
                    new_finance.kind = kind;
                    new_finance.cents = cents;
                }
                Err(err) => {
                    edit.error = Some(err.to_owned());
                    return Some(false);
                }
            },
        }

        let unchanged = new_date == row.item.date
            && new_title == row.item.title
            && new_finance == row.item.finance
            && (col == SheetCol::Date || raw.trim() == original.trim());
        self.editing = None;
        if unchanged {
            return Some(true);
        }

        if row.item.recurring {
            self.pending_recurring = Some(PendingRecurringAction {
                source: row.item.source,
                orig_date: row.item.date,
                title_label: row.item.title.clone(),
                kind: PendingRecurringKind::InlineUpdate {
                    title: new_title,
                    date: new_date,
                    finance: new_finance,
                },
            });
        } else {
            emit_inline_update(
                row.item.source,
                row.item.date,
                new_title,
                new_date,
                new_finance,
                false,
                out_actions,
            );
        }
        Some(true)
    }

    fn request_delete_row(&mut self, row: &LedgerRow, out_actions: &mut Vec<FinanceAction>) {
        self.editing = None;
        if row.item.recurring {
            self.pending_recurring = Some(PendingRecurringAction {
                source: row.item.source,
                orig_date: row.item.date,
                title_label: row.item.title.clone(),
                kind: PendingRecurringKind::Delete,
            });
        } else {
            emit_delete(row.item.source, row.item.date, false, out_actions);
        }
    }

    fn handle_grid_keyboard(
        &mut self,
        ui: &mut Ui,
        report: &LedgerViewReport,
        _today: Date,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        if self.editing.is_some() || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let Some((SheetRowKey::Row(source), col)) = self.selected else {
            return;
        };
        let Some(row_idx) = report.rows.iter().position(|r| r.item.source == source) else {
            self.selected = None;
            return;
        };

        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
            if row_idx == 0 {
                self.selected = Some((SheetRowKey::Entry, col));
                self.focus_request = Some((SheetRowKey::Entry, col));
            } else {
                self.selected = Some((SheetRowKey::Row(report.rows[row_idx - 1].item.source), col));
            }
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
            if row_idx + 1 < report.rows.len() {
                self.selected = Some((SheetRowKey::Row(report.rows[row_idx + 1].item.source), col));
            }
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft))
            || ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab))
        {
            if let Some(prev) = col.prev() {
                self.selected = Some((SheetRowKey::Row(source), prev));
            } else if row_idx > 0 {
                self.selected = Some((
                    SheetRowKey::Row(report.rows[row_idx - 1].item.source),
                    SheetCol::Amount,
                ));
            }
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight))
            || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab))
        {
            if let Some(next) = col.next() {
                self.selected = Some((SheetRowKey::Row(source), next));
            } else if row_idx + 1 < report.rows.len() {
                self.selected = Some((
                    SheetRowKey::Row(report.rows[row_idx + 1].item.source),
                    SheetCol::Date,
                ));
            }
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            self.start_editing(&report.rows[row_idx], col, None);
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2)) {
            emit_open_full_editor(&report.rows[row_idx], out_actions);
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
            || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))
        {
            self.request_delete_row(&report.rows[row_idx], out_actions);
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.selected = None;
            return;
        }

        let typed: Option<String> = ui.input(|i| {
            if i.modifiers.ctrl || i.modifiers.alt || i.modifiers.command {
                return None;
            }
            i.events.iter().find_map(|ev| match ev {
                Event::Text(s) if !s.is_empty() && !s.chars().all(char::is_control) => {
                    Some(s.clone())
                }
                _ => None,
            })
        });
        if let Some(text) = typed {
            self.start_editing(&report.rows[row_idx], col, Some(text));
        }
    }

    fn show_recurring_modal(&mut self, ctx: &Context, out_actions: &mut Vec<FinanceAction>) {
        let Some(pending) = self.pending_recurring.clone() else {
            return;
        };
        let is_delete = matches!(pending.kind, PendingRecurringKind::Delete);
        let heading = if is_delete {
            "Delete Recurring Item"
        } else {
            "Edit Recurring Item"
        };
        let prompt = if is_delete {
            format!("Apply deletion of “{}” to:", pending.title_label)
        } else {
            format!("Apply changes to “{}” for:", pending.title_label)
        };

        let mut close = false;
        let mut choice: Option<bool> = None;
        let resp = components::dialog(ctx, "finance_recurring_prompt").show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(strong_text(heading, 18.0).color(INK));
            ui.add_space(8.0);
            ui.label(RichText::new(prompt).size(13.5).color(MUTED));
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if components::action(
                    ui,
                    "Only This Occurrence",
                    components::ButtonKind::Primary,
                )
                .clicked()
                {
                    choice = Some(false);
                }
                if components::action(
                    ui,
                    "This and Future Occurrences",
                    if is_delete {
                        components::ButtonKind::Danger
                    } else {
                        components::ButtonKind::Secondary
                    },
                )
                .clicked()
                {
                    choice = Some(true);
                }
                if components::action(ui, "Cancel", components::ButtonKind::Secondary).clicked() {
                    close = true;
                }
            });
        });

        if resp.should_close() || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            close = true;
        }
        if let Some(future) = choice {
            match pending.kind {
                PendingRecurringKind::InlineUpdate {
                    title,
                    date,
                    finance,
                } => emit_inline_update(
                    pending.source,
                    pending.orig_date,
                    title,
                    date,
                    finance,
                    future,
                    out_actions,
                ),
                PendingRecurringKind::Delete => {
                    emit_delete(pending.source, pending.orig_date, future, out_actions);
                }
            }
            self.pending_recurring = None;
        } else if close {
            self.pending_recurring = None;
        }
    }
}

fn entry_cell_id(col: SheetCol) -> egui::Id {
    egui::Id::unique(("finance_entry_cell", col))
}

fn cell_rect(row_rect: Rect, x: f32, w: f32) -> Rect {
    let h = (row_rect.height() - 12.0).clamp(26.0, components::ACTION_HEIGHT);
    let top = row_rect.center().y - h * 0.5;
    Rect::from_min_size(pos2(row_rect.left() + x + 3.0, top), vec2((w - 6.0).max(20.0), h))
}

fn cell_edit_text(row: &LedgerRow, col: SheetCol) -> String {
    match col {
        SheetCol::Date => format_sheet_date(row.item.date),
        SheetCol::Title => row.item.title.clone(),
        SheetCol::Category => row.item.finance.category.clone().unwrap_or_default(),
        SheetCol::Amount => format_sheet_amount(row.item.finance.kind, row.item.finance.cents),
    }
}

fn paint_cell_display(painter: &Painter, rect: Rect, row: &LedgerRow, col: SheetCol) -> bool {
    let cy = rect.center().y;
    match col {
        SheetCol::Date => {
            painter.text(
                pos2(rect.left() + CELL_PAD_X, cy),
                Align2::LEFT_CENTER,
                format_sheet_date(row.item.date),
                FontId::proportional(12.5),
                MUTED,
            );
            false
        }
        SheetCol::Title => {
            let is_task = matches!(
                row.item.source,
                PricedSource::Task(_) | PricedSource::ProjectedTask { .. }
            );
            let max_total_w = (rect.width() - CELL_PAD_X * 2.0).max(24.0);
            paint_item_title_with_badges(
                painter,
                rect.left() + CELL_PAD_X,
                cy,
                max_total_w,
                &row.item.title,
                row.item.recurring,
                is_task,
            )
        }
        SheetCol::Category => {
            if let Some(cat) = row.item.finance.category.as_deref() {
                let galley = ellipsized_galley(
                    painter,
                    cat.to_owned(),
                    FontId::proportional(12.0),
                    MUTED,
                    (rect.width() - CELL_PAD_X * 2.0).max(20.0),
                );
                let elided = galley.elided;
                painter.galley(
                    pos2(rect.left() + CELL_PAD_X, cy - galley.size().y * 0.5),
                    galley,
                    MUTED,
                );
                elided
            } else {
                false
            }
        }
        SheetCol::Amount => {
            let color = flow_color(row.item.finance.kind);
            let amt_text = format_signed_currency_cents(row.item.finance.signed_cents());
            let max_w = (rect.width() - CELL_PAD_X * 2.0).max(24.0);
            let font_sz = [13.0, 11.5, 10.5]
                .into_iter()
                .find(|&sz| {
                    painter
                        .layout_no_wrap(amt_text.clone(), strong_font(sz), color)
                        .size()
                        .x
                        <= max_w
                })
                .unwrap_or(10.5);
            let galley = ellipsized_galley(painter, amt_text, strong_font(font_sz), color, max_w);
            painter.galley(
                pos2(rect.right() - CELL_PAD_X - galley.size().x, cy - galley.size().y * 0.5),
                galley,
                color,
            );
            false
        }
    }
}

fn emit_open_full_editor(row: &LedgerRow, out_actions: &mut Vec<FinanceAction>) {
    match row.item.source {
        PricedSource::Task(id) => out_actions.push(FinanceAction::EditTask(id)),
        PricedSource::Transaction(id) => out_actions.push(FinanceAction::EditTransaction(id)),
        PricedSource::ProjectedTask { series, index } => {
            out_actions.push(FinanceAction::EditProjectedTask {
                series,
                index,
                date: row.item.date,
            });
        }
        PricedSource::ProjectedTransaction { series, index } => {
            out_actions.push(FinanceAction::EditProjectedTransaction {
                series,
                index,
                date: row.item.date,
            });
        }
    }
}

fn emit_inline_update(
    source: PricedSource,
    orig_date: Date,
    title: String,
    date: Date,
    finance: FinanceEntry,
    future: bool,
    out_actions: &mut Vec<FinanceAction>,
) {
    match source {
        PricedSource::Transaction(id) => {
            out_actions.push(FinanceAction::InlineUpdateTransaction {
                id,
                title,
                date,
                finance,
                future,
            });
        }
        PricedSource::Task(id) => {
            out_actions.push(FinanceAction::InlineUpdateTask {
                id,
                title,
                date,
                finance,
                future,
            });
        }
        PricedSource::ProjectedTransaction { series, index } => {
            out_actions.push(FinanceAction::InlineUpdateProjectedTransaction {
                series,
                index,
                orig_date,
                title,
                date,
                finance,
                future,
            });
        }
        PricedSource::ProjectedTask { series, index } => {
            out_actions.push(FinanceAction::InlineUpdateProjectedTask {
                series,
                index,
                orig_date,
                title,
                date,
                finance,
                future,
            });
        }
    }
}

fn emit_delete(
    source: PricedSource,
    orig_date: Date,
    future: bool,
    out_actions: &mut Vec<FinanceAction>,
) {
    match source {
        PricedSource::Transaction(id) => {
            out_actions.push(FinanceAction::DeleteTransaction { id, future });
        }
        PricedSource::Task(id) => {
            out_actions.push(FinanceAction::DeleteTask { id, future });
        }
        PricedSource::ProjectedTransaction { series, index } => {
            out_actions.push(FinanceAction::DeleteProjectedTransaction {
                series,
                index,
                orig_date,
                future,
            });
        }
        PricedSource::ProjectedTask { series, index } => {
            out_actions.push(FinanceAction::DeleteProjectedTask {
                series,
                index,
                orig_date,
                future,
            });
        }
    }
}

struct SheetColumns {
    total_width: f32,
    date_x: f32,
    date_w: f32,
    title_x: f32,
    title_w: f32,
    cat_x: f32,
    cat_w: f32,
    amount_x: f32,
    amount_w: f32,
    status_x: f32,
    status_w: f32,
    balance_x: f32,
    balance_w: f32,
    actions_x: f32,
}

fn compute_sheet_columns(width: f32, show_balance: bool) -> SheetColumns {
    let date_w = if width < 720.0 { 176.0 } else { 186.0 };
    let cat_w = if width >= 1040.0 {
        164.0
    } else if width >= 840.0 {
        140.0
    } else {
        104.0
    };
    let amount_w = if width >= 1040.0 {
        124.0
    } else if width >= 840.0 {
        112.0
    } else {
        96.0
    };
    let status_w = if width >= 840.0 { 92.0 } else { 78.0 };
    let balance_w = if show_balance {
        if width >= 1040.0 {
            120.0
        } else if width >= 840.0 {
            106.0
        } else {
            88.0
        }
    } else {
        0.0
    };
    let actions_w = 56.0;
    let fixed = date_w + cat_w + amount_w + status_w + balance_w + actions_w;
    let title_w = (width - fixed).max(120.0);

    let date_x = 0.0;
    let title_x = date_x + date_w;
    let cat_x = title_x + title_w;
    let amount_x = cat_x + cat_w;
    let status_x = amount_x + amount_w;
    let balance_x = status_x + status_w;
    let actions_x = balance_x + balance_w;

    SheetColumns {
        total_width: actions_x + actions_w,
        date_x,
        date_w,
        title_x,
        title_w,
        cat_x,
        cat_w,
        amount_x,
        amount_w,
        status_x,
        status_w,
        balance_x,
        balance_w,
        actions_x,
    }
}

fn paint_divider(ui: &mut Ui, width: f32) {
    let sep = ui.allocate_space(vec2(width, 1.0)).1;
    ui.painter()
        .line_segment([sep.left_center(), sep.right_center()], Stroke::new(1.0, LINE));
}

fn render_ledger_summary_strip(
    ui: &mut Ui,
    width: f32,
    report: &LedgerViewReport,
    period: LedgerPeriod,
) {
    let in_color = if report.filtered_in_cents > 0 {
        FINANCE_POSITIVE
    } else {
        MUTED
    };
    let out_color = if report.filtered_out_cents > 0 {
        RED
    } else {
        MUTED
    };
    let net_color = signed_color(report.filtered_net_cents);
    let bal_color = signed_color(report.today_balance_cents);
    let item_count_sub = if report.rows.len() == 1 {
        "1 item".to_owned()
    } else {
        format!("{} items", report.rows.len())
    };
    let unpaid_sub = if report.unpaid_due_count > 0 {
        format!(
            "{} unpaid due · {}",
            report.unpaid_due_count,
            format_currency_cents(report.unpaid_due_cents)
        )
    } else {
        "All time · due ≤ today".to_owned()
    };

    let in_val = format_currency_cents(report.filtered_in_cents);
    let out_val = format_currency_cents(report.filtered_out_cents);
    let net_val = format_signed_currency_cents(report.filtered_net_cents);
    let bal_val = format_balance_currency_cents(report.today_balance_cents);
    let period_subtitle = period.label_for(report.pay_cycle_active);

    render_kpi_strip(
        ui,
        width,
        &[
            KpiCardSpec {
                title: "Money In",
                value: &in_val,
                value_color: in_color,
                subtitle: period_subtitle,
            },
            KpiCardSpec {
                title: "Money Out",
                value: &out_val,
                value_color: out_color,
                subtitle: period_subtitle,
            },
            KpiCardSpec {
                title: "Net",
                value: &net_val,
                value_color: net_color,
                subtitle: &item_count_sub,
            },
            KpiCardSpec {
                title: "Balance Today",
                value: &bal_val,
                value_color: bal_color,
                subtitle: &unpaid_sub,
            },
        ],
    );
}
