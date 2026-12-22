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

fn options(multisampling: u16, depth_buffer: u8) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("railplan")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        // for the 3D view
        depth_buffer,
        multisampling,
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    // smooth edges where the graphics driver can, without them otherwise (virtual machines, old computers)
    let mut result = Ok(());
    for (samples, depth) in [(4, 24), (0, 24), (0, 0)] {
        result =
            eframe::run_native("railplan", options(samples, depth), Box::new(|cc| Ok(Box::new(app::RailApp::new(cc)))));
        match &result {
            Err(eframe::Error::NoGlutinConfigs(..)) => eprintln!("railplan: trying a simpler graphics mode"),
            _ => break,
        }
    }
    result
}
