//! Port of playback/CrossfadePlan.kt and playback/TransitionPlanner.kt, with the equal-power fade
//! curves from playback/CrossfadeController.kt. Planning is arithmetic on stored analysis; the
//! players and the tail's alignment live above this crate.

use attic_core::records::SongTransitions;

use crate::engine::TransitionPlan;
use crate::levelling::{LevelTrack, album_run_follows};

/// What happens between two songs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransitionMode {
    /// The next song starts when this one ends.
    #[default]
    Off,
    /// A fixed fade over the crossfade length.
    Crossfade,
    /// Planned from each song's analysis, falling back to a fixed fade for songs without it.
    Smart,
}

/// The fixed crossfade's length and the timing every transition shares.
/// The tail starts this long before the fade, to line up with the main voice while silent:
/// a second for positions to settle after a seek, 750 ms of readings, a nudge of up to five
/// seconds, then a second at normal speed and another set of readings.
pub const ARM_LEAD_MS: i64 = 10_000;
/// With less than this left before the fade there isn't time to line up, so the song just ends.
pub const MIN_ARM_MS: i64 = 1_500;
/// A fade shorter than this sounds like a glitch rather than a blend.
pub const MIN_FADE_MS: i64 = 1_000;

/// The crossfade lengths offered, in seconds.
pub const LENGTH_CHOICES: [i32; 6] = [2, 4, 6, 8, 10, 12];
pub const DEFAULT_LENGTH_SECONDS: i32 = 6;

/// Positions measured from a decode this far from the player's length aren't trusted for that song.
pub const MAX_LENGTH_MISMATCH_MS: i64 = 1_500;
/// Tempos further apart than this, after folding half and double time, are never lined up.
pub const MAX_TEMPO_GAP: f64 = 0.06;
/// The most the beats may drift apart at either end of an aligned overlap.
pub const DRIFT_BUDGET_MS: f64 = 40.0;
pub const MIN_ALIGNED_MS: i64 = 1_500;

const LENGTHS_MS: [i64; 9] = [
    1_000, 1_500, 2_000, 3_000, 4_000, 6_000, 8_000, 10_000, 12_000,
];
const STEP_MS: i64 = 500;
const SAMPLE_MS: i64 = 250;
const EARLIEST_BEFORE_OUTRO_MS: i64 = 4_000;
const ENTRY_MARGIN_MS: i64 = 20;
const ENERGY_BLOCK_MS: i64 = 500;
const ENERGY_BLOCKS: usize = 60;
/// A level below 12 dB under the songs' reference is dead air.
const DEAD_POWER: f64 = 0.063_095_734_448_019_33;
const W_CLASH: f64 = 2.0;
const W_LOST: f64 = 3.0;
const W_DEAD: f64 = 1.5;
/// Score every candidate over the same stretch, ending this long after the outgoing song.
const AFTER_END_MS: i64 = 6_000;
/// A score table this long covers far more of a song than any candidate uses.
const MAX_SCORING_SAMPLES: usize = 2_000;
const ALIGNED_COST_SLACK: f64 = 1.3;
const ALIGNED_COST_EXTRA: f64 = 0.2;
const MIN_CONFIDENCE: f32 = 0.35;

/// What to do at the current position while waiting for a fade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Nothing to do for `ms`; then ask again.
    Wait { ms: i64 },
    /// Start the tail player now.
    Arm,
    /// The fade is due, or nearly, with no time to line up: let the song end as it would.
    TooLate,
}

/// The fade into the next song, in ms, or 0 for none. None when the setting is off, there is no
/// next song, repeat-one is on, the sleep timer stops at the end of this song, or the two are
/// consecutive songs of one album, which stay gapless. A fade is never more than a third of either
/// song, so a short interlude isn't swallowed by it.
#[allow(clippy::too_many_arguments)]
pub fn fade_ms(
    setting_seconds: i32,
    current: Option<&LevelTrack>,
    next: Option<&LevelTrack>,
    current_duration_ms: i64,
    next_duration_ms: Option<i64>,
    repeat_one: bool,
    stops_after_this_song: bool,
) -> i64 {
    fade_with_flags(
        setting_seconds,
        next.is_some(),
        album_run_follows(current, next),
        current_duration_ms,
        next_duration_ms,
        repeat_one,
        stops_after_this_song,
    )
}

/// [`fade_ms`] for a player that already knows whether a next song exists and whether the two are
/// consecutive tracks of one album played in order.
#[allow(clippy::too_many_arguments)]
pub fn fade_with_flags(
    setting_seconds: i32,
    has_next: bool,
    album_run: bool,
    current_duration_ms: i64,
    next_duration_ms: Option<i64>,
    repeat_one: bool,
    stops_after_this_song: bool,
) -> i64 {
    if setting_seconds <= 0 || !has_next || repeat_one || stops_after_this_song {
        return 0;
    }
    if current_duration_ms <= 0 || album_run {
        return 0;
    }
    let mut fade = i64::from(setting_seconds).saturating_mul(1_000);
    fade = fade.min(current_duration_ms / 3);
    if let Some(next_ms) = next_duration_ms
        && next_ms > 0
    {
        fade = fade.min(next_ms / 3);
    }
    if fade < MIN_FADE_MS { 0 } else { fade }
}

/// What to do at `position_ms` for a fade that starts at `fade_start_ms`.
pub fn step(position_ms: i64, fade_start_ms: i64) -> Step {
    let until_fade = fade_start_ms.saturating_sub(position_ms);
    if until_fade < MIN_ARM_MS {
        Step::TooLate
    } else if until_fade > ARM_LEAD_MS {
        Step::Wait {
            ms: until_fade - ARM_LEAD_MS,
        }
    } else {
        Step::Arm
    }
}

/// The outgoing song's gain at a point of the overlap, from 0 to 1. Equal power with
/// [`incoming_gain`]: the two squared gains always add up to one.
pub fn outgoing_gain(progress: f32) -> f32 {
    let clamped = progress.clamp(0.0, 1.0) as f64;
    ((clamped * std::f64::consts::PI) / 2.0).cos() as f32
}

/// The incoming song's gain at a point of the overlap, from 0 to 1.
pub fn incoming_gain(progress: f32) -> f32 {
    let clamped = progress.clamp(0.0, 1.0) as f64;
    ((clamped * std::f64::consts::PI) / 2.0).sin() as f32
}

/// The outgoing song's volume, the name CrossfadePlan.kt uses.
pub fn outgoing_volume(progress: f32) -> f32 {
    outgoing_gain(progress)
}

/// The incoming song's volume, the name CrossfadePlan.kt uses.
pub fn incoming_volume(progress: f32) -> f32 {
    incoming_gain(progress)
}

/// A beat grid: `bpm`, one beat at `beat_ms`, and the confidence in the reading. The others are
/// `beat_ms + k × 60000 / bpm`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    pub bpm: f64,
    pub beat_ms: i64,
    pub confidence: f32,
}

impl Beat {
    /// The time between beats, in ms.
    pub fn period_ms(&self) -> f64 {
        60_000.0 / self.bpm
    }
}

