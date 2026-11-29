//! Port of analysis/Loudness.kt: integrated loudness in LUFS and the sample peak.

use std::f64::consts::PI;

/// What a whole song measured: integrated loudness in LUFS (`None` when it never rose above silence)
/// and its sample peak, 1.0 = full scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SongLoudness {
    pub integrated_lufs: Option<f64>,
    pub sample_peak: f64,
}

/// Integrated loudness after ITU-R BS.1770-4 / EBU R128: K-weighting, 400 ms blocks every 100 ms, an
/// absolute gate at -70 LUFS and a relative gate 10 LU under the ungated level. Fed the decoder's own
/// interleaved samples at their own rate, before analysis downmixes them, because a mono downmix reads
/// 3 to 6 dB low depending on how alike the channels are.
///
/// Costs two biquads per channel per sample, a few percent of the decode it rides on.
pub struct LoudnessMeter {
    filters: Vec<KWeighting>,
    weights: Vec<f64>,
    step_frames: usize,
    step_filled: usize,
    step_sum: Vec<f64>,
    /// Weighted mean square of each 100 ms step; a 400 ms block is four in a row.
    steps: Vec<f64>,
    step_count: usize,
    peak: f64,
}

impl LoudnessMeter {
    /// Builds a meter for `channels` of interleaved samples at `sample_rate` Hz.
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let filters = (0..channels)
            .map(|_| KWeighting::new(sample_rate as f64))
            .collect();
        let weights = (0..channels)
            .map(|c| Self::channel_weight(c, channels))
            .collect();
        Self {
            filters,
            weights,
            step_frames: (sample_rate / 10) as usize,
            step_filled: 0,
            step_sum: vec![0.0; channels],
            steps: vec![0.0; 64 * 60 * 10],
            step_count: 0,
            peak: 0.0,
        }
    }

    /// Adds whole frames of interleaved samples in -1..1.
    pub fn add(&mut self, interleaved: &[f32]) {
        let channels = self.filters.len();
        if channels == 0 {
            return;
        }
        let frames = interleaved.len() / channels;
        let mut i = 0;
        for _ in 0..frames {
            for c in 0..channels {
                let x = interleaved[i] as f64;
                i += 1;
                let a = x.abs();
                if a > self.peak {
                    self.peak = a;
                }
                let y = self.filters[c].process(x);
                self.step_sum[c] += y * y;
            }
            self.step_filled += 1;
            if self.step_filled == self.step_frames {
                self.close_step();
            }
        }
    }

    /// The integrated loudness so far and the largest sample seen.
    pub fn result(&self) -> SongLoudness {
        SongLoudness {
            integrated_lufs: self.integrated(),
            sample_peak: self.peak,
        }
    }

    fn close_step(&mut self) {
        let mut power = 0.0;
        for c in 0..self.filters.len() {
            power += self.weights[c] * self.step_sum[c] / self.step_frames as f64;
            self.step_sum[c] = 0.0;
        }
        if self.step_count == self.steps.len() {
            self.steps.resize(self.steps.len() * 2, 0.0);
        }
        self.steps[self.step_count] = power;
        self.step_count += 1;
        self.step_filled = 0;
    }

    fn integrated(&self) -> Option<f64> {
        let blocks = self.step_count.checked_sub(STEPS_PER_BLOCK - 1)?;
        if blocks == 0 {
            return None;
        }
        let block_power: Vec<f64> = (0..blocks)
            .map(|b| {
                let mut sum = 0.0;
                for step in self.steps.iter().skip(b).take(STEPS_PER_BLOCK) {
                    sum += step;
                }
                sum / STEPS_PER_BLOCK as f64
            })
            .collect();
        let absolute = Self::power_of(ABSOLUTE_GATE_LUFS);
        let above_absolute: Vec<f64> = block_power.into_iter().filter(|p| *p > absolute).collect();
        if above_absolute.is_empty() {
            return None;
        }
        let mean = above_absolute.iter().sum::<f64>() / above_absolute.len() as f64;
        let relative = Self::power_of(Self::loudness_of(mean) + RELATIVE_GATE_LU);
        let gated: Vec<f64> = above_absolute
            .into_iter()
            .filter(|p| *p > relative)
            .collect();
        if gated.is_empty() {
            return None;
        }
        Some(Self::loudness_of(
            gated.iter().sum::<f64>() / gated.len() as f64,
        ))
    }

    /// Loudness in LUFS of a weighted mean square.
    pub fn loudness_of(power: f64) -> f64 {
        -0.691 + 10.0 * power.log10()
    }

    fn power_of(lufs: f64) -> f64 {
        10.0f64.powf((lufs + 0.691) / 10.0)
    }

    /// BS.1770's channel weights: 1 for left, right and centre, 0 for LFE, 1.41 for the surrounds of a 5.1 file.
    fn channel_weight(index: usize, channels: usize) -> f64 {
        if channels != 6 {
            return 1.0;
        }
        match index {
            3 => 0.0,
            4.. => 1.41,
            _ => 1.0,
        }
    }
}

