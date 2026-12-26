//! The icon in the menu bar, or the Windows tray, and its menu.

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::driver::Status;

pub struct Tray {
    icon: TrayIcon,
    line: MenuItem,
    pause: MenuItem,
}

pub enum Chosen {
    Pause,
    Quit,
}

/// From scripts/make-icons.py.
macro_rules! drawing {
    ($state:literal) => {
        include_bytes!(concat!("../../../assets/icon/tray-", $state, ".bin"))
    };
}

/// The controller: smiling when driving, with pause bars for eyes when paused,
/// and no smile with none connected.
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
        "Needs Accessibility permission in System Settings".into()
    } else if s.pads.is_empty() {
        "No controller connected".into()
    } else {
        format!("{}: {}", if s.paused { "Paused" } else { "On" }, s.pads.join(", "))
    }
}

impl Tray {
    /// On the main thread, once the app is running.
    pub fn new(chosen: impl Fn(Chosen) + Send + Sync + 'static) -> Result<Self, String> {
        let s = Status { allowed: true, ..Default::default() };
        let (line, pause, quit) = (MenuItem::new(says(&s), false, None), MenuItem::new("Pause", true, None), MenuItem::new("Quit Controller Everywhere", true, None));
        let hint = MenuItem::new("Back + Start pauses and resumes", false, None);
        let menu = Menu::new();
        menu.append_items(&[&line, &PredefinedMenuItem::separator(), &pause, &hint, &PredefinedMenuItem::separator(), &quit]).map_err(|e| e.to_string())?;
        let (pause_id, quit_id) = (pause.id().clone(), quit.id().clone());
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if e.id == pause_id {
                chosen(Chosen::Pause);
            } else if e.id == quit_id {
                chosen(Chosen::Quit);
            }
        }));
        let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon(picture(&s)).with_icon_as_template(true).with_tooltip("Controller Everywhere").build().map_err(|e| e.to_string())?;
        Ok(Self { icon, line, pause })
    }

    pub fn show(&self, s: &Status) {
        let says = says(s);
        self.line.set_text(&says);
        self.pause.set_text(if s.paused { "Resume" } else { "Pause" });
        // Windows cuts a longer one off at 127.
        let tip: String = format!("Controller Everywhere\n{says}").chars().take(120).collect();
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
