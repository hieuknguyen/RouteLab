fn main() {
    #[cfg(feature = "desktop")]
    {
        println!("cargo:rerun-if-changed=app.manifest");
        let windows = tauri_build::WindowsAttributes::new();
        #[cfg(feature = "admin-manifest")]
        let windows = windows.app_manifest(include_str!("app.manifest"));
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
            .expect("Tauri build failed");
    }
}
