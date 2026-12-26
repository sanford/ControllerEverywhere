//! Steps aside while a game is in front, and comes back after.
//!
//! It goes by where the app in front is installed, or on a Mac by what the app
//! says it is. Any other app that fills the screen could be a film, so it stays
//! on there until it's paused by hand once, and remembers that.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use ce_platform::Front;

const LOOK: Duration = Duration::from_millis(250);
/// Games can show and hide a few windows as they start.
const GONE: Duration = Duration::from_secs(1);
/// Steam takes the same two buttons for its own, to leave a game and to go back
/// to one, and doesn't always get there. How long it may take.
const SWITCH: Duration = Duration::from_secs(2);

/// Never games, though some fill the screen, and some say they're games.
const NEVER: [&str; 42] = [
    "controllereverywhere", "dock", "explorer", "finder", "lockapp", "searchhost", "shellexperiencehost", "startmenuexperiencehost", //
    "arc", "brave", "brave browser", "chrome", "chromium", "firefox", "google chrome", "iexplore", "microsoft edge", "msedge", "opera", "safari", "vivaldi", "zen", //
    "iina", "infuse", "jellyfinmediaplayer", "jellyfin media player", "kodi", "mpc-hc64", "mpc-be64", "mpv", "netflix", "plex", "plex htpc", "quicktime player", "tv", "vlc", //
    "epic games launcher", "epicgameslauncher", "games", "gog galaxy", "galaxyclient", "applicationframehost",
];
const STEAM: [&str; 3] = ["steam", "steamwebhelper", "steam helper"];
/// Folders that hold a folder for each game.
const LIBRARIES: [&str; 2] = ["/steamapps/common/", "/xboxgames/"];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Game,
    Never,
    Unknown,
}

/// The same way of writing it on every system.
fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn stem(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let name = path.rsplit('/').next().unwrap_or_default();
    name.rsplit_once('.').map_or(name, |n| n.0).to_string()
}

fn kind(f: &Front, folders: &[String]) -> Kind {
    let (path, name) = (plain(&f.path), stem(&f.path).to_lowercase());
    if STEAM.contains(&name.as_str()) {
        // Filling the screen it's Big Picture, which reads controllers itself.
        return if f.fills { Kind::Game } else { Kind::Never };
    }
    if NEVER.contains(&name.as_str()) {
        return Kind::Never;
    }
    let installed = LIBRARIES.iter().any(|l| path.contains(l)) || folders.iter().any(|d| path.strip_prefix(d.as_str()).is_some_and(|rest| rest.starts_with('/')));
    // A Mac's own idea of a game takes in chess in a window, which needs a pointer.
    if installed || f.game && f.fills { Kind::Game } else { Kind::Unknown }
}

/// What to call it: the game's folder, or else the program.
fn name(path: &Path) -> String {
    let (whole, plain) = (path.to_string_lossy().replace('\\', "/"), plain(path));
    let folder = LIBRARIES.iter().find_map(|l| whole.get(plain.find(l)? + l.len()..)?.split('/').next());
    folder.map_or_else(|| stem(path), |f| f.trim_end_matches(".app").to_string())
}

/// Where Epic put each game. It notes other things there too.
fn epic() -> Vec<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("ProgramData").map(|d| PathBuf::from(d).join("Epic/EpicGamesLauncher/Data/Manifests"))
    } else {
        std::env::var_os("HOME").map(|d| PathBuf::from(d).join("Library/Application Support/Epic/EpicGamesLauncher/Data/Manifests"))
    };
    let files = base.and_then(|b| std::fs::read_dir(b).ok()).into_iter().flatten().flatten();
    files.filter(|f| f.path().extension().is_some_and(|e| e == "item")).filter_map(|f| epic_game(&std::fs::read(f.path()).ok()?)).collect()
}

fn epic_game(manifest: &[u8]) -> Option<PathBuf> {
    let m: serde_json::Value = serde_json::from_slice(manifest).ok()?;
    let game = m["AppCategories"].as_array().is_none_or(|c| c.iter().any(|c| c == "games"));
    m["InstallLocation"].as_str().filter(|d| game && !d.is_empty()).map(PathBuf::from)
}

/// The app in front, and the folders games are in.
type Seen = (Option<Front>, Vec<String>);

/// Finding out can take a while, so not on the thread that moves the pointer.
fn looker() -> (Sender<()>, Receiver<Seen>) {
    let (ask, asked) = channel();
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let (mut was, mut folders) = (PathBuf::new(), Vec::new());
        while asked.recv().is_ok() {
            let front = ce_platform::front();
            // Something may have been installed since the last one.
            if let Some(f) = front.as_ref().filter(|f| f.path != was) {
                was = f.path.clone();
                folders = ce_platform::game_folders().into_iter().chain(epic()).map(|d| plain(&d).trim_end_matches('/').to_string()).filter(|d| !d.is_empty()).collect();
            }
            if tell.send((front, folders.clone())).is_err() {
                return;
            }
        }
    });
    (ask, told)
}

