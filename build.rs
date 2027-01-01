fn main() {
    tauri_build::build();
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=icons");
}
