fn main() {
    let config = "../Sugerly/Firebase/Firebase.swift";
    println!("cargo:rerun-if-changed={config}");
    println!("cargo:rerun-if-env-changed=SUGERLY_FIREBASE_API_KEY");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("ios") {
        return;
    }
    // Reuse the public client configuration without compiling any Swift.
    let key = std::env::var("SUGERLY_FIREBASE_API_KEY")
        .ok()
        .or_else(|| {
            let source = std::fs::read_to_string(config).ok()?;
            let line = source
                .lines()
                .find(|line| line.trim_start().starts_with("static let apiKey ="))?;
            Some(line.split('"').nth(1)?.to_string())
        })
        .expect("Set SUGERLY_FIREBASE_API_KEY to the Firebase client key");
    println!("cargo:rustc-env=SUGERLY_FIREBASE_API_KEY={key}");
}