/// The tempo ratio after folding half and double time into 0.75..1.5 around 1, or `None` if a
/// beat is missing or either reading lacks confidence.
pub fn tempo_ratio(out: Option<&Beat>, incoming: Option<&Beat>) -> Option<f64> {
    let (out, incoming) = (out?, incoming?);
    if out.confidence < MIN_CONFIDENCE || incoming.confidence < MIN_CONFIDENCE {
        return None;
    }
    let mut ratio = incoming.bpm / out.bpm;
    if !ratio.is_finite() || ratio <= 0.0 {
        return None;
    }
    while ratio > 1.5 {
        ratio /= 2.0;
    }
    while ratio < 0.75 {
        ratio *= 2.0;
    }
    Some(ratio)
}

/// How the overlap was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The Crossfade setting: the last `fade_ms` of the song.
    Fixed,
    /// Planned from both songs' analysis, or the outgoing one's.
    Smart,
    /// Smart, but the outgoing song has no usable analysis, so it fades like `Fixed`.
    SmartFallback,
}

/// One planned move from the song playing into the next. `fade_start_ms` is in the outgoing song,
/// where the tail takes it over; `incoming_start_ms` is where the main voice enters the next song.
/// Over `fade_ms` the two cross on equal-power curves.
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub fade_start_ms: i64,
    pub fade_ms: i64,
    pub incoming_start_ms: i64,
    pub kind: Kind,
    pub beat_aligned: bool,
    pub out_bpm: Option<f64>,
    pub in_bpm: Option<f64>,
    /// The worst the two beat grids drift apart over the overlap, from the gap between their tempos.
    pub expected_drift_ms: i64,
}

impl Transition {
    /// The engine's view of the plan, without the reporting fields.
    pub fn to_plan(&self) -> TransitionPlan {
        TransitionPlan {
            start_in_current_ms: self.fade_start_ms,
            overlap_ms: self.fade_ms,
            start_in_next_ms: self.incoming_start_ms,
        }
    }
}

/// Plans transitions. Smart planning searches overlaps of a few fixed lengths and start points
/// around the outgoing song's outro, scoring each by how the two songs' level curves mix, then lines
/// the beats up at the overlap's middle when the tempos allow.
#[allow(clippy::too_many_arguments)]
pub fn plan(
    mode: TransitionMode,
    length_seconds: i32,
    current: Option<&LevelTrack>,
    next: Option<&LevelTrack>,
    current_duration_ms: i64,
    next_duration_ms: Option<i64>,
    repeat_one: bool,
    stops_after_this_song: bool,
    outgoing: Option<&SongTransitions>,
    incoming: Option<&SongTransitions>,
) -> Option<TransitionPlan> {
    plan_detail(
        mode,
        length_seconds,
        current,
        next,
        current_duration_ms,
        next_duration_ms,
        repeat_one,
        stops_after_this_song,
        outgoing,
        incoming,
    )
    .map(|transition| transition.to_plan())
}

/// [`plan`] with the kind, beats and drift the player reports. None means no transition: the mode
/// is off, there is no next song, repeat-one is on, the sleep timer stops at the end of this song,
/// or the two are consecutive songs of one album, which stay gapless.
#[allow(clippy::too_many_arguments)]
pub fn plan_detail(
    mode: TransitionMode,
    length_seconds: i32,
    current: Option<&LevelTrack>,
    next: Option<&LevelTrack>,
    current_duration_ms: i64,
    next_duration_ms: Option<i64>,
    repeat_one: bool,
    stops_after_this_song: bool,
    outgoing: Option<&SongTransitions>,
    incoming: Option<&SongTransitions>,
) -> Option<Transition> {
    plan_with_flags(
        mode,
        length_seconds,
        next.is_some(),
        album_run_follows(current, next),
        current_duration_ms,
        next_duration_ms,
        repeat_one,
        stops_after_this_song,
        outgoing,
        incoming,
    )
}

/// [`plan_detail`] for a player that already knows whether a next song exists and whether the two
/// are consecutive tracks of one album played in order. Analysis from a decode of a different
/// length is ignored.
#[allow(clippy::too_many_arguments)]
pub fn plan_with_flags(
    mode: TransitionMode,
    length_seconds: i32,
    has_next: bool,
    album_run: bool,
    current_duration_ms: i64,
    next_duration_ms: Option<i64>,
    repeat_one: bool,
    stops_after_this_song: bool,
    outgoing: Option<&SongTransitions>,
    incoming: Option<&SongTransitions>,
) -> Option<Transition> {
    if mode == TransitionMode::Off {
        return None;
    }
    let fixed = fade_with_flags(
        length_seconds,
        has_next,
        album_run,
        current_duration_ms,
        next_duration_ms,
        repeat_one,
        stops_after_this_song,
    );
    if mode == TransitionMode::Crossfade {
        return (fixed > 0).then(|| Transition::fixed(current_duration_ms, fixed));
    }
    // Smart turns off for the same reasons a fixed fade does; only its length differs.
    if !has_next || repeat_one || stops_after_this_song || current_duration_ms <= 0 || album_run {
        return None;
    }
    let out = outgoing.filter(|level| trusted(level, current_duration_ms));
    let into = incoming.filter(|level| {
        next_duration_ms.is_none_or(|duration| duration <= 0 || trusted(level, duration))
    });
    let Some(out) = out else {
        return (fixed > 0).then(|| {
            let mut transition = Transition::fixed(current_duration_ms, fixed);
            transition.kind = Kind::SmartFallback;
            transition
        });
    };
    smart(out, into, current_duration_ms, next_duration_ms)
}

impl Transition {
    fn fixed(duration_ms: i64, fade_ms: i64) -> Self {
        Self {
            fade_start_ms: duration_ms - fade_ms,
            fade_ms,
            incoming_start_ms: 0,
            kind: Kind::Fixed,
            beat_aligned: false,
            out_bpm: None,
            in_bpm: None,
            expected_drift_ms: 0,
        }
    }
}

fn trusted(analysis: &SongTransitions, duration_ms: i64) -> bool {
    analysis
        .decoded_ms
        .is_some_and(|decoded| decoded.abs_diff(duration_ms) <= MAX_LENGTH_MISMATCH_MS as u64)
}

fn audio_start(analysis: &SongTransitions) -> i64 {
    analysis.audio_start_ms.unwrap_or(0).max(0)
}

fn audio_end(analysis: &SongTransitions, duration_ms: i64) -> i64 {
    analysis.audio_end_ms.unwrap_or(duration_ms).max(0)
}

fn intro_beat(analysis: &SongTransitions) -> Option<Beat> {
    beat(
        analysis.intro_bpm,
        analysis.intro_beat_ms,
        analysis.intro_beat_confidence,
    )
}

fn outro_beat(analysis: &SongTransitions) -> Option<Beat> {
    beat(
        analysis.outro_bpm,
        analysis.outro_beat_ms,
        analysis.outro_beat_confidence,
    )
}

fn beat(bpm: Option<f64>, beat_ms: Option<i64>, confidence: Option<f32>) -> Option<Beat> {
    match (bpm, beat_ms, confidence) {
        (Some(bpm), Some(beat_ms), Some(confidence)) if bpm.is_finite() && bpm > 0.0 => {
            Some(Beat {
                bpm,
                beat_ms,
                confidence,
            })
        }
        _ => None,
    }
}

/// Java's `Math.round(double)` and Kotlin's `roundToLong`: floor of the value plus a half.
fn java_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

