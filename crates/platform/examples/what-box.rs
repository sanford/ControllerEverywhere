//! Says whether what's focused is a password box, and where its text cursor is, for a few seconds:
//! cargo run -p ce-platform --example what-box

fn main() {
    let mut private = ce_platform::Focus::default();
    let (start, mut last) = (std::time::Instant::now(), None);
    while start.elapsed().as_secs() < 3 {
        let now = private.look(true);
        if now != last {
            println!("{:?} after {} ms", now, start.elapsed().as_millis());
            last = now;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
