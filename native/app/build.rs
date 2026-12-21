fn main() {
    let icon = "../packaging/icons/suite.ico";
    println!("cargo:rerun-if-changed=../packaging/icons");
    println!("cargo:rerun-if-changed={icon}");
    println!("cargo:rerun-if-changed=app.manifest");
    winresource::WindowsResource::new()
        .set_icon(icon)
        .set_icon_with_id("../packaging/icons/sentinel.ico", "2")
        .set_icon_with_id("../packaging/icons/alarm.ico", "3")
        .set_icon_with_id("../packaging/icons/dock.ico", "4")
        .set_manifest_file("app.manifest")
        .set("FileDescription", "Ultra Productivity Suite 4 (alpha)")
        .set(
            "ProductName",
            if std::env::var_os("CARGO_FEATURE_SILENT_TEST").is_some() {
                "Ultra Suite silent test only"
            } else {
                "Ultra Productivity Suite 4"
            },
        )
        .compile()
        .expect("compile Windows UI resources");
}
