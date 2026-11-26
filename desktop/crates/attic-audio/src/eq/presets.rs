//! Port of `EqPresets.kt`: the eleven built-in curves and the stable ids stored in the database.

use std::sync::OnceLock;

use attic_core::strings;

use crate::eq::bands::{BAND_COUNT, EqBands, EqCurve};

pub const FLAT: &str = "flat";
pub const BASS_BOOST: &str = "bass_boost";
pub const BASS_REDUCER: &str = "bass_reducer";
pub const TREBLE_BOOST: &str = "treble_boost";
pub const VOCAL: &str = "vocal";
pub const LOUDNESS: &str = "loudness";
pub const ACOUSTIC: &str = "acoustic";
pub const ELECTRONIC: &str = "electronic";
pub const HIP_HOP: &str = "hip_hop";
pub const CLASSICAL: &str = "classical";
pub const SPOKEN_WORD: &str = "spoken_word";

/// The match tolerance: well under the slider step, above float noise from storage.
pub const MATCH_TOLERANCE_DB: f32 = 0.05;

/// A named curve. Built-in presets have the stable ids above; the UI looks their names up by id.
#[derive(Debug, Clone, PartialEq)]
pub struct EqPreset {
    pub id: String,
    pub curve: EqCurve,
}

static ALL: OnceLock<Vec<EqPreset>> = OnceLock::new();

/// The built-in presets, in the order Android shows them. Their shapes are the ones that have
/// shipped with iTunes and the Mac's Music app for years, rounded to the nearest slider step.
/// The ids never change: they are stored in the database.
pub fn presets() -> &'static [EqPreset] {
    ALL.get_or_init(|| {
        // Bands: 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k, 16k.
        vec![
            preset(FLAT, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            preset(
                BASS_BOOST,
                [5.5, 4.25, 3.5, 2.5, 1.25, 0.0, 0.0, 0.0, 0.0, 0.0],
            ),
            preset(
                BASS_REDUCER,
                [-5.5, -4.25, -3.5, -2.5, -1.25, 0.0, 0.0, 0.0, 0.0, 0.0],
            ),
            preset(
                TREBLE_BOOST,
                [0.0, 0.0, 0.0, 0.0, 0.0, 1.25, 2.5, 3.5, 4.25, 5.5],
            ),
            preset(
                VOCAL,
                [-1.5, -3.0, -3.0, 1.5, 3.75, 3.75, 3.0, 1.5, 0.0, -1.5],
            ),
            preset(
                LOUDNESS,
                [6.0, 4.0, 0.0, 0.0, -2.0, 0.0, -1.0, -5.0, 5.0, 1.0],
            ),
            preset(
                ACOUSTIC,
                [5.0, 4.9, 3.95, 1.05, 2.15, 1.75, 3.5, 4.1, 3.55, 2.15],
            ),
            preset(
                ELECTRONIC,
                [4.25, 3.8, 1.2, 0.0, -2.15, 2.25, 0.85, 1.25, 3.95, 4.8],
            ),
            preset(
                HIP_HOP,
                [5.0, 4.25, 1.5, 3.0, -1.0, -1.0, 1.5, -0.5, 2.0, 3.0],
            ),
            preset(
                CLASSICAL,
                [4.75, 3.75, 3.0, 2.5, -1.5, -1.5, 0.0, 2.25, 3.25, 3.75],
            ),
            preset(
                SPOKEN_WORD,
                [-3.46, -0.47, 0.0, 0.69, 3.46, 4.61, 4.84, 4.28, 2.54, 0.0],
            ),
        ]
    })
}

/// The built-in preset with `id`, if any.
pub fn preset_by_id(id: &str) -> Option<&'static EqPreset> {
    presets().iter().find(|p| p.id == id)
}

/// The preset `curve` is, built-ins first and then `user_presets` in order, or `None` when it is
/// a custom curve. Each band must be within [`MATCH_TOLERANCE_DB`].
pub fn match_curve<'a>(curve: &EqCurve, user_presets: &'a [EqPreset]) -> Option<&'a EqPreset> {
    presets()
        .iter()
        .find(|p| p.curve.matches(curve, MATCH_TOLERANCE_DB))
        .or_else(|| {
            user_presets
                .iter()
                .find(|p| p.curve.matches(curve, MATCH_TOLERANCE_DB))
        })
}

