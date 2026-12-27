//! ControllerEverywhere: drive your computer with a game controller.
//!
//!   --dry-run   print what it would do, and send nothing
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]
// The program is ControllerEverywhere, as people see it.
#![allow(non_snake_case)]

mod badge;
mod driver;
mod games;
mod guard;
mod jump;
mod keys;
mod one;
mod settings;
mod setup;
mod steam;
mod store;
mod tray;
mod update;

use std::sync::mpsc::channel;

use driver::{Ask, Status};
use tray::{Chosen, Tray};

/// Windows' installer, Velopack, runs the program with one of these as it
/// installs, updates and removes it, and waits for it to end.
fn installer_step(step: &str) {
    if step == "--veloapp-uninstall" {
        let _ = ce_platform::start_at_login(false);
        if let Some(folder) = store::path().parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

fn main() {
    if let Some(step) = std::env::args().nth(1).filter(|a| a.starts_with("--veloapp-")) {
        return installer_step(&step);
    }
    if std::env::args().nth(1).is_some_and(|a| a == update::VERSION) {
        return println!(env!("CARGO_PKG_VERSION"));
    }
    if std::env::args().nth(1).is_some_and(|a| a == update::UPDATING) {
        return update::run(&store::folder());
    }
    if std::env::args().nth(1).is_some_and(|a| a == ce_platform::MAY_LISTEN) {
        std::process::exit(if ce_platform::may_listen() { ce_platform::LISTENS } else { 0 });
    }
    ce_platform::prepare();
    if std::env::args().any(|a| a == "--guard") {
        return guard::run();
    }
    if std::env::args().any(|a| a == "--keys") {
        return keys::run();
    }
    if std::env::args().any(|a| a == "--settings") {
        return settings::run();
    }
    if std::env::args().any(|a| a == "--setup") {
        return setup::run();
    }
    if std::env::args().any(|a| a == "--steam") {
        return steam::run();
    }
    let dry = std::env::args().any(|a| a == "--dry-run");
    let Some(_only) = one::take(&store::folder()) else { return };
    let app = gpui_platform::application();
    // On a Mac, an app with no Dock icon that isn't brought to the front.
    #[cfg(target_os = "macos")]
    let app = app.with_windowing(gpui::WindowingRequest::Headless);
    app.run(move |cx| {
        ce_platform::stay_responsive();
        let (ask, asks) = channel();
        let (tell, told) = async_channel::unbounded::<Option<Status>>();
        let ended = tell.clone();
        let used = std::sync::Arc::new(driver::Used::default());
        let using = used.clone();
        let hears = ask.clone();
        // The window asks to be told of the next button pressed, or not to be
        // after all. Once it's closed, it isn't asking.
        let said = move |line: Option<&str>| {
            let _ = hears.send(Ask::Listen(line == Some(settings::LISTEN)));
        };
        let opener = std::sync::Arc::new(std::sync::Mutex::new(settings::Opener::new("--settings", said)));
        let window = opener.clone();
        let heard = move |button: ce_core::Button| {
            window.lock().unwrap_or_else(|e| e.into_inner()).tell(button.name());
        };
        std::thread::spawn(move || {
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                driver::run(asks, dry || update::trying_out().is_some(), &using, heard, move |s| {
                    let _ = tell.send_blocking(Some(s));
                })
            }));
            if ran.is_err() {
                // Dead with something held: the guard lets go as we end.
                std::process::exit(101);
            }
            let _ = ended.send_blocking(None);
        });
        let menu = ask.clone();
        let setup = std::sync::Arc::new(std::sync::Mutex::new(settings::Opener::new("--setup", |_| {})));
        let steam = std::sync::Arc::new(std::sync::Mutex::new(settings::Opener::new("--steam", |_| {})));
        // Nobody looks for a new icon by the clock, so show them around.
        let mut shown = false;
        let windows = !dry && update::trying_out().is_none();
        if windows {
            if store::first_run(&store::path()) {
                setup::begin(&store::folder());
            }
            if setup::going(&store::folder()) {
                setup.lock().unwrap_or_else(|e| e.into_inner()).open();
                shown = true;
            }
        }
        let (allow, tells) = (setup.clone(), steam.clone());
        let (quit, opens) = (ask.clone(), opener.clone());
        one::listen(store::folder(), move |asked| match asked {
            one::Asked::Quit => {
                if quit.send(Ask::Quit).is_err() {
                    std::process::exit(0);
                }
            }
            one::Asked::Settings => opens.lock().unwrap_or_else(|e| e.into_inner()).open(),
        });
        if !dry {
            update::well_soon(store::folder());
            let (quit, open) = (ask.clone(), [opener.clone(), setup.clone(), steam.clone()]);
            let free = move || used.long_ago() && open.iter().all(|w| !w.lock().unwrap_or_else(|e| e.into_inner()).is_open());
            update::watch(store::folder(), free, move || {
                if quit.send(Ask::Quit).is_err() {
                    std::process::exit(0);
                }
            });
        }
        let tray = Tray::new(move |c| {
            if matches!(c, Chosen::Setup) {
                return allow.lock().unwrap_or_else(|e| e.into_inner()).open();
            }
            if matches!(c, Chosen::Steam) {
                return tells.lock().unwrap_or_else(|e| e.into_inner()).open();
            }
            if matches!(c, Chosen::Settings) {
                return opener.lock().unwrap_or_else(|e| e.into_inner()).open();
            }
            let quit = matches!(c, Chosen::Quit);
            // The driver ends the app once it has let go of everything. If it's
            // already gone, there's nothing left to let go.
            if menu.send(if quit { Ask::Quit } else { Ask::TogglePause }).is_err() && quit {
                std::process::exit(0);
            }
        });
        let tray = match tray {
            Ok(t) => t,
            Err(e) => {
                eprintln!("no menu bar icon: {e}");
                std::process::exit(1);
            }
        };
        cx.spawn(async move |cx| {
            let _ask = ask;
            let (mut problem, mut told_of_steam) = (false, false);
            while let Ok(said) = told.recv().await {
                match said {
                    Some(s) => {
                        problem = s.problem.is_some();
                        // Without it nothing would happen, and nothing say why.
                        // A Steam controller plugged in later needs one more.
                        if s.needs() && !shown && windows {
                            setup.lock().unwrap_or_else(|e| e.into_inner()).open();
                        }
                        shown = s.needs();
                        // Once each time the app runs, and the menu says it too.
                        if s.steam && !told_of_steam && windows && store::Chosen::load(&store::path()).steam {
                            told_of_steam = true;
                            steam.lock().unwrap_or_else(|e| e.into_inner()).open();
                        }
                        tray.show(&s);
                    }
                    // Kept up, so the reason can be read.
                    None if problem => continue,
                    None => {
                        update::well(&store::folder());
                        break;
                    }
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
