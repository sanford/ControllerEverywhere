//! Pictures of a controller's buttons, the same everywhere they're named: on the
//! keyboard, in settings and in setup.

use gpui_kit::*;

const DARK: u32 = 0x17191e;
const LIGHT: u32 = 0xffffff;
/// Anything that isn't a colored button.
const QUIET: (u32, u32) = (0x2b2f37, 0xc3c8d1);

/// One button, by its name on an Xbox controller and in its color.
pub fn badge(s: f32, name: &'static str) -> Div {
    let color = match name {
        "A" => (0x2f9e44, LIGHT),
        "B" => (0xd93a3a, LIGHT),
        "X" => (0x2f7de1, LIGHT),
        "Y" => (0xf6b91a, DARK),
        _ => QUIET,
    };
    let b = div().flex().flex_none().items_center().justify_center().bg(rgb(color.0)).text_color(rgb(color.1)).whitespace_nowrap();
    let words = |b: Div| b.text_size(px(12.0 * s)).font_weight(FontWeight::SEMIBOLD).child(name);
    let (round, square) = (px(13.0 * s), px(4.0 * s));
    // Bumpers and triggers are shaped like them.
    let shaped = |b: Div, h: f32, left, right| words(b.w(px(36.0 * s)).h(px(h * s)).rounded_tl(left).rounded_tr(right).rounded_bl(square).rounded_br(square));
    match name {
        "A" | "B" | "X" | "Y" => b.size(px(24.0 * s)).rounded_full().text_size(px(14.0 * s)).font_weight(FontWeight::BOLD).child(name),
        "LB" => shaped(b, 20.0, round, square),
        "RB" => shaped(b, 20.0, square, round),
        "LT" | "RT" => shaped(b, 26.0, round, round),
        _ => words(b.h(px(22.0 * s)).min_w(px(24.0 * s)).px(px(8.0 * s)).rounded(px(5.0 * s))),
    }
}

enum Part {
    Is(&'static str),
    Says(&'static str),
}

/// What's named in words, drawn: a button, two, or how to press one.
pub fn badges(s: f32, words: &'static str) -> Div {
    use Part::*;
    let parts = match words {
        "Left trigger" => vec![Is("LT")],
        "Right trigger" => vec![Is("RT")],
        "Press left stick" => vec![Says("Press"), Is("Left stick")],
        "Press right stick" => vec![Says("Press"), Is("Right stick")],
        "D-pad up" => vec![Is("D-pad ↑")],
        "D-pad down" => vec![Is("D-pad ↓")],
        "D-pad left" => vec![Is("D-pad ←")],
        "D-pad right" => vec![Is("D-pad →")],
        "D-pad up and down" => vec![Is("D-pad ↑"), Is("D-pad ↓")],
        "LB and RB" => vec![Is("LB"), Is("RB")],
        "Y and A" => vec![Is("Y"), Is("A")],
        "View + Menu" => vec![Is("View"), Says("+"), Is("Menu")],
        "Hold View" => vec![Says("Hold"), Is("View")],
        "Hold Menu" => vec![Says("Hold"), Is("Menu")],
        one => vec![Is(one)],
    };
    div().flex().items_center().gap(px(6.0 * s)).children(parts.into_iter().map(|p| match p {
        Is(name) => badge(s, name),
        Says(word) => div().text_size(px(13.0 * s)).font_weight(FontWeight::MEDIUM).child(word),
    }))
}
