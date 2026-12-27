//! The D-pad in our own windows: it puts the pointer on the next control that
//! way. So there's only ever one place that A presses, wherever it came from.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::*;

type Place = Bounds<Pixels>;

/// Where the controls are, as last drawn, and the one jumped to.
#[derive(Clone, Default)]
pub struct Jumps(Rc<RefCell<Known>>);

#[derive(Default)]
struct Known {
    places: Vec<Place>,
    on: Option<Place>,
}

impl Jumps {
    /// As the window starts to draw.
    pub fn start(&self) {
        self.0.borrow_mut().places.clear();
    }

    /// Something else is showing, so the ring would be round nothing.
    pub fn forget(&self) {
        self.0.borrow_mut().on = None;
    }

    /// A control, so it can be jumped to.
    pub fn to(&self, control: impl IntoElement) -> Div {
        let known = self.0.clone();
        div().flex().flex_col().relative().child(control).child(canvas(
            move |at, window, _| {
                // Not what's scrolled out of sight.
                if window.content_mask().bounds.contains(&at.center()) {
                    known.borrow_mut().places.push(at);
                }
            },
            |_, _, _, _| {},
        ).absolute().inset_0())
    }

    /// True if it was an arrow key, and the pointer has gone that way.
    pub fn key(&self, e: &KeyDownEvent, window: &Window) -> bool {
        let way = match e.keystroke.key.as_str() {
            "left" => (-1.0, 0.0),
            "right" => (1.0, 0.0),
            "up" => (0.0, -1.0),
            "down" => (0.0, 1.0),
            _ => return false,
        };
        if e.keystroke.modifiers.modified() {
            return false;
        }
        let mut known = self.0.borrow_mut();
        let from = known.on.unwrap_or(Bounds { origin: window.mouse_position(), size: Size::default() });
        if let Some(to) = next(&known.places, from, way) {
            known.on = Some(to);
            point(window, to.center());
        }
        true
    }

    /// Whether the ring should go, since the pointer has left by some other way.
    pub fn moved(&self, at: Point<Pixels>) -> bool {
        let mut known = self.0.borrow_mut();
        let left = known.on.is_some_and(|on| !on.dilate(px(4.0)).contains(&at));
        if left {
            known.on = None;
        }
        left
    }

    #[cfg(test)]
    pub fn on(&self) -> Option<Place> {
        self.0.borrow().on
    }

    /// Round the control the pointer is on.
    pub fn ring(&self) -> Option<Div> {
        self.0.borrow().on.map(|on| {
            let on = on.dilate(px(4.0));
            div().absolute().left(on.left()).top(on.top()).w(on.size.width).h(on.size.height).rounded(px(10.0)).border_3().border_color(rgb(0xFF6B4A))
        })
    }
}

/// The nearest that way. Anything straight on beats what's off to a side.
fn next(places: &[Place], from: Place, (x, y): (f32, f32)) -> Option<Place> {
    let gap = |a: (Pixels, Pixels), b: (Pixels, Pixels)| f32::from(b.0 - a.1).max(f32::from(a.0 - b.1)).max(0.0);
    let far = |to: &Place| {
        let (a, b) = (from.center(), to.center());
        let ahead = f32::from(b.x - a.x) * x + f32::from(b.y - a.y) * y;
        let (across, down) = (gap((from.left(), from.right()), (to.left(), to.right())), gap((from.top(), from.bottom()), (to.top(), to.bottom())));
        let (along, aside) = if x == 0.0 { (down, across) } else { (across, down) };
        let middle = if x == 0.0 { b.x - a.x } else { b.y - a.y };
        let straight = if aside == 0.0 { 0.0 } else { 10_000.0 };
        // Overlapping both ways isn't ahead, it's the same place.
        (ahead > 2.0 && *to != from && along + aside > 0.0).then_some(straight + along + aside * 3.0 + f32::from(middle).abs() * 0.05)
    };
    places.iter().filter_map(|p| Some((far(p)?, *p))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|p| p.1)
}

fn point(window: &Window, to: Point<Pixels>) {
    // There's no real window in tests, nor a pointer to be taken from anyone.
    if cfg!(test) {
        return;
    }
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let raw = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        #[cfg(target_os = "macos")]
        Ok(RawWindowHandle::AppKit(h)) => h.ns_view.as_ptr(),
        #[cfg(windows)]
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as _,
        _ => return,
    };
    // SAFETY: our own window, on its thread.
    unsafe { ce_platform::point_in(raw, (to.x.into(), to.y.into()), window.viewport_size().height.into(), window.scale_factor()) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn at(x: f32, y: f32, w: f32, h: f32) -> Place {
        Bounds { origin: gpui_kit::point(px(x), px(y)), size: size(px(w), px(h)) }
    }

    #[test]
    fn it_goes_to_whats_straight_on() {
        // Tabs down the left, two columns of lines, and a button at the right.
        let tabs: Vec<_> = (0..4).map(|i| at(16.0, 80.0 + 60.0 * i as f32, 216.0, 52.0)).collect();
        let left: Vec<_> = (0..8).map(|i| at(276.0, 270.0 + 45.0 * i as f32, 336.0, 44.0)).collect();
        let right: Vec<_> = (0..5).map(|i| at(636.0, 180.0 + 45.0 * i as f32, 336.0, 44.0)).collect();
        let reset = at(840.0, 700.0, 130.0, 44.0);
        let all = [tabs.clone(), left.clone(), right.clone(), vec![reset]].concat();
        let go = |from, way| next(&all, from, way);
        assert_eq!(go(tabs[0], (0.0, 1.0)), Some(tabs[1]));
        assert_eq!(go(tabs[3], (1.0, 0.0)), Some(left[0]));
        assert_eq!(go(left[0], (0.0, 1.0)), Some(left[1]));
        assert_eq!(go(left[2], (1.0, 0.0)), Some(right[4]));
        assert_eq!(go(right[4], (-1.0, 0.0)), Some(left[2]));
        assert_eq!(go(right[4], (0.0, 1.0)), Some(reset));
        assert_eq!(go(tabs[0], (0.0, -1.0)), None);
        assert_eq!(go(tabs[0], (-1.0, 0.0)), None);
        // From a pointer that's between things, or not on any.
        assert_eq!(go(at(250.0, 100.0, 0.0, 0.0), (-1.0, 0.0)), Some(tabs[0]));
        // Everything can be reached from the first tab.
        let mut seen = vec![tabs[0]];
        let mut i = 0;
        while i < seen.len() {
            for way in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                if let Some(to) = go(seen[i], way).filter(|to| !seen.contains(to)) {
                    seen.push(to);
                }
            }
            i += 1;
        }
        assert_eq!(seen.len(), all.len());
    }
}
