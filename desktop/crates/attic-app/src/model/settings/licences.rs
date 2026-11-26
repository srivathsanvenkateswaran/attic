//! Port of `ui/model/LicencesModel.kt`: the notices on the Open-source licences page and the
//! splitting of their texts into paragraphs.
//!
//! Desktop drops Android's "Onest" entry (its font is not shipped) and replaces "Jetpack, Kotlin
//! and other libraries" with an entry for the Rust crates. Names of software and licences are
//! proper nouns, so they live here rather than in the string table.

use std::io;
use std::path::Path;

/// One entry on the Open-source licences page. `files` names the notice texts, relative to the
/// licence root; the build copies them there from `third_party/` and the repository's `LICENSE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSourceNotice {
    pub id: String,
    pub name: String,
    pub licence: String,
    pub files: Vec<String>,
}

fn notice(id: &str, name: &str, licence: &str, files: &[&str]) -> OpenSourceNotice {
    OpenSourceNotice {
        id: id.to_owned(),
        name: name.to_owned(),
        licence: licence.to_owned(),
        files: files.iter().map(|file| (*file).to_owned()).collect(),
    }
}

/// Desktop's entries, in the order the page lists them. Android's `OpenSourceNotices`.
pub fn notices() -> Vec<OpenSourceNotice> {
    vec![
        notice(
            "attic",
            "Attic",
            "GNU General Public License v3.0",
            &["LICENSE-attic.txt"],
        ),
        notice(
            "discogs-effnet",
            "Discogs-EffNet model and mood classifiers",
            "Creative Commons BY-NC-SA 4.0",
            &["discogs-effnet-NOTICE.txt"],
        ),
        notice(
            "google-sans-flex",
            "Google Sans Flex",
            "SIL Open Font License 1.1",
            &["OFL-google-sans-flex.txt", "fonts-NOTICE.txt"],
        ),
        notice(
            "material-symbols",
            "Material Symbols",
            "Apache License 2.0",
            &["fonts-NOTICE.txt", "LICENSE-material-symbols.txt"],
        ),
        notice(
            "libraries",
            "egui, eframe and other Rust crates",
            "MIT License, Apache License 2.0 and others",
            &[],
        ),
    ]
}

/// The list the page draws. Android's `OpenSourceNotices`.
pub fn build() -> Vec<OpenSourceNotice> {
    notices()
}

/// One entry's text. `paragraphs` is none while the text is being read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenceState {
    pub notice: OpenSourceNotice,
    pub paragraphs: Option<Vec<String>>,
}

/// The state for a licence page. An unknown id falls back to the first entry, as Android does.
pub fn build_detail(id: &str, paragraphs: Option<Vec<String>>) -> LicenceState {
    let all = notices();
    let notice = all
        .iter()
        .find(|notice| notice.id == id)
        .cloned()
        .unwrap_or_else(|| all[0].clone());
    LicenceState { notice, paragraphs }
}

/// Reads one notice text as UTF-8. Android's asset read, with a path instead of an asset name.
pub fn load_text(path: &Path) -> io::Result<String> {
    std::fs::read_to_string(path)
}

/// Reads and splits every file of `notice` under `root`.
pub fn load_paragraphs(root: &Path, notice: &OpenSourceNotice) -> io::Result<Vec<String>> {
    let mut paragraphs = Vec::new();
    for file in &notice.files {
        let text = load_text(&root.join(file))?;
        paragraphs.extend(licence_paragraphs(&text));
    }
    Ok(paragraphs)
}

fn is_rule(line: &str) -> bool {
    line.chars().count() >= 3 && line.chars().all(|ch| matches!(ch, '=' | '-' | '_' | '*'))
}

/// Splits a licence file at blank lines. Wrapped prose is joined back into one line per paragraph;
/// an indented or bulleted block, or a rule, keeps its line breaks. Android's `licenceParagraphs`.
pub fn licence_paragraphs(text: &str) -> Vec<String> {
    let mut blocks: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").split('\n') {
        let line = raw.trim_end().to_owned();
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
        .into_iter()
        .filter(|lines| lines.iter().any(|line| !line.is_empty()))
        .map(|lines| {
            let laid_out = lines
                .iter()
                .skip(1)
                .any(|line| line.starts_with(' ') || line.starts_with('\t'))
                || lines.iter().any(|line| {
                    let trimmed = line.trim_start();
                    trimmed.starts_with("- ") || trimmed.starts_with("* ") || is_rule(trimmed)
                });
            if laid_out {
                lines.join("\n")
            } else {
                lines
                    .iter()
                    .map(|line| line.trim())
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejoins_hard_wrapped_prose() {
        let text = r#"Permission is hereby granted, free of charge,
to any person obtaining a copy.

THE SOFTWARE IS PROVIDED "AS IS".
"#;
        assert_eq!(
            vec![
                "Permission is hereby granted, free of charge, to any person obtaining a copy.",
                r#"THE SOFTWARE IS PROVIDED "AS IS"."#,
            ],
            licence_paragraphs(text)
        );
    }

    #[test]
    fn keeps_indented_and_listed_blocks_as_laid_out() {
        let text = "Modified with fontTools:\n    python3 -m fontTools.subset inst.ttf\n\n- one\n- two\r\n";
        assert_eq!(
            vec![
                "Modified with fontTools:\n    python3 -m fontTools.subset inst.ttf",
                "- one\n- two",
            ],
            licence_paragraphs(text)
        );
    }

    #[test]
    fn keeps_an_underlined_heading_on_two_lines() {
        assert_eq!(vec!["Fonts\n====="], licence_paragraphs("Fonts\n=====\n"));
    }

    #[test]
    fn collapses_runs_of_blank_lines() {
        assert_eq!(vec!["A", "B"], licence_paragraphs("\n\nA\n\n\n\nB\n\n"));
    }

    #[test]
    fn every_notice_id_is_named_once() {
        let all = build();
        let ids: Vec<&str> = all.iter().map(|notice| notice.id.as_str()).collect();
        let mut unique = ids.clone();
        unique.dedup();
        assert_eq!(unique, ids);
        assert_eq!(all[0], build_detail("does-not-exist", None).notice);
    }
}
