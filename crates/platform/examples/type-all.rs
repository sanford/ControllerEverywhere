//! Types everything the keyboard can, a line for each kind, into whatever is in
//! front three seconds from now: cargo run -p ce-platform --example type-all

fn main() {
    ce_platform::prepare();
    std::thread::sleep(std::time::Duration::from_secs(3));
    let mut out = ce_platform::Output::new();
    for more in [false, true] {
        for row in 0..ce_core::ROWS {
            for column in 0..ce_core::COLUMNS {
                out.type_char(ce_core::key(row, column, more, more));
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        }
        out.type_char(' ');
        out.tap(ce_core::Tap::Enter);
    }
    out.type_char('x');
    for down in [true, false] {
        out.hold(ce_core::Hold::Backspace, down);
    }
}
