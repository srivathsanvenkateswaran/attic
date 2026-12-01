//! Port of `EqBands.kt`: the ten octave bands, and the immutable curve stored in the database
//! and in backups.

use std::borrow::Cow;
use std::fmt;
use std::hash::{Hash, Hasher};

/// The equaliser's ten octave bands. The centres are exact octaves of 1 kHz, so each band sits an
/// octave from its neighbours and the interaction maths in [`crate::eq::EqDesign`] works on an
/// even grid; the labels are the rounded figures people expect to read under the sliders.
pub struct EqBands;

impl EqBands {
    pub const COUNT: usize = 10;

    pub const FREQUENCIES_HZ: [f64; Self::COUNT] = [
        31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
    ];

    pub const LABELS: [&'static str; Self::COUNT] = [
        "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
    ];

    pub const MIN_DB: f32 = -12.0;
    pub const MAX_DB: f32 = 12.0;

    /// The slider step. Presets sit on it too, so nudging a preset's slider never leaves the grid.
    pub const STEP_DB: f32 = 0.5;
}

/// Number of bands in an equaliser curve.
pub const BAND_COUNT: usize = EqBands::COUNT;

/// Kotlin's `coerceIn`: NaN falls through unchanged, unlike [`f32::clamp`].
fn coerce_f32(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// Ten slider gains in dB, one per [`EqBands`] band. Immutable and compared by value, so it can
/// key maps and be handed between threads freely. Negative zero is stored as zero, so a curve
/// that went down and back up still equals [`Self::FLAT`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqCurve {
    gains: [f32; BAND_COUNT],
}

impl Hash for EqCurve {
    /// Kotlin's `FloatArray.contentHashCode()` hashes the raw bits of each gain.
    fn hash<H: Hasher>(&self, state: &mut H) {
        for &gain in &self.gains {
            gain.to_bits().hash(state);
        }
    }
}

impl EqCurve {
    /// All ten bands at 0 dB.
    pub const FLAT: Self = Self {
        gains: [0.0; BAND_COUNT],
    };

    /// Builds a curve from exactly ten gains. Out-of-range arrays are a caller mistake; use
    /// [`Self::from_slice`] for values that came from a file or a user.
    pub fn new(gains: [f32; BAND_COUNT]) -> Self {
        Self {
            gains: gains.map(|g| g + 0.0),
        }
    }

    /// Builds a curve from a slice, returning `None` unless it has exactly ten entries.
    pub fn from_slice(gains_db: &[f32]) -> Option<Self> {
        let array: [f32; BAND_COUNT] = gains_db.try_into().ok()?;
        Some(Self::new(array))
    }

    /// The ten gains, in band order.
    pub fn gains(&self) -> &[f32; BAND_COUNT] {
        &self.gains
    }

    /// One band's gain, or `None` for a band index outside 0..[`BAND_COUNT`].
    pub fn get(&self, band: usize) -> Option<f32> {
        self.gains.get(band).copied()
    }

    /// True when every band is at 0 dB: the equaliser then copies audio straight through.
    pub fn is_flat(&self) -> bool {
        self.gains.iter().all(|&g| g == 0.0)
    }

    /// The same curve with every gain inside `MIN_DB`..`MAX_DB`; NaN and infinities become 0 dB.
    /// Returns a borrow when nothing needed changing, as Kotlin's `coerced()` returns `this`.
    pub fn coerced(&self) -> Cow<'_, Self> {
        if self
            .gains
            .iter()
            .all(|&g| g.is_finite() && (EqBands::MIN_DB..=EqBands::MAX_DB).contains(&g))
        {
            Cow::Borrowed(self)
        } else {
            Cow::Owned(Self::new(self.gains.map(|g| {
                if g.is_finite() {
                    coerce_f32(g, EqBands::MIN_DB, EqBands::MAX_DB)
                } else {
                    0.0
                }
            })))
        }
    }

    /// A copy with one band changed. `None` for a band index outside 0..[`BAND_COUNT`].
    pub fn with(&self, band: usize, gain_db: f32) -> Option<Self> {
        let mut gains = self.gains;
        *gains.get_mut(band)? = gain_db;
        Some(Self::new(gains))
    }

    /// Whether every band is within `tolerance_db` of `other`'s.
    pub fn matches(&self, other: &Self, tolerance_db: f32) -> bool {
        self.gains
            .iter()
            .zip(other.gains.iter())
            .all(|(&a, &b)| (a - b).abs() <= tolerance_db)
    }

    /// Compact text for storage, such as `"0,1.5,-3,0,0,0,0,0,2.25,6"`. Gains keep two decimals
    /// at most. The format is the one Android wrote into its database and backups.
    pub fn encode(&self) -> String {
        self.gains
            .iter()
            .map(|&g| format_gain(g))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Reads what [`Self::encode`] wrote. Anything that is not ten comma-separated finite numbers
    /// gives `None`, so a damaged row falls back to no equaliser instead of crashing playback.
    /// Values out of range are clamped.
    pub fn decode(text: Option<&str>) -> Option<Self> {
        let text = text?;
        let parts: Vec<&str> = text.split(',').collect();
        if parts.len() != BAND_COUNT {
            return None;
        }
        let mut gains = [0.0; BAND_COUNT];
        for (slot, part) in gains.iter_mut().zip(parts.iter()) {
            let value = part.trim().parse::<f32>().ok()?;
            if !value.is_finite() {
                return None;
            }
            *slot = value;
        }
        Some(Self::new(gains).coerced().into_owned())
    }
}

