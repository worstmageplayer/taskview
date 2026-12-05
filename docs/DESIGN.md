# Interface design

Implement product behaviour from [PLAN.md](PLAN.md); tune visual values in the shared Rust owners while preserving hit targets, keyboard operation, and documented outcomes.

## Shared design standards

1. **Continuous, concentric corners.** Use iOS-style continuous (squircle) corners that ease smoothly out of straight edges, and derive nested corner radii concentrically from the outer radius minus padding where practical.
2. **Shared-element transitions.** Within Calendar, match shared elements by stable identity and animate from source to destination geometry.
3. **Optimistic UI.** Apply valid actions immediately and save in the background; on failure, roll back or offer recovery without losing user input.
4. **Undo for deletion and discard.** Apply deletes and changed-draft discards immediately and offer **Undo** in the notification banner.
5. **Balanced line breaks.** Balance wrapped lines and avoid single-word orphan lines when width permits.
6. **Show each fact and state once.** Never duplicate indicators, controls, or context already established by the element or its parent heading (e.g., strike/dim completed tasks without adding a checkbox; omit repeated dates inside grouped items while keeping full dates in accessible descriptions).
7. **Matched icon weight.** Pair icon stroke thickness with surrounding typography weight (Regular/SemiBold) so icons and text share the same visual density.
8. **OKLCH palettes and gradients.** Maintain consistent perceived lightness across hues and contrast levels, and interpolate gradients in OKLCH space to preserve saturation and avoid muddy midpoints.
9. **Soft scroll edges.** Fade scrollable content at viewport edges rather than clipping on a hard line, except where an existing UI element (such as a pinned header divider, toolbar, or fixed dialog footer) already serves as a hard boundary.

### Controls, layout, and motion rules

- Define appearance, layout, and interaction once per UI family; pass intentional view differences as inputs.
- Give each control one visible selection cue; keep sizes and hit targets stable across hover, press, selection, and focus; keep pointer and keyboard parity.
- Use primary, secondary, and destructive action roles consistently; keep form actions visible while fields scroll, and show validation inline next to the affected field.
- Use the exact same geometry for layout, hit testing, and transition capture. Keep painting, layout, and animation capture bounded to visible content.
- Return focus to the triggering control when a dialog closes.

## taskview interface specification

### Shared UI families

| Family | Shared behaviour and view variations | Rust owner |
| --- | --- | --- |
| Theme and controls | Palette roles, action styles, selection, focus rings, menus, and fields; callers supply labels and actions | [theme.rs](src/ui/theme.rs), [components.rs](src/ui/components.rs) |
| Icons | Unified Style A soft rounded-stroke vector icons with typography-matched stroke weights (`1.2 / 1.4 / 1.8 px`) | [icons.rs](src/ui/components/icons.rs) |
| Task cards | Measurement, painting, completion, and Edit controls; callers choose date/note visibility | [task_card.rs](src/ui/components/task_card.rs) |
| Date & time inputs | Shared segmented input (`DD` / `MMM` / `YYYY`, `HH` : `MM`), hover steppers, calendar picker, and blur normalization (shared with gallery) | [segmented_input.rs](src/ui/components/segmented_input.rs), [date_input.rs](src/ui/components/date_input.rs), [time_input.rs](src/ui/components/time_input.rs) |
| Forms and dialogs | Dialog frame, scrolling body, priority/notes, Repeat panel, and footer geometry | [components.rs](src/ui/components.rs), [editor.rs](src/ui/editor.rs) |
| Notification banner | Footer-free bottom-left banner for notices, errors, and Undo/recovery actions | [notification.rs](src/ui/components/notification.rs) |
| Calendar days and dates | Day-surface styling and Year/Month/Day/transition date markers | [calendar_style.rs](src/ui/calendar_style.rs), [month.rs](src/ui/month.rs), [year.rs](src/ui/year.rs), [ui.rs](src/ui.rs) |
| View navigation | Sliding selection control for Calendar/List/Finance and Year/Month/Day | [components.rs](src/ui/components.rs), [ui.rs](src/ui.rs), [transition.rs](src/ui/transition.rs) |
| Finance view | Unified interactive balance chart, summary strip, Monthly and Weekly Cashflow (P&L) tables, and category-filtered Ledger | [finance.rs](src/ui/finance.rs) |
| Task lists and sidebar | Indexed variable-height rows, section headings, and scroll/flight animations | [list.rs](src/ui/list.rs), [rows.rs](src/ui/rows.rs), [sidebar_motion.rs](src/ui/sidebar_motion.rs) |
| UI motion | Shared easing curves, colour feedback, and short transitions | [motion.rs](src/ui/motion.rs) |

### Visual language and tokens

