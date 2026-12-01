//! The About window, new on desktop. Android has only the About section in Settings, which
//! [`super::settings::SettingsState`] carries.

use attic_core::strings;
use attic_core::strings::fmt;

/// One link at the foot of the About window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutLink {
    pub label: &'static str,
    pub url: &'static str,
}

/// What the About window draws. `Version %1$s` carries the app's build version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutModel {
    pub title: &'static str,
    pub version: String,
    pub description: &'static str,
    pub licence: &'static str,
    pub links: Vec<AboutLink>,
}

/// Builds the About window. The fourth link is a navigation to the licences page, so it carries an
/// empty address; the screen opens the page itself.
pub fn build(version: &str) -> AboutModel {
    AboutModel {
        title: strings::DESKTOP_ABOUT_TITLE,
        version: fmt(strings::DESKTOP_ABOUT_VERSION, &[&version]),
        description: strings::DESKTOP_ABOUT_DESCRIPTION,
        licence: strings::DESKTOP_ABOUT_LICENCE,
        links: vec![
            AboutLink {
                label: strings::DESKTOP_ABOUT_WEBSITE,
                url: "https://srivathsanvenkateswaran.github.io/attic/",
            },
            AboutLink {
                label: strings::DESKTOP_ABOUT_SOURCE,
                url: "https://github.com/srivathsanvenkateswaran/attic",
            },
            AboutLink {
                label: strings::DESKTOP_ABOUT_PRIVACY,
                url: "https://srivathsanvenkateswaran.github.io/attic/privacy.html",
            },
            AboutLink {
                label: strings::SETTINGS_LICENCES,
                url: "",
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_shows_the_version_and_four_links() {
        let model = build("1.3.0");
        assert_eq!("Version 1.3.0", model.version);
        assert_eq!(strings::DESKTOP_ABOUT_TITLE, model.title);
        assert_eq!(4, model.links.len());
        assert_eq!(strings::SETTINGS_LICENCES, model.links[3].label);
        assert!(model.links[3].url.is_empty());
    }
}
