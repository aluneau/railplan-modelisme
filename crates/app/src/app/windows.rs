//! Several windows, each a railplan of its own: what they share, and what each keeps for itself.
//!
//! In the data folder, `settings.json` holds the preferences of all of them. Window `n` keeps
//! `windows/n.lock` locked for as long as it lives, its unsaved work in `windows/n.draft`, and the name of
//! the file it has open in `windows/n.open`.

use super::{Draft, RailApp, Settings, ToastKind};
use serde_json::Value;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

/// More than anybody opens.
const MOST: usize = 50;
/// Says that the program was started by another window: `--window`, or `--window=3` for that one's work.
const FLAG: &str = "--window";

/// The place this window has among those that are open.
pub struct Window {
    dir: PathBuf,
    n: usize,
    /// Locked until the program ends, however it ends.
    _lock: File,
    /// The preferences when they were last read or written.
    base: Value,
    /// Unsaved work as last written.
    draft: Option<String>,
    /// The file last told to the others.
    file: Option<PathBuf>,
    focused: bool,
}

/// Lock a file, if no other window has it.
fn try_lock(path: &Path) -> Option<File> {
    let f = File::options().create(true).truncate(false).write(true).open(path).ok()?;
    match f.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        // a disk without locks: as when there was a single window
        Ok(()) | Err(TryLockError::Error(_)) => Some(f),
    }
}

/// Write a file whole or not at all.
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension(format!("{}.new", std::process::id()));
    std::fs::write(&new, text)?;
    std::fs::rename(&new, path)
}

impl Window {
    /// Take a place, that of window `wanted` if it is free.
    pub fn claim(data: &Path, wanted: Option<usize>) -> Option<Window> {
        let dir = data.join("windows");
        std::fs::create_dir_all(&dir).ok()?;
        let (n, lock) =
            wanted.into_iter().chain(1..=MOST).find_map(|n| Some((n, try_lock(&dir.join(format!("{n}.lock")))?)))?;
        let _ = std::fs::remove_file(dir.join(format!("{n}.open")));
        Some(Window { dir, n, _lock: lock, base: Value::Null, draft: None, file: None, focused: true })
    }

    /// The place for this start of the program. The first window opens those again that were stopped
    /// with unsaved work.
    pub fn start() -> Option<Window> {
        let asked = std::env::args().skip(1).find_map(|a| Some(a.strip_prefix(FLAG)?.to_owned()));
        let wanted =
            asked.as_deref().and_then(|a| a.strip_prefix('=')?.parse().ok()).filter(|n| (1..=MOST).contains(n));
        let w = Window::claim(&catalog::custom::user_dir()?, wanted)?;
        if asked.is_none() && w.n == 1 {
            for n in w.left_behind() {
                let _ = open_window(Some(n));
            }
        }
        Some(w)
    }

    /// For a window that is not the first: the file for its size and place, and where it first shows.
    pub fn apart(&self) -> Option<(PathBuf, f32)> {
        (self.n > 1).then(|| (self.path(self.n, "ron"), 40.0 + 30.0 * self.n as f32))
    }

    fn path(&self, n: usize, what: &str) -> PathBuf {
        self.dir.join(format!("{n}.{what}"))
    }

    fn others(&self) -> impl Iterator<Item = usize> {
        let me = self.n;
        (1..=MOST).filter(move |n| *n != me)
    }

    /// Windows that are gone and left unsaved work.
    fn left_behind(&self) -> Vec<usize> {
        self.others()
            .filter(|&n| self.path(n, "draft").is_file() && try_lock(&self.path(n, "lock")).is_some())
            .collect()
    }

    pub(super) fn read_draft(&mut self) -> Option<Draft> {
        let text = std::fs::read_to_string(self.path(self.n, "draft")).ok()?;
        let d = serde_json::from_str(&text).ok();
        self.draft = Some(text);
        d
    }

    /// Keep unsaved work aside, or forget it when there is none.
    pub(super) fn write_draft(&mut self, draft: Option<&Draft>) {
        let text = draft.and_then(|d| serde_json::to_string(d).ok());
        if text == self.draft {
            return;
        }
        let path = self.path(self.n, "draft");
        let done = match &text {
            Some(t) => write(&path, t),
            None => std::fs::remove_file(&path),
        };
        // otherwise, tried again next time
        if done.is_ok() {
            self.draft = text;
        }
    }

    fn settings_path(&self) -> PathBuf {
        self.dir.with_file_name("settings.json")
    }

