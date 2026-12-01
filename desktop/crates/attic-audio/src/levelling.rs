//! Port of playback/Levelling.kt, the gain arithmetic of playback/ReplayGain.kt and the per-sample
//! processing of playback/LevellingAudioProcessor.kt. Tag reading lives in the library crate; this
//! module takes the parsed gains as inputs.

use crate::effect::{AudioEffect, EffectParam};

/// A measured song: integrated loudness in LUFS and sample peak, 1.0 at full scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasuredLevel {
    pub lufs: f64,
    pub peak: Option<f64>,
}

/// Where a song sits for levelling: its album and number, so an album played in order is levelled as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelTrack {
    pub key: String,
    pub album_key: Option<String>,
    pub track_number: Option<i32>,
}

/// Gains a file's tags ask for, in dB against ReplayGain 2's reference of -18 LUFS. Peaks are linear,
/// 1.0 at full scale, and `None` when the tags don't give one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TagGain {
    pub track_gain_db: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub album_peak: Option<f32>,
}

impl TagGain {
    /// Whether neither a track nor an album gain was found.
    pub fn is_empty(&self) -> bool {
        self.track_gain_db.is_none() && self.album_gain_db.is_none()
    }
}

/// Every song is brought to this level, about where streaming services play.
pub const TARGET_LUFS: f32 = -14.0;
/// ReplayGain 2 and the tags written to it aim at this level.
pub const REPLAYGAIN_REFERENCE_LUFS: f32 = -18.0;
pub const MAX_BOOST_DB: f32 = 12.0;
pub const MAX_CUT_DB: f32 = 24.0;
/// Peaks stay this far under full scale, which leaves room for resampling.
pub const PEAK_CEILING_DB: f32 = -1.0;

/// Opus output gain is Q7.8 against -23 LUFS; ReplayGain's reference is 5 dB louder.
const R128_TO_REPLAYGAIN_DB: f32 = 5.0;

/// Gain for a song measured at `lufs`, kept under the ceiling for `peak`.
pub fn for_loudness(lufs: f64, peak: Option<f64>) -> f32 {
    let wanted = (TARGET_LUFS as f64 - lufs) as f32;
    clamp(wanted, peak.map(|value| value as f32))
}

/// Gain for a ReplayGain value, which is relative to -18 LUFS, moved to Attic's target.
pub fn for_replay_gain(gain_db: f32, peak: Option<f32>) -> f32 {
    clamp(gain_db + (TARGET_LUFS - REPLAYGAIN_REFERENCE_LUFS), peak)
}

/// Holds a gain inside the boost and cut limits, then lowers it until `peak` would land at the ceiling.
/// With no peak known, only cuts are allowed.
pub fn clamp(gain_db: f32, peak: Option<f32>) -> f32 {
    let ranged = gain_db.clamp(-MAX_CUT_DB, MAX_BOOST_DB);
    let headroom = match peak {
        Some(value) if value > 0.0 => PEAK_CEILING_DB - 20.0 * value.log10(),
        _ => 0.0,
    };
    ranged.min(headroom)
}

/// A gain in dB as a linear amplitude.
pub fn linear(gain_db: f32) -> f32 {
    10.0_f32.powf(gain_db / 20.0)
}

/// One loudness for an album, from its songs' loudness weighted by length: the level of the album
/// played through, so the songs keep the balance the album was mastered with. Each song is weighted
/// by at least one millisecond, so a zero-length entry still counts.
pub fn album_level(songs: &[(MeasuredLevel, i64)]) -> Option<MeasuredLevel> {
    let total = songs
        .iter()
        .fold(0_i64, |sum, (_, ms)| sum.saturating_add((*ms).max(1)));
    if songs.is_empty() || total <= 0 {
        return None;
    }
    let total_f = total as f64;
    let power: f64 = songs
        .iter()
        .map(|(level, ms)| 10.0_f64.powf(level.lufs / 10.0) * (*ms).max(1) as f64)
        .sum::<f64>()
        / total_f;
    let peak = if songs.iter().any(|(level, _)| level.peak.is_none()) {
        None
    } else {
        songs
            .iter()
            .filter_map(|(level, _)| level.peak)
            .reduce(f64::max)
    };
    Some(MeasuredLevel {
        lufs: 10.0 * power.log10(),
        peak,
    })
}

