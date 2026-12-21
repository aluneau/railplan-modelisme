//! Starting the railplan GUI on a layout file.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn exe_name() -> &'static str {
    if cfg!(windows) { "railplan.exe" } else { "railplan" }
}

/// The GUI executable: `RAILPLAN_GUI`, then next to this server (same target
/// directory or install folder), then on `PATH`.
pub fn find_gui() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RAILPLAN_GUI").map(PathBuf::from)
        && p.is_file()
    {
        return Some(p);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let p = dir.join(exe_name());
        if p.is_file() {
            return Some(p);
        }
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|d| d.join(exe_name()))
        .find(|p| p.is_file())
}

/// Launch the GUI on `file`, detached (it outlives this server). Returns how it was started.
pub fn open_gui(file: &Path) -> Result<String, String> {
    let quiet = |c: &mut Command| {
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    };
    if let Some(gui) = find_gui() {
        let mut c = Command::new(&gui);
        c.arg(file);
        quiet(&mut c);
        let mut child = c.spawn().map_err(|e| format!("could not start {}: {e}", gui.display()))?;
        // reap it when it exits, so it does not linger as a zombie while we run
        std::thread::spawn(move || child.wait());
        return Ok(format!("started {}", gui.display()));
    }
    if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.args(["-a", "railplan"]).arg(file);
        quiet(&mut c);
        let status = c.status().map_err(|e| format!("could not run `open`: {e}"))?;
        if status.success() {
            return Ok("started the railplan application (open -a railplan)".into());
        }
    }
    Err(format!(
        "the railplan GUI was not found (looked next to this server, on PATH{}). \
         Build it with `cargo build -p railplan` or set RAILPLAN_GUI to its path. The layout is saved in {}.",
        if cfg!(target_os = "macos") { " and for a macOS app named railplan" } else { "" },
        file.display()
    ))
}
