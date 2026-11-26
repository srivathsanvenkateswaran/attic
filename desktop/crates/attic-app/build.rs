// Copy this to desktop/crates/attic-app/build.rs.
//
// The resource is embedded only when the build script itself runs on Windows. A macOS or Linux
// host gets an empty main, even when cross-compiling to Windows; the icon and version info are then
// left out of that binary. Windows CI builds natively and gets both.
//
// Add the dependency only for Windows hosts, so other platforms do not fetch or run a resource
// compiler:
//
//   [target.'cfg(windows)'.build-dependencies]
//   embed-resource = "3"
//
// attic.rc names attic.ico, attic.manifest and the version strings. The build script passes their
// absolute paths as macros because rc.exe runs from the crate root. Keep the version strings in
// step with desktop/Cargo.toml when the workspace version changes.

fn main() {
    #[cfg(windows)]
    {
        // Forward slashes work in Windows paths and need no escaping in rc strings.
        let resources =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/windows").replace('\\', "/");
        let icon = format!("ATTIC_ICON_PATH=\\\"{resources}/attic.ico\\\"");
        let manifest = format!("ATTIC_MANIFEST_PATH=\\\"{resources}/attic.manifest\\\"");
        let result = embed_resource::compile(
            format!("{resources}/attic.rc"),
            &[icon.as_str(), manifest.as_str()],
        )
        .manifest_optional();
        if let Err(error) = result {
            eprintln!("could not embed the Windows resources: {error}");
            std::process::exit(1);
        }
    }

    #[cfg(not(windows))]
    {}
}
