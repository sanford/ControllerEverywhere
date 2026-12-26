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

/// Where the pointer is on its own screen, and the part of that screen there is
/// to draw on, all in GPUI's points.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub screen: u64,
    pub pointer: (f32, f32),
    /// Left, top, right, bottom.
    pub room: (f32, f32, f32, f32),
    pub height: f32,
}

pub use os::{Output, Private, Quiet, SingleInstance, allowed, ask_permission, detach, float, let_front, mouse_down, near_pointer, prepare, release, started, stay_responsive};