- **Copy casing**: Title Case for headings, buttons, menus, short labels, and accessible names (e.g. `Days from Today…`, `This and Future Occurrences`); sentence case for instructions, tooltips, validation, and status text, preserving task titles verbatim.
- **Typography & palette**: Regular/SemiBold UI sans-serif pair (`Noto Sans`, bundled fallback) with a custom **Soft Wisteria** pastel palette:
  - Surfaces: `Warm Cream Paper` (`#F5F1EC`) window background; `Crisp Warm White` (`#FCFBF9`) weekday calendar cells, List date panels, and dialogs; `Whisper Lilac-Cream` (`#F9F7F9`) weekend Month cells; `Pastel Lavender Mist` (`#ECE8F4`) right-hand sidebar; `Pastel Periwinkle Pill` (`#E6E9FA`) non-overdue Year task-count badges; `Warm Stone` (`#DFD9D2`) hairline dividers and resting input borders; `Modal Backdrop` (black up to alpha `100`) modal scrim and translucent `Warm Plum-Charcoal` popup/window shadows.
  - Accents: `Warm Plum-Charcoal` / `Soft Mauve-Slate` ink (also used for `$0` summary metrics and past `$0` balance segments); `Dusty Wisteria` (`#6E5BA6`) primary actions, active selections, `Window Too Small` brackets, and today's marker (`Pastel Lilac` `#E8E0FA` for non-today selection; translucent `TEXT_SELECTION` `rgba(110, 91, 166, 64)` for editable text selection highlights); `Soft Cornflower` (`#4867BE`) keyboard-only focus outline (clipped to control radius, hidden on pointer press); `Muted Rose-Berry` (`#A1344D`) destructive actions, overdue warnings, error banners, and negative/expense finance values; `Dusty Sage-Green` (`#2D7A56`, `FINANCE_POSITIVE`, OKLCH `L ≈ 0.50`) positive/income finance values, `Paid`/`Received` status, and above-zero past balance line segments; `Soft Sage Mist` (`#88B7A0`, `FINANCE_POSITIVE_FORECAST`), `Soft Rose-Berry Mist` (`#CE8898`, `FINANCE_NEGATIVE_FORECAST`), and `Soft Mauve Mist` (`#A7A1B5`, `FINANCE_NEUTRAL_FORECAST`) dimmed dashed forecast line segments and scrub indicators; OKLCH-balanced sidebar section headings (`Muted Rose-Berry` Overdue, `Wisteria` `#64529B` Today, `Dusty Teal` `#176E6A` Undated, `Dusty Cornflower` `#415E9C` Later); and the `Window Too Small` red-berry → amber → green OKLCH resize readout gradient.
  - Task cards: unfinished cards use a continuous OKLCH pastel gradient from blossom peach (`P1`) through honey buttercream (`P2`), sage mint (`P3`), soft seafoam (`P4`), and powder sky (`P5`) toward wisteria mist (`P6+`); overdue unfinished cards use a continuous rose-blush OKLCH gradient; hover/pressed intensify along each card's OKLCH hue; completed cards use a neutral `Warm Cream Paper` fill with dimmed struck-through text. Titles stay `Ink` across views; recurring cards show a repeat icon in the footer with no `P{n}` badge.
  - Event cards: non-completable calendar cards use `Crisp Warm White` fill (interpolating toward the Event's color on hover/press) with a `Warm Stone` resting border, the Event's chosen color on the left accent strip and hover/focus border, `Ink` title, and `Soft Mauve-Slate` metadata (`Day k of N` for multi-day spans and repeat icon when recurring), pinned above task cards. Event colors come from a dedicated 6-token palette: `Lavender` (`#7A66B2`, default), `Sky` (`#4E79B2`), `Sage` (`#4C866A`), `Amber` (`#B88030`), `Coral` (`#BF6456`), and `Plum` (`#945680`). Clicking opens the editor directly with no separate Edit pencil. Year view marks dates that have Events with up to 3 small colored dots side-by-side (distinct Event colors in deterministic event order) without changing unfinished task counts.
- **Key layout & radius tokens**:
  - Minimum window: `900 × 500` logical px (resizable down to `256 × 256` with a `Window Too Small` fallback below `900 × 500`); outer gutter `12 px`; sidebar width `300 → 156 px` (insets `16 px`); Month cell padding `6 px`, card horizontal insets `8 px`, and task stack gaps `8 px`.
  - Controls: `38 px` standard height; `28 × 28 px` edit-pencil hitbox (`6 px` from right edge, hidden in Month); List main feed capped at `860 px` centered.
  - Continuous corner radii: `9 px` date markers, `10 px` Month cards, `11 px` form controls, `13 px` other task cards/menus, `16 px` panels/banners, `18 px` dialogs (capped at half shortest side).
  - Year grid: `16 px` card gutters/insets, `37 px` week pitch, two-letter weekday headings below `250 px` card width, reserved badge space.

### Window layout, views, and editor

- **Toolbar & chrome**: switches **Calendar** / **List** / **Finance**; Calendar shows **Year / Month / Day** and **Previous / Today / Next**; Finance shows **Today** and `1W / 1M / 3M / 6M / 12M` timeframe presets (with the single active viewport date range in the Balance Chart header); **Import .ics** action opens a native file picker (drag-and-drop `.ics` files onto the window also opens the import confirmation modal). No permanent footer bar; views extend to the window bottom.
- **Scrollbars**: hidden in Month/Year continuous timelines; visible in Day, List, sidebar, and overflowing modal forms.
- **Floating New Task**: fixed bottom-right in Month and Day (Day panel extends `8 px` beyond it on right/bottom); fixed bottom-right row in List central pane.
- **Month / Day / List**:
  - Month pins one Monday–Sunday row above scrolling months; date number has accessible name `"Open …"` and cell background `"Add task on …"`.
  - Day expands the Month cell into a `16 px`-inset panel with fixed day number and relative date header above scrolling Event and task cards (with notes, optional local time / original `TZID` badge, location, URL, and edit pencils).
  - List shows **Tasks** or **Completed** header with a fixed **Completed** toggle; rounded `Crisp Warm White` date panels with `1 px` `Warm Stone` borders; right-hand `Pastel Lavender Mist` sidebar (hidden when empty).
- **Editor dialog**: `24 px` inset, `16 px` body/footer gap, capped at viewport or `780 px` height (body scrolls above fixed footer). Calendar/List editors show a **Task / Event** toggle at the top; segmented 24-hour `TimeInput` controls (`HH` : `MM`, with smart hour-to-minute auto-advance and clear button) sit on their own row directly under Date (`Due Time` for dated Tasks, `Start Time` and `End Time` side-by-side for Events), and a collapsible **More details** toggle on the **Notes** header row reveals **Timezone** (with live filtered IANA suggestion chips), **Location**, and **URL** (auto-expanded when any are populated). Event mode shows **Start Date**, optional **End Date**, **Start Time** / **End Time**, **Color** (6 circular swatches), **Notes**, **Repeat**, and **More details** (omitting Priority and Finance). Integer fields (`Priority`, relative days, repeat interval, count) share one width and reject non-digits. **Amount** shows an optional `$`-prefixed input beside a fixed-width `38 px` Secondary toggle (`Muted Rose-Berry` `− Expense` / `Dusty Sage-Green` `+ Income`) on its right, revealing **Category** and suggestion chips once an amount is entered (or when creating from Finance). **Repeat** popup opens below/above the control with `Done` / `Turn Off` and a two-column date preview; `Due Date` label changes to `Starts On` when active.
- **Structured input normalization**: fixed-width date and time input segments always use zero-padded canonical display (`DD` `01`–`31`, `MMM` `Jan`–`Dec`, `YYYY` `0001`–`9999`, `HH` `00`–`23`, `MM` `00`–`59`), while calendar day grids, prose dates, and plain integer fields stay unpadded. All structured/formatted inputs (`DateInput`, `TimeInput`, and Finance `Amount`) normalize valid text to their canonical displayed form on unfocus (and on programmatic segment advance) using the same formatter as initialization and stepping, while leaving invalid raw text untouched alongside the error state; unfocusing `TimeInput` with a valid hour and empty minute fills `00`. Free-text fields remain untouched on blur. All text and segmented inputs route through the shared helpers in [components.rs](src/ui/components.rs) and [segmented_input.rs](src/ui/components/segmented_input.rs) (`clippy.toml` disallows raw `egui::TextEdit` elsewhere).
- **Calendar & List transitions**:
  - Calendar/List highlight slides over `140 ms` (settling immediately on manual scroll); screens keep independent scroll state.
  - Month/Year `Today` / `Previous` / `Next` scroll uses `300 ms` ease-out.
  - Stage transitions keep the selected date anchored (`200 ms` adjacent, `300 ms` Year↔Day, single cubic ease-out, clipped to calendar viewport); layouts and offscreen month/Year card geometry prepare before the clock starts. Month/Year keep bounded period windows and cached heights.

### Notification banner and everyday motion

- **Banner**: bottom-left anchored (`Mauve` notice / `Red` error), with message, `×` Dismiss (mauve hover/focus, no hover tooltip), and at most one action. Draggable/throwable with pointer; gentle release returns to slot; deliberate flick or `×` exits and falls away (instant in reduced motion).
- **Queue & timers**: deletion and draft-discard **Undo** (`8 s`, paused on hover, button focus, hold/flight, open editor, or higher-priority banner) take priority over date-move **Undo**, **Recover Draft**, **Retry Calendar**, completion/storage errors, durability warnings, and **Show Task** (`6 s`). Error notifications do not auto-expire.
- **Motion & reduced motion**: read system reduced-motion preference (or `TASKVIEW_REDUCED_MOTION=1`) at launch to snap views, rows, highlights, and banners immediately. Otherwise: `30 ms` hover-in / `240 ms` hover-out, `90 ms` press/text feedback, `140 ms` card/highlight shifts, `180 ms` sidebar section shifts and `Day ↔ Sidebar` card flights, and curved arc flight into **Completed** on List completion.

### Interface verification

Inspect shared families across all affected views (pointer, keyboard, accessible names/states, long text, minimum `900 × 500` size, and Title/sentence case copy), plus both directions of calendar transitions.
