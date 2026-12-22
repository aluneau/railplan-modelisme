//! railplan — a friendly model railway track planner.
// no console behind the window on Windows
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod camera;
mod export;
mod fonts;
mod library;
mod pdf;
mod render;
mod scene3d;
mod theme;

/// The window's icon (X11, Windows) and the one in the Dock.
fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon/railplan.png")).unwrap_or_default()
}

fn options(multisampling: u16, depth_buffer: u8) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("railplan")
            // the name of the menu entry on Linux, which gives the icon under Wayland
            .with_app_id("railplan")
            .with_icon(icon())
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

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_can_be_read() {
        let i = super::icon();
        assert_eq!((i.width, i.height, i.rgba.len()), (512, 512, 512 * 512 * 4));
    }
}
