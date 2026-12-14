fn main() {
    // The desktop shell serves the built SPA, so it needs the frontend and
    // the Tauri context. The Android library serves the API only.
    #[cfg(feature = "desktop")]
    {
        let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontend/dist");
        if !dist.join("index.html").exists() {
            panic!(
                "frontend/dist/index.html is missing — run `npm --prefix frontend run build` before building the Rust app"
            );
        }
        tauri_build::build();
    }
}