pub struct Games {
    file: PathBuf,
    /// What people have taught it, by path: whether to pause.
    taught: BTreeMap<String, bool>,
    folders: Vec<String>,
    front: Option<Front>,
    /// Whether we're the ones who paused.
    ours: bool,
    /// A game someone turned it back on in, until that game is closed.
    let_be: Option<u32>,
    /// The game it last paused for, the one the two buttons left, and the one
    /// they're to go back to.
    last: Option<u32>,
    out_of: Option<u32>,
    back_to: Option<u32>,
    pressed: Option<Instant>,
    running: fn(u32) -> bool,
    paused: bool,
    left: Option<Instant>,
    asked: Option<Instant>,
    looker: Option<(Sender<()>, Receiver<Seen>)>,
}

impl Games {
    pub fn new(file: PathBuf) -> Self {
        let taught = std::fs::read(&file).ok().and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or_default();
        Self { file, taught, folders: Vec::new(), front: None, ours: false, let_be: None, last: None, out_of: None, back_to: None, pressed: None, running: ce_platform::running, paused: false, left: None, asked: None, looker: None }
    }

    /// Call often. Says when to pause, and when to resume.
    pub fn look(&mut self, paused: bool, on: bool) -> Option<bool> {
        let now = Instant::now();
        if self.asked.is_none_or(|t| now - t >= LOOK) {
            self.asked = Some(now);
            // It ends with us, or with the app.
            let (ask, _) = self.looker.get_or_insert_with(looker);
            let _ = ask.send(());
        }
        let seen = self.looker.as_ref().and_then(|(_, told)| told.try_iter().last());
        if seen.is_none() && paused == self.paused {
            return None;
        }
        let front = seen.and_then(|(front, folders)| {
            self.folders = folders;
            front
        });
        self.turn(front, paused, on, now)
    }

    fn turn(&mut self, front: Option<Front>, paused: bool, on: bool, now: Instant) -> Option<bool> {
        // Between two apps there can be a moment with none.
        if front.is_some() {
            self.front = front;
        }
        if paused != self.paused {
            self.paused = paused;
            self.by_hand(on);
            self.pressed = Some(now);
        }
        let process = self.front.as_ref().map(|f| f.process);
        let switching = self.pressed.is_some_and(|t| now - t < SWITCH);
        // It was to leave the game, not to have the pointer in it.
        if switching && self.let_be.is_some() && self.let_be != process {
            self.out_of = self.let_be.take();
        }
        let game = on && self.front.as_ref().is_some_and(|f| self.wants(f));
        if game {
            self.left = None;
            if !self.paused || self.back_to.is_some() && self.back_to == process {
                self.ours = true;
                (self.last, self.out_of, self.back_to) = (process, None, None);
            }
            if !self.paused {
                self.paused = true;
                return Some(true);
            }
        } else if self.paused && self.back_to.is_some() && !switching {
            // It never got there, and nobody should be left with no pointer.
            self.out_of = self.back_to.take();
            self.paused = false;
            return Some(false);
        } else if self.paused && self.ours && now - *self.left.get_or_insert(now) >= GONE {
            (self.paused, self.ours, self.left) = (false, false, None);
            return Some(false);
        }
        None
    }

    /// What it paused for, if it did so by itself.
    pub fn pausing(&self) -> Option<String> {
        self.front.as_ref().filter(|f| self.paused && self.ours && self.wants(f)).map(|f| name(&f.path))
    }

    fn wants(&self, f: &Front) -> bool {
        let kind = kind(f, &self.folders);
        self.let_be != Some(f.process)
            && kind != Kind::Never
            && match self.taught.get(&plain(&f.path)) {
                // Out of full screen, an emulator's own menus need a pointer.
                Some(pause) => *pause && f.fills,
                None => kind == Kind::Game,
            }
    }

    /// Someone paused or resumed it themselves, which can teach it something.
    fn by_hand(&mut self, on: bool) {
        let was_ours = std::mem::take(&mut self.ours);
        (self.left, self.back_to) = (None, None);
        // The game can be gone from the front by now.
        if self.paused {
            self.back_to = self.let_be.take().or(self.out_of.take()).filter(|p| (self.running)(*p));
        } else if was_ours {
            self.let_be = self.last;
        }
        let Some(f) = self.front.clone().filter(|_| on) else { return };
        let (kind, path) = (kind(&f, &self.folders), plain(&f.path));
        if self.paused {
            if kind == Kind::Unknown && f.fills {
                self.teach(path, Some(true));
            } else if kind == Kind::Game {
                self.teach(path, None);
            }
            self.ours = self.wants(&f);
        } else if self.wants(&f) || self.let_be == Some(f.process) {
            match kind {
                // Something else that came from a game shop.
                Kind::Game if !f.fills => self.teach(path, Some(false)),
                Kind::Game => self.let_be = Some(f.process),
                _ => self.teach(path, None),
            }
        }
    }

