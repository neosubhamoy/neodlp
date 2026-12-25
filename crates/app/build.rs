fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        // mpv's library and those it needs look for each other through the program that loads them.
        Ok("macos") => println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks"),
        // The manifest comes from GPUI, which looks for the icon of its windows under this number.
        Ok("windows") => {
            let icon = "../../src-tauri/icons/icon.ico";
            println!("cargo:rerun-if-changed={icon}");
            tauri_winres::WindowsResource::new()
                .set_icon_with_id(icon, "1")
                .set("ProductName", "NeoDLP")
                .set("FileDescription", "NeoDLP")
                .compile()
                .expect("the program's icon and version can be added");
        }
        _ => {}
    }
}
