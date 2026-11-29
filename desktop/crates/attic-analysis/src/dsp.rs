//! Port of analysis/AudioDsp.kt: the mel spectrogram and patches fed to EffNet, the melody chroma,
//! and the small PCM helpers. The numbers here have to match the Kotlin byte for byte in spirit,
//! because the bundled models were trained on exactly this input.

use std::f64::consts::PI;

/// Power spectrum of a real signal, using a radix-2 FFT with its tables computed once.
struct PowerSpectrum {
    cos_table: Vec<f64>,
    sin_table: Vec<f64>,
    reversed: Vec<usize>,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl PowerSpectrum {
    fn new(size: usize) -> Self {
        let bits = (size as f64).log2().round() as u32;
        let reversed = (0..size)
            .map(|i| i.reverse_bits() >> (usize::BITS - bits))
            .collect();
        Self {
            cos_table: (0..size / 2)
                .map(|i| (2.0 * PI * i as f64 / size as f64).cos())
                .collect(),
            sin_table: (0..size / 2)
                .map(|i| (2.0 * PI * i as f64 / size as f64).sin())
                .collect(),
            reversed,
            re: vec![0.0; size],
            im: vec![0.0; size],
        }
    }

    /// Returns `size / 2 + 1` values, written into `out`.
    fn compute(&mut self, windowed: &[f32], out: &mut [f64]) {
        let size = self.re.len();
        for (i, &source) in self.reversed.iter().enumerate() {
            self.re[i] = windowed[source] as f64;
            self.im[i] = 0.0;
        }
        let mut span = 2;
        while span <= size {
            let half = span / 2;
            let step = size / span;
            let mut start = 0;
            while start < size {
                for k in 0..half {
                    let wr = self.cos_table[k * step];
                    let wi = -self.sin_table[k * step];
                    let a = start + k;
                    let b = a + half;
                    let tr = wr * self.re[b] - wi * self.im[b];
                    let ti = wr * self.im[b] + wi * self.re[b];
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
                start += span;
            }
            span *= 2;
        }
        for (i, value) in out.iter_mut().enumerate().take(size / 2 + 1) {
            *value = self.re[i] * self.re[i] + self.im[i] * self.im[i];
        }
    }
}

/// The input EffNet expects, matching Essentia's TensorflowInputMusiCNN: 16 kHz audio cut into frames
/// of 512 samples every 256, turned into 96 mel bands, then compressed with log10(1 + 10000x).
pub struct MelSpectrogram {
    spectrum: PowerSpectrum,
    window: Vec<f32>,
    windowed: Vec<f32>,
    power: Vec<f64>,
    band_start: Vec<usize>,
    band_weights: Vec<Vec<f64>>,
}

impl MelSpectrogram {
    pub const FRAME: usize = 512;
    pub const HOP: usize = 256;
    pub const BANDS: usize = 96;
    pub const PATCH_FRAMES: usize = 128;
    const PATCH_STEP_FRAMES: usize = 62 * 4;

    pub fn new() -> Self {
        let window = (0..Self::FRAME)
            .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / (Self::FRAME - 1) as f64).cos()) as f32)
            .collect();
        let points: Vec<f64> = (0..Self::BANDS + 2)
            .map(|i| {
                from_mel(
                    to_mel(0.0)
                        + i as f64 * (to_mel(8_000.0) - to_mel(0.0)) / (Self::BANDS + 1) as f64,
                )
            })
            .collect();
        let hz_per_bin = 8_000.0 / (Self::FRAME / 2) as f64;
        let mut band_start = vec![0usize; Self::BANDS];
        let mut band_weights = vec![Vec::new(); Self::BANDS];
        for (band, weights) in band_weights.iter_mut().enumerate() {
            let low = points[band];
            let mid = points[band + 1];
            let high = points[band + 2];
            let first = (low / hz_per_bin).round() as isize;
            let last = (high / hz_per_bin).round() as isize;
            band_start[band] = first as usize;
            *weights = (first..=last)
                .map(|i| {
                    let hz = i as f64 * hz_per_bin;
                    let rise = if hz >= low && hz < mid {
                        (hz - low) / (mid - low)
                    } else if hz >= mid && hz < high {
                        (high - hz) / (high - mid)
                    } else {
                        0.0
                    };
                    rise * 2.0 / (high - low)
                })
                .collect();
        }
        Self {
            spectrum: PowerSpectrum::new(Self::FRAME),
            window,
            windowed: vec![0.0; Self::FRAME],
            power: vec![0.0; Self::FRAME / 2 + 1],
            band_start,
            band_weights,
        }
    }

    /// Fills 96 values for the frame at `start` into `out` at `out_offset`.
    pub fn frame(&mut self, pcm: &[f32], start: usize, out: &mut [f32], out_offset: usize) {
        if start + Self::FRAME > pcm.len() {
            return;
        }
        for (i, value) in self.windowed.iter_mut().enumerate() {
            *value = pcm[start + i] * self.window[i];
        }
        self.spectrum.compute(&self.windowed, &mut self.power);
        for band in 0..Self::BANDS {
            let weights = &self.band_weights[band];
            let first = self.band_start[band];
            let sum: f64 = weights
                .iter()
                .enumerate()
                .map(|(i, w)| w * self.power[first + i])
                .sum();
            out[out_offset + band] = (1.0 + 10_000.0 * sum).log10() as f32;
        }
    }

    /// One 96-value frame, for callers that don't need to fill a patch.
    pub fn frame_vec(&mut self, pcm: &[f32], start: usize) -> Vec<f32> {
        let mut out = vec![0.0; Self::BANDS];
        self.frame(pcm, start, &mut out, 0);
        out
    }

    /// Patches of 128 frames, taking every fourth of the positions EffNet's authors use. Tested on 30
    /// songs, the averaged result stays above 0.995 cosine of the full version at a quarter of the work.
    pub fn patches(&mut self, pcm: &[f32]) -> Vec<Vec<f32>> {
        let frames = if pcm.len() < Self::FRAME {
            0
        } else {
            (pcm.len() - Self::FRAME) / Self::HOP + 1
        };
        let mut patches = Vec::new();
        let mut first = 0;
        while first + Self::PATCH_FRAMES <= frames {
            let mut patch = vec![0.0; Self::PATCH_FRAMES * Self::BANDS];
            for f in 0..Self::PATCH_FRAMES {
                self.frame(pcm, (first + f) * Self::HOP, &mut patch, f * Self::BANDS);
            }
            patches.push(patch);
            first += Self::PATCH_STEP_FRAMES;
        }
        patches
    }
}

