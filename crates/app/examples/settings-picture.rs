//! Draws the settings window to docs/images/settings-{light,dark}.png, to look at
//! without opening it. Mac only: cargo run --example settings-picture

#![allow(dead_code)]

#[path = "../src/jump.rs"]
mod jump;
#[path = "../src/badge.rs"]
mod badge;
#[path = "../src/settings.rs"]
mod settings;
#[path = "../src/store.rs"]
mod store;

#[cfg(target_os = "macos")]
fn main() {
    use gpui_kit::component::{Theme, ThemeMode};
    use gpui_kit::{AppContext, HeadlessAppContext, base::Root, platform, px, size};

    use settings::{Changing, Tab::*};
    let one = Some(Changing::One(ce_core::Button::North));
    let all = [
        // The first two are for the README. The rest are only to look at.
        ("docs/images/settings-light", ThemeMode::Light, Buttons, None, "both"),
        ("docs/images/settings-dark", ThemeMode::Dark, Buttons, None, "both"),
        ("target/settings-general", ThemeMode::Light, General, None, "both"),
        ("target/settings-pointer", ThemeMode::Light, Pointer, None, "both"),
        ("target/settings-left", ThemeMode::Light, Buttons, None, "left"),
        ("target/settings-right", ThemeMode::Dark, Buttons, None, "right"),
        ("target/settings-press", ThemeMode::Light, Buttons, Some(Changing::Pressing), "both"),
        ("target/settings-one", ThemeMode::Light, Buttons, one, "both"),
        ("target/settings-typing", ThemeMode::Light, Typing, None, "both"),
    ];
    for (name, mode, tab, changing, hands) in all {
        let text = platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(text, std::sync::Arc::new(gpui_kit::assets::Assets), platform::current_headless_renderer);
        cx.update(|cx| {
            gpui_kit::init(cx);
        });
        let window = cx
            .open_window(size(px(settings::SIZE.0), px(settings::SIZE.1)), |window, cx| {
                let view = cx.new(|cx| {
                    let mut settings = settings::SettingsWindow::new("nowhere.json".into(), window, cx);
                    settings.at_login = Some(true);
                    settings.changing = changing;
                    settings.tab = tab;
                    settings.chosen.hands = hands.into();
                    settings
                });
                cx.new(|cx| Root::new(view, window, cx))
            })
            .expect("a window");
        cx.run_until_parked();
        cx.update(|cx| {
            Theme::change(mode, None, cx);
            settings::coral(cx);
        });
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).expect("drawn");
        cx.run_until_parked();
        cx.capture_screenshot(window.into()).expect("a picture").save(format!("{name}.png")).expect("saved");
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