const STEPS_PER_BLOCK: usize = 4;
const ABSOLUTE_GATE_LUFS: f64 = -70.0;
const RELATIVE_GATE_LU: f64 = -10.0;

/// BS.1770's two-stage K filter (a high shelf, then the RLB high-pass), with its coefficients worked out
/// for any sample rate from the filters' analogue parameters the way libebur128 does, so 44.1 kHz files
/// aren't measured with 48 kHz coefficients.
struct KWeighting {
    shelf: Biquad,
    high_pass: Biquad,
}

impl KWeighting {
    fn new(sample_rate: f64) -> Self {
        let mut k = (PI * SHELF_HZ / sample_rate).tan();
        let vh = 10.0f64.powf(SHELF_GAIN_DB / 20.0);
        let vb = vh.powf(0.4996667741545416);
        let a0 = 1.0 + k / SHELF_Q + k * k;
        let shelf = Biquad::new(
            (vh + vb * k / SHELF_Q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / SHELF_Q + k * k) / a0,
            2.0 * (k * k - 1.0) / a0,
            (1.0 - k / SHELF_Q + k * k) / a0,
        );
        k = (PI * HIGH_PASS_HZ / sample_rate).tan();
        let a0 = 1.0 + k / HIGH_PASS_Q + k * k;
        let high_pass = Biquad::new(
            1.0,
            -2.0,
            1.0,
            2.0 * (k * k - 1.0) / a0,
            (1.0 - k / HIGH_PASS_Q + k * k) / a0,
        );
        Self { shelf, high_pass }
    }

    fn process(&mut self, x: f64) -> f64 {
        self.high_pass.process(self.shelf.process(x))
    }
}

const SHELF_HZ: f64 = 1681.974450955533;
const SHELF_GAIN_DB: f64 = 3.999843853973347;
const SHELF_Q: f64 = 0.7071752369554196;
const HIGH_PASS_HZ: f64 = 38.13547087602444;
const HIGH_PASS_Q: f64 = 0.5003270373238773;

