fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    for file in [
        "build.ts",
        "context.ts",
        "toolbar.tsx",
        "../../packages/design-system/styles/application.css",
        "../../packages/design-system/styles/candidates.txt",
        "../../packages/design-system/design-system.receipt.json",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    let output =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("toolbar.html");
    let status = std::process::Command::new("bun")
        .arg("build.ts")
        .arg(output)
        .status()
        .expect("Bun is required to bundle the vendored toolbar");
    assert!(status.success(), "Preview toolbar build failed");
}