impl fmt::Display for EqCurve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EqCurve({})", self.encode())
    }
}

/// Kotlin's private `format`: round to hundredths in f32, then print the shortest decimal that
/// still has at most two places. `Locale.ROOT` is Rust's default decimal point.
fn format_gain(value: f32) -> String {
    let hundredths = (value * 100.0).round() as i32;
    if hundredths % 100 == 0 {
        return (hundredths / 100).to_string();
    }
    let text = format!("{:.2}", hundredths as f64 / 100.0);
    text.trim_end_matches('0').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_are_ten_octaves() {
        assert_eq!(EqBands::COUNT, EqBands::FREQUENCIES_HZ.len());
        assert_eq!(EqBands::COUNT, EqBands::LABELS.len());
        for i in 1..EqBands::COUNT {
            assert_eq!(
                2.0,
                EqBands::FREQUENCIES_HZ[i] / EqBands::FREQUENCIES_HZ[i - 1]
            );
        }
        assert_eq!("1k", EqBands::LABELS[5]);
    }

    #[test]
    fn equality_is_by_value() {
        let values = [0.0, 1.5, -3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 6.0];
        let a = EqCurve::new(values);
        let b = EqCurve::from_slice(&values).unwrap();
        assert_eq!(a, b);
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut ha = DefaultHasher::new();
        let mut hb = DefaultHasher::new();
        a.hash(&mut ha);
        b.hash(&mut hb);
        assert_eq!(ha.finish(), hb.finish());
        assert_ne!(a, a.with(0, 0.5).unwrap());
        let mut negative_zero = [0.0; BAND_COUNT];
        negative_zero[0] = -0.0;
        assert_eq!(EqCurve::FLAT, EqCurve::new(negative_zero));
    }

    #[test]
    fn flatness() {
        assert!(EqCurve::FLAT.is_flat());
        assert!(!EqCurve::FLAT.with(9, 0.5).unwrap().is_flat());
    }

    #[test]
    fn encodes_compactly_and_round_trips() {
        let c =
            EqCurve::from_slice(&[0.0, 1.5, -3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.25, 12.0]).unwrap();
        assert_eq!("0,1.5,-3,0,0,0,0,0,2.25,12", c.encode());
        assert_eq!(Some(c), EqCurve::decode(Some(&c.encode())));
        assert_eq!(
            Some(EqCurve::FLAT),
            EqCurve::decode(Some(&EqCurve::FLAT.encode()))
        );
        assert_eq!(
            EqCurve::from_slice(&[-0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            EqCurve::decode(Some(" -0.5 ,0,0,0,0,0,0,0,0,0")).unwrap()
        );
    }

    #[test]
    fn bad_text_decodes_to_null() {
        for text in [
            "",
            "0,0,0",
            "0,0,0,0,0,0,0,0,0,0,0",
            "0,0,0,0,x,0,0,0,0,0",
            "0,0,0,0,NaN,0,0,0,0,0",
            "0,0,0,0,Infinity,0,0,0,0,0",
            "0,0,0,0,,0,0,0,0,0",
        ] {
            assert_eq!(None, EqCurve::decode(Some(text)), "{text}");
        }
        assert_eq!(None, EqCurve::decode(None));
    }

    #[test]
    fn out_of_range_is_clamped() {
        assert_eq!(
            EqCurve::from_slice(&[12.0, -12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            EqCurve::decode(Some("40,-99,0,0,0,0,0,0,0,0")).unwrap()
        );
        assert_eq!(
            EqCurve::from_slice(&[0.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            EqCurve::from_slice(&[f32::NAN, 13.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
                .unwrap()
                .coerced()
                .into_owned()
        );
        let in_range =
            EqCurve::from_slice(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
        assert!(matches!(in_range.coerced(), Cow::Borrowed(_)));
    }
}