/// The outgoing song's power relative to its reference at `at_ms`: full before its last 30 s,
/// nothing after its end.
fn outgoing_power(analysis: &SongTransitions, at_ms: i64, end_ms: i64) -> f64 {
    if at_ms >= end_ms {
        return 0.0;
    }
    let curve_start = end_ms.saturating_sub(ENERGY_BLOCK_MS * ENERGY_BLOCKS as i64);
    if at_ms < curve_start {
        return 1.0;
    }
    let block = (at_ms - curve_start) / ENERGY_BLOCK_MS;
    power(analysis.outro_energy.as_deref(), block)
}

/// The incoming song's power at its own position `at_ms`. Without analysis it is full from the start.
fn incoming_power(analysis: Option<&SongTransitions>, at_ms: i64) -> f64 {
    let Some(analysis) = analysis else {
        return 1.0;
    };
    let start = audio_start(analysis);
    if at_ms < start {
        return 0.0;
    }
    let block = (at_ms - start) / ENERGY_BLOCK_MS;
    if block >= ENERGY_BLOCKS as i64 {
        return 1.0;
    }
    power(analysis.intro_energy.as_deref(), block)
}

/// One half-second block of an energy curve, in dB under the reference. A missing block, or a
/// record without the curve, counts as full level.
fn power(curve: Option<&[u8]>, block: i64) -> f64 {
    match curve {
        Some(curve) if block >= 0 && (block as usize) < curve.len() => {
            10.0_f64.powf(-((curve[block as usize] as i32 & 0xFF) as f64) / 20.0)
        }
        _ => 1.0,
    }
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    start: i64,
    length: i64,
    cost: f64,
}

impl Candidate {
    /// Lower cost wins; ties go to the shorter overlap, then the later start.
    fn beats(&self, other: &Candidate) -> bool {
        if self.cost < other.cost - 1e-9 {
            true
        } else if self.cost > other.cost + 1e-9 {
            false
        } else if self.length != other.length {
            self.length < other.length
        } else {
            self.start > other.start
        }
    }
}

/// Scores candidates on a 250 ms grid. `out_power` is the outgoing song's power at each grid step;
/// `in_power` the incoming song's at each step after it starts.
struct Scorer<'a> {
    out_power: &'a [f64],
    in_power: &'a [f64],
    end_index: usize,
}

impl Scorer<'_> {
    fn cost(&self, start_index: usize, gain_out: &[f64]) -> f64 {
        let dt = SAMPLE_MS as f64 / 1000.0;
        let steps = gain_out.len();
        let mut clash = 0.0;
        let mut lost = 0.0;
        let mut dead = 0.0;
        for (i, &out_power) in self.out_power.iter().enumerate() {
            let k = i as i64 - start_index as i64;
            if k < 0 {
                dead += deficit(out_power);
            } else if (k as usize) < steps {
                let k = k as usize;
                let gain = gain_out[k];
                let gain_in = 1.0 - gain;
                let in_power = self.in_power.get(k).copied().unwrap_or(1.0);
                clash += (out_power * gain).min(in_power * gain_in);
                lost += out_power * gain_in + in_power * gain;
                dead += deficit(out_power * gain + in_power * gain_in);
            } else {
                if i < self.end_index {
                    lost += out_power;
                }
                let index = (k as usize).min(self.in_power.len() - 1);
                dead += deficit(self.in_power[index]);
            }
        }
        (W_CLASH * clash + W_LOST * lost + W_DEAD * dead) * dt
    }
}

fn deficit(power: f64) -> f64 {
    if power >= DEAD_POWER {
        0.0
    } else {
        (DEAD_POWER - power) / DEAD_POWER
    }
}

/// The overlap with the lowest cost. Every candidate is scored over the same stretch of listening,
/// with the two level curves mixed through the equal-power ramps. Clash is the power of whichever
/// song is quieter at each moment, lost is music the fade takes away, and dead air is what the
/// listener hears more than 12 dB under the reference.
fn smart(
    out: &SongTransitions,
    into: Option<&SongTransitions>,
    duration_ms: i64,
    next_duration_ms: Option<i64>,
) -> Option<Transition> {
    let out_end = audio_end(out, duration_ms);
    let end = out_end.min(duration_ms);
    let entry = into.map_or(0, |song| (audio_start(song) - ENTRY_MARGIN_MS).max(0));
    let next_length = next_duration_ms.filter(|&duration| duration > 0);
    let mut max_length = duration_ms / 3;
    if let Some(next) = next_length {
        max_length = max_length.min(next / 3);
        max_length = max_length.min(next.saturating_sub(entry));
    }
    let earliest = audio_start(out).max(
        out.outro_start_ms
            .unwrap_or(out_end)
            .max(0)
            .saturating_sub(EARLIEST_BEFORE_OUTRO_MS),
    );
    // The scoring grid, laid so the song's end falls on it. Saturating arithmetic and a cap keep a
    // corrupt stored position from allocating an enormous score table.
    let window_start = end.saturating_sub(
        ((end.saturating_sub(earliest.min(end.saturating_sub(LENGTHS_MS[0]))))
            .saturating_add(SAMPLE_MS - 1)
            / SAMPLE_MS)
            .saturating_mul(SAMPLE_MS),
    );
    let samples = (end
        .saturating_add(AFTER_END_MS)
        .saturating_sub(window_start)
        / SAMPLE_MS)
        .clamp(0, MAX_SCORING_SAMPLES as i64) as usize;
    let out_power = (0..samples)
        .map(|i| {
            outgoing_power(
                out,
                window_start
                    .saturating_add(i as i64 * SAMPLE_MS)
                    .saturating_add(SAMPLE_MS / 2),
                out_end,
            )
        })
        .collect::<Vec<_>>();
    let in_power = (0..=samples)
        .map(|i| {
            incoming_power(
                into,
                entry
                    .saturating_add(i as i64 * SAMPLE_MS)
                    .saturating_add(SAMPLE_MS / 2),
            )
        })
        .collect::<Vec<_>>();
    let scorer = Scorer {
        out_power: &out_power,
        in_power: &in_power,
        end_index: ((end - window_start) / SAMPLE_MS) as usize,
    };

    let chosen = search(out, max_length, &scorer, window_start, earliest, end)?;
    let out_beat = outro_beat(out);
    let in_beat = into.and_then(intro_beat);
    let plain = Transition {
        fade_start_ms: chosen.start,
        fade_ms: chosen.length,
        incoming_start_ms: entry,
        kind: Kind::Smart,
        beat_aligned: false,
        out_bpm: out_beat.map(|beat| beat.bpm),
        in_bpm: in_beat.map(|beat| beat.bpm),
        expected_drift_ms: 0,
    };
    // Lining the beats up limits the overlap to what the tempo gap allows. The best overlap within
    // that limit is used if it costs little more than the best overall; otherwise the beats stay
    // as they fall.
    let Some(budget) = alignable_length(out_beat.as_ref(), in_beat.as_ref()) else {
        return Some(plain);
    };
    if budget >= chosen.length {
        return Some(align(&plain, out, into, end, next_length).unwrap_or(plain));
    }
    let Some(within) = search(
        out,
        max_length.min(budget),
        &scorer,
        window_start,
        earliest,
        end,
    ) else {
        return Some(plain);
    };
    if within.cost > chosen.cost * ALIGNED_COST_SLACK + ALIGNED_COST_EXTRA {
        return Some(plain);
    }
    let shorter = Transition {
        fade_start_ms: within.start,
        fade_ms: within.length,
        ..plain.clone()
    };
    Some(align(&shorter, out, into, end, next_length).unwrap_or(plain))
}

