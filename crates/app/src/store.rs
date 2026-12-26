//! What people have chosen, in a file. The settings window writes it, and the
//! running app picks up each change.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

/// All in percent, as the settings window shows them.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Chosen {
    pub pointer: f32,
    pub scroll: f32,
    /// What's left of the pointer's speed with the left trigger all the way in.
    pub precise: f32,
    pub dead_zone: f32,
}

impl Default for Chosen {
    fn default() -> Self {
        Self { pointer: 100.0, scroll: 100.0, precise: 25.0, dead_zone: 15.0 }
    }
}

/// The least, the most, and one press of a button.
pub type Range = (f32, f32, f32);
pub const SPEED: Range = (20.0, 300.0, 10.0);
pub const PRECISE: Range = (5.0, 100.0, 5.0);
pub const DEAD_ZONE: Range = (5.0, 50.0, 1.0);

impl Chosen {
    pub fn settings(self) -> ce_core::Settings {
        let d = ce_core::Settings::default();
        // Whatever the file says, the pointer stays usable.
        let within = |v: f32, r: Range| v.clamp(r.0, r.1) / 100.0;
        ce_core::Settings {
            pointer_speed: d.pointer_speed * within(self.pointer, SPEED),
            scroll_speed: d.scroll_speed * within(self.scroll, SPEED),
            precise: within(self.precise, PRECISE),
            dead_zone: within(self.dead_zone, DEAD_ZONE),
            ..d
        }
    }

    /// The defaults if there's no file yet, or it can't be read.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// All at once, so the app never reads half of it.
    pub fn save(self, path: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        let part = path.with_extension("part");
        std::fs::write(&part, serde_json::to_vec_pretty(&self)?)?;
        std::fs::rename(part, path)
    }
}

pub fn path() -> PathBuf {
    let var = |v| std::env::var_os(v).map(PathBuf::from).unwrap_or_default();
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").join("Library/Application Support")
    } else {
        var("HOME").join(".config")
    };
    dir.join("ControllerEverywhere").join("settings.json")
}

/// Whether this is the first time. Only once: it leaves the defaults behind.
pub fn first_run(path: &Path) -> bool {
    !path.exists() && Chosen::default().save(path).is_ok()
}

/// Says when the file has changed.
pub struct Watch {
    path: PathBuf,
    seen: Option<SystemTime>,
    at: Instant,
}

impl Watch {
    pub fn new(path: PathBuf) -> (Self, Chosen) {
        let seen = changed(&path);
        let chosen = Chosen::load(&path);
        (Self { path, seen, at: Instant::now() }, chosen)
    }

    /// Call often. Looks four times a second.
    pub fn look(&mut self) -> Option<Chosen> {
        if self.at.elapsed() < Duration::from_millis(250) {
            return None;
        }
        self.at = Instant::now();
        let now = changed(&self.path);
        (now != self.seen).then(|| {
            self.seen = now;
            Chosen::load(&self.path)
        })
    }
}

fn changed(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: ce_core::Settings, b: ce_core::Settings) -> bool {
        [(a.pointer_speed, b.pointer_speed), (a.scroll_speed, b.scroll_speed), (a.precise, b.precise), (a.dead_zone, b.dead_zone)].iter().all(|(a, b)| (a - b).abs() < 0.001)
    }

    #[test]
    fn untouched_settings_are_the_engines_own() {
        assert!(close(Chosen::default().settings(), ce_core::Settings::default()));
    }

    #[test]
    fn a_running_app_sees_a_change_and_survives_a_bad_file() {
        let path = std::env::temp_dir().join(format!("ce-store-{}", std::process::id())).join("settings.json");
        assert!(first_run(&path) && !first_run(&path));
        let (mut watch, first) = Watch::new(path.clone());
        assert_eq!(first, Chosen::default());
        let wait = || std::thread::sleep(Duration::from_millis(300));
        let faster = Chosen { pointer: 150.0, ..Default::default() };
        faster.save(&path).unwrap();
        wait();
        assert_eq!(watch.look(), Some(faster));
        wait();
        assert_eq!(watch.look(), None);
        std::fs::write(&path, r#"{"pointer": 0, "dead_zone": 900, "new": 1}"#).unwrap();
        wait();
        let odd = watch.look().unwrap().settings();
        assert!(odd.pointer_speed > 100.0 && odd.dead_zone <= 0.5, "{odd:?}");
        std::fs::write(&path, "oops").unwrap();
        wait();
        assert_eq!(watch.look(), Some(Chosen::default()));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
