//! Draws the petals to docs/images/petals-*.png, to look at without opening
//! them. Mac only: cargo run --example petals-picture

#![allow(dead_code)]

#[path = "../src/petals.rs"]
mod petals;

#[cfg(target_os = "macos")]
fn main() {
    use ce_core::Typing;
    use gpui_kit::{AppContext, HeadlessAppContext, platform, px, size};

    let up_right = Typing { stick: (0.66, -0.66), petal: Some(1), ..Default::default() };
    for (name, typing) in [
        ("rest", Typing::default()),
        ("letters", up_right),
        ("symbols", Typing { symbols: true, stick: (-1.0, 0.0), petal: Some(6), ..up_right }),
        ("capitals", Typing { capitals: true, locked: true, ..up_right }),
    ] {
        let text = platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(text, std::sync::Arc::new(()), platform::current_headless_renderer);
        let window = cx
            .open_window(size(px(petals::WIDTH), px(petals::HEIGHT)), |_, cx| {
                cx.new(|_| {
                    let mut wheel = petals::Wheel::new(typing, 1.0);
                    if let Some(p) = typing.petal {
                        wheel.lift[p] = 1.0;
                    }
                    wheel
                })
            })
            .expect("a window");
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).expect("drawn");
        cx.run_until_parked();
        cx.capture_screenshot(window.into()).expect("a picture").save(format!("docs/images/petals-{name}.png")).expect("saved");
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