/// A direct form I biquad, a0 already divided out.
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn new(b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) -> Self {
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tone {
        hz: f64,
        amplitude: f64,
        seconds: f64,
    }

    fn dbfs(db: f64) -> f64 {
        10.0f64.powf(db / 20.0)
    }

    /// Feeds the tones in 1024-frame chunks, the same sine on every channel.
    fn measure(rate: u32, channels: usize, tones: &[Tone]) -> Option<f64> {
        let mut meter = LoudnessMeter::new(rate, channels);
        let mut n = 0i64;
        for tone in tones {
            let frames = (tone.seconds * rate as f64) as i64;
            let mut done = 0i64;
            while done < frames {
                let count = 1024i64.min(frames - done) as usize;
                let mut chunk = vec![0.0f32; count * channels];
                for f in 0..count {
                    let v = (tone.amplitude
                        * (2.0 * PI * tone.hz * (n + f as i64) as f64 / rate as f64).sin())
                        as f32;
                    for c in 0..channels {
                        chunk[f * channels + c] = v;
                    }
                }
                meter.add(&chunk);
                done += count as i64;
                n += count as i64;
            }
        }
        meter.result().integrated_lufs
    }

    /// EBU Tech 3341 case 1: a 1 kHz stereo sine with -23 dBFS peaks reads -23.0 LUFS (±0.1).
    #[test]
    fn stereo_sine_at_minus_23_reads_minus_23() {
        let lufs = measure(
            48_000,
            2,
            &[Tone {
                hz: 997.0,
                amplitude: dbfs(-23.0),
                seconds: 20.0,
            }],
        );
        assert!((lufs.unwrap() - (-23.0)).abs() <= 0.1);
    }

    /// The same sine at CD rate, so the coefficients worked out for 44.1 kHz are right too.
    #[test]
    fn sine_at_44100_reads_the_same() {
        let lufs = measure(
            44_100,
            2,
            &[Tone {
                hz: 997.0,
                amplitude: dbfs(-23.0),
                seconds: 20.0,
            }],
        );
        assert!((lufs.unwrap() - (-23.0)).abs() <= 0.1);
    }

    /// One channel carries half the power of two: BS.1770 puts a mono sine 3.01 LU below the stereo one.
    #[test]
    fn mono_sine_reads_three_decibels_lower() {
        let lufs = measure(
            48_000,
            1,
            &[Tone {
                hz: 997.0,
                amplitude: dbfs(-23.0),
                seconds: 20.0,
            }],
        );
        assert!((lufs.unwrap() - (-26.01)).abs() <= 0.1);
    }

    /// EBU Tech 3341 case 3: 10 s at -36, 60 s at -23, 10 s at -36 reads -23.0, because the relative
    /// gate drops the quiet parts.
    #[test]
    fn relative_gate_ignores_quiet_passages() {
        let lufs = measure(
            48_000,
            2,
            &[
                Tone {
                    hz: 997.0,
                    amplitude: dbfs(-36.0),
                    seconds: 10.0,
                },
                Tone {
                    hz: 997.0,
                    amplitude: dbfs(-23.0),
                    seconds: 60.0,
                },
                Tone {
                    hz: 997.0,
                    amplitude: dbfs(-36.0),
                    seconds: 10.0,
                },
            ],
        );
        assert!((lufs.unwrap() - (-23.0)).abs() <= 0.1);
    }

    /// EBU Tech 3341 case 5: 20 s at -26, 20.1 s at -20, 20 s at -26 reads -23.0.
    #[test]
    fn mixed_levels_average_by_power() {
        let lufs = measure(
            48_000,
            2,
            &[
                Tone {
                    hz: 997.0,
                    amplitude: dbfs(-26.0),
                    seconds: 20.0,
                },
                Tone {
                    hz: 997.0,
                    amplitude: dbfs(-20.0),
                    seconds: 20.1,
                },
                Tone {
                    hz: 997.0,
                    amplitude: dbfs(-26.0),
                    seconds: 20.0,
                },
            ],
        );
        assert!((lufs.unwrap() - (-23.0)).abs() <= 0.1);
    }

    /// Stereo white noise, against the level BS.1770's own published 48 kHz filter predicts for it:
    /// the mean of the filter's power response across the band, times the noise power in both channels.
    #[test]
    fn white_noise_matches_the_reference_filter() {
        let sigma = 0.05;
        let rate = 48_000;
        let mut random = JavaRandom::new(7);
        let mut meter = LoudnessMeter::new(rate, 2);
        let mut chunk = vec![0.0f32; rate as usize * 2];
        for _ in 0..30 {
            for sample in &mut chunk {
                *sample = (random.next_gaussian() * sigma) as f32;
            }
            meter.add(&chunk);
        }
        let expected = -0.691 + 10.0 * (2.0 * sigma * sigma * reference_power_gain()).log10();
        assert!((meter.result().integrated_lufs.unwrap() - expected).abs() <= 0.1);
    }

    #[test]
    fn silence_has_no_loudness() {
        let mut meter = LoudnessMeter::new(48_000, 2);
        meter.add(&vec![0.0f32; 48_000 * 2 * 5]);
        let result = meter.result();
        assert!(result.integrated_lufs.is_none());
        assert_eq!(0.0, result.sample_peak);
    }

    #[test]
    fn shorter_than_one_block_has_no_loudness() {
        assert!(
            measure(
                48_000,
                2,
                &[Tone {
                    hz: 997.0,
                    amplitude: 0.5,
                    seconds: 0.3,
                }],
            )
            .is_none()
        );
    }

    #[test]
    fn peak_is_the_largest_sample() {
        let mut meter = LoudnessMeter::new(48_000, 2);
        meter.add(&[0.1f32, -0.2, 0.75, -0.9, 0.3, 0.0]);
        assert!((meter.result().sample_peak - 0.9).abs() <= 1e-6);
    }

    /// Mean |H(e^jw)|² of the K filter over 0..π, from the coefficients printed in BS.1770-4 for 48 kHz.
    fn reference_power_gain() -> f64 {
        let shelf_b = [1.53512485958697, -2.69169618940638, 1.19839281085285];
        let shelf_a = [1.0, -1.69065929318241, 0.73248077421585];
        let hp_b = [1.0, -2.0, 1.0];
        let hp_a = [1.0, -1.99004745483398, 0.99007225036621];
        let points = 200_000;
        let mut sum = 0.0;
        for i in 0..points {
            let w = PI * (i as f64 + 0.5) / points as f64;
            sum += power(&shelf_b, &shelf_a, w) * power(&hp_b, &hp_a, w);
        }
        sum / points as f64
    }

    fn power(b: &[f64; 3], a: &[f64; 3], w: f64) -> f64 {
        fn magnitude2(c: &[f64; 3], w: f64) -> f64 {
            let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
            let im = -c[1] * w.sin() - c[2] * (2.0 * w).sin();
            re * re + im * im
        }
        magnitude2(b, w) / magnitude2(a, w)
    }

    /// The parts of java.util.Random the white-noise case needs: the same seed and Gaussian sequence.
    struct JavaRandom {
        seed: u64,
        spare: Option<f64>,
    }

    impl JavaRandom {
        fn new(seed: i64) -> Self {
            Self {
                seed: (seed as u64) ^ 0x0005_DEEC_E66D,
                spare: None,
            }
        }

        fn next(&mut self, bits: u32) -> i32 {
            self.seed =
                self.seed.wrapping_mul(0x0005_DEEC_E66D).wrapping_add(0xB) & ((1u64 << 48) - 1);
            (self.seed >> (48 - bits)) as i32
        }

        fn next_double(&mut self) -> f64 {
            (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 / (1i64 << 53) as f64
        }

        fn next_gaussian(&mut self) -> f64 {
            if let Some(spare) = self.spare.take() {
                return spare;
            }
            let (v1, v2, s) = loop {
                let v1 = 2.0 * self.next_double() - 1.0;
                let v2 = 2.0 * self.next_double() - 1.0;
                let s = v1 * v1 + v2 * v2;
                if s < 1.0 && s != 0.0 {
                    break (v1, v2, s);
                }
            };
            let multiplier = (-2.0 * s.ln() / s).sqrt();
            self.spare = Some(v2 * multiplier);
            v1 * multiplier
        }
    }
}
