//! railplan — a friendly model railway track planner.

mod app;
mod camera;
mod export;
mod fonts;
mod library;
mod pdf;
mod render;
mod scene3d;
mod theme;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("railplan")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        // for the 3D view
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native("railplan", options, Box::new(|cc| Ok(Box::new(app::RailApp::new(cc)))))
}
