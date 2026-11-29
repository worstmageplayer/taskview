use std::path::PathBuf;
use taskview::ui::CalendarApp;

fn default_tasks_path() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("taskview").join("tasks.json");
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join(".local/share/taskview/tasks.json");
    }
    PathBuf::from("data/tasks-rust.json")
}

fn main() -> eframe::Result {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(default_tasks_path);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Taskview")
            .with_inner_size([1380.0, 900.0])
            .with_min_inner_size(taskview::ui::MIN_RESIZE_SIZE),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "taskview",
        options,
        Box::new(move |cc| Ok(Box::new(CalendarApp::new(cc, path)))),
    )
}
