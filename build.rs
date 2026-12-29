fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let version = env!("CARGO_PKG_VERSION");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico")
        .set("ProductName", "IPShift")
        .set("FileDescription", "IPShift — ISP Public IP Reconnect Utility")
        .set("InternalName", "IPShift")
        .set("OriginalFilename", "IPShift.exe")
        .set("CompanyName", "spwmrk")
        .set("LegalCopyright", "Copyright (c) 2026 spwmrk")
        .set("ProductVersion", version)
        .set("FileVersion", version);
    res.compile().expect("embed the icon and version info");
}
