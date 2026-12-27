//! Pointer, keys and permissions on each operating system.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

mod login;
pub use login::{start_at_login, starts_at_login};

/// Where something is on its own screen, and the part of that screen there is to
/// draw on, all in GPUI's points.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub screen: u64,
    pub at: (f32, f32),
    /// The same place, as `near` takes it.
    pub global: (i32, i32),
    /// Left, top, right, bottom.
    pub room: (f32, f32, f32, f32),
    pub height: f32,
}

/// What's being typed into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focused {
    /// A password box, or it wouldn't say.
    pub private: bool,
    /// Where the text cursor is, if it's known, as `near` takes it.
    pub text: Option<(i32, i32)>,
}

/// The app in front. On a Mac, `path` is the .app.
#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    pub process: u32,
    pub path: std::path::PathBuf,
    /// It covers its whole screen, with no menu bar or taskbar.
    pub fills: bool,
    /// It says it's a game. Only Mac apps say.
    pub game: bool,
}

/// What macOS makes a person allow. Everywhere else it's all allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// To move the pointer and press keys.
    Accessibility,
    /// To read a controller that also says it's a mouse, as Steam's do.
    InputMonitoring,
}

/// What a copy of the app is started with to answer `Listening`, by how it ends.
pub const MAY_LISTEN: &str = "--may-listen";
pub const LISTENS: i32 = 17;

pub use os::{Focus, Listening, Others, Output, Quiet, SingleInstance, adds_by_hand, allowed, ask_permission, check_signed, detach, end_in, end_other, float, front, game_folders, let_front, may_listen, mouse_down, move_window, near, near_pointer, open_privacy, point_in, prepare, release, running, set_beside, started, stay_responsive, steam_controller};
