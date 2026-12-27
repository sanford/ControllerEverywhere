//! Looks for six seconds for something else moving the pointer, as the app does
//! for Steam. On a Mac it's only noticed from a program whose name starts with
//! "steam", on Windows from any.

fn main() {
    let mut others = ce_platform::Others::default();
    println!("Steam running: {}", ce_platform::Others::steam());
    others.set(true);
    let mut output = ce_platform::Output::new();
    let mut count = |says: &str, ours: bool| {
        others.moved();
        let mut n = 0;
        for i in 0..100 {
            if ours {
                output.move_by(if i % 2 == 0 { 1.0 } else { -1.0 }, 0.0);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            n += i32::from(others.moved());
        }
        println!("{says}: {n} of 100");
    };
    count("us moving", true);
    count("waiting", false);
    count("waiting", false);
}
