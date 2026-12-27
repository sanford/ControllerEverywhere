//! Says whether each file is signed by us, as the app sees it.

fn main() {
    for file in std::env::args().skip(1) {
        println!("{file}: {:?}", ce_platform::check_signed(file.as_ref()));
    }
}
