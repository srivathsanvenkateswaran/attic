//! The parsing cases from app/src/test/.../ReplayGainTagsTest.kt.

use attic_library::tags::ReplayGainTags;

fn fields(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn reads_replay_gain_fields_whatever_their_case() {
    let gain = ReplayGainTags::parse(&fields(&[
        ("REPLAYGAIN_TRACK_GAIN", "-6.48 dB"),
        ("replaygain_track_peak", "0.988312"),
        ("ReplayGain_Album_Gain", "-7.10 dB"),
        ("REPLAYGAIN_ALBUM_PEAK", "1.000000"),
    ]))
    .unwrap();
    assert_eq!(gain.track_gain_db, Some(-6.48));
    assert_eq!(gain.track_peak, Some(0.988312));
    assert_eq!(gain.album_gain_db, Some(-7.1));
    assert_eq!(gain.album_peak, Some(1.0));
}

#[test]
fn reads_positive_gains_and_decimal_commas() {
    assert_eq!(ReplayGainTags::decibels("+1.5dB"), Some(1.5));
    assert_eq!(ReplayGainTags::decibels("-6,48 dB"), Some(-6.48));
    assert_eq!(ReplayGainTags::decibels("3 dB"), Some(3.0));
}

#[test]
fn ignores_garbage() {
    assert_eq!(ReplayGainTags::decibels("loud"), None);
    assert_eq!(ReplayGainTags::decibels("-900 dB"), None);
    assert_eq!(ReplayGainTags::decibels("NaN"), None);
    assert!(ReplayGainTags::parse(&fields(&[("REPLAYGAIN_TRACK_GAIN", "n/a")])).is_none());
    assert!(ReplayGainTags::parse(&[]).is_none());
}

#[test]
fn peaks_are_positive_and_below_full_scale_times_hundred() {
    assert_eq!(
        ReplayGainTags::parse(&fields(&[("REPLAYGAIN_TRACK_PEAK", "1.5")])),
        None
    );
    let gain = ReplayGainTags::parse(&fields(&[
        ("REPLAYGAIN_TRACK_GAIN", "-1 dB"),
        ("REPLAYGAIN_TRACK_PEAK", "0"),
    ]))
    .unwrap();
    assert_eq!(gain.track_peak, None);
}

#[test]
fn reads_opus_r128_gain_against_minus_23() {
    let gain = ReplayGainTags::parse(&fields(&[("R128_TRACK_GAIN", "-512")])).unwrap();
    assert_eq!(gain.track_gain_db, Some(3.0));
    assert_eq!(gain.track_peak, None);
}

#[test]
fn replay_gain_wins_over_sound_check() {
    let gain = ReplayGainTags::parse(&fields(&[
        (
            "iTunNORM",
            " 000003E8 000003E8 00000000 00000000 00000000 00000000 00007FFF 00007FFF 00000000 00000000",
        ),
        ("replaygain_track_gain", "-2.00 dB"),
    ]))
    .unwrap();
    assert_eq!(gain.track_gain_db, Some(-2.0));
}

#[test]
fn reads_sound_check() {
    let gain = ReplayGainTags::parse(&fields(&[(
        "iTunNORM",
        " 00002710 00001F40 00006590 00004E20 00024CA8 00024CA8 00004000 00003000 00007E54 00007E54",
    )]))
    .unwrap();
    assert_eq!(gain.track_gain_db, Some(-10.0));
    assert_eq!(gain.track_peak, Some(0.5));
    assert_eq!(gain.album_gain_db, None);
}

#[test]
fn shorts_sound_check_and_bad_levels_are_ignored() {
    assert!(ReplayGainTags::parse(&fields(&[("iTunNORM", "000003E8 000003E8")])).is_none());
    assert!(ReplayGainTags::sound_check(
        "00000000 00000000 00000000 00000000 00000000 00000000 00008000 00008000 00000000 00000000"
    )
    .is_none());
}

#[test]
fn reads_the_names_id3_mp4_and_vorbis_use() {
    let id3 = ReplayGainTags::parse(&fields(&[
        ("REPLAYGAIN_TRACK_GAIN", "-4.20 dB"),
        ("REPLAYGAIN_TRACK_PEAK", "0.9"),
    ]))
    .unwrap();
    assert_eq!(id3.track_gain_db, Some(-4.2));
    assert_eq!(id3.track_peak, Some(0.9));

    let mp4 = ReplayGainTags::parse(&fields(&[(
        "----:com.apple.iTunes:replaygain_track_gain",
        "-8.01 dB",
    )]))
    .unwrap();
    assert_eq!(mp4.track_gain_db, Some(-8.01));

    let vorbis = ReplayGainTags::parse(&fields(&[
        ("replaygain_album_gain", "-9.5 dB"),
        ("REPLAYGAIN_TRACK_GAIN", "-9 dB"),
    ]))
    .unwrap();
    assert_eq!(vorbis.track_gain_db, Some(-9.0));
    assert_eq!(vorbis.album_gain_db, Some(-9.5));
}

#[test]
fn first_value_with_a_name_wins() {
    let gain = ReplayGainTags::parse(&fields(&[
        ("replaygain_track_gain", "-1 dB"),
        ("REPLAYGAIN_TRACK_GAIN", "n/a"),
    ]))
    .unwrap();
    assert_eq!(gain.track_gain_db, Some(-1.0));
}
