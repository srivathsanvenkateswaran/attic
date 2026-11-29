// Ported from AndroidX Palette 1.1.0, Copyright The Android Open Source Project, Apache License 2.0.
//! Palette's swatch selection for a cover: 5-bit median cut, `Target` scoring and Attic's deepen step.
//!
//! Android calls `Palette.from(bitmap).generate()` and takes the vibrant swatch, else muted, else
//! dominant, then deepens it. This module follows that path, including the default resize area, the
//! default filter, the six exclusive targets and the order in which they claim colours.

use std::borrow::Cow;

use egui::Color32;

/// Default `Builder` area: a bitmap larger than 112 by 112 pixels is scaled down before quantising.
const RESIZE_AREA: usize = 12_544;
/// Default `Builder` maximum colour count.
const MAX_COLORS: usize = 16;
/// Bits per channel in Palette's histogram.
const WORD_WIDTH: i32 = 5;
const WORD_MASK: i32 = 31;

/// A swatch Palette produced: an opaque sRGB colour and its population.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Swatch {
    rgb: u32,
    population: i32,
}

/// Hue in degrees, saturation and lightness, as Palette's `ColorUtils` computes them in `f32`.
#[derive(Clone, Copy, Debug)]
struct Hsl {
    hue: f32,
    saturation: f32,
    lightness: f32,
}

/// Which channel a box is split along. Matches Palette's `COMPONENT_*` constants.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Red,
    Green,
    Blue,
}

/// A range of the sorted 5-bit colours, with the bounds and population Palette's `Vbox` tracks.
#[derive(Clone, Debug)]
struct Vbox {
    lower: usize,
    upper: usize,
    population: i32,
    min_red: i32,
    max_red: i32,
    min_green: i32,
    max_green: i32,
    min_blue: i32,
    max_blue: i32,
}

impl Vbox {
    fn new(lower: usize, upper: usize, colors: &[i32], histogram: &[i32]) -> Self {
        let mut bounds = Self {
            lower,
            upper,
            population: 0,
            min_red: i32::MAX,
            max_red: i32::MIN,
            min_green: i32::MAX,
            max_green: i32::MIN,
            min_blue: i32::MAX,
            max_blue: i32::MIN,
        };
        bounds.fit(colors, histogram);
        bounds
    }

    /// Recomputes the bounds and population from the colours in the range.
    fn fit(&mut self, colors: &[i32], histogram: &[i32]) {
        self.population = 0;
        self.min_red = i32::MAX;
        self.max_red = i32::MIN;
        self.min_green = i32::MAX;
        self.max_green = i32::MIN;
        self.min_blue = i32::MAX;
        self.max_blue = i32::MIN;
        for &color in &colors[self.lower..=self.upper] {
            self.population += histogram[color as usize];
            let (r, g, b) = channels(color);
            self.max_red = self.max_red.max(r);
            self.min_red = self.min_red.min(r);
            self.max_green = self.max_green.max(g);
            self.min_green = self.min_green.min(g);
            self.max_blue = self.max_blue.max(b);
            self.min_blue = self.min_blue.min(b);
        }
    }

    fn can_split(&self) -> bool {
        self.upper + 1 - self.lower > 1
    }

    fn volume(&self) -> i32 {
        (self.max_red - self.min_red + 1)
            * (self.max_green - self.min_green + 1)
            * (self.max_blue - self.min_blue + 1)
    }

    /// The channel with the widest range; ties pick red, then green, as Palette does.
    fn longest_dimension(&self) -> Dimension {
        let red = self.max_red - self.min_red;
        let green = self.max_green - self.min_green;
        let blue = self.max_blue - self.min_blue;
        if red >= green && red >= blue {
            Dimension::Red
        } else if green >= red && green >= blue {
            Dimension::Green
        } else {
            Dimension::Blue
        }
    }