fn search(
    out: &SongTransitions,
    longest: i64,
    scorer: &Scorer<'_>,
    window_start: i64,
    earliest: i64,
    end: i64,
) -> Option<Candidate> {
    let audio_start = audio_start(out);
    let mut best: Option<Candidate> = None;
    for &length in &LENGTHS_MS {
        if length > longest {
            break;
        }
        let latest = end - length;
        if latest < audio_start {
            break;
        }
        let steps = (length / SAMPLE_MS) as usize;
        if steps == 0 {
            continue;
        }
        let gain_out = (0..steps)
            .map(|i| {
                let cosine = ((i as f64 + 0.5) / steps as f64 * std::f64::consts::PI / 2.0).cos();
                cosine * cosine
            })
            .collect::<Vec<_>>();
        let lower = window_start.max(earliest.min(latest));
        let mut start = latest - ((latest - lower) / STEP_MS) * STEP_MS;
        while start <= latest {
            let cost = scorer.cost(((start - window_start) / SAMPLE_MS) as usize, &gain_out);
            let candidate = Candidate {
                start,
                length,
                cost,
            };
            if best.as_ref().is_none_or(|current| candidate.beats(current)) {
                best = Some(candidate);
            }
            start = match start.checked_add(STEP_MS) {
                Some(next) => next,
                None => break,
            };
        }
    }
    best
}

/// The longest overlap whose beats stay within the drift budget once lined up, or `None` if they
/// can't be.
fn alignable_length(out: Option<&Beat>, incoming: Option<&Beat>) -> Option<i64> {
    let ratio = tempo_ratio(out, incoming)?;
    let gap = (1.0 - ratio).abs();
    if gap > MAX_TEMPO_GAP {
        return None;
    }
    let length = if gap < 1e-6 {
        i64::MAX
    } else {
        (2.0 * DRIFT_BUDGET_MS / gap) as i64
    };
    (length >= MIN_ALIGNED_MS).then_some(length)
}

/// Moves the overlap so a beat of each song falls on its middle: each end moves by at most half a
/// beat. `None` when the tempos don't allow it or the overlap is longer than the drift budget.
fn align(
    plan: &Transition,
    out: &SongTransitions,
    into: Option<&SongTransitions>,
    end: i64,
    next_length: Option<i64>,
) -> Option<Transition> {
    let out_beat = outro_beat(out)?;
    let in_beat = into.and_then(intro_beat)?;
    let ratio = tempo_ratio(Some(&out_beat), Some(&in_beat))?;
    let gap = (1.0 - ratio).abs();
    if gap > MAX_TEMPO_GAP {
        return None;
    }
    let budget = if gap < 1e-6 {
        i64::MAX
    } else {
        (2.0 * DRIFT_BUDGET_MS / gap) as i64
    };
    let length = plan.fade_ms;
    if length > budget || length < MIN_ALIGNED_MS {
        return None;
    }
    let half = length as f64 / 2.0;
    let out_period = out_beat.period_ms();
    let in_period = in_beat.period_ms();
    let middle_out = plan.fade_start_ms as f64 + plan.fade_ms as f64 / 2.0;
    let middle_in = plan.incoming_start_ms as f64 + plan.fade_ms as f64 / 2.0;
    let mut beat_out = out_beat.beat_ms as f64
        + java_round((middle_out - out_beat.beat_ms as f64) / out_period) as f64 * out_period;
    let mut beat_in = in_beat.beat_ms as f64
        + java_round((middle_in - in_beat.beat_ms as f64) / in_period) as f64 * in_period;
    while beat_out + half > end as f64 {
        beat_out -= out_period;
    }
    while beat_in - half < 0.0 {
        beat_in += in_period;
    }
    let fade_start = (beat_out - half).floor() as i64;
    let entry = (beat_in - half).floor() as i64;
    if fade_start < audio_start(out) || fade_start.saturating_add(length) > end {
        return None;
    }
    if next_length.is_some_and(|duration| entry.saturating_add(length) > duration) {
        return None;
    }
    Some(Transition {
        fade_start_ms: fade_start,
        fade_ms: length,
        incoming_start_ms: entry,
        beat_aligned: true,
        expected_drift_ms: java_round(half * gap),
        ..plan.clone()
    })
}

/// Verdict from a set of position readings while lining up the silent tail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    NeedMore,
    Aligned,
    /// Too far out to nudge: seek the tail again, using the learned lead.
    Reseek,
    /// Play the silent tail at `speed` for `for_ms`, then at normal speed, then measure again.
    Nudge {
        speed: f32,
        for_ms: i64,
    },
}

const MAX_LEAD_MS: i64 = 2_000;
/// How much faster or slower than normal the silent tail plays while it catches up.
pub const NUDGE_RATE: f32 = 0.08;
/// Further out than this a nudge would take more than five seconds, so the tail seeks instead.
pub const MAX_NUDGE_MS: i64 = 400;
/// A nudge gains a little more than its length says, as the speed change takes effect and then
/// unwinds through the audio already buffered.
pub const NUDGE_GAIN: f32 = 0.85;

/// Lines the tail player up with the main one. Position readings from a player that has just
/// started jump about, so it takes the median of several. A seek can't do the fine work: the same
/// seek can land anywhere from 140 to 450 ms late, so the tail is seeked once, close, and then
/// played slightly slow or fast, while still silent, until it is level.
pub struct TailAlignment {
    tolerance_ms: i64,
    readings_needed: usize,
    lead_ms: i64,
    last_median_ms: i64,
    readings: Vec<i64>,
    after_seek: bool,
}

impl TailAlignment {
    /// The default tolerance of 20 ms and nine readings, half a second of position reports.
    pub fn new() -> Self {
        Self::with_params(20, 9)
    }

    /// A custom tolerance and number of readings.
    pub fn with_params(tolerance_ms: i64, readings_needed: usize) -> Self {
        Self {
            tolerance_ms,
            readings_needed: readings_needed.max(1),
            lead_ms: 80,
            last_median_ms: 0,
            readings: Vec::new(),
            after_seek: true,
        }
    }

    /// How far ahead of the main player's position to seek the tail. Learned as it goes.
    pub fn lead_ms(&self) -> i64 {
        self.lead_ms
    }

    /// The median of the last full set of readings.
    pub fn last_median_ms(&self) -> i64 {
        self.last_median_ms
    }

    /// The position to seek the tail to.
    pub fn seek_target(&self, main_position_ms: i64) -> i64 {
        main_position_ms.saturating_add(self.lead_ms)
    }

    /// Starts a new set of readings after a seek.
    pub fn reset(&mut self) {
        self.readings.clear();
        self.after_seek = true;
    }

    /// Starts a new set of readings after a nudge, with no seek in between.
    pub fn remeasure(&mut self) {
        self.readings.clear();
        self.after_seek = false;
    }

