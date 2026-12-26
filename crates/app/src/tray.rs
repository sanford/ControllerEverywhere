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

const SIDE: u32 = 44;

/// A controller: solid when driving, an outline with none connected, and
/// with two bars across it when paused.
fn picture(s: &Status) -> Icon {
    let on = !s.pads.is_empty() && s.allowed;
    let capsule = |x: f32, y: f32, ax: f32, bx: f32, cy: f32, r: f32| {
        let t = x.clamp(ax, bx);
        (x - t).hypot(y - cy) - r
    };
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for py in 0..SIDE {
        for px in 0..SIDE {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let body = capsule(x, y, 13.0, 31.0, 20.0, 10.0);
            let grips = ((x - 9.5).hypot(y - 29.0) - 6.0).min((x - 34.5).hypot(y - 29.0) - 6.0);
            let shape = body.min(grips);
            let holes = if s.paused {
                ((x - 18.0).abs() - 2.0).max((y - 20.0).abs() - 6.0).min(((x - 26.0).abs() - 2.0).max((y - 20.0).abs() - 6.0))
            } else {
                let cross = ((x - 13.0).abs() - 1.6).max((y - 20.0).abs() - 5.0).min(((x - 13.0).abs() - 5.0).max((y - 20.0).abs() - 1.6));
                cross.min((x - 28.5).hypot(y - 22.0) - 2.2).min((x - 33.0).hypot(y - 17.5) - 2.2)
            };
            let d = if on { shape.max(-holes) } else { shape.abs() - 1.4 };
            let a = (0.5 - d).clamp(0.0, 1.0);
            // macOS colours it to suit the menu bar. Windows shows it as it is.
            let c = if cfg!(target_os = "macos") || s.light_taskbar { 25 } else { 255 };
            rgba.extend([c, c, c, (a * 255.0) as u8]);
        }
    }
    Icon::from_rgba(rgba, SIDE, SIDE).expect("four bytes for each pixel")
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
        let s = Status { allowed: true, light_taskbar: ce_platform::light_taskbar(), ..Default::default() };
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
        let _ = self.icon.set_icon_with_as_template(Some(picture(s)), cfg!(target_os = "macos"));
    }
}
