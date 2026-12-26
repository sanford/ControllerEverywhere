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

pub use os::{Output, Quiet, SingleInstance, allowed, ask_permission, detach, let_front, prepare, release, started, stay_responsive};