impl Default for MelSpectrogram {
    fn default() -> Self {
        Self::new()
    }
}

fn to_mel(hz: f64) -> f64 {
    if hz < 1000.0 {
        3.0 * hz / 200.0
    } else {
        15.0 + 27.0 * (hz / 1000.0).log10() / 6.4_f64.log10()
    }
}

fn from_mel(mel: f64) -> f64 {
    if mel < 15.0 {
        200.0 * mel / 3.0
    } else {
        1000.0 * 6.4_f64.powf((mel - 15.0) / 27.0)
    }
}

/// Twelve pitch-class strengths, four times a second, stored as bytes. This is what melody matching reads.
pub struct Chroma;

impl Chroma {
    const FRAME: usize = 4096;
    const HOP: usize = 4000;
    const SAMPLE_RATE: u32 = 16_000;
    /// Ten minutes, enough to recognise a song inside a long mix.
    const MAX_FRAMES: usize = 2400;

    pub fn frames(pcm: &[f32]) -> Vec<u8> {
        let count = if pcm.len() <= Self::FRAME {
            0
        } else {
            ((pcm.len() - Self::FRAME) / Self::HOP).min(Self::MAX_FRAMES)
        };
        let mut out = vec![0u8; count * 12];
        if count == 0 {
            return out;
        }
        let mut spectrum = PowerSpectrum::new(Self::FRAME);
        let window: Vec<f32> = (0..Self::FRAME)
            .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / (Self::FRAME - 1) as f64).cos()) as f32)
            .collect();
        let bin_hz = Self::SAMPLE_RATE as f64 / Self::FRAME as f64;
        let first_bin = (100.0 / bin_hz).ceil() as usize;
        let last_bin = (2000.0 / bin_hz) as usize;
        let pitch_class: Vec<usize> = (first_bin..=last_bin)
            .map(|i| (12.0 * ((i as f64 * bin_hz) / 440.0).log2()).round() as i64)
            .map(|value| value.rem_euclid(12) as usize)
            .collect();
        let mut windowed = vec![0.0; Self::FRAME];
        let mut power = vec![0.0; Self::FRAME / 2 + 1];
        let mut classes = [0.0f64; 12];
        for f in 0..count {
            for (i, value) in windowed.iter_mut().enumerate() {
                *value = pcm[f * Self::HOP + i] * window[i];
            }
            spectrum.compute(&windowed, &mut power);
            classes.fill(0.0);
            for (i, &class) in pitch_class.iter().enumerate() {
                classes[class] += power[first_bin + i];
            }
            let mut norm = 0.0;
            for value in &mut classes {
                *value = value.sqrt();
                norm += *value * *value;
            }
            norm = norm.sqrt() + 1e-9;
            for (c, value) in classes.iter().enumerate() {
                out[f * 12 + c] = (value / norm * 255.0).round() as u8;
            }
        }
        out
    }
}

