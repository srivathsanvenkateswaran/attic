//! Link Apple's compiler-rt builtins on macOS. The prebuilt ONNX Runtime that `ort` downloads
//! calls `___isPlatformVersionAtLeast` from its CoreML code; Apple clang emits that symbol for
//! `@available` checks. Rust does not link the builtins by default, so the symbol is undefined.

use std::path::Path;
use std::process::Command;

fn output(program: &str, args: &[&str]) -> String {
    let result = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("cannot run {program}: {error}"));
    assert!(
        result.status.success(),
        "{program} {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout)
        .unwrap_or_else(|error| panic!("{program} printed invalid UTF-8: {error}"))
}

fn main() {
    // The build script runs on the host, so check the target the crate is being built for.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    let clang = output("xcrun", &["--find", "clang"]);
    let resource_dir = output(clang.trim(), &["--print-resource-dir"]);
    let builtins = Path::new(resource_dir.trim()).join("lib/darwin");
    println!("cargo:rustc-link-search=native={}", builtins.display());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