    /// Sorts the chosen channel to the front of each packed colour, finds where half the population
    /// lies, then puts the colours back. Java's sort has no duplicate keys here: each histogram entry
    /// appears once.
    fn split_point(&self, colors: &mut [i32], histogram: &[i32]) -> usize {
        let dimension = self.longest_dimension();
        modify_significant_octet(colors, self.lower, self.upper, dimension);
        colors[self.lower..=self.upper].sort_unstable();
        modify_significant_octet(colors, self.lower, self.upper, dimension);
        let half = self.population / 2;
        let mut seen = 0;
        for index in self.lower..=self.upper {
            seen += histogram[colors[index] as usize];
            if seen >= half {
                return (self.upper - 1).min(index);
            }
        }
        self.lower
    }

    /// The population-weighted mean of the box's 5-bit colours, as a swatch.
    fn average(&self, colors: &[i32], histogram: &[i32]) -> Option<Swatch> {
        let mut red = 0_i64;
        let mut green = 0_i64;
        let mut blue = 0_i64;
        let mut population = 0_i64;
        for &color in &colors[self.lower..=self.upper] {
            let count = i64::from(histogram[color as usize]);
            let (r, g, b) = channels(color);
            population += count;
            red += count * i64::from(r);
            green += count * i64::from(g);
            blue += count * i64::from(b);
        }
        if population == 0 {
            return None;
        }
        let mean = |sum: i64| -> u8 {
            (sum as f32 / population as f32)
                .round()
                .clamp(0.0, WORD_MASK as f32) as u8
        };
        let rgb = argb(
            u32::from(mean(red)) << 3,
            u32::from(mean(green)) << 3,
            u32::from(mean(blue)) << 3,
        );
        Some(Swatch {
            rgb,
            population: population as i32,
        })
    }
}

/// A binary heap that matches Java's `PriorityQueue` sift rules, including which of two equal-volume
/// boxes comes out first. Palette's swatch order depends on it when scores tie.
struct BoxHeap {
    data: Vec<usize>,
    volumes: Vec<i32>,
}

impl BoxHeap {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            data: Vec::with_capacity(capacity),
            volumes: Vec::new(),
        }
    }

    fn set_volumes(&mut self, volumes: Vec<i32>) {
        self.volumes = volumes;
    }

    fn len(&self) -> usize {
        self.data.len()
    }

    /// Java's comparator returns `other.volume - this.volume`, so the largest volume has priority and
    /// an equal volume stays where it was inserted.
    fn above(&self, child: usize, parent: usize) -> bool {
        self.volumes[self.data[child]] > self.volumes[self.data[parent]]
    }

    fn right_wins(&self, left: usize, right: usize) -> bool {
        self.volumes[self.data[right]] > self.volumes[self.data[left]]
    }

    fn offer(&mut self, index: usize) {
        self.data.push(index);
        let mut child = self.data.len() - 1;
        while child > 0 {
            let parent = (child - 1) / 2;
            if !self.above(child, parent) {
                break;
            }
            self.data.swap(child, parent);
            child = parent;
        }
    }

    fn poll(&mut self) -> Option<usize> {
        if self.data.is_empty() {
            return None;
        }
        let result = self.data[0];
        let last = self.data.pop()?;
        if self.data.is_empty() {
            return Some(result);
        }
        let mut parent = 0;
        let half = self.data.len() / 2;
        while parent < half {
            let mut child = 2 * parent + 1;
            if child + 1 < self.data.len() && self.right_wins(child, child + 1) {
                child += 1;
            }
            // Java stops when `compare(x, child) <= 0`, i.e. when x's volume is at least the child's.
            if self.volumes[last] >= self.volumes[self.data[child]] {
                break;
            }
            self.data[parent] = self.data[child];
            parent = child;
        }
        self.data[parent] = last;
        Some(result)
    }
}

/// One of Palette's six default targets. Bounds and weights come from `Target`'s constants.
struct Target {
    min_saturation: f32,
    target_saturation: f32,
    max_saturation: f32,
    min_lightness: f32,
    target_lightness: f32,
    max_lightness: f32,
}