/// Linear interpolation, the same resampling the reference embeddings used, and safe across decoder buffers.
pub struct LinearResampler {
    step: f64,
    position: f64,
    previous: f32,
}

impl LinearResampler {
    pub fn new(input_rate: u32, output_rate: u32) -> Self {
        Self {
            step: input_rate as f64 / output_rate as f64,
            position: 0.0,
            previous: 0.0,
        }
    }

    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new();
        }
        let capacity = (input.len() as f64 / self.step) as usize + 2;
        let mut out = Vec::with_capacity(capacity);
        // position counts from the sample before this buffer, which sits at -1.
        while self.position < input.len() as f64 - 1.0 && out.len() < capacity {
            let index = self.position.floor() as isize;
            let fraction = (self.position - index as f64) as f32;
            let from = if index < 0 {
                self.previous
            } else {
                input[index as usize]
            };
            out.push(from + (input[(index + 1) as usize] - from) * fraction);
            self.position += self.step;
        }
        self.previous = input[input.len() - 1];
        self.position -= input.len() as f64;
        out
    }
}

/// Android's PCM encodings, kept here so the reading rules can be checked without an Android device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleEncoding {
    Pcm16,
    Pcm24,
    Pcm32,
    Float,
    /// An encoding this reader doesn't know; refused instead of misread.
    Unknown(u32),
}

/// Turns decoder output into floats. `None` for a format this doesn't know, rather than misreading it.
pub fn samples(bytes: &[u8], encoding: SampleEncoding) -> Option<Vec<f32>> {
    match encoding {
        SampleEncoding::Pcm16 => Some(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|chunk| i16::from_le_bytes(*chunk) as f32 / 32768.0)
                .collect(),
        ),
        SampleEncoding::Pcm32 => Some(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| i32::from_le_bytes(*chunk) as f32 / 2_147_483_648.0)
                .collect(),
        ),
        SampleEncoding::Float => Some(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| f32::from_le_bytes(*chunk))
                .collect(),
        ),
        SampleEncoding::Pcm24 => Some(
            bytes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|chunk| {
                    let value = chunk[0] as i32
                        | ((chunk[1] as i32) << 8)
                        | ((chunk[2] as i8 as i32) << 16);
                    value as f32 / 8_388_608.0
                })
                .collect(),
        ),
        SampleEncoding::Unknown(_) => None,
    }
}

