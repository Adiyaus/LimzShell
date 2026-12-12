fn main() {
    let _ = std::fs::create_dir_all("bundle-bin");
    tauri_build::build()
}
