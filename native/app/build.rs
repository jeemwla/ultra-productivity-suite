fn main() {
    let icon = "../../ultra_dock/src-tauri/icons/icon.ico";
    println!("cargo:rerun-if-changed={icon}");
    println!("cargo:rerun-if-changed=app.manifest");
    winresource::WindowsResource::new()
        .set_icon(icon)
        .set_manifest_file("app.manifest")
        .set("FileDescription", "Ultra Productivity Suite 4 (alpha)")
        .set("ProductName", "Ultra Productivity Suite 4")
        .compile()
        .expect("compile Windows UI resources");
}
