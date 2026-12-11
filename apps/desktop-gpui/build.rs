fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Windows MSVC defaults the main thread stack to 1 MiB, which overflows in
    // unoptimized GPUI debug frames. Reserve a 16 MiB stack like Zed/GPUI.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:16777216");
    }
}