    /// `difference_ms` is the tail's position minus the main player's, read at the same moment.
    pub fn record(&mut self, difference_ms: i64) -> Verdict {
        self.readings.push(difference_ms);
        if self.readings.len() < self.readings_needed {
            return Verdict::NeedMore;
        }
        self.readings.sort_unstable();
        let median = self.readings[self.readings.len() / 2];
        self.last_median_ms = median;
        self.readings.clear();
        // Only a reading straight after a seek says how far a seek lands out.
        if self.after_seek {
            self.lead_ms = self
                .lead_ms
                .saturating_sub(median)
                .clamp(-MAX_LEAD_MS, MAX_LEAD_MS);
        }
        self.after_seek = false;
        let difference = median.unsigned_abs();
        if difference <= self.tolerance_ms.unsigned_abs() {
            Verdict::Aligned
        } else if difference > MAX_NUDGE_MS as u64 {
            Verdict::Reseek
        } else {
            // A tail ahead (positive) plays slow to let the main player catch up; one behind plays fast.
            Verdict::Nudge {
                speed: if median > 0 {
                    1.0 - NUDGE_RATE
                } else {
                    1.0 + NUDGE_RATE
                },
                for_ms: (difference as f32 / NUDGE_RATE * NUDGE_GAIN) as i64,
            }
        }
    }
}

impl Default for TailAlignment {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level_track(key: &str, album: Option<&str>, number: Option<i32>) -> LevelTrack {
        LevelTrack {
            key: key.into(),
            album_key: album.map(str::to_owned),
            track_number: number,
        }
    }

    fn fade(
        seconds: i32,
        current: Option<&LevelTrack>,
        next: Option<&LevelTrack>,
        duration: i64,
        next_duration: Option<i64>,
        repeat_one: bool,
        stops: bool,
    ) -> i64 {
        fade_ms(
            seconds,
            current,
            next,
            duration,
            next_duration,
            repeat_one,
            stops,
        )
    }

    const SONG: &str = "a.mp3";
    const OTHER: &str = "b.mp3";

    fn song() -> LevelTrack {
        level_track(SONG, Some("albumA"), Some(3))
    }

    fn other() -> LevelTrack {
        level_track(OTHER, Some("albumB"), Some(1))
    }

    #[test]
    fn fades_for_the_chosen_length() {
        assert_eq!(
            6_000,
            fade(
                6,
                Some(&song()),
                Some(&other()),
                240_000,
                Some(200_000),
                false,
                false
            )
        );
    }

    #[test]
    fn off_means_no_fade() {
        assert_eq!(
            0,
            fade(
                0,
                Some(&song()),
                Some(&other()),
                240_000,
                Some(200_000),
                false,
                false
            )
        );
    }

    #[test]
    fn no_next_song_means_no_fade() {
        assert_eq!(
            0,
            fade(6, Some(&song()), None, 240_000, Some(200_000), false, false)
        );
    }

    #[test]
    fn repeat_one_means_no_fade() {
        assert_eq!(
            0,
            fade(
                6,
                Some(&song()),
                Some(&other()),
                240_000,
                Some(200_000),
                true,
                false
            )
        );
    }

    #[test]
    fn sleep_timer_at_end_of_song_means_no_fade() {
        assert_eq!(
            0,
            fade(
                6,
                Some(&song()),
                Some(&other()),
                240_000,
                Some(200_000),
                false,
                true
            )
        );
    }

    #[test]
    fn an_album_in_order_stays_gapless() {
        assert_eq!(
            0,
            fade(
                6,
                Some(&song()),
                Some(&level_track("a4.mp3", Some("albumA"), Some(4))),
                240_000,
                Some(200_000),
                false,
                false,
            )
        );
    }

    #[test]
    fn the_same_album_out_of_order_still_fades() {
        assert_eq!(
            6_000,
            fade(
                6,
                Some(&song()),
                Some(&level_track("a7.mp3", Some("albumA"), Some(7))),
                240_000,
                Some(200_000),
                false,
                false,
            )
        );
    }

    #[test]
    fn a_song_from_outside_the_library_still_fades() {
        assert_eq!(
            6_000,
            fade(
                6,
                Some(&song()),
                Some(&level_track("content://x", None, None)),
                240_000,
                Some(200_000),
                false,
                false,
            )
        );
    }

    #[test]
    fn fade_is_at_most_a_third_of_either_song() {
        assert_eq!(
            10_000,
            fade(
                12,
                Some(&song()),
                Some(&other()),
                30_000,
                Some(200_000),
                false,
                false
            )
        );
        assert_eq!(
            5_000,
            fade(
                12,
                Some(&song()),
                Some(&other()),
                240_000,
                Some(15_000),
                false,
                false
            )
        );
    }

    #[test]
    fn songs_too_short_for_a_second_of_fade_do_not_fade() {
        assert_eq!(
            0,
            fade(
                6,
                Some(&song()),
                Some(&other()),
                2_500,
                Some(200_000),
                false,
                false
            )
        );
    }

    #[test]
    fn unknown_length_means_no_fade() {
        assert_eq!(
            0,
            fade(
                6,
                Some(&song()),
                Some(&other()),
                0,
                Some(200_000),
                false,
                false
            )
        );
    }

    #[test]
    fn explicit_flags_agree_with_level_tracks() {
        assert_eq!(
            fade(
                6,
                Some(&song()),
                Some(&other()),
                240_000,
                Some(200_000),
                false,
                false
            ),
            fade_with_flags(6, true, false, 240_000, Some(200_000), false, false)
        );
        assert_eq!(
            fade(
                6,
                Some(&song()),
                Some(&level_track("a4.mp3", Some("albumA"), Some(4))),
                240_000,
                Some(200_000),
                false,
                false,
            ),
            fade_with_flags(6, true, true, 240_000, Some(200_000), false, false)
        );
    }

    #[test]
    fn waits_until_ten_seconds_before_the_fade() {
        // A 4:00 song with a 6 s fade fades at 3:54, so the tail starts at 3:44.
        assert_eq!(
            Step::Wait {
                ms: 224_000 - 100_000
            },
            step(100_000, 234_000)
        );
    }

    #[test]
    fn arms_inside_the_lead() {
        assert_eq!(Step::Arm, step(225_000, 234_000));
        assert_eq!(Step::Arm, step(232_500, 234_000));
    }

    #[test]
    fn seeking_close_to_the_end_skips_the_fade() {
        assert_eq!(Step::TooLate, step(233_000, 234_000));
        assert_eq!(Step::TooLate, step(239_000, 234_000));
    }

    #[test]
    fn curves_keep_the_power_steady() {
        for i in 0..=10 {
            let progress = i as f32 / 10.0;
            let out = outgoing_gain(progress);
            let incoming = incoming_gain(progress);
            assert!((out * out + incoming * incoming - 1.0).abs() < 1e-5);
        }
        assert_eq!(1.0, outgoing_gain(0.0));
        assert_eq!(0.0, incoming_gain(0.0));
        assert!((incoming_gain(1.5) - 1.0).abs() < 1e-6);
        assert_eq!(1.0, outgoing_gain(-1.0));
    }

    #[test]
    fn lengths_are_two_to_twelve_seconds_with_six_the_default() {
        assert_eq!([2, 4, 6, 8, 10, 12], LENGTH_CHOICES);
        assert!(LENGTH_CHOICES.contains(&DEFAULT_LENGTH_SECONDS));
    }

    #[test]
    fn waits_for_nine_readings() {
        let mut alignment = TailAlignment::new();
        for _ in 0..8 {
            assert_eq!(Verdict::NeedMore, alignment.record(5));
        }
        assert_eq!(Verdict::Aligned, alignment.record(5));
    }

    #[test]
    fn one_wild_reading_does_not_decide() {
        let mut alignment = TailAlignment::new();
        for reading in [3, -4, 250, 6] {
            alignment.record(reading);
        }
        for _ in 0..4 {
            alignment.record(1);
        }
        assert_eq!(Verdict::Aligned, alignment.record(2));
    }

