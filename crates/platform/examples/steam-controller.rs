//! Says whether a Steam controller is connected.

fn main() {
    println!("{}", if ce_platform::steam_controller() { "yes" } else { "no" });
}
