//! The radix-2 power spectrum from AudioDsp.kt, with its tables computed once.

use std::f64::consts::TAU;

/// Power spectrum of a real signal, written into the caller's `size / 2 + 1` values.
pub(super) struct PowerSpectrum {
    cos_table: Vec<f64>,
    sin_table: Vec<f64>,
    reversed: Vec<usize>,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl PowerSpectrum {
    pub(super) fn new(size: usize) -> Self {
        let cos_table = (0..size / 2)
            .map(|i| (TAU * i as f64 / size as f64).cos())
            .collect();
        let sin_table = (0..size / 2)
            .map(|i| (TAU * i as f64 / size as f64).sin())
            .collect();
        let bits = (size as f64).log2().round() as u32;
        let reversed = (0..size)
            .map(|i| (i as u32).reverse_bits() as usize >> (32 - bits))
            .collect();
        Self {
            cos_table,
            sin_table,
            reversed,
            re: vec![0.0; size],
            im: vec![0.0; size],
        }
    }

    pub(super) fn compute(&mut self, windowed: &[f32], out: &mut [f64]) {
        let size = self.re.len();
        for i in 0..size {
            self.re[i] = windowed[self.reversed[i]] as f64;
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