/// Averages interleaved samples to one channel.
pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The expected numbers come from Essentia, the library EffNet was trained against.
    const MEL_EXPECTED: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../app/src/test/resources/analysis/mel_expected.txt"
    ));
    fn resource(text: &str) -> Vec<Vec<f32>> {
        text.lines()
            .map(|line| {
                line.split_whitespace()
                    .map(|value| value.parse().unwrap())
                    .collect()
            })
            .collect()
    }

    fn signal() -> Vec<f32> {
        (0..32_000)
            .map(|i| {
                let t = i as f64 / 16_000.0;
                (0.3 * (2.0 * PI * 440.0 * t).sin()
                    + 0.2 * (2.0 * PI * 1234.5 * t).sin()
                    + 0.1 * (2.0 * PI * 90.0 * t).sin()) as f32
            })
            .collect()
    }

    fn assert_close(actual: &[f32], expected: &[f32], tolerance: f32) {
        assert_eq!(actual.len(), expected.len());
        for (i, (a, e)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (a - e).abs() <= tolerance,
                "value {i}: {a} differs from {e} by more than {tolerance}"
            );
        }
    }

    #[test]
    fn mel_frames_match_essentia() {
        let expected = resource(MEL_EXPECTED);
        let signal = signal();
        let mut mel = MelSpectrogram::new();
        for (row, frame) in [0, 1, 50, 123].into_iter().enumerate() {
            assert_close(&mel.frame_vec(&signal, frame * 256), &expected[row], 0.002);
        }
    }

    #[test]
    fn patches_are_every_248_frames_and_128_frames_long() {
        let mut mel = MelSpectrogram::new();
        let patches = mel.patches(&vec![0.0; 16_000 * 10]);
        // 10 s is 624 usable frames, so patches start at frames 0, 248 and 496.
        assert_eq!(3, patches.len());
        assert_eq!(128 * 96, patches[0].len());
    }

    #[test]
    fn audio_shorter_than_one_patch_gives_no_patches() {
        assert!(MelSpectrogram::new().patches(&vec![0.0; 1000]).is_empty());
    }

    #[test]
    fn chroma_matches_the_prototype() {
        let expected = resource(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../app/src/test/resources/analysis/chroma_expected.txt"
        )));
        let chroma = Chroma::frames(&signal());
        assert_eq!(expected.len(), chroma.len() / 12);
        for (row, values) in expected.iter().enumerate() {
            let actual: Vec<f32> = (0..12)
                .map(|i| chroma[row * 12 + i] as f32 / 255.0)
                .collect();
            assert_close(&actual, values, 0.006);
        }
    }

    #[test]
    fn resampling_keeps_the_pitch_of_a_tone() {
        let input: Vec<f32> = (0..44_100)
            .map(|i| (2.0 * PI * 440.0 * i as f64 / 44_100.0).sin() as f32)
            .collect();
        let resampled = LinearResampler::new(44_100, 16_000).push(&input);
        assert!((resampled.len() as f32 - 16_000.0).abs() <= 2.0);
        let crossings = resampled
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count();
        assert!((crossings as f32 - 880.0).abs() <= 4.0);
    }

    #[test]
    fn resampling_across_buffers_matches_one_buffer() {
        let input: Vec<f32> = (0..4_410)
            .map(|i| (2.0 * PI * 300.0 * i as f64 / 44_100.0).sin() as f32)
            .collect();
        let whole = LinearResampler::new(44_100, 16_000).push(&input);
        let mut resampler = LinearResampler::new(44_100, 16_000);
        let mut split = resampler.push(&input[..1_000]);
        split.extend(resampler.push(&input[1_000..]));
        assert_close(&split, &whole, 1e-5);
    }

    #[test]
    fn sixteen_bit_samples_are_read() {
        assert_close(
            &samples(&[0, 0x40, 0, 0xC0], SampleEncoding::Pcm16).unwrap(),
            &[0.5, -0.5],
            1e-4,
        );
    }

    #[test]
    fn twenty_four_bit_samples_are_read() {
        assert_close(
            &samples(&[0, 0, 0x40, 0, 0, 0xC0], SampleEncoding::Pcm24).unwrap(),
            &[0.5, -0.5],
            1e-4,
        );
    }

    #[test]
    fn thirty_two_bit_samples_are_read() {
        assert_close(
            &samples(&[0, 0, 0, 0x40, 0, 0, 0, 0xC0], SampleEncoding::Pcm32).unwrap(),
            &[0.5, -0.5],
            1e-4,
        );
    }

    #[test]
    fn float_samples_are_read() {
        let mut bytes = Vec::new();
        bytes.extend(0.25_f32.to_le_bytes());
        bytes.extend((-1.0_f32).to_le_bytes());
        assert_close(
            &samples(&bytes, SampleEncoding::Float).unwrap(),
            &[0.25, -1.0],
            1e-6,
        );
    }

    #[test]
    fn an_unreadable_sample_format_is_refused_instead_of_misread() {
        assert_eq!(samples(&[0; 4], SampleEncoding::Unknown(9999)), None);
    }

    #[test]
    fn stereo_is_averaged_to_mono() {
        assert_close(&to_mono(&[1.0, 0.0, -0.5, 0.0], 2), &[0.5, -0.25], 1e-6);
    }
}
