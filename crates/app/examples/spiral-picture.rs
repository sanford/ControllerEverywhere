//! Draws the spiral to docs/images/spiral-*.png, to look at without opening
//! it. Mac only: cargo run --example spiral-picture

#![allow(dead_code)]

#[path = "../src/spiral.rs"]
mod spiral;

#[cfg(target_os = "macos")]
fn main() {
    use ce_core::Typing;
    use gpui_kit::{AppContext, HeadlessAppContext, platform, px, size};

    for (name, typing) in [
        ("letters", Typing { place: 5, ..Default::default() }),
        ("numbers", Typing { place: 36, ..Default::default() }),
        ("capitals", Typing { place: 22, capitals: true, locked: true, ..Default::default() }),
    ] {
        let text = platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(text, std::sync::Arc::new(()), platform::current_headless_renderer);
        let window = cx.open_window(size(px(spiral::WIDTH), px(spiral::HEIGHT)), |_, cx| cx.new(|_| spiral::Wheel::new(typing, 1.0))).expect("a window");
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).expect("drawn");
        cx.run_until_parked();
        cx.capture_screenshot(window.into()).expect("a picture").save(format!("docs/images/spiral-{name}.png")).expect("saved");
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
