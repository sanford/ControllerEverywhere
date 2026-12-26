//! Gives the Windows program its icon, and the name Task Manager shows.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/app.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../assets/icon/app.ico")
        .set("ProductName", "Controller Everywhere")
        .set("FileDescription", "Controller Everywhere")
        .set("OriginalFilename", "ControllerEverywhere.exe")
        .compile()
        .expect("the Windows icon and name");
}
