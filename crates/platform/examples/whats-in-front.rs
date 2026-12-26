//! Prints the app in front each time it changes.

fn main() {
    let (mut was, mut slowest) = (None, std::time::Duration::ZERO);
    let seconds = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10u64);
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < seconds {
        let at = std::time::Instant::now();
        let now = ce_platform::front();
        slowest = slowest.max(at.elapsed());
        if now != was {
            println!("{:5.1}s {now:?}", start.elapsed().as_secs_f32());
            was = now;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    println!("slowest: {slowest:?}");
}
