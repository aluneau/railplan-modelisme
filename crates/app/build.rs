//! Puts the icon in the Windows program.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/railplan.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../assets/icon/railplan.ico")
        .compile()
        .expect("the icon of the program");
}
