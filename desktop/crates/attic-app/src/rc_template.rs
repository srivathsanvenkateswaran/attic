// Shared by the Windows build script and the unit test: build.rs includes this file when it runs on
// Windows, and the app's test build includes it so the rendered resource script can be checked on
// hosts without rc.exe.

/// Puts absolute paths into the quoted placeholders of the resource template.
pub(crate) fn render_rc_template(template: &str, icon: &str, manifest: &str) -> String {
    template
        .replace("\"@ATTIC_ICON_PATH@\"", &format!("\"{icon}\""))
        .replace("\"@ATTIC_MANIFEST_PATH@\"", &format!("\"{manifest}\""))
}

#[cfg(test)]
mod tests {
    use super::render_rc_template;

    #[test]
    fn renders_paths_inside_quotes_without_placeholders() {
        let template = "1 ICON \"@ATTIC_ICON_PATH@\"\n1 24 \"@ATTIC_MANIFEST_PATH@\"\n";
        let rendered = render_rc_template(
            template,
            "C:/work/attic/packaging/windows/attic.ico",
            "C:/work/attic/packaging/windows/attic.manifest",
        );

        assert_eq!(
            rendered,
            concat!(
                "1 ICON \"C:/work/attic/packaging/windows/attic.ico\"\n",
                "1 24 \"C:/work/attic/packaging/windows/attic.manifest\"\n",
            )
        );
        assert!(!rendered.contains('@'));
    }
}
