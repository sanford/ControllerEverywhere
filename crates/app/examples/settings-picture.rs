//! Draws the settings window to docs/images/settings-{light,dark}.png, to look at
//! without opening it. Mac only: cargo run --example settings-picture

#![allow(dead_code)]

#[path = "../src/settings.rs"]
mod settings;
#[path = "../src/store.rs"]
mod store;

#[cfg(target_os = "macos")]
fn main() {
    use gpui_kit::component::{Theme, ThemeMode};
    use gpui_kit::{AppContext, HeadlessAppContext, base::Root, platform, px, size};

    // One button being changed is only to look at.
    let one = Some(settings::Changing::One(ce_core::Button::North));
    for (name, mode, changing, hands) in [("docs/images/settings-light", ThemeMode::Light, None, "both"), ("docs/images/settings-dark", ThemeMode::Dark, None, "both"), ("target/settings-left", ThemeMode::Light, None, "left"), ("target/settings-right", ThemeMode::Dark, None, "right"), ("target/settings-one", ThemeMode::Light, one, "both")] {
        let text = platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(text, std::sync::Arc::new(gpui_kit::assets::Assets), platform::current_headless_renderer);
        cx.update(|cx| {
            gpui_kit::init(cx);
        });
        let window = cx
            .open_window(size(px(920.0), px(settings::HEIGHT)), |window, cx| {
                let view = cx.new(|cx| {
                    let mut settings = settings::SettingsWindow::new("nowhere.json".into(), window, cx);
                    settings.at_login = Some(true);
                    settings.changing = changing;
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
