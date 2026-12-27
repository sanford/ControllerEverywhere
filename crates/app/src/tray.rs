//! The icon in the menu bar, or the Windows tray, and its menu.

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use ce_core::Hands;

use crate::driver::Status;

pub struct Tray {
    icon: TrayIcon,
    line: MenuItem,
    pause: MenuItem,
    hint: MenuItem,
}

/// What the menu's first line is about, when it can be chosen.
static LINE_IS_STEAM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub enum Chosen {
    Pause,
    /// What's still to allow.
    Setup,
    /// How to have Steam leave the controller to us.
    Steam,
    Settings,
    Quit,
}

/// From scripts/make-icons.py.
macro_rules! drawing {
    ($state:literal) => {
        include_bytes!(concat!("../../../assets/icon/tray-", $state, ".bin"))
    };
}

/// The controller: smiling when driving, with pause bars for eyes when paused,
/// and grey, or an outline on a Mac, with none connected.
fn picture(s: &Status) -> Icon {
    let off = s.pads.is_empty() || !s.allowed;
    let (side, rgba) = if cfg!(target_os = "macos") {
        // How solid each dot is. The menu bar picks the colour.
        let solid = if off { drawing!("mac-none") } else if s.paused { drawing!("mac-paused") } else { drawing!("mac-on") };
        (44, solid.iter().flat_map(|a| [0, 0, 0, *a]).collect())
    } else {
        (32, if off { drawing!("win-none") } else if s.paused { drawing!("win-paused") } else { drawing!("win-on") }.to_vec())
    };
    Icon::from_rgba(rgba, side, side).expect("four bytes for each dot")
}

fn says(s: &Status) -> String {
    if let Some(p) = &s.problem {
        p.clone()
    } else if !s.allowed {
        "Allow Accessibility to start…".into()
    } else if s.deaf && s.pads.is_empty() {
        "Allow Input Monitoring for your Steam controller…".into()
    } else if s.pads.is_empty() {
        "No controller connected".into()
    } else if let Some(game) = s.game.as_ref().filter(|_| s.paused) {
        format!("Paused for {game}")
    } else if s.steam && !s.paused {
        "Steam is using your controller too…".into()
    } else {
        format!("{}: {}", if s.paused { "Paused" } else { "Controller" }, s.pads.join(", "))
    }
}

fn hint(hands: Hands) -> &'static str {
    match hands {
        Hands::Both => "View + Menu pauses and resumes",
        Hands::Left => "Hold View to pause and resume",
        Hands::Right => "Hold Menu to pause and resume",
    }
}

impl Tray {
    /// On the main thread, once the app is running.
    pub fn new(chosen: impl Fn(Chosen) + Clone + Send + Sync + 'static) -> Result<Self, String> {
        let s = Status { allowed: true, ..Default::default() };
        let (line, pause, quit) = (MenuItem::new(says(&s), false, None), MenuItem::new("Pause", true, None), MenuItem::new("Quit ControllerEverywhere", true, None));
        let settings = MenuItem::new("Settings…", true, None);
        let how = MenuItem::new(hint(s.hands), false, None);
        let version = MenuItem::new(concat!("Version ", env!("CARGO_PKG_VERSION")), false, None);
        let menu = Menu::new();
        menu.append_items(&[&line, &PredefinedMenuItem::separator(), &pause, &how, &PredefinedMenuItem::separator(), &settings, &PredefinedMenuItem::separator(), &version, &quit]).map_err(|e| e.to_string())?;
        let (line_id, pause_id, settings_id, quit_id) = (line.id().clone(), pause.id().clone(), settings.id().clone(), quit.id().clone());
        // On Windows a click opens settings and a right-click the menu. On a
        // Mac either opens the menu, as menu bar icons do.
        let menu_on_click = cfg!(target_os = "macos");
        let clicked = chosen.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if !menu_on_click && matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                clicked(Chosen::Settings);
            }
        }));
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if e.id == pause_id {
                chosen(Chosen::Pause);
            } else if e.id == line_id {
                chosen(if LINE_IS_STEAM.load(std::sync::atomic::Ordering::Relaxed) { Chosen::Steam } else { Chosen::Setup });
            } else if e.id == settings_id {
                chosen(Chosen::Settings);
            } else if e.id == quit_id {
                chosen(Chosen::Quit);
            }
        }));
        let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(menu_on_click).with_icon(picture(&s)).with_icon_as_template(true).with_tooltip("ControllerEverywhere").build().map_err(|e| e.to_string())?;
        Ok(Self { icon, line, pause, hint: how })
    }

    pub fn show(&self, s: &Status) {
        let says = says(s);
        self.line.set_text(&says);
        let steam = s.steam && !s.paused && !s.needs();
        LINE_IS_STEAM.store(steam, std::sync::atomic::Ordering::Relaxed);
        self.line.set_enabled(s.needs() || steam);
        self.pause.set_text(if s.paused { "Resume" } else { "Pause" });
        self.hint.set_text(hint(s.hands));
        // Windows cuts a longer one off at 127.
        let tip: String = format!("ControllerEverywhere\n{says}").chars().take(120).collect();
        let _ = self.icon.set_tooltip(Some(tip));
        // The one for templates does nothing at all on Windows.
        #[cfg(target_os = "macos")]
        let set = self.icon.set_icon_with_as_template(Some(picture(s)), true);
        #[cfg(not(target_os = "macos"))]
        let set = self.icon.set_icon(Some(picture(s)));
        if let Err(e) = set {
            eprintln!("the tray icon didn't change: {e}");
        }
    }
}