/// In builder order: light vibrant, vibrant, dark vibrant, light muted, muted, dark muted. The order
/// matters because targets are exclusive and claim swatches in turn.
const TARGETS: [Target; 6] = [
    Target {
        min_saturation: 0.35,
        target_saturation: 1.0,
        max_saturation: 1.0,
        min_lightness: 0.55,
        target_lightness: 0.74,
        max_lightness: 1.0,
    },
    Target {
        min_saturation: 0.35,
        target_saturation: 1.0,
        max_saturation: 1.0,
        min_lightness: 0.3,
        target_lightness: 0.5,
        max_lightness: 0.7,
    },
    Target {
        min_saturation: 0.35,
        target_saturation: 1.0,
        max_saturation: 1.0,
        min_lightness: 0.0,
        target_lightness: 0.26,
        max_lightness: 0.45,
    },
    Target {
        min_saturation: 0.0,
        target_saturation: 0.3,
        max_saturation: 0.4,
        min_lightness: 0.55,
        target_lightness: 0.74,
        max_lightness: 1.0,
    },
    Target {
        min_saturation: 0.0,
        target_saturation: 0.3,
        max_saturation: 0.4,
        min_lightness: 0.3,
        target_lightness: 0.5,
        max_lightness: 0.7,
    },
    Target {
        min_saturation: 0.0,
        target_saturation: 0.3,
        max_saturation: 0.4,
        min_lightness: 0.0,
        target_lightness: 0.26,
        max_lightness: 0.45,
    },
];

const WEIGHT_SATURATION: f32 = 0.24;
const WEIGHT_LIGHTNESS: f32 = 0.52;
const WEIGHT_POPULATION: f32 = 0.24;

/// Picks a cover's seed the way Android's `coverTint` does: the vibrant swatch Palette finds, else
/// muted, else dominant, deepened to keep white text readable. `None` means no usable pixels, which is
/// where Art.kt keeps its fallback colour.
pub(super) fn seed(pixels: &[u8], width: usize, height: usize) -> Option<Color32> {
    let count = width.checked_mul(height)?.checked_mul(4)?;
    if count == 0 || pixels.len() != count {
        return None;
    }
    // A decoded fully transparent bitmap has no visible colour; Art.kt falls back for it.
    if pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        return None;
    }

    let (pixels, _, _) = resize(pixels, width, height);
    let swatches = quantize(&pixels);
    let swatch = select(&swatches)?;
    Some(deepen(swatch))
}

