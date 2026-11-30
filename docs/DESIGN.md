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
8. **OKLCH palettes and gradients.** Maintain consistent perceived lightness across hues and contrast levels, and interpolate gradients in OKLCH space to preserve saturation and avoid muddy midpoints. *(Current Soft Wisteria tokens and HSL/sRGB gradients in `theme.rs` remain unchanged until previewed and approved on a dedicated branch.)*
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
| Task cards | Measurement, painting, completion, and Edit controls; callers choose date/note visibility | [task_card.rs](src/ui/components/task_card.rs) |
| Date inputs | Segmented date field, calendar picker, and validation (shared with gallery) | [date_input.rs](src/ui/components/date_input.rs) |
| Forms and dialogs | Dialog frame, scrolling body, priority/notes, Repeat panel, and footer geometry | [components.rs](src/ui/components.rs), [editor.rs](src/ui/editor.rs) |
| Notification banner | Footer-free bottom-left banner for notices, errors, and Undo/recovery actions | [notification.rs](src/ui/components/notification.rs) |
| Calendar days and dates | Day-surface styling and Year/Month/Day/transition date markers | [calendar_style.rs](src/ui/calendar_style.rs), [month.rs](src/ui/month.rs), [year.rs](src/ui/year.rs), [ui.rs](src/ui.rs) |
| View navigation | Sliding selection control for Calendar/List and Year/Month/Day | [components.rs](src/ui/components.rs), [ui.rs](src/ui.rs), [transition.rs](src/ui/transition.rs) |
| Task lists and sidebar | Indexed variable-height rows, section headings, and scroll/flight animations | [list.rs](src/ui/list.rs), [rows.rs](src/ui/rows.rs), [sidebar_motion.rs](src/ui/sidebar_motion.rs) |
| UI motion | Shared easing curves, colour feedback, and short transitions | [motion.rs](src/ui/motion.rs) |

### Visual language and tokens

- **Copy casing**: Title Case for headings, buttons, menus, short labels, and accessible names (e.g. `Days from Today…`, `This and Future Occurrences`); sentence case for instructions, tooltips, validation, and status text, preserving task titles verbatim.
- **Typography & palette**: Regular/SemiBold UI sans-serif pair (`Noto Sans`, bundled fallback) with a custom **Soft Wisteria** pastel palette:
  - Surfaces: `Warm Cream Paper` (`#F5F1EC`) window background; `Crisp Warm White` (`#FCFBF9`) weekday calendar cells, List date panels, and dialogs; `Whisper Lilac-Cream` (`#F9F7F9`) weekend Month cells; `Pastel Lavender Mist` (`#ECE8F4`) right-hand sidebar; `Pastel Periwinkle Pill` (`#E6E9FA`) non-overdue Year task-count badges; `Warm Stone` (`#DFD9D2`) hairline dividers and resting input borders; `Modal Backdrop` (black up to alpha `100`) modal scrim and translucent `Warm Plum-Charcoal` popup/window shadows.
  - Accents: `Warm Plum-Charcoal` / `Soft Mauve-Slate` ink; `Dusty Wisteria` (`#6E5BA6`) primary actions, active selections, `Window Too Small` brackets, and today's marker (`Pastel Lilac` `#E8E0FA` for non-today selection); `Soft Cornflower` keyboard-only focus outline (clipped to control radius, hidden on pointer press); `Muted Rose-Berry` destructive actions, overdue warnings, and error banners; softly colored sidebar section headings (`Muted Rose-Berry` Overdue, `Wisteria` Today, `Dusty Teal` Undated, `Dusty Cornflower` Later); and the `Window Too Small` red-berry → amber → green resize readout gradient.
  - Task cards: unfinished cards use a continuous HSL pastel gradient from blossom peach (`P1`) through honey buttercream (`P2`), sage mint (`P3`), soft seafoam (`P4`), and powder sky (`P5`) toward wisteria mist (`P6+`); overdue unfinished cards use a continuous rose-blush gradient; hover/pressed intensify along each card's hue; completed cards use a neutral `Warm Cream Paper` fill with dimmed struck-through text. Titles stay `Ink` across views; recurring cards show a repeat icon in the footer with no `P{n}` badge.
- **Key layout & radius tokens**:
  - Minimum window: `900 × 500` logical px (resizable down to `256 × 256` with a `Window Too Small` fallback below `900 × 500`); outer gutter `12 px`; sidebar width `300 → 156 px` (insets `16 px`); Month cell padding `6 px`, card horizontal insets `8 px`, and task stack gaps `8 px`.
  - Controls: `38 px` standard height; `28 × 28 px` edit-pencil hitbox (`6 px` from right edge, hidden in Month); List main feed capped at `860 px` centered.
  - Continuous corner radii: `9 px` date markers, `10 px` Month cards, `11 px` form controls, `13 px` other task cards/menus, `16 px` panels/banners, `18 px` dialogs (capped at half shortest side).
  - Year grid: `16 px` card gutters/insets, `37 px` week pitch, two-letter weekday headings below `250 px` card width, reserved badge space.

### Window layout, views, and editor

- **Toolbar & chrome**: switches **Calendar** / **List**; Calendar shows **Year / Month / Day** and **Previous / Today / Next**. No permanent footer bar; views extend to the window bottom.
- **Scrollbars**: hidden in Month/Year continuous timelines; visible in Day, List, sidebar, and overflowing modal forms.
- **Floating New Task**: fixed bottom-right in Month and Day (Day panel extends `8 px` beyond it on right/bottom); fixed bottom-right row in List central pane.
- **Month / Day / List**:
  - Month pins one Monday–Sunday row above scrolling months; date number has accessible name `"Open …"` and cell background `"Add task on …"`.
  - Day expands the Month cell into a `16 px`-inset panel with fixed day number and relative date header above scrolling task cards (with notes and edit pencils).
  - List shows **Tasks** or **Completed** header with a fixed **Completed** toggle; rounded `Crisp Warm White` date panels with `1 px` `Warm Stone` borders; right-hand `Pastel Lavender Mist` sidebar (hidden when empty).
- **Editor dialog**: `24 px` inset, `16 px` body/footer gap, capped at viewport or `680 px` height (body scrolls above fixed footer). Integer fields (`Priority`, relative days, repeat interval, count) share one width and reject non-digits. **Repeat** popup opens below/above the control with `Done` / `Turn Off` and a two-column date preview; `Due Date` label changes to `Starts On` when active.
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
