//! Draws the keyboard to docs/images/keys-*.png, to look at without opening
//! it. Mac only: cargo run --example keys-picture

#![allow(dead_code)]

#[path = "../src/keys.rs"]
mod keys;

#[cfg(target_os = "macos")]
fn main() {
    use ce_core::Typing;
    use gpui_kit::{AppContext, HeadlessAppContext, platform, px, size};

    let words = |w: &str| w.split(' ').map(String::from).collect::<Vec<_>>();
    for (name, typing) in [
        ("letters", Typing { row: 0, column: 7, word: "th".into(), words: words("the that this that's"), ..Default::default() }),
        ("words", Typing { row: 0, column: 7, word: "th".into(), words: words("the that this that's"), chosen: Some(0), ..Default::default() }),
        ("done", Typing { row: 0, column: 4, word: "the".into(), done: true, words: words("teh they their then"), ..Default::default() }),
        ("moving", Typing { row: 0, column: 4, moving: true, word: "the".into(), words: words("they their then these"), ..Default::default() }),
        ("private", Typing { row: 0, column: 7, private: true, off: true, ..Default::default() }),
        ("capitals", Typing { row: 3, column: 3, capitals: true, more: true, ..Default::default() }),
    ] {
        let text = platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(text, std::sync::Arc::new(()), platform::current_headless_renderer);
        let window = cx.open_window(size(px(keys::WIDTH), px(keys::HEIGHT)), |_, cx| cx.new(|_| keys::Board::new(typing, 1.0))).expect("a window");
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).expect("drawn");
        cx.run_until_parked();
        cx.capture_screenshot(window.into()).expect("a picture").save(format!("docs/images/keys-{name}.png")).expect("saved");
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
