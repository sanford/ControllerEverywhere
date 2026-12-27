//! Starts without Steam's controllers, reads them two seconds later as the app
//! does once it's allowed, and says what it hears for ten more.

use std::time::{Duration, Instant};

fn main() {
    let mut pads = ce_input::Controllers::new(false).unwrap();
    let (start, mut late, mut axes) = (Instant::now(), false, 0);
    while start.elapsed() < Duration::from_secs(12) {
        if !late && start.elapsed() > Duration::from_secs(2) {
            late = true;
            println!("reading Steam's controllers now");
            pads.read_steam();
        }
        pads.poll(|i| match i {
            ce_core::Input::Axis { .. } => axes += 1,
            i => println!("{:?} {i:?}", start.elapsed()),
        });
        std::thread::sleep(Duration::from_millis(8));
    }
    println!("{axes} stick and trigger movements");
}
