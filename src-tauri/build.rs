fn main() {
    // The version lives only in package.json (see CLAUDE.md); the Rust side reads it from here,
    // e.g. for the Radio Browser user agent. Cargo.toml's own version is not used.
    println!("cargo:rerun-if-changed=../package.json");
    let package = std::fs::read_to_string("../package.json").expect("can't read ../package.json");
    let version = package
        .lines()
        .find_map(|line| line.trim().strip_prefix("\"version\": \""))
        .and_then(|rest| rest.split('"').next())
        .expect("no version in package.json");
    println!("cargo:rustc-env=AIRGLOW_VERSION={version}");
    tauri_build::build()
}