/// Whether two songs are an album played in order, which keeps them gapless and levels them as one.
pub fn album_run_follows(before: Option<&LevelTrack>, after: Option<&LevelTrack>) -> bool {
    let (Some(before), Some(after)) = (before, after) else {
        return false;
    };
    let (Some(album), Some(number)) = (&before.album_key, before.track_number) else {
        return false;
    };
    after.album_key.as_deref() == Some(album.as_str())
        && after.track_number == Some(number.wrapping_add(1))
}

/// The gain for `current`, or `None` to leave it at unity. Tags win over measurements, as they are
/// what the file's owner chose. When the song runs on from or into the next one on its album, the
/// album's gain is used, so no level step lands between them.
pub fn gain_db<F, G>(
    previous: Option<&LevelTrack>,
    current: &LevelTrack,
    next: Option<&LevelTrack>,
    tags: Option<&TagGain>,
    measured: F,
    album_measured: G,
) -> Option<f32>
where
    F: Fn(&str) -> Option<MeasuredLevel>,
    G: Fn(&str) -> Option<MeasuredLevel>,
{
    let in_album =
        album_run_follows(previous, Some(current)) || album_run_follows(Some(current), next);
    if let Some(tags) = tags {
        if in_album && let Some(gain) = tags.album_gain_db {
            return Some(for_replay_gain(gain, tags.album_peak.or(tags.track_peak)));
        }
        if let Some(gain) = tags.track_gain_db {
            return Some(for_replay_gain(gain, tags.track_peak));
        }
    }
    if in_album
        && let Some(album_key) = &current.album_key
        && let Some(level) = album_measured(album_key)
    {
        return Some(for_loudness(level.lufs, level.peak));
    }
    measured(&current.key).map(|level| for_loudness(level.lufs, level.peak))
}

/// The first `-6.48 dB`, `+1.2dB` or `-6,48 dB` style number in `value`, without its unit.
fn first_number(value: &str) -> Option<&str> {
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        if bytes[index] == b'+' || bytes[index] == b'-' {
            index += 1;
            if index == bytes.len() || !bytes[index].is_ascii_digit() {
                index = start + 1;
                continue;
            }
        } else if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index + 1 < bytes.len()
            && (bytes[index] == b'.' || bytes[index] == b',')
            && bytes[index + 1].is_ascii_digit()
        {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
        }
        return Some(&value[start..index]);
    }
    None
}

/// A tag's gain written as a decimal number of dB, with a comma or a point as the separator.
/// Returns `None` for garbage, values outside -60..60 dB and non-finite values.
pub fn decibels(value: &str) -> Option<f32> {
    let gain = first_number(value)?.replace(',', ".").parse::<f32>().ok()?;
    (gain.is_finite() && (-60.0..=60.0).contains(&gain)).then_some(gain)
}

/// A tag's linear peak, 1.0 at full scale. Returns `None` unless it is finite and in 0..100.
pub fn peak(value: &str) -> Option<f32> {
    let peak = first_number(value)?.replace(',', ".").parse::<f32>().ok()?;
    (peak.is_finite() && (0.0..100.0).contains(&peak) && peak > 0.0).then_some(peak)
}

/// An Opus `R128_*_GAIN` value in Q7.8, moved from -23 LUFS to ReplayGain's reference.
pub fn r128_gain(value: &str) -> Option<f32> {
    let raw = value.trim().parse::<i32>().ok()?;
    Some(raw as f32 / 256.0 + R128_TO_REPLAYGAIN_DB)
}

