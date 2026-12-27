//! Draws setup's pages to target/setup-*.png, to look at without opening it.
//! Mac only: cargo run --example setup-picture

#![allow(dead_code)]

#[path = "../src/jump.rs"]
mod jump;
#[path = "../src/badge.rs"]
mod badge;
#[path = "../src/one.rs"]
mod one;
#[path = "../src/settings.rs"]
mod settings;
#[path = "../src/setup.rs"]
mod setup;
#[path = "../src/store.rs"]
mod store;

#[cfg(target_os = "macos")]
fn main() {
    use gpui_kit::component::{Theme, ThemeMode};
    use gpui_kit::{AppContext, HeadlessAppContext, base::Root, platform, px, size};
    use setup::Page::*;

    let pages = [
        ("welcome", Welcome, [false, false], false, None),
        ("permissions", Permissions, [false, false], false, None),
        ("permissions-steam", Permissions, [false, false], true, None),
        ("accessibility", Permissions, [false, false], true, Some(0)),
        ("monitoring", Permissions, [true, false], true, Some(1)),
        ("partly", Permissions, [true, false], true, None),
        ("allowed", Permissions, [true, true], true, None),
        ("ready", Ready, [true, true], true, None),
    ];
    for (look, mode) in [("light", ThemeMode::Light), ("dark", ThemeMode::Dark)] {
        for (name, page, on, steam, guide) in pages {
            let (w, h) = if guide.is_some() { setup::SMALL } else { setup::SIZE };
            let text = platform::current_platform(true).text_system();
            let mut cx = HeadlessAppContext::with_platform(text, std::sync::Arc::new(gpui_kit::assets::Assets), platform::current_headless_renderer);
            cx.update(|cx| {
                gpui_kit::init(cx);
            });
            let window = cx
                .open_window(size(px(w), px(h)), |window, cx| {
                    let view = cx.new(|cx| {
                        let mut s = setup::Setup::new("nowhere".into(), window, cx);
                        s.pose(page, on, steam, guide);
                        s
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
            cx.capture_screenshot(window.into()).expect("a picture").save(format!("target/setup-{name}-{look}.png")).expect("saved");
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
