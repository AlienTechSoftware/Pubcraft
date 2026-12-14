//! On Windows, gives the program its icon and version information. Elsewhere it does nothing.

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=../../assets/app-icon/pubcraft.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/app-icon/pubcraft.ico");
    res.set("ProductName", "Pubcraft");
    res.set("FileDescription", "Pubcraft command line");
    if let Err(e) = res.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}

#[cfg(not(windows))]
fn main() {}