/// Palette's default resize: `ceil(width * sqrt(12544 / area))` by `ceil(height * scale)`, with
/// filtering on. Here the filter is bilinear over straight RGB channels; the source pixels are
/// already un-premultiplied, as `Bitmap.getPixels` returns them on Android.
fn resize(pixels: &[u8], width: usize, height: usize) -> (Cow<'_, [u8]>, usize, usize) {
    let area = width * height;
    if area <= RESIZE_AREA {
        return (Cow::Borrowed(pixels), width, height);
    }
    let scale = (RESIZE_AREA as f64 / area as f64).sqrt();
    let new_width = ((width as f64 * scale).ceil() as usize).clamp(1, width);
    let new_height = ((height as f64 * scale).ceil() as usize).clamp(1, height);
    let mut out = vec![0_u8; new_width * new_height * 4];
    for y in 0..new_height {
        let source_y = (y as f64 + 0.5) * height as f64 / new_height as f64 - 0.5;
        let y0 = source_y.floor();
        let wy = source_y - y0;
        for x in 0..new_width {
            let source_x = (x as f64 + 0.5) * width as f64 / new_width as f64 - 0.5;
            let x0 = source_x.floor();
            let wx = source_x - x0;
            let mut channels = [0.0_f64; 4];
            for (dy, weight_y) in [(0.0, 1.0 - wy), (1.0, wy)] {
                let sy = (y0 + dy) as isize;
                let sy = sy.clamp(0, height as isize - 1) as usize;
                for (dx, weight_x) in [(0.0, 1.0 - wx), (1.0, wx)] {
                    let sx = (x0 + dx) as isize;
                    let sx = sx.clamp(0, width as isize - 1) as usize;
                    let pixel = &pixels[(sy * width + sx) * 4..][..4];
                    let weight = weight_x * weight_y;
                    for channel in 0..4 {
                        channels[channel] += f64::from(pixel[channel]) * weight;
                    }
                }
            }
            let out_pixel = &mut out[(y * new_width + x) * 4..][..4];
            for channel in 0..4 {
                out_pixel[channel] = channels[channel].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    (Cow::Owned(out), new_width, new_height)
}

/// Builds Palette's 5-bit histogram, removes colours the default filter rejects and median-cuts the
/// rest into at most 16 swatches.
fn quantize(pixels: &[u8]) -> Vec<Swatch> {
    let mut histogram = vec![0_i32; 1 << (3 * WORD_WIDTH as usize)];
    for pixel in pixels.as_chunks::<4>().0 {
        let color = quantize_rgb(pixel[0], pixel[1], pixel[2]);
        histogram[color as usize] += 1;
    }
    let mut colors = Vec::new();
    for (color, count) in histogram.iter_mut().enumerate() {
        if *count == 0 {
            continue;
        }
        if ignored(color as i32) {
            *count = 0;
        } else {
            colors.push(color as i32);
        }
    }
    if colors.len() <= MAX_COLORS {
        return colors
            .into_iter()
            .map(|color| Swatch {
                rgb: approximate(color),
                population: histogram[color as usize],
            })
            .collect();
    }

    let mut boxes = vec![Vbox::new(0, colors.len() - 1, &colors, &histogram)];
    let mut heap = BoxHeap::with_capacity(MAX_COLORS);
    heap.offer(0);
    while heap.len() < MAX_COLORS {
        let Some(index) = heap.poll() else { break };
        if !boxes[index].can_split() {
            break;
        }
        let point = boxes[index].split_point(&mut colors, &histogram);
        let upper = boxes[index].upper;
        let second = Vbox::new(point + 1, upper, &colors, &histogram);
        boxes[index].upper = point;
        boxes[index].fit(&colors, &histogram);
        let second_index = boxes.len();
        boxes.push(second);
        heap.set_volumes(boxes.iter().map(Vbox::volume).collect());
        heap.offer(second_index);
        heap.offer(index);
    }

    // Palette iterates the queue's backing array, not the priority order, when it averages boxes.
    heap.data
        .iter()
        .filter_map(|&index| boxes[index].average(&colors, &histogram))
        .filter(|swatch| !ignored_rgb(swatch.rgb))
        .collect()
}

/// Runs all six targets in builder order, then returns the swatch Art.kt asks for.
fn select(swatches: &[Swatch]) -> Option<Swatch> {
    // Palette's findDominantSwatch keeps the first swatch on a population tie.
    let mut dominant = *swatches.first()?;
    for swatch in &swatches[1..] {
        if swatch.population > dominant.population {
            dominant = *swatch;
        }
    }
    let mut claimed = Vec::new();
    let mut selected: Vec<Option<usize>> = vec![None; TARGETS.len()];
    for (target_index, target) in TARGETS.iter().enumerate() {
        let mut best: Option<(f32, usize)> = None;
        for (index, swatch) in swatches.iter().enumerate() {
            let hsl = rgb_to_hsl(swatch.rgb);
            if hsl.saturation < target.min_saturation
                || hsl.saturation > target.max_saturation
                || hsl.lightness < target.min_lightness
                || hsl.lightness > target.max_lightness
                || claimed.contains(&swatch.rgb)
            {
                continue;
            }
            let score = score(hsl, target, swatch.population, dominant.population);
            if best.is_none_or(|(previous, _)| score > previous) {
                best = Some((score, index));
            }
        }
        if let Some((_, index)) = best {
            selected[target_index] = Some(index);
            claimed.push(swatches[index].rgb);
        }
    }
    let index = selected[1].or(selected[4]).or_else(|| {
        swatches
            .iter()
            .position(|swatch| swatch.rgb == dominant.rgb)
    })?;
    swatches.get(index).copied()
}

/// Palette's weighted score: closeness to the target's saturation and lightness, then population.
fn score(target_hsl: Hsl, target: &Target, population: i32, dominant: i32) -> f32 {
    let saturation =
        WEIGHT_SATURATION * (1.0 - (target_hsl.saturation - target.target_saturation).abs());
    let lightness =
        WEIGHT_LIGHTNESS * (1.0 - (target_hsl.lightness - target.target_lightness).abs());
    let population = WEIGHT_POPULATION * (population as f32 / dominant as f32);
    (saturation + lightness) + population
}

/// Art.kt's `deepenTint`: cap saturation, hold lightness between 0.2 and 0.3.
fn deepen(swatch: Swatch) -> Color32 {
    let hsl = rgb_to_hsl(swatch.rgb);
    hsl_to_color(Hsl {
        hue: hsl.hue,
        saturation: hsl.saturation.min(0.62),
        lightness: hsl.lightness.clamp(0.2, 0.3),
    })
}

/// Palette's default filter: drop near-black and near-white lightness, and low-saturation hues on
/// the red I-line. The thresholds are `f32` in `Palette$1`.
fn ignored(color: i32) -> bool {
    ignored_rgb(approximate(color))
}

fn ignored_rgb(rgb: u32) -> bool {
    let hsl = rgb_to_hsl(rgb);
    hsl.lightness <= 0.05
        || hsl.lightness >= 0.95
        || (hsl.hue >= 10.0 && hsl.hue <= 37.0 && hsl.saturation <= 0.82)
}

/// `ColorUtils.RGBToHSL`, in `f32` so the filter's thresholds round the same way they do on Android.
fn rgb_to_hsl(rgb: u32) -> Hsl {
    let r = f32::from(((rgb >> 16) & 0xff) as u8) / 255.0;
    let g = f32::from(((rgb >> 8) & 0xff) as u8) / 255.0;
    let b = f32::from((rgb & 0xff) as u8) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let lightness = (max + min) / 2.0;
    let (hue, saturation) = if max == min {
        (0.0, 0.0)
    } else {
        let hue = if max == r {
            ((g - b) / delta) % 6.0
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        (hue, delta / (1.0 - (2.0 * lightness - 1.0).abs()))
    };
    let mut hue = (hue * 60.0) % 360.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    Hsl {
        hue: hue.clamp(0.0, 360.0),
        saturation: saturation.clamp(0.0, 1.0),
        lightness: lightness.clamp(0.0, 1.0),
    }
}

/// `ColorUtils.HSLToColor`, using the same `f32` maths and `Math.round` steps as Android.
fn hsl_to_color(hsl: Hsl) -> Color32 {
    let Hsl {
        hue,
        saturation,
        lightness,
    } = hsl;
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let middle = lightness - 0.5 * chroma;
    let x = chroma * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (hue as i32) / 60 {
        0 => (chroma + middle, x + middle, middle),
        1 => (x + middle, chroma + middle, middle),
        2 => (middle, chroma + middle, x + middle),
        3 => (middle, x + middle, chroma + middle),
        4 => (x + middle, middle, chroma + middle),
        _ => (chroma + middle, middle, x + middle),
    };
    let round = |channel: f32| (channel * 255.0).round().clamp(0.0, 255.0) as u32;
    Color32::from_rgb(round(r) as u8, round(g) as u8, round(b) as u8)
}

fn quantize_rgb(r: u8, g: u8, b: u8) -> i32 {
    (i32::from(r >> 3) << 10) | (i32::from(g >> 3) << 5) | i32::from(b >> 3)
}

fn approximate(color: i32) -> u32 {
    let (r, g, b) = channels(color);
    argb((r << 3) as u32, (g << 3) as u32, (b << 3) as u32)
}

fn channels(color: i32) -> (i32, i32, i32) {
    (
        (color >> 10) & WORD_MASK,
        (color >> 5) & WORD_MASK,
        color & WORD_MASK,
    )
}

fn argb(r: u32, g: u32, b: u32) -> u32 {
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

/// Rotates a channel into the high bits so an ascending sort orders by that channel. Palette calls
/// this before and after sorting the range.
fn modify_significant_octet(colors: &mut [i32], lower: usize, upper: usize, dimension: Dimension) {
    if dimension == Dimension::Red {
        return;
    }
    for color in &mut colors[lower..=upper] {
        let (r, g, b) = channels(*color);
        *color = if dimension == Dimension::Green {
            (g << 10) | (r << 5) | b
        } else {
            (b << 10) | (g << 5) | r
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
        let mut pixels = vec![0_u8; width * height * 4];
        for y in 0..height {
            for x in 0..width {
                pixels[(y * width + x) * 4..][..4].copy_from_slice(&pixel(x, y));
            }
        }
        pixels
    }

    fn patch(
        width: usize,
        height: usize,
        background: [u8; 4],
        patch: [u8; 4],
        patch_width: usize,
        patch_height: usize,
    ) -> Vec<u8> {
        image(width, height, |x, y| {
            if x < patch_width && y < patch_height {
                patch
            } else {
                background
            }
        })
    }

    fn seed_hex(pixels: &[u8], width: usize, height: usize) -> Option<u32> {
        seed(pixels, width, height).map(|color| {
            let [r, g, b, _] = color.to_array();
            argb(u32::from(r), u32::from(g), u32::from(b))
        })
    }

    #[test]
    fn a_mostly_red_cover_takes_palettes_vibrant_swatch() {
        // Real Palette 1.1.0 on this image: dominant and vibrant ffC81818, tint ff7C1D1D.
        let pixels = patch(10, 10, [200, 30, 30, 255], [30, 60, 240, 255], 2, 2);
        assert_eq!(seed_hex(&pixels, 10, 10), Some(0xFF7C1D1D));
    }

    #[test]
    fn a_grey_cover_falls_through_to_the_muted_swatch() {
        // Palette finds no vibrant swatch for grey; its muted swatch is ff686868, tint ff4D4D4D.
        let pixels = image(8, 8, |_, _| [110, 110, 110, 255]);
        assert_eq!(seed_hex(&pixels, 8, 8), Some(0xFF4D4D4D));
    }

    #[test]
    fn transparent_and_near_black_covers_have_no_seed() {
        let pixels = image(4, 4, |_, _| [0, 0, 0, 0]);
        assert_eq!(seed(&pixels, 4, 4), None);
        let pixels = image(4, 4, |_, _| [3, 3, 3, 255]);
        assert_eq!(seed(&pixels, 4, 4), None);
        assert_eq!(seed(&[], 0, 0), None);
        assert_eq!(seed(&[0, 0, 0, 255], 2, 2), None);
    }

    #[test]
    fn near_black_and_near_white_pixels_are_filtered_out() {
        // Palette returns the blue patch: ff2850C8, deepened to ff1D357C.
        let pixels = patch(6, 6, [3, 3, 3, 255], [40, 80, 200, 255], 2, 2);
        assert_eq!(seed_hex(&pixels, 6, 6), Some(0xFF1D357C));
        // The white background is filtered out; the orange patch lies on the red I-line and is too
        // desaturated, so Palette finds no colour at all.
        let pixels = patch(6, 6, [250, 250, 250, 255], [190, 60, 30, 255], 2, 2);
        assert_eq!(seed_hex(&pixels, 6, 6), None);
    }

    #[test]
    fn the_default_filter_drops_low_saturation_red_i_line_colours() {
        // Hue about 22 degrees, saturation about 0.7: rejected by Palette's isNearRedILine, so the
        // blue patch wins. Real Palette 1.1.0 deepens it to ff213078.
        let pixels = patch(6, 6, [200, 100, 40, 255], [60, 80, 200, 255], 2, 2);
        assert_eq!(seed_hex(&pixels, 6, 6), Some(0xFF213078));
        // The same hue saturated above 0.82 survives and, being dominant and vivid, wins instead.
        let pixels = patch(6, 6, [200, 40, 10, 255], [60, 80, 200, 255], 2, 2);
        assert_eq!(seed_hex(&pixels, 6, 6), Some(0xFF7C2D1D));
    }

    #[test]
    fn the_quantizer_matches_palette_on_a_many_colour_image() {
        // Real Palette 1.1.0: dominant ff902058, vibrant ff18D070, tint ff1D7C4A.
        let pixels = image(40, 40, |x, y| {
            [(x * 6) as u8, (y * 6) as u8, ((x + y) * 3) as u8, 255]
        });
        assert_eq!(seed_hex(&pixels, 40, 40), Some(0xFF1D7C4A));
        assert_eq!(seed_hex(&pixels, 40, 40), Some(0xFF1D7C4A));
    }

    #[test]
    fn hand_traced_swatches_match_the_java_target_logic() {
        // One solid blue: its quantized colour is ff1838F0; HSL lightness 0.53 and saturation 0.91
        // fall inside VIBRANT, whose score beats the muted targets. Deepening gives ff1D2B7C.
        let pixels = image(1, 1, |_, _| [30, 60, 240, 255]);
        assert_eq!(seed_hex(&pixels, 1, 1), Some(0xFF1D2B7C));

        // Two swatches of equal population: the larger, muted red is dominant (ff781810), but the
        // smaller green is closer to VIBRANT's target (ff189038). Art.kt takes the vibrant one.
        let pixels = patch(8, 8, [120, 30, 20, 255], [30, 150, 60, 255], 3, 3);
        assert_eq!(seed_hex(&pixels, 8, 8), Some(0xFF1D7C36));

        // A bright yellow patch on near-black: the patch is the only colour VIBRANT can score, and
        // the dark background is not dominant. Palette picks ffF0B010, deepened to ff7C611D.
        let pixels = patch(8, 8, [20, 20, 20, 255], [240, 180, 20, 255], 3, 3);
        assert_eq!(seed_hex(&pixels, 8, 8), Some(0xFF7C611D));
    }

    #[test]
    fn oversized_images_are_downscaled_without_panicking() {
        // 200 by 100 has area 20,000, so Palette scales it to 159 by 80 before quantising.
        let pixels = image(200, 100, |x, y| {
            if x < 40 && y < 40 {
                [30, 60, 240, 255]
            } else {
                [200, 30, 30, 255]
            }
        });
        let first = seed(&pixels, 200, 100);
        assert!(first.is_some());
        // An extreme aspect ratio rounds to a one-pixel dimension; that must not divide by zero.
        let pixels = vec![40_u8; 40_004 * 4];
        assert!(seed(&pixels, 20_002, 2).is_some());
    }

    #[test]
    fn twelve_mixed_colour_images_match_real_palette() {
        // Each image was run through the real androidx.palette 1.1.0 classes on the JVM, with the
        // default builder and Art.kt's deepen step; these are the tints it produced.
        let expected = [
            0xFF7C1D7C, 0xFF1D377C, 0xFF7C1D6A, 0xFF7C1D71, 0xFF1D427C, 0xFF7C1D77, 0xFF377326,
            0xFF377821, 0xFF1D6F7C, 0xFF1D777C, 0xFF307C1D, 0xFF2B7C1D,
        ];
        for (index, &want) in expected.iter().enumerate() {
            let pixels = image(7, 7, |x, y| {
                [
                    ((x * 37 + y * 53 + index * 17) % 256) as u8,
                    ((x * 19 + y * 71 + index * 31) % 256) as u8,
                    ((x * 61 + y * 29 + index * 13) % 256) as u8,
                    255,
                ]
            });
            assert_eq!(seed_hex(&pixels, 7, 7), Some(want), "case {index:02}");
        }
    }

    #[test]
    fn hsl_round_trips_palette_swatch_colours() {
        for rgb in [0xFF_C8_18_18, 0xFF_18_38_F0, 0xFF_68_68_68, 0xFF_18_D0_70] {
            let back = hsl_to_color(rgb_to_hsl(rgb));
            let [r, g, b, _] = back.to_array();
            assert_eq!(argb(u32::from(r), u32::from(g), u32::from(b)), rgb);
        }
    }
}