/// Sound Check: the first two words are each channel's level in thousandths, so the gain is
/// -10·log10(max/1000); words seven and eight are the channel peaks out of 32768. Sound Check's
/// reference is close enough to ReplayGain's that players treat the two alike.
pub fn sound_check(value: &str) -> Option<TagGain> {
    let words = value
        .split_whitespace()
        .filter_map(|word| i64::from_str_radix(word, 16).ok())
        .collect::<Vec<_>>();
    if words.len() < 10 {
        return None;
    }
    let level = words[0].max(words[1]);
    if level <= 0 {
        return None;
    }
    let gain = (-10.0_f64 * (level as f64 / 1000.0).log10()) as f32;
    if !(-60.0..=60.0).contains(&gain) {
        return None;
    }
    let peak_word = words[6].max(words[7]);
    let peak = (peak_word > 0).then(|| peak_word as f32 / 32768.0);
    Some(TagGain {
        track_gain_db: Some(gain),
        track_peak: peak,
        album_gain_db: None,
        album_peak: None,
    })
}

/// About 20 ms at 48 kHz: long enough not to click, short enough to sound immediate.
const RAMP_FRAMES: f32 = 1024.0;

/// Applies one song's levelling gain to interleaved f32 audio. A new song's gain starts at once;
/// a change while it plays ramps over [`RAMP_FRAMES`] frames so it never clicks. Samples are clamped
/// to full scale, which is the last guard before the equaliser and the output.
#[derive(Debug, Clone)]
pub struct LevellingEffect {
    /// The linear gain the signal is moving towards.
    target: f32,
    /// The linear gain applied to the current sample.
    applied: f32,
}

impl LevellingEffect {
    /// An effect for a new song: `gain_db` applies from its first sample. Use
    /// [`AudioEffect::set_param`] for changes while it plays.
    pub fn new(gain_db: f32) -> Self {
        let gain = linear(gain_db);
        Self {
            target: gain,
            applied: gain,
        }
    }

    /// The gain this voice is moving towards, in dB.
    pub fn gain_db(&self) -> f32 {
        20.0 * self.target.log10()
    }
}

impl Default for LevellingEffect {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl AudioEffect for LevellingEffect {
    fn configure(&mut self, _sample_rate: u32, _channels: usize) {}

    fn process(&mut self, frames: &mut [f32]) {
        if self.applied == 1.0 && self.target == 1.0 {
            return;
        }
        let step = (self.target - self.applied) / RAMP_FRAMES;
        let mut gain = self.applied;
        for sample in frames.iter_mut() {
            if gain != self.target {
                let next = gain + step;
                gain = if (step > 0.0 && next >= self.target) || (step < 0.0 && next <= self.target)
                {
                    self.target
                } else {
                    next
                };
            }
            *sample = (*sample * gain).clamp(-1.0, 1.0);
        }
        self.applied = gain;
    }

    /// A seek or a new song starts at the current gain, with no ramp from the old position.
    fn reset(&mut self) {
        self.applied = self.target;
    }

