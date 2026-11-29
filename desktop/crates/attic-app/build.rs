// Build script for the Windows resources. A non-Windows host does nothing, even when cross-compiling
// to Windows; the icon and version info are left out of that binary. Windows CI builds natively and
// gets both.
//
// attic.rc is a template: build.rs fills its quoted path placeholders with absolute paths, writes the
// result into OUT_DIR and embeds that file. rc.exe runs from the crate root and would not find the
// icon or manifest by relative path. Keep the version strings in attic.rc in step with
// desktop/Cargo.toml when the workspace version changes.
//
// Add the dependency only for Windows hosts, so other platforms do not fetch or run a resource
// compiler:
//
//   [target.'cfg(windows)'.build-dependencies]
//   embed-resource = "3"

#[cfg(windows)]
mod rc_template {
    include!("src/rc_template.rs");
}

fn main() {
    #[cfg(windows)]
    {
        if let Err(error) = embed_windows_resources() {
            eprintln!("could not embed the Windows resources: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn embed_windows_resources() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::Path;

    // Forward slashes work in Windows paths and need no escaping in rc strings.
    let resources =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/windows").replace('\\', "/");
    let template = format!("{resources}/attic.rc");
    let icon = format!("{resources}/attic.ico");
    let manifest = format!("{resources}/attic.manifest");
    for path in [&template, &icon, &manifest] {
        println!("cargo:rerun-if-changed={path}");
    }

    let source = std::fs::read_to_string(&template)?;
    let rendered = rc_template::render_rc_template(&source, &icon, &manifest);
    let out = Path::new(&std::env::var("OUT_DIR")?).join("attic.rc");
    std::fs::write(&out, rendered)?;
    embed_resource::compile(&out, embed_resource::NONE).manifest_optional()?;
    Ok(())
}