/// The name Android looks up for a built-in id, from `attic_core::strings`. The id is the one
/// stored in the database; the upper-cased strings constant is `EQUALISER_PRESET_` plus the
/// upper-cased id, except that "hip_hop" is "Hip-hop".
pub fn name_of(id: &str) -> &'static str {
    match id {
        FLAT => strings::EQUALISER_PRESET_FLAT,
        BASS_BOOST => strings::EQUALISER_PRESET_BASS_BOOST,
        BASS_REDUCER => strings::EQUALISER_PRESET_BASS_REDUCER,
        TREBLE_BOOST => strings::EQUALISER_PRESET_TREBLE_BOOST,
        VOCAL => strings::EQUALISER_PRESET_VOCAL,
        LOUDNESS => strings::EQUALISER_PRESET_LOUDNESS,
        ACOUSTIC => strings::EQUALISER_PRESET_ACOUSTIC,
        ELECTRONIC => strings::EQUALISER_PRESET_ELECTRONIC,
        HIP_HOP => strings::EQUALISER_PRESET_HIP_HOP,
        CLASSICAL => strings::EQUALISER_PRESET_CLASSICAL,
        _ => strings::EQUALISER_PRESET_SPOKEN_WORD,
    }
}

fn preset(id: &str, gains_db: [f32; BAND_COUNT]) -> EqPreset {
    EqPreset {
        id: id.to_string(),
        curve: EqCurve::new(gains_db.map(on_grid)),
    }
}

fn on_grid(gain_db: f32) -> f32 {
    (gain_db / EqBands::STEP_DB).round() as i32 as f32 * EqBands::STEP_DB
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_the_stored_ones() {
        let ids: Vec<&str> = presets().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            [
                "flat",
                "bass_boost",
                "bass_reducer",
                "treble_boost",
                "vocal",
                "loudness",
                "acoustic",
                "electronic",
                "hip_hop",
                "classical",
                "spoken_word"
            ],
            ids.as_slice()
        );
    }

    #[test]
    fn curves_are_in_range_and_on_the_slider_grid() {
        for p in presets() {
            for &g in p.curve.gains() {
                assert!(
                    (EqBands::MIN_DB..=EqBands::MAX_DB).contains(&g),
                    "{} {g}",
                    p.id
                );
                assert_eq!(0.0, (g / EqBands::STEP_DB) % 1.0, "{} {g}", p.id);
            }
        }
        assert!(preset_by_id(FLAT).unwrap().curve.is_flat());
        assert_eq!(
            EqCurve::from_slice(&[5.5, 4.5, 3.5, 2.5, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            preset_by_id(BASS_BOOST).unwrap().curve
        );
    }

    #[test]
    fn built_ins_are_distinct() {
        let mut curves: Vec<EqCurve> = presets().iter().map(|p| p.curve).collect();
        let n = curves.len();
        curves.dedup();
        assert_eq!(n, curves.len());
    }

    #[test]
    fn match_finds_built_ins_first_then_user_presets_then_nothing() {
        let bass = preset_by_id(BASS_BOOST).unwrap();
        let nearly = EqCurve::new(std::array::from_fn(|b| bass.curve.get(b).unwrap() + 0.04));
        assert!(std::ptr::eq(bass, match_curve(&nearly, &[]).unwrap()));

        let mine = EqPreset {
            id: "user:1".to_string(),
            curve: EqCurve::from_slice(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
                .unwrap(),
        };
        let shadow = EqPreset {
            id: "user:2".to_string(),
            curve: bass.curve,
        };
        let user = [mine.clone(), shadow];
        assert!(std::ptr::eq(bass, match_curve(&bass.curve, &user).unwrap()));
        assert!(std::ptr::eq(
            &user[0],
            match_curve(&user[0].curve, &user).unwrap()
        ));
        assert!(
            match_curve(
                &EqCurve::from_slice(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5]).unwrap(),
                &user
            )
            .is_none()
        );
        assert!(
            match_curve(
                &bass
                    .curve
                    .with(0, bass.curve.get(0).unwrap() + 0.1)
                    .unwrap(),
                &[]
            )
            .is_none()
        );
    }

    #[test]
    fn names_come_from_the_shared_strings() {
        assert_eq!("Bass boost", name_of(BASS_BOOST));
        assert_eq!("Spoken word", name_of(SPOKEN_WORD));
        assert_eq!("Hip-hop", name_of(HIP_HOP));
    }
}
