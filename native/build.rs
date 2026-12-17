fn main() {
    const RESOURCES: &str = "windows-resources.rc";
    const APP_ICON: &str = "../src-tauri/icons/icon.ico";

    println!("cargo:rerun-if-changed={RESOURCES}");
    println!("cargo:rerun-if-changed={APP_ICON}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // GPUI loads icon group 1 from the application executable. GPUI already
        // provides the DPI and privilege manifest, so compile only the icon here.
        embed_resource::compile_for(RESOURCES, ["FolderPainter-GPUI"], embed_resource::NONE)
            .manifest_required()
            .expect("embed the FolderPainter Windows icon");
    }
}
