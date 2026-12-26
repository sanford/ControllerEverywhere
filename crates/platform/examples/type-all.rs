//! Types everything the petals can, a line for each kind, into whatever is in
//! front three seconds from now: cargo run -p ce-platform --example type-all

fn main() {
    ce_platform::prepare();
    std::thread::sleep(std::time::Duration::from_secs(3));
    let mut out = ce_platform::Output::new();
    for (capitals, symbols) in [(false, false), (true, false), (false, true), (true, true)] {
        for i in 0..32 {
            out.type_char(ce_core::letter(i / 4, i % 4, capitals, symbols));
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        out.type_char(' ');
        out.tap(ce_core::Tap::Enter);
    }
    out.type_char('x');
    for down in [true, false] {
        out.hold(ce_core::Hold::Backspace, down);
    }
}