    /// Readings from a failed line-up: the true offset near 25 ms with a third of them about 270 ms out.
    #[test]
    fn a_third_of_the_readings_being_outliers_does_not_decide() {
        let mut alignment = TailAlignment::with_params(30, 15);
        let readings: [i64; 15] = [73, 14, 9, 9, 240, 318, 35, 25, 25, 25, 329, 61, 26, 26, 26];
        for &reading in &readings[..14] {
            assert_eq!(Verdict::NeedMore, alignment.record(reading));
        }
        assert_eq!(Verdict::Aligned, alignment.record(readings[14]));
    }

    #[test]
    fn a_late_tail_plays_fast_and_the_next_seek_goes_further_ahead() {
        let mut alignment = TailAlignment::new();
        let before = alignment.lead_ms();
        for _ in 0..8 {
            alignment.record(-60);
        }
        assert_eq!(
            Verdict::Nudge {
                speed: 1.0 + NUDGE_RATE,
                for_ms: 637,
            },
            alignment.record(-60)
        );
        assert_eq!(before + 60, alignment.lead_ms());
        assert_eq!(1_000 + before + 60, alignment.seek_target(1_000));
    }

    #[test]
    fn an_early_tail_plays_slow_and_the_next_seek_goes_less_far_ahead() {
        let mut alignment = TailAlignment::new();
        let before = alignment.lead_ms();
        for _ in 0..8 {
            alignment.record(200);
        }
        assert_eq!(
            Verdict::Nudge {
                speed: 1.0 - NUDGE_RATE,
                for_ms: 2_125,
            },
            alignment.record(200)
        );
        assert_eq!(before - 200, alignment.lead_ms());
    }

    #[test]
    fn a_reading_after_a_nudge_does_not_change_the_lead() {
        let mut alignment = TailAlignment::new();
        for _ in 0..9 {
            alignment.record(100);
        }
        let lead = alignment.lead_ms();
        alignment.remeasure();
        for _ in 0..8 {
            alignment.record(30);
        }
        assert_eq!(
            Verdict::Nudge {
                speed: 1.0 - NUDGE_RATE,
                for_ms: 318,
            },
            alignment.record(30)
        );
        assert_eq!(lead, alignment.lead_ms());
    }

    #[test]
    fn far_out_seeks_again() {
        let mut alignment = TailAlignment::new();
        for _ in 0..8 {
            alignment.record(-900);
        }
        assert_eq!(Verdict::Reseek, alignment.record(-900));
    }

    #[test]
    fn reset_drops_half_a_set() {
        let mut alignment = TailAlignment::new();
        for _ in 0..3 {
            alignment.record(500);
        }
        alignment.reset();
        for _ in 0..8 {
            assert_eq!(Verdict::NeedMore, alignment.record(0));
        }
        assert_eq!(Verdict::Aligned, alignment.record(0));
    }

    fn encode(relative_db: f64) -> u8 {
        ((-relative_db * 2.0).round() as i32).clamp(0, 255) as u8
    }

    /// A measured song. `outro` gives the level (dB under the reference) at a number of seconds
    /// before the audio's end; `intro` at a number of seconds after its start.
    #[allow(clippy::too_many_arguments)]
    fn measured(
        length: i64,
        audio_start: i64,
        audio_end: i64,
        outro_start: i64,
        outro: impl Fn(f64) -> f64,
        intro: impl Fn(f64) -> f64,
        intro_beat: Option<Beat>,
        outro_beat: Option<Beat>,
    ) -> SongTransitions {
        SongTransitions {
            track_key: "song".into(),
            version: 0,
            decoded_ms: Some(length),
            audio_start_ms: Some(audio_start),
            audio_end_ms: Some(audio_end),
            outro_start_ms: Some(outro_start),
            intro_bpm: intro_beat.map(|beat| beat.bpm),
            intro_beat_ms: intro_beat.map(|beat| beat.beat_ms),
            intro_beat_confidence: intro_beat.map(|beat| beat.confidence),
            outro_bpm: outro_beat.map(|beat| beat.bpm),
            outro_beat_ms: outro_beat.map(|beat| beat.beat_ms),
            outro_beat_confidence: outro_beat.map(|beat| beat.confidence),
            energy: Some(0.5),
            key: None,
            key_confidence: None,
            intro_energy: Some(
                (0..ENERGY_BLOCKS)
                    .map(|i| encode(intro(i as f64 * 0.5 + 0.25)))
                    .collect(),
            ),
            outro_energy: Some(
                (0..ENERGY_BLOCKS)
                    .map(|i| encode(outro(30.0 - i as f64 * 0.5 - 0.25)))
                    .collect(),
            ),
            measured_at: 0,
        }
    }

    fn plain(length: i64) -> SongTransitions {
        measured(length, 0, length, length, |_| 0.0, |_| 0.0, None, None)
    }

    const DURATION: i64 = 240_000;
    const NEXT_DURATION: i64 = 200_000;

    fn plan(
        mode: TransitionMode,
        outgoing: Option<&SongTransitions>,
        incoming: Option<&SongTransitions>,
        next: Option<&LevelTrack>,
        repeat_one: bool,
        stops: bool,
        seconds: i32,
    ) -> Option<Transition> {
        plan_detail(
            mode,
            seconds,
            Some(&song()),
            next,
            DURATION,
            Some(NEXT_DURATION),
            repeat_one,
            stops,
            outgoing,
            incoming,
        )
    }

    /// As in the Kotlin tests, an omitted measured song is a flat, fully analysed one.
    fn smart_plan(
        outgoing: Option<&SongTransitions>,
        incoming: Option<&SongTransitions>,
    ) -> Option<Transition> {
        let flat_out = plain(DURATION);
        let flat_in = plain(NEXT_DURATION);
        plan(
            TransitionMode::Smart,
            Some(outgoing.unwrap_or(&flat_out)),
            Some(incoming.unwrap_or(&flat_in)),
            Some(&other()),
            false,
            false,
            6,
        )
    }

    #[test]
    fn crossfade_is_the_fixed_fade_at_the_end() {
        let fixed = plan(
            TransitionMode::Crossfade,
            Some(&plain(DURATION)),
            Some(&plain(NEXT_DURATION)),
            Some(&other()),
            false,
            false,
            6,
        )
        .unwrap();
        assert_eq!(
            Transition {
                fade_start_ms: 234_000,
                fade_ms: 6_000,
                incoming_start_ms: 0,
                kind: Kind::Fixed,
                beat_aligned: false,
                out_bpm: None,
                in_bpm: None,
                expected_drift_ms: 0,
            },
            fixed
        );
        assert_eq!(
            TransitionPlan {
                start_in_current_ms: 234_000,
                overlap_ms: 6_000,
                start_in_next_ms: 0,
            },
            fixed.to_plan()
        );
        assert_eq!(
            Some(fixed.to_plan()),
            crate::transitions::plan(
                TransitionMode::Crossfade,
                6,
                Some(&song()),
                Some(&other()),
                DURATION,
                Some(NEXT_DURATION),
                false,
                false,
                Some(&plain(DURATION)),
                Some(&plain(NEXT_DURATION)),
            )
        );
    }

    #[test]
    fn off_means_no_transition() {
        assert!(
            plan(
                TransitionMode::Off,
                Some(&plain(DURATION)),
                Some(&plain(NEXT_DURATION)),
                Some(&other()),
                false,
                false,
                6,
            )
            .is_none()
        );
    }