    fn teach(&mut self, path: String, pause: Option<bool>) {
        let was = match pause {
            Some(p) => self.taught.insert(path, p),
            None => self.taught.remove(&path),
        };
        if was != pause {
            let saved = serde_json::to_vec_pretty(&self.taught).map_err(std::io::Error::from).and_then(|j| std::fs::write(&self.file, j));
            if let Err(e) = saved {
                eprintln!("couldn't remember that: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(path: &str, fills: bool) -> Option<Front> {
        Some(Front { process: path.len() as u32, path: path.into(), fills, game: false })
    }

    const GAME: &str = r"D:\SteamLibrary\steamapps\common\Geometry Wars\GeometryWars.exe";
    const DESKTOP: &str = r"C:\Windows\explorer.exe";
    const BROWSER: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    const EMULATOR: &str = r"C:\Emulators\Dolphin.exe";

    /// A driver that does as it's told, and a clock.
    struct Try(Games, bool, Instant);
    impl Try {
        fn new(name: &str) -> Self {
            let file = std::env::temp_dir().join(format!("ce-games-{name}-{}.json", std::process::id()));
            let _ = std::fs::remove_file(&file);
            Self(Games { running: |_| true, ..Games::new(file) }, false, Instant::now())
        }
        /// Two seconds with this in front. Whether it's paused after.
        fn with(&mut self, front: Option<Front>) -> bool {
            for _ in 0..8 {
                self.2 += LOOK;
                if let Some(p) = self.0.turn(front.clone(), self.1, true, self.2) {
                    assert_ne!(p, self.1);
                    self.1 = p;
                }
            }
            self.1
        }
        fn press(&mut self) {
            self.1 = !self.1;
        }
    }

    #[test]
    fn what_counts_as_a_game() {
        let folders = ["c:/gog games/old one".to_string()];
        for (path, fills, game) in [
            (GAME, false, true),
            (GAME, true, true),
            (r"C:\XboxGames\Halo\Content\halo.exe", true, true),
            (r"C:\GOG Games\Old One\old.exe", false, true),
            (r"C:\GOG Games\Old One Tools\tool.exe", true, false),
            ("/Users/a/Library/Application Support/Steam/steamapps/common/Hades/Hades.app", false, true),
            (r"C:\Program Files (x86)\Steam\bin\cef\cef.win64\steamwebhelper.exe", true, true),
            (r"C:\Program Files (x86)\Steam\bin\cef\cef.win64\steamwebhelper.exe", false, false),
            (BROWSER, true, false),
            (EMULATOR, true, false),
            ("/Applications/Epic Games Launcher.app", true, false),
            (DESKTOP, true, false),
        ] {
            assert_eq!(kind(&app(path, fills).unwrap(), &folders) == Kind::Game, game, "{path} {fills}");
        }
        let says = |path: &str, fills| kind(&Front { game: true, ..app(path, fills).unwrap() }, &[]) == Kind::Game;
        assert!(says("/Applications/Some Game.app", true) && !says("/System/Applications/Chess.app", false) && !says("/Applications/Epic Games Launcher.app", true));
        assert_eq!((name(Path::new(GAME)), name(Path::new(EMULATOR))), ("Geometry Wars".into(), "Dolphin".into()));
        assert_eq!(name(Path::new("/x/steamapps/common/Hades.app")), "Hades");
        let epic = |s: &str| epic_game(s.as_bytes());
        assert_eq!(epic(r#"{"InstallLocation": "C:\\Epic\\Fort", "AppCategories": ["public", "games"]}"#), Some(r"C:\Epic\Fort".into()));
        assert_eq!(epic(r#"{"InstallLocation": "C:\\Epic\\UE_5", "AppCategories": ["engines"]}"#), None);
    }

    #[test]
    fn it_steps_aside_and_comes_back() {
        let mut t = Try::new("aside");
        assert!(!t.with(app(DESKTOP, true)));
        assert!(t.with(app(GAME, true)));
        assert_eq!(t.0.pausing().as_deref(), Some("Geometry Wars"));
        assert!(t.with(None));
        assert!(!t.with(app(DESKTOP, true)));
        assert!(!t.with(app(BROWSER, true)));
        // Switched away for a moment only: no buzzing back and forth.
        t.with(app(GAME, true));
        t.2 += LOOK;
        assert_eq!(t.0.turn(app(DESKTOP, false), true, true, t.2), None);
        assert!(t.with(app(GAME, true)));
        // Turned off in settings while in a game.
        t.2 += GONE;
        t.0.turn(app(GAME, true), true, false, t.2);
        assert_eq!(t.0.turn(app(GAME, true), true, false, t.2 + GONE), Some(false));
    }

    #[test]
    fn a_pause_by_hand_stays() {
        let mut t = Try::new("hand");
        t.with(app(DESKTOP, false));
        t.press();
        assert!(t.with(app(DESKTOP, true)));
        assert!(t.0.taught.is_empty());
        assert!(t.with(app(GAME, true)));
        assert!(t.with(app(DESKTOP, false)));
        // In a browser too, and it isn't remembered.
        t.press();
        t.with(app(BROWSER, true));
        t.press();
        assert!(t.with(app(BROWSER, true)));
        t.press();
        t.with(app(DESKTOP, false));
        assert!(!t.with(app(BROWSER, true)));
    }

    #[test]
    fn turned_back_on_in_a_game_it_stays_on_until_the_game_closes() {
        let mut t = Try::new("on");
        t.with(app(GAME, true));
        t.press();
        assert!(!t.with(app(GAME, true)));
        t.with(app(DESKTOP, false));
        assert!(!t.with(app(GAME, true)));
        let again = Front { process: 9999, ..app(GAME, true).unwrap() };
        assert!(t.with(Some(again)));
        // Paused again by hand, it's as it was: it comes back after.
        t.press();
        t.with(Some(Front { process: 9999, ..app(GAME, true).unwrap() }));
        t.press();
        assert!(t.with(Some(Front { process: 9999, ..app(GAME, true).unwrap() })));
        assert!(!t.with(app(DESKTOP, false)));
    }

    /// As Steam did it on 26 December 2026, with Geometry Wars.
    #[test]
    fn it_follows_steam_out_of_a_game_and_back() {
        let mut t = Try::new("steam");
        assert!(t.with(app(GAME, true)));
        // Out to the desktop, seen before or after the press.
        t.press();
        assert!(!t.with(app(DESKTOP, true)));
        // Steam doesn't go back this time: there's a pointer again soon.
        t.press();
        t.with(app(DESKTOP, true));
        assert!(!t.with(app(DESKTOP, true)));
        // Now it does.
        t.press();
        t.with(app(DESKTOP, true));
        assert!(t.with(app(GAME, true)));
        assert_eq!(t.0.pausing().as_deref(), Some("Geometry Wars"));
        assert!(!t.with(app(DESKTOP, true)));
        // Out, and back by the taskbar.
        assert!(t.with(app(GAME, true)));
        t.press();
        t.2 += LOOK;
        assert_eq!(t.0.turn(app(GAME, true), t.1, true, t.2), None);
        assert!(!t.with(app(DESKTOP, true)));
        assert!(t.with(app(GAME, true)));
        assert!(!t.with(app(DESKTOP, true)));
        // After that, on the desktop, a pause by hand is just that.
        t.press();
        t.with(app(DESKTOP, true));
        assert!(t.with(app(DESKTOP, true)));
        t.press();
        assert!(!t.with(app(DESKTOP, true)));
        // And so it is once the game has closed.
        assert!(t.with(app(GAME, true)));
        t.press();
        assert!(!t.with(app(DESKTOP, true)));
        t.0.running = |_| false;
        t.press();
        t.with(app(DESKTOP, true));
        assert!(t.with(app(DESKTOP, true)));
    }

    #[test]
    fn it_learns_once_and_forgets_when_told() {
        let mut t = Try::new("learn");
        assert!(!t.with(app(EMULATOR, true)));
        t.press();
        assert!(t.with(app(EMULATOR, true)));
        assert!(!t.with(app(EMULATOR, false)));
        // It's still known after a restart.
        t = Try(Games::new(t.0.file.clone()), false, t.2);
        assert!(t.with(app(EMULATOR, true)));
        t.press();
        assert!(!t.with(app(EMULATOR, true)));
        t.with(app(DESKTOP, false));
        assert!(!t.with(app(EMULATOR, true)));
        // A tool from Steam, in a window.
        let tool = r"C:\Steam\steamapps\common\Painter\painter.exe";
        assert!(t.with(app(tool, false)));
        t.press();
        assert!(!t.with(app(tool, false)));
        t.with(app(DESKTOP, false));
        assert!(!t.with(app(tool, false)));
        let _ = std::fs::remove_file(&t.0.file);
    }
}
