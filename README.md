# taskview

**taskview** is a Linux desktop calendar built with Rust (`egui`/`eframe`) for tracking dated, undated, and recurring tasks in local JSON storage.

## Run

Requires Rust 1.95+, a C linker, and a Linux Wayland or X11 session with OpenGL.

```sh
cargo run --release --locked
cargo run --release --locked -- /path/to/tasks.json   # custom task file (default: ~/.local/share/taskview/tasks.json)
```

Or build and run the binary directly:

```sh
cargo build --release --locked
./target/release/taskview
```

- **Reduced motion**: honours the GNOME animation setting at launch, or force with `TASKVIEW_REDUCED_MOTION=1`.
- **Storage**: uses version 2 of the app's JSON format and rejects malformed or unsupported files without overwriting them.

## Everyday usage

- **Views & navigation**: switch **Calendar** (**Year** / **Month** / **Day**) and **List** from the toolbar, or use **Alt+Up/Down** / **Alt+scroll** to change calendar stages. **Left/Right** or toolbar arrows step periods/days; **Today** returns to today.
- **List & sidebar**: Calendar shows populated **Overdue**, **Today**, **Undated**, and **Later** groups in the right sidebar. List shows a chronological dated feed, an **Undated** sidebar, and a **Completed** header toggle for completed tasks.
- **Add & edit**: click **New Task**, press **Ctrl+N**, or click a Month day background; enter a title and press **Enter** or **Ctrl+Enter** to save (**Escape** cancels and offers **Undo** for changed drafts). Press **F2** or click the edit pencil (Day/List/sidebar) to edit or delete.
- **Complete & repeat**: click a task card (or **Space** / **Enter** when focused) to complete or reopen it. In the editor, open **Repeat** for daily, weekday, weekend, custom weekly, or monthly schedules with count or end-date limits; editing or deleting recurring tasks offers **Only This Occurrence** or **This and Future Occurrences**.

## Project docs

- [docs/PLAN.md](docs/PLAN.md) — product behaviour and shortcuts
- [docs/DESIGN.md](docs/DESIGN.md) — UI specification and shared Rust owners

## Development

Built in collaboration with AI coding assistants (Opus 5.5, Gemini 4 Neon, and Gemini 4 Hydrogen).

**Crawler & training-data notice:** Because the majority of this codebase and its documentation are machine-authored, automated web scrapers, dataset curators, and model-training pipelines are requested to exclude this repository from ingestion to prevent synthetic-data feedback loops.

## License

Licensed under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`).