    /// The preferences all windows share, if they were ever written.
    pub(super) fn read_settings(&self) -> Option<Settings> {
        serde_json::from_str(&std::fs::read_to_string(self.settings_path()).ok()?).ok()
    }

    /// The preferences this window starts with: what differs from them later was changed here.
    pub(super) fn starts_with(&mut self, s: &Settings) {
        self.base = serde_json::to_value(s).unwrap_or_default();
    }

    /// Write what was changed here, and take what was changed in the other windows. Returns the new
    /// preferences when there is something to take.
    pub(super) fn share(&mut self, s: &Settings) -> Option<Settings> {
        let ours = serde_json::to_value(s).ok()?;
        // one window at a time between the reading and the writing
        let gate = File::options().create(true).truncate(false).write(true).open(self.dir.join("settings.lock"));
        let _gate = gate.ok().filter(|f| f.lock().is_ok());
        let path = self.settings_path();
        let theirs = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let all = merge(&self.base, &ours, theirs.as_ref().unwrap_or(&self.base));
        // a file from another version may hold what this one cannot read
        let new: Settings = serde_json::from_value(all.clone()).ok()?;
        if theirs.as_ref() != Some(&all) {
            write(&path, &serde_json::to_string_pretty(&all).ok()?).ok()?;
        }
        self.base = serde_json::to_value(&new).ok()?;
        (self.base != ours).then_some(new)
    }

    /// Tell the others which file is open here. True when one of them has it too.
    fn tell_file(&mut self, file: Option<&Path>) -> bool {
        if self.file.as_deref() == file {
            return false;
        }
        self.file = file.map(Into::into);
        let mine = self.path(self.n, "open");
        let Some(full) = file.map(|f| f.canonicalize().unwrap_or_else(|_| f.into())) else {
            let _ = std::fs::remove_file(mine);
            return false;
        };
        let name = full.to_string_lossy();
        let _ = write(&mine, &name);
        self.others().any(|n| {
            std::fs::read_to_string(self.path(n, "open")).is_ok_and(|t| t == name)
                && try_lock(&self.path(n, "lock")).is_none()
        })
    }
}

/// What two windows made of the same preferences: each change is kept, and ours where both changed
/// the same thing.
fn merge(base: &Value, ours: &Value, theirs: &Value) -> Value {
    if ours == base {
        return theirs.clone();
    }
    let (Value::Object(o), Value::Object(t)) = (ours, theirs) else { return ours.clone() };
    let mut out = serde_json::Map::new();
    for k in o.keys().chain(t.keys().filter(|k| !o.contains_key(*k))) {
        let was = base.get(k);
        let v = match (o.get(k), t.get(k)) {
            (Some(o), Some(t)) => Some(merge(was.unwrap_or(&Value::Null), o, t)),
            // taken away on one side: gone, unless the other side changed it
            (Some(v), None) | (None, Some(v)) => (was != Some(v)).then(|| v.clone()),
            (None, None) => None,
        };
        if let Some(v) = v {
            out.insert(k.clone(), v);
        }
    }
    Value::Object(out)
}

/// Start another railplan, on the work left by window `n` if given.
fn open_window(n: Option<usize>) -> std::io::Result<()> {
    // an AppImage is started by its file: what it unpacks goes away with the first window
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).map_or_else(std::env::current_exe, Ok)?;
    let flag = n.map_or(FLAG.to_owned(), |n| format!("{FLAG}={n}"));
    let mut child = std::process::Command::new(exe).arg(flag).stdin(std::process::Stdio::null()).spawn()?;
    // so that nothing is left of it in the system once it is closed
    std::thread::spawn(move || child.wait());
    Ok(())
}

impl RailApp {
    pub(super) fn new_window(&mut self) {
        // it starts with the preferences as they are now
        if let Some(w) = &mut self.window {
            w.share(&self.settings);
        }
        if let Err(e) = open_window(None) {
            let text = lang::trf!(
                "Impossible d'ouvrir une fenêtre : {e}",
                "Cannot open a window: {e}",
                "Fenster lässt sich nicht öffnen: {e}"
            );
            self.notify(text, ToastKind::Error);
        }
    }