    fn set_param(&mut self, param: &EffectParam) {
        if let EffectParam::GainDb(gain_db) = param {
            self.target = linear(*gain_db);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn assert_db(expected: f32, actual: f32, tolerance: f32) {
        assert!(
            (expected - actual).abs() <= tolerance,
            "expected {expected} dB, got {actual} dB"
        );
    }

    #[test]
    fn loud_song_is_turned_down_to_the_target() {
        assert_db(-6.0, for_loudness(-8.0, Some(1.0)), 1e-4);
    }

    #[test]
    fn quiet_song_is_turned_up_when_its_peak_allows() {
        // -20 LUFS wants +6 dB; a peak at -10 dBFS leaves 9 dB below the -1 dB ceiling.
        assert_db(6.0, for_loudness(-20.0, Some(0.316)), 1e-3);
    }

    #[test]
    fn boost_stops_where_the_peak_would_pass_the_ceiling() {
        // A peak at -3 dBFS leaves 2 dB, so the +6 dB the loudness asks for is held to +2.
        assert_db(2.0, for_loudness(-20.0, Some(0.7079)), 1e-3);
    }

    #[test]
    fn a_song_that_already_peaks_at_full_scale_is_never_raised() {
        assert_db(-1.0, clamp(5.0, Some(1.0)), 1e-4);
    }

    #[test]
    fn without_a_peak_only_cuts_are_allowed() {
        assert_eq!(0.0, clamp(4.0, None));
        assert_eq!(-3.0, clamp(-3.0, None));
    }

    #[test]
    fn gain_stays_inside_its_range() {
        assert_eq!(MAX_BOOST_DB, clamp(40.0, Some(0.001)));
        assert_eq!(-MAX_CUT_DB, clamp(-40.0, Some(1.0)));
    }

    #[test]
    fn replay_gain_is_moved_from_minus18_to_the_target() {
        // A ReplayGain of -6 dB brings a song to -18 LUFS; Attic plays 4 dB louder than that.
        assert_db(-2.0, for_replay_gain(-6.0, Some(0.9)), 1e-4);
    }

    #[test]
    fn album_level_is_a_power_average_weighted_by_length() {
        let level = album_level(&[
            (
                MeasuredLevel {
                    lufs: -10.0,
                    peak: Some(0.9),
                },
                60_000,
            ),
            (
                MeasuredLevel {
                    lufs: -20.0,
                    peak: Some(0.5),
                },
                60_000,
            ),
        ])
        .unwrap();
        // Mean of 10^-1 and 10^-2 is 0.055, which is -12.6 LUFS: loud songs dominate, as they do to the ear.
        assert!((level.lufs + 12.596).abs() < 1e-3, "{}", level.lufs);
        assert_eq!(Some(0.9), level.peak);
    }

    #[test]
    fn an_empty_album_has_no_level() {
        assert!(album_level(&[]).is_none());
    }

    #[test]
    fn album_run_needs_the_same_album_and_the_next_number() {
        let one = LevelTrack {
            key: "a/1".into(),
            album_key: Some("album".into()),
            track_number: Some(1),
        };
        let two = LevelTrack {
            key: "a/2".into(),
            album_key: Some("album".into()),
            track_number: Some(2),
        };
        assert!(album_run_follows(Some(&one), Some(&two)));
        assert!(!album_run_follows(
            Some(&one),
            Some(&LevelTrack {
                key: "a/3".into(),
                album_key: Some("album".into()),
                track_number: Some(3),
            })
        ));
        assert!(!album_run_follows(
            Some(&one),
            Some(&LevelTrack {
                key: "b/2".into(),
                album_key: Some("other".into()),
                track_number: Some(2),
            })
        ));
        assert!(!album_run_follows(
            Some(&LevelTrack {
                key: "x".into(),
                album_key: None,
                track_number: Some(1),
            }),
            Some(&LevelTrack {
                key: "y".into(),
                album_key: None,
                track_number: Some(2),
            })
        ));
        assert!(!album_run_follows(
            Some(&LevelTrack {
                key: "x".into(),
                album_key: Some("album".into()),
                track_number: None,
            }),
            Some(&two)
        ));
        assert!(!album_run_follows(Some(&one), None));
    }

    fn level_track(key: &str, album: Option<&str>, number: Option<i32>) -> LevelTrack {
        LevelTrack {
            key: key.into(),
            album_key: album.map(str::to_owned),
            track_number: number,
        }
    }

    fn measured_level(lufs: f64) -> MeasuredLevel {
        MeasuredLevel {
            lufs,
            peak: Some(1.0),
        }
    }

    #[test]
    fn song_on_its_own_uses_its_own_level() {
        let measured = HashMap::from([
            ("a/1", measured_level(-8.0)),
            ("a/2", measured_level(-12.0)),
        ]);
        let albums = HashMap::from([("album", measured_level(-10.0))]);
        let gain = gain_db(
            None,
            &level_track("a/2", Some("album"), Some(2)),
            Some(&level_track("z", Some("zz"), Some(9))),
            None,
            |key| measured.get(key).copied(),
            |key| albums.get(key).copied(),
        );
        assert_db(-2.0, gain.unwrap(), 1e-4);
    }

    #[test]
    fn song_in_an_album_run_uses_the_album_level() {
        let measured = HashMap::from([
            ("a/1", measured_level(-8.0)),
            ("a/2", measured_level(-12.0)),
        ]);
        let albums = HashMap::from([("album", measured_level(-10.0))]);
        let gain = gain_db(
            Some(&level_track("a/1", Some("album"), Some(1))),
            &level_track("a/2", Some("album"), Some(2)),
            None,
            None,
            |key| measured.get(key).copied(),
            |key| albums.get(key).copied(),
        );
        assert_db(-4.0, gain.unwrap(), 1e-4);
    }

    #[test]
    fn tags_win_over_measurement() {
        let measured = HashMap::from([("a/2", measured_level(-12.0))]);
        let albums = HashMap::from([("album", measured_level(-10.0))]);
        let tags = TagGain {
            track_gain_db: Some(-3.0),
            track_peak: Some(0.5),
            album_gain_db: Some(-5.0),
            album_peak: Some(0.6),
        };
        let gain = gain_db(
            None,
            &level_track("a/2", Some("album"), Some(2)),
            None,
            Some(&tags),
            |key| measured.get(key).copied(),
            |key| albums.get(key).copied(),
        );
        assert_db(1.0, gain.unwrap(), 1e-4);
        // In an album run the album's tag is used.
        let gain = gain_db(
            Some(&level_track("a/1", Some("album"), Some(1))),
            &level_track("a/2", Some("album"), Some(2)),
            None,
            Some(&tags),
            |key| measured.get(key).copied(),
            |key| albums.get(key).copied(),
        );
        assert_db(-1.0, gain.unwrap(), 1e-4);
    }

    #[test]
    fn unmeasured_song_plays_at_unity() {
        let measured: HashMap<&str, MeasuredLevel> = HashMap::new();
        let albums: HashMap<&str, MeasuredLevel> = HashMap::new();
        assert!(
            gain_db(
                None,
                &level_track("new", None, None),
                None,
                None,
                |key| measured.get(key).copied(),
                |key| albums.get(key).copied(),
            )
            .is_none()
        );
    }

    #[test]
    fn reads_positive_gains_and_decimal_commas() {
        assert_db(1.5, decibels("+1.5dB").unwrap(), 1e-4);
        assert_db(-6.48, decibels("-6,48 dB").unwrap(), 1e-4);
        assert_db(3.0, decibels("3 dB").unwrap(), 0.0);
    }

    #[test]
    fn ignores_garbage() {
        assert_eq!(None, decibels("loud"));
        assert_eq!(None, decibels("-900 dB"));
        assert_eq!(None, decibels("NaN dB"));
        assert_eq!(None, decibels("Infinity dB"));
        assert_eq!(None, peak("0"));
        assert_eq!(None, peak("100"));
        assert_eq!(Some(1.0), peak("1.000000"));
    }

    #[test]
    fn reads_opus_r128_gain_against_minus23() {
        // -512 is -2 dB against -23 LUFS, which is +3 dB against ReplayGain's -18.
        assert_db(3.0, r128_gain("-512").unwrap(), 1e-4);
        assert_eq!(None, r128_gain("n/a"));
    }

    #[test]
    fn reads_sound_check() {
        // 0x2710 is 10000, ten times the reference 1000, so Sound Check asks for -10 dB;
        // the peak word 0x4000 is half scale.
        let gain = sound_check(
            " 00002710 00001F40 00006590 00004E20 00024CA8 00024CA8 00004000 00003000 00007E54 00007E54",
        )
        .unwrap();
        assert_db(-10.0, gain.track_gain_db.unwrap(), 1e-4);
        assert!((gain.track_peak.unwrap() - 0.5).abs() < 1e-6);
        assert_eq!(None, gain.album_gain_db);
    }

    #[test]
    fn sound_check_at_the_reference_is_unity() {
        let gain = sound_check(
            " 000003E8 000003E8 00000000 00000000 00000000 00000000 00008000 00008000 00000000 00000000",
        )
        .unwrap();
        assert_db(0.0, gain.track_gain_db.unwrap(), 1e-4);
        assert!((gain.track_peak.unwrap() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn short_sound_check_is_ignored() {
        assert!(sound_check("000003E8 000003E8").is_none());
        assert!(sound_check(" 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000").is_none());
    }

    fn run(effect: &mut LevellingEffect, input: &[f32]) -> Vec<f32> {
        let mut output = input.to_vec();
        effect.process(&mut output);
        output
    }

    // Desktop audio is interleaved f32 at full scale, so the Kotlin test's 16-bit values
    // are scaled here: 10_000 becomes 0.5 and 30_000 becomes 0.9.

    #[test]
    fn applies_the_songs_gain() {
        let mut effect = LevellingEffect::new(-6.0206);
        assert_eq!(vec![0.25, -0.25], run(&mut effect, &[0.5, -0.5]));
    }

    #[test]
    fn clamps_instead_of_wrapping_around() {
        let mut effect = LevellingEffect::new(6.0);
        let out = run(&mut effect, &[0.9, -0.9]);
        assert_eq!(1.0, out[0]);
        assert_eq!(-1.0, out[1]);
    }

    #[test]
    fn unmeasured_song_passes_through_unchanged() {
        let mut effect = LevellingEffect::default();
        assert_eq!(vec![0.1234, -0.4321], run(&mut effect, &[0.1234, -0.4321]));
    }

    #[test]
    fn switching_off_ramps_back_to_unity() {
        let mut effect = LevellingEffect::new(-6.0206);
        effect.set_param(&EffectParam::GainDb(0.0));
        let input = vec![0.5; 4096 * 2];
        let out = run(&mut effect, &input);
        // Starts at the old gain, glides, and ends at full level within the ramp.
        assert!((out[0] - 0.25).abs() <= 1e-3, "{}", out[0]);
        assert_eq!(0.5, out[out.len() - 1]);
    }

    #[test]
    fn a_new_song_starts_at_its_own_gain_after_a_seek() {
        let mut effect = LevellingEffect::new(0.0);
        effect.set_param(&EffectParam::GainDb(-6.0206));
        effect.reset();
        assert_eq!(vec![0.25, -0.25], run(&mut effect, &[0.5, -0.5]));
    }

    #[test]
    fn float_samples_are_levelled_and_clamped() {
        let mut effect = LevellingEffect::new(6.0206);
        let out = run(&mut effect, &[0.25, 0.75]);
        assert!((out[0] - 0.5).abs() < 1e-4);
        assert_eq!(1.0, out[1]);
    }

    #[test]
    fn a_ramp_survives_a_block_boundary() {
        let mut effect = LevellingEffect::new(-6.0206);
        effect.set_param(&EffectParam::GainDb(0.0));
        let first = run(&mut effect, &[0.5; 512]);
        let second = run(&mut effect, &[0.5; 4096]);
        assert!((first[0] - 0.25).abs() <= 1e-3);
        assert!(first[511] > 0.25 && first[511] < 0.5);
        assert_eq!(0.5, second[second.len() - 1]);
    }

    #[test]
    fn unrelated_params_are_ignored() {
        let mut effect = LevellingEffect::new(-6.0206);
        effect.set_param(&EffectParam::EqGains(None));
        assert_eq!(vec![0.25], run(&mut effect, &[0.5]));
    }
}