    #[test]
    fn smart_keeps_an_album_in_order_gapless() {
        assert!(
            plan(
                TransitionMode::Smart,
                Some(&plain(DURATION)),
                Some(&plain(NEXT_DURATION)),
                Some(&level_track("a4.mp3", Some("albumA"), Some(4))),
                false,
                false,
                6,
            )
            .is_none()
        );
    }

    #[test]
    fn smart_stops_for_repeat_one_the_sleep_timer_and_the_end_of_the_queue() {
        let incoming = plain(NEXT_DURATION);
        let outgoing = plain(DURATION);
        assert!(
            plan(
                TransitionMode::Smart,
                Some(&outgoing),
                Some(&incoming),
                Some(&other()),
                true,
                false,
                6,
            )
            .is_none()
        );
        assert!(
            plan(
                TransitionMode::Smart,
                Some(&outgoing),
                Some(&incoming),
                Some(&other()),
                false,
                true,
                6,
            )
            .is_none()
        );
        assert!(
            plan(
                TransitionMode::Smart,
                Some(&outgoing),
                Some(&incoming),
                None,
                false,
                false,
                6,
            )
            .is_none()
        );
    }

    #[test]
    fn smart_without_analysis_uses_the_crossfade_length() {
        let planned = plan(
            TransitionMode::Smart,
            None,
            Some(&plain(NEXT_DURATION)),
            Some(&other()),
            false,
            false,
            8,
        )
        .unwrap();
        assert_eq!(232_000, planned.fade_start_ms);
        assert_eq!(8_000, planned.fade_ms);
        assert_eq!(0, planned.incoming_start_ms);
        assert_eq!(Kind::SmartFallback, planned.kind);
    }

    #[test]
    fn smart_distrusts_analysis_of_a_different_length() {
        // The file changed since it was measured: two seconds out.
        let stale = plain(DURATION - 2_000);
        assert_eq!(
            Kind::SmartFallback,
            smart_plan(Some(&stale), None).unwrap().kind
        );
    }

    #[test]
    fn trailing_silence_is_never_played() {
        let outgoing = measured(
            DURATION,
            0,
            DURATION - 5_000,
            DURATION - 5_000,
            |_| 0.0,
            |_| 0.0,
            None,
            None,
        );
        let planned = smart_plan(Some(&outgoing), None).unwrap();
        assert!(
            planned.fade_start_ms + planned.fade_ms <= DURATION - 5_000,
            "{planned:?}"
        );
    }

    #[test]
    fn leading_silence_of_the_next_song_is_skipped() {
        let incoming = measured(
            NEXT_DURATION,
            3_000,
            NEXT_DURATION,
            NEXT_DURATION,
            |_| 0.0,
            |_| 0.0,
            None,
            None,
        );
        assert_eq!(
            2_980,
            smart_plan(None, Some(&incoming)).unwrap().incoming_start_ms
        );
    }

    #[test]
    fn without_incoming_analysis_the_next_song_starts_at_zero() {
        let planned = plan(
            TransitionMode::Smart,
            Some(&plain(DURATION)),
            None,
            Some(&other()),
            false,
            false,
            6,
        )
        .unwrap();
        assert_eq!(0, planned.incoming_start_ms);
    }

    /// Full level, then falling 4 dB a second over the last `seconds`.
    fn fade_out(seconds: f64) -> impl Fn(f64) -> f64 {
        move |before| {
            if before >= seconds {
                0.0
            } else {
                -4.0 * (seconds - before)
            }
        }
    }

    /// Rising from -30 dB to full over `seconds`.
    fn build_up(seconds: f64) -> impl Fn(f64) -> f64 {
        move |after| {
            if after >= seconds {
                0.0
            } else {
                -30.0 * (1.0 - after / seconds)
            }
        }
    }

    #[test]
    fn a_cold_ending_into_a_loud_start_is_short_and_at_the_end() {
        let planned = smart_plan(None, None).unwrap();
        assert!(planned.fade_ms <= 2_000, "{planned:?}");
        assert_eq!(DURATION, planned.fade_start_ms + planned.fade_ms);
    }

    #[test]
    fn a_long_fade_out_into_a_slow_build_overlaps_long() {
        let outgoing = measured(
            DURATION,
            0,
            DURATION,
            DURATION - 10_000,
            fade_out(10.0),
            |_| 0.0,
            None,
            None,
        );
        let incoming = measured(
            NEXT_DURATION,
            0,
            NEXT_DURATION,
            NEXT_DURATION,
            |_| 0.0,
            build_up(8.0),
            None,
            None,
        );
        let planned = smart_plan(Some(&outgoing), Some(&incoming)).unwrap();
        assert!(planned.fade_ms >= 6_000, "{planned:?}");
        assert!(
            (DURATION - 12_000..=DURATION - 7_000).contains(&planned.fade_start_ms),
            "{planned:?}"
        );
    }

    #[test]
    fn a_fade_out_into_a_loud_start_skips_the_quiet_tail() {
        let outgoing = measured(
            DURATION,
            0,
            DURATION,
            DURATION - 10_000,
            fade_out(10.0),
            |_| 0.0,
            None,
            None,
        );
        let planned = smart_plan(Some(&outgoing), None).unwrap();
        assert!(
            planned.fade_start_ms + planned.fade_ms <= DURATION - 4_000,
            "{planned:?}"
        );
    }

    #[test]
    fn a_cold_ending_into_a_quiet_intro_lets_the_intro_play() {
        let incoming = measured(
            NEXT_DURATION,
            0,
            NEXT_DURATION,
            NEXT_DURATION,
            |_| 0.0,
            build_up(10.0),
            None,
            None,
        );
        let planned = smart_plan(None, Some(&incoming)).unwrap();
        assert!(planned.fade_ms <= 2_000, "{planned:?}");
        assert_eq!(DURATION, planned.fade_start_ms + planned.fade_ms);
    }

    #[test]
    fn an_overlap_is_at_most_a_third_of_either_song() {
        let outgoing = measured(
            DURATION,
            0,
            DURATION,
            DURATION - 20_000,
            fade_out(20.0),
            |_| 0.0,
            None,
            None,
        );
        let incoming = measured(
            15_000,
            0,
            15_000,
            15_000,
            |_| 0.0,
            build_up(10.0),
            None,
            None,
        );
        let planned = plan_detail(
            TransitionMode::Smart,
            6,
            Some(&song()),
            Some(&other()),
            DURATION,
            Some(15_000),
            false,
            false,
            Some(&outgoing),
            Some(&incoming),
        )
        .unwrap();
        assert!(planned.fade_ms <= 5_000, "{planned:?}");
    }

    fn beat(bpm: f64, at: i64, confidence: f32) -> Beat {
        Beat {
            bpm,
            beat_ms: at,
            confidence,
        }
    }

    fn on_beat(position: f64, grid: &Beat) -> f64 {
        let period = grid.period_ms();
        let raw = (position - grid.beat_ms as f64).rem_euclid(period);
        raw.min(period - raw)
    }