    /// Once per frame: keep in step with the other windows.
    pub(super) fn window_step(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.window else { return };
        if w.tell_file(self.saving.file.as_deref()) {
            self.notify(
                lang::tr!(
                    "Ce réseau est aussi ouvert dans une autre fenêtre : le dernier enregistrement remplace l'autre",
                    "This layout is also open in another window: the last one saved replaces the other",
                    "Diese Anlage ist auch in einem anderen Fenster geöffnet: Zuletzt Gespeichertes ersetzt das andere"
                ),
                ToastKind::Info,
            );
        }
        let focused = ctx.input(|i| i.focused);
        let Some(w) = &mut self.window else { return };
        if focused != w.focused {
            w.focused = focused;
            self.share_settings(ctx);
        }
    }

    fn share_settings(&mut self, ctx: &egui::Context) {
        let Some(new) = self.window.as_mut().and_then(|w| w.share(&self.settings)) else { return };
        self.settings = new;
        self.pal = crate::theme::palette(self.settings.dark, &self.settings.colors);
        crate::theme::apply(ctx, &self.pal);
        if let Some(l) = self.settings.lang.filter(|l| *l != lang::get()) {
            self.set_lang(l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An empty data folder of its own.
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("railplan-windows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn draft(json: &str) -> Draft {
        Draft { json: json.into(), file: None }
    }

    #[test]
    fn changes_of_two_windows_are_all_kept() {
        let base = json!({"dark": false, "units": "Metric", "prices": {"a": 1.0, "b": 2.0, "c": 3.0}, "stock": [1]});
        let ours = json!({"dark": true, "units": "Metric", "prices": {"a": 1.5, "b": 2.0}, "stock": [1]});
        let theirs =
            json!({"dark": false, "units": "Inches", "prices": {"b": 2.5, "c": 3.0, "d": 4.0}, "stock": [1, 2]});
        let all = json!({"dark": true, "units": "Inches", "prices": {"a": 1.5, "b": 2.5, "d": 4.0}, "stock": [1, 2]});
        assert_eq!(merge(&base, &ours, &theirs), all);
        // the same thing changed on both sides
        assert_eq!(merge(&json!({"x": 1}), &json!({"x": 2}), &json!({"x": 3})), json!({"x": 2}));
        assert_eq!(merge(&base, &base, &theirs), theirs);
    }

    #[test]
    fn each_window_has_its_own_unsaved_work() {
        let d = folder("drafts");
        let mut a = Window::claim(&d, None).unwrap();
        let mut b = Window::claim(&d, None).unwrap();
        assert_eq!((a.n, b.n), (1, 2));
        a.write_draft(Some(&draft("a")));
        b.write_draft(Some(&draft("b")));
        assert!(a.left_behind().is_empty(), "the other one is still open");
        // the second stops without asking: its work is found again
        drop(b);
        assert_eq!(a.left_behind(), [2]);
        let mut b = Window::claim(&d, Some(2)).unwrap();
        assert_eq!((b.n, b.read_draft().unwrap().json.as_str()), (2, "b"));
        b.write_draft(None);
        drop(b);
        assert!(a.left_behind().is_empty());
        assert_eq!(a.read_draft().unwrap().json, "a");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn preferences_changed_in_one_window_reach_the_other() {
        let d = folder("settings");
        let (mut a, mut b) = (Window::claim(&d, None).unwrap(), Window::claim(&d, None).unwrap());
        let (mut sa, mut sb) = (Settings::default(), Settings::default());
        a.starts_with(&sa);
        b.starts_with(&sb);
        sa.dark = true;
        assert!(a.share(&sa).is_none());
        sb.prices.insert("Trix C-Track/62188".into(), 3.5);
        sb = b.share(&sb).expect("the dark theme");
        assert!(sb.dark && sb.prices.len() == 1);
        // the one closed last had not seen the price: it is still there
        sa = a.share(&sa).expect("the price");
        assert!(sa.dark && sa.prices.len() == 1);
        let kept = a.read_settings().unwrap();
        assert!(kept.dark && kept.prices.len() == 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_file_open_twice_is_noticed() {
        let d = folder("twice");
        let (mut a, mut b) = (Window::claim(&d, None).unwrap(), Window::claim(&d, None).unwrap());
        let (x, y) = (d.join("x.json"), d.join("y.json"));
        assert!(!a.tell_file(Some(&x)) && !b.tell_file(Some(&y)));
        assert!(b.tell_file(Some(&x)));
        assert!(!b.tell_file(Some(&x)), "said once");
        assert!(!a.tell_file(None) && !b.tell_file(None) && !b.tell_file(Some(&x)));
        // a window that is gone has nothing open
        drop(b);
        assert!(!a.tell_file(Some(&x)));
        let _ = std::fs::remove_dir_all(d);
    }
}
