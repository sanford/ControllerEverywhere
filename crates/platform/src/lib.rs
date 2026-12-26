//! Pointer, keys and permissions on each operating system.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

pub use os::{Output, Quiet, SingleInstance, allowed, ask_permission, detach, light_taskbar, prepare, release, started, stay_responsive};