    /// Two beat songs. By default a 10 s fade-out into an 8 s build; with `short`, a 3 s fade-out
    /// into a punchy start.
    fn aligned(
        out_bpm: f64,
        in_bpm: f64,
        in_confidence: f32,
        short: bool,
    ) -> (Transition, Beat, Beat) {
        let out_beat = beat(out_bpm, DURATION - 10_123, 0.9);
        let in_beat = beat(in_bpm, 2_210, in_confidence);
        let outgoing = measured(
            DURATION,
            0,
            DURATION,
            DURATION - if short { 3_000 } else { 10_000 },
            fade_out(if short { 3.0 } else { 10.0 }),
            |_| 0.0,
            None,
            Some(out_beat),
        );
        let incoming = measured(
            NEXT_DURATION,
            2_000,
            NEXT_DURATION,
            NEXT_DURATION,
            |_| 0.0,
            build_up(if short { 1.5 } else { 8.0 }),
            Some(in_beat),
            None,
        );
        (
            smart_plan(Some(&outgoing), Some(&incoming)).unwrap(),
            out_beat,
            in_beat,
        )
    }

    #[test]
    fn matching_tempos_put_a_beat_of_each_on_the_middle() {
        let (planned, out_beat, in_beat) = aligned(120.0, 120.0, 0.9, false);
        assert!(planned.beat_aligned, "{planned:?}");
        let middle = planned.fade_ms as f64 / 2.0;
        assert!(
            on_beat(planned.fade_start_ms as f64 + middle, &out_beat) < 1.0,
            "{planned:?}"
        );
        assert!(
            on_beat(planned.incoming_start_ms as f64 + middle, &in_beat) < 1.0,
            "{planned:?}"
        );
        assert!(planned.fade_ms >= 6_000, "{planned:?}");
        assert_eq!(0, planned.expected_drift_ms);
    }

    #[test]
    fn a_three_percent_gap_is_aligned_within_the_drift_budget() {
        let (planned, out_beat, in_beat) = aligned(120.0, 123.6, 0.9, true);
        assert!(planned.beat_aligned, "{planned:?}");
        assert!(
            (MIN_ALIGNED_MS..=2_667).contains(&planned.fade_ms),
            "{planned:?}"
        );
        assert!(planned.expected_drift_ms as f64 <= DRIFT_BUDGET_MS);
        assert!(
            on_beat(
                planned.fade_start_ms as f64 + planned.fade_ms as f64 / 2.0,
                &out_beat
            ) < 1.0,
            "{planned:?}"
        );
        assert!(
            on_beat(
                planned.incoming_start_ms as f64 + planned.fade_ms as f64 / 2.0,
                &in_beat
            ) < 1.0,
            "{planned:?}"
        );
    }

    #[test]
    fn a_long_blend_is_not_given_up_for_beats_that_would_drift() {
        // 3 % apart, the beats could only stay together for 2.7 s; the 8 s blend sounds better.
        let (planned, _, _) = aligned(120.0, 123.6, 0.9, false);
        assert!(!planned.beat_aligned, "{planned:?}");
        assert!(planned.fade_ms >= 6_000, "{planned:?}");
    }

    #[test]
    fn half_time_counts_as_the_same_tempo() {
        let (planned, _, in_beat) = aligned(128.0, 64.2, 0.9, false);
        assert!(planned.beat_aligned, "{planned:?}");
        assert!(
            on_beat(
                planned.incoming_start_ms as f64 + planned.fade_ms as f64 / 2.0,
                &in_beat
            ) < 1.0,
            "{planned:?}"
        );
    }

    #[test]
    fn tempos_too_far_apart_stay_unaligned() {
        assert!(!aligned(120.0, 128.4, 0.9, true).0.beat_aligned);
        // 5 %: the drift budget leaves 1.6 s, room for a 1.5 s overlap; 5.5 % leaves under the floor.
        assert!(aligned(120.0, 126.0, 0.9, true).0.beat_aligned);
        assert!(!aligned(120.0, 126.6, 0.9, true).0.beat_aligned);
    }

    #[test]
    fn an_unsure_beat_is_not_lined_up() {
        assert!(!aligned(120.0, 120.0, 0.2, false).0.beat_aligned);
    }

    #[test]
    fn alignment_never_plays_trailing_silence_or_starts_before_the_song() {
        let (planned, _, _) = aligned(120.0, 120.0, 0.9, false);
        assert!(
            planned.fade_start_ms + planned.fade_ms <= DURATION,
            "{planned:?}"
        );
        assert!(planned.incoming_start_ms >= 0, "{planned:?}");
    }

    #[test]
    fn the_same_songs_give_the_same_plan() {
        let first = aligned(124.0, 125.0, 0.9, false).0;
        for _ in 0..5 {
            assert_eq!(first, aligned(124.0, 125.0, 0.9, false).0);
        }
    }

    #[test]
    fn planning_is_fast() {
        let out_beat = beat(124.0, DURATION - 20_000, 0.9);
        let in_beat = beat(124.0, 100, 0.9);
        let outgoing = measured(
            DURATION,
            0,
            DURATION,
            DURATION - 20_000,
            fade_out(20.0),
            |_| 0.0,
            None,
            Some(out_beat),
        );
        let incoming = measured(
            NEXT_DURATION,
            0,
            NEXT_DURATION,
            NEXT_DURATION,
            |_| 0.0,
            build_up(8.0),
            Some(in_beat),
            None,
        );
        for _ in 0..200 {
            assert!(smart_plan(Some(&outgoing), Some(&incoming)).is_some());
        }
        let runs = 1_000;
        let started = std::time::Instant::now();
        for _ in 0..runs {
            assert!(smart_plan(Some(&outgoing), Some(&incoming)).is_some());
        }
        // Debug builds are far slower than the JVM's JIT; this only catches an accidental
        // explosion in the search, not the Kotlin test's 1000 µs budget.
        assert!(started.elapsed().as_micros() / (runs as u128) < 10_000);
    }

    #[test]
    fn folded_tempo_ratios() {
        assert!(
            (tempo_ratio(Some(&beat(120.0, 0, 0.9)), Some(&beat(60.0, 0, 0.9))).unwrap() - 1.0)
                .abs()
                < 1e-9
        );
        assert!(
            (tempo_ratio(Some(&beat(87.0, 0, 0.9)), Some(&beat(174.0, 0, 0.9))).unwrap() - 1.0)
                .abs()
                < 1e-9
        );
        assert!(
            (tempo_ratio(Some(&beat(120.0, 0, 0.9)), Some(&beat(126.0, 0, 0.9))).unwrap() - 1.05)
                .abs()
                < 1e-9
        );
        assert_eq!(
            None,
            tempo_ratio(Some(&beat(120.0, 0, 0.1)), Some(&beat(120.0, 0, 0.9)))
        );
    }

    #[test]
    fn missing_and_bad_analysis_fields_do_not_panic() {
        let mut broken = plain(DURATION);
        broken.decoded_ms = None;
        broken.audio_start_ms = None;
        broken.audio_end_ms = None;
        broken.outro_start_ms = None;
        broken.outro_bpm = Some(0.0);
        broken.outro_beat_ms = Some(0);
        broken.outro_beat_confidence = Some(0.9);
        broken.intro_energy = None;
        broken.outro_energy = None;
        // No trusted decode means the fixed fallback, with no lookups into the bad fields.
        assert_eq!(
            Kind::SmartFallback,
            smart_plan(Some(&broken), Some(&broken)).unwrap().kind
        );

        broken.decoded_ms = Some(DURATION);
        let planned = smart_plan(Some(&broken), Some(&broken));
        assert!(planned.is_some());
        assert!(!planned.unwrap().beat_aligned);
    }
}
