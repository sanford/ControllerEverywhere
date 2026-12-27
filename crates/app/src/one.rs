//! One copy at a time. Starting another, a newer one for instance, takes over
//! from the one that's running. Starting the same one again shows its settings.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ce_platform::SingleInstance;

/// Which copy is running, and what another has asked it.
const RUNNING: &str = "running";
const ASK: &str = "ask";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    Quit,
    Settings,
}

/// This copy: where it is, its size and its date, since a newer one is often put
/// in the same place.
fn me() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let file = std::fs::metadata(&exe).ok()?;
    let date = file.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(format!("{}\n{}\n{}", exe.display(), file.len(), date.as_millis()))
}

fn wait() -> Option<SingleInstance> {
    let start = Instant::now();
    loop {
        if let Some(only) = SingleInstance::take() {
            return Some(only);
        }
        if start.elapsed() > Duration::from_secs(3) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// `None` when this copy should end, with the other one still running.
pub fn take(folder: &Path) -> Option<SingleInstance> {
    let only = SingleInstance::take().or_else(|| {
        let running = std::fs::read_to_string(folder.join(RUNNING)).ok();
        let same = running.is_some() && running == me();
        // Those before 0.3 don't listen, and don't say they're running.
        let asked = running.is_some() && std::fs::write(folder.join(ASK), if same { "settings" } else { "quit" }).is_ok();
        if same && asked && heard(folder) {
            return None;
        }
        asked.then(wait).flatten().or_else(|| {
            ce_platform::end_other();
            wait()
        })
    });
    if only.is_some() {
        let _ = std::fs::create_dir_all(folder);
        let _ = std::fs::remove_file(folder.join(ASK));
        if let Some(me) = me() {
            let _ = std::fs::write(folder.join(RUNNING), me);
        }
    }
    only
}

/// Whether the other copy took what it was asked. One that's stuck won't.
fn heard(folder: &Path) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if !folder.join(ASK).exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Asks the running copy, from a window of its own.
pub fn ask(folder: &Path, what: Asked) {
    let _ = std::fs::write(folder.join(ASK), if what == Asked::Quit { "quit" } else { "settings" });
}

fn asked(folder: &Path) -> Option<Asked> {
    let file = folder.join(ASK);
    let asked = match std::fs::read_to_string(&file).ok()?.as_str() {
        "quit" => Asked::Quit,
        "settings" => Asked::Settings,
        // Not all written yet.
        _ => return None,
    };
    std::fs::remove_file(file).ok().map(|()| asked)
}

/// Hears what another copy asks of this one.
pub fn listen(folder: PathBuf, does: impl Fn(Asked) + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(250));
            if let Some(a) = asked(&folder) {
                does(a);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_its_asked_is_heard_once() {
        let folder = std::env::temp_dir().join(format!("ce-one-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(asked(&folder), None);
        for (says, means) in [("quit", Some(Asked::Quit)), ("settings", Some(Asked::Settings)), ("qu", None)] {
            std::fs::write(folder.join(ASK), says).unwrap();
            assert_eq!(asked(&folder), means);
            assert_eq!(asked(&folder), None);
        }
        assert!(me().is_some() && me() == me());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
