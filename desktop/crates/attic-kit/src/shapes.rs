//! Port of `ui/expressive/Shapes.kt` and the wave geometry in `PlayControls.kt`.
//!
//! Values are in points, egui's logical pixels, which corresponds to Android's dp. Every outline
//! function takes a [`Rect`] and returns a closed [`Vec<Pos2>`] (the first point is repeated at the
//! end) with enough points to stay smooth on a 2x display.

use std::cmp::Ordering;
use std::f32::consts::PI;
use std::sync::LazyLock;

use egui::epaint::{PathShape, PathStroke, Vertex, WHITE_UV};
use egui::{Color32, Mesh, Painter, Pos2, Rect, TextureId, pos2};

const TAU: f32 = std::f32::consts::TAU;

/// The corner scale from `ExpressiveShapes`, in points.
pub const EXTRA_SMALL: f32 = 4.0;
pub const SMALL: f32 = 8.0;
pub const MEDIUM: f32 = 12.0;
pub const LARGE: f32 = 16.0;
pub const LARGE_INCREASED: f32 = 20.0;
pub const EXTRA_LARGE: f32 = 28.0;
pub const EXTRA_LARGE_INCREASED: f32 = 32.0;
pub const EXTRA_EXTRA_LARGE: f32 = 48.0;

/// The gap between rows of a group, and the space between two groups.
pub const GROUP_GAP: f32 = 2.0;
pub const GROUP_SPACING: f32 = 12.0;

/// Corner radii in points, one per corner. Kept in f32 because egui's `CornerRadius` is in u8.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerRadii {
    /// Top left, in points.
    pub nw: f32,
    /// Top right, in points.
    pub ne: f32,
    /// Bottom left, in points.
    pub sw: f32,
    /// Bottom right, in points.
    pub se: f32,
}

impl CornerRadii {
    /// The same radius on all four corners.
    pub const fn same(radius: f32) -> Self {
        Self {
            nw: radius,
            ne: radius,
            sw: radius,
            se: radius,
        }
    }

    /// Round to egui's u8 corner radius, clamped to what a u8 can hold.
    pub fn to_egui(self) -> egui::CornerRadius {
        let clamp = |r: f32| r.clamp(0.0, u8::MAX as f32).round() as u8;
        egui::CornerRadius {
            nw: clamp(self.nw),
            ne: clamp(self.ne),
            sw: clamp(self.sw),
            se: clamp(self.se),
        }
    }
}

/// A cover's radius for its size: 8 up to 48, 12 up to 64, 16 up to 128, 20 up to 180, 28 above.
pub fn cover_radius(size: f32) -> f32 {
    if size <= 48.0 {
        SMALL
    } else if size <= 64.0 {
        MEDIUM
    } else if size <= 128.0 {
        LARGE
    } else if size <= 180.0 {
        LARGE_INCREASED
    } else {
        EXTRA_LARGE
    }
}

/// The corners of a cover whose size is known.
pub fn cover(size: f32) -> CornerRadii {
    CornerRadii::same(cover_radius(size))
}

/// The corners of row `index` of `count` in a group: 20 on the outside, 4 inside.
pub fn group_item_shape(index: usize, count: usize) -> CornerRadii {
    let top = if index == 0 {
        LARGE_INCREASED
    } else {
        EXTRA_SMALL
    };
    let bottom = if index + 1 == count {
        LARGE_INCREASED
    } else {
        EXTRA_SMALL
    };
    CornerRadii {
        nw: top,
        ne: top,
        sw: bottom,
        se: bottom,
    }
}

/// The corner a control takes when it is on: 11 up to 36, 12 up to 40, 16 up to 56, 28 above.
pub fn on_corner(height: f32) -> f32 {
    if height <= 36.0 {
        11.0
    } else if height <= 40.0 {
        MEDIUM
    } else if height <= 56.0 {
        LARGE
    } else {
        EXTRA_LARGE
    }
}

/// A play control's corner while playing: 11 at 36, 18 at 56, 28 above.
pub fn play_corner(height: f32) -> f32 {
    if height <= 36.0 {
        11.0
    } else if height <= 56.0 {
        18.0
    } else {
        EXTRA_LARGE
    }
}

/// "Fully round" means half the shorter side of the box.
pub fn pill_radius(rect: Rect) -> f32 {
    0.5 * rect.width().min(rect.height())
}

// ---------------------------------------------------------------------------
// Sampling. Kotlin's radial shapes use 180 points; large outlines need more so a
// segment never spans more than half a point (one physical pixel at 2x).
// ---------------------------------------------------------------------------

/// The point count Kotlin uses for a radial shape.
pub const SAMPLES: usize = 180;
/// The longest outline segment, in points.
pub const SEGMENT_LENGTH: f32 = 0.5;

/// How many points an outline of this size needs. Always even, so radial outlines stay symmetric.
pub fn samples_for(rect: Rect) -> usize {
    let perimeter = 2.0 * (rect.width() + rect.height());
    if !perimeter.is_finite() || perimeter <= 0.0 {
        return SAMPLES;
    }
    let needed = (perimeter / SEGMENT_LENGTH).ceil() as usize;
    let mut n = needed.max(SAMPLES);
    if !n.is_multiple_of(2) {
        n += 1;
    }
    n
}

/// Strip the repeated last point before handing an outline to egui.
fn open_points(outline: &[Pos2]) -> &[Pos2] {
    if outline.len() > 1 && outline.first() == outline.last() {
        &outline[..outline.len() - 1]
    } else {
        outline
    }
}

fn arc_to(points: &mut Vec<Pos2>, center: Pos2, radius: f32, start: f32, end: f32) {
    if radius <= 0.0 {
        points.push(center);
        return;
    }
    let segments = ((radius * (end - start) / SEGMENT_LENGTH).ceil() as usize).max(1);
    for i in 0..=segments {
        let angle = start + (end - start) * (i as f32 / segments as f32);
        points.push(pos2(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        ));
    }
}

/// A closed rounded-rectangle outline, with quarter-circle corners.
pub fn rounded_rect_outline(rect: Rect, radii: CornerRadii) -> Vec<Pos2> {
    let w = rect.width();
    let h = rect.height();
    if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
        return Vec::new();
    }
    let limit = 0.5 * w.min(h);
    let tr = radii.ne.clamp(0.0, limit);
    let br = radii.se.clamp(0.0, limit);
    let bl = radii.sw.clamp(0.0, limit);
    let tl = radii.nw.clamp(0.0, limit);

    let mut points = Vec::new();
    arc_to(
        &mut points,
        pos2(rect.max.x - tr, rect.min.y + tr),
        tr,
        -PI / 2.0,
        0.0,
    );
    arc_to(
        &mut points,
        pos2(rect.max.x - br, rect.max.y - br),
        br,
        0.0,
        PI / 2.0,
    );
    arc_to(
        &mut points,
        pos2(rect.min.x + bl, rect.max.y - bl),
        bl,
        PI / 2.0,
        PI,
    );
    arc_to(
        &mut points,
        pos2(rect.min.x + tl, rect.min.y + tl),
        tl,
        PI,
        3.0 * PI / 2.0,
    );
    for point in &mut points {
        *point = rect.clamp(*point);
    }
    if let Some(&first) = points.first() {
        points.push(first);
    }
    points
}

/// A cover outline, whose radius follows its measured size.
pub fn cover_outline(rect: Rect) -> Vec<Pos2> {
    rounded_rect_outline(rect, cover(rect.width().min(rect.height())))
}

/// A pill outline: fully round at either end.
pub fn pill_outline(rect: Rect) -> Vec<Pos2> {
    rounded_rect_outline(rect, CornerRadii::same(pill_radius(rect)))
}

/// A play control's outline. It is round while paused and squared off while playing.
pub fn play_outline(rect: Rect, playing: bool) -> Vec<Pos2> {
    let radius = if playing {
        play_corner(rect.height())
    } else {
        0.5 * rect.height()
    };
    rounded_rect_outline(rect, CornerRadii::same(radius))
}

// ---------------------------------------------------------------------------
// Radial shapes: a radius at each angle, sampled evenly. Morphing blends radii.
// ---------------------------------------------------------------------------

/// A closed shape described by its radius at each angle around the centre.
///
/// The numbers are fractions of half the width and half the height, so a shape fits any rect.
#[derive(Clone, Debug, PartialEq)]
pub struct RadialShape {
    radii: Vec<f32>,
}

impl RadialShape {
    /// The radius samples, for callers that want to inspect or blend a shape.
    pub fn radii(&self) -> &[f32] {
        &self.radii
    }

    /// Build a shape from a CSS `polygon()` list in percent, star-shaped around the centre.
    pub fn from_polygon(percent_points: &str) -> Self {
        let values = parse_percentages(percent_points);
        let mut polar: Vec<(f32, f32)> = values
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                let (x, y) = (pair[0], pair[1]);
                let angle = y.atan2(x);
                let angle = if angle < 0.0 { angle + TAU } else { angle };
                (angle, (x * x + y * y).sqrt())
            })
            .collect();
        polar.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
        if polar.is_empty() {
            return Self {
                radii: vec![1.0; SAMPLES],
            };
        }
        let radii = (0..SAMPLES)
            .map(|i| {
                let angle = TAU * i as f32 / SAMPLES as f32;
                let after = polar.iter().position(|&(a, _)| a >= angle).unwrap_or(0);
                let before = (after + polar.len() - 1) % polar.len();
                let (a0, r0) = polar[before];
                let (a1, r1) = polar[after];
                let span = (a1 - a0 + TAU) % TAU;
                let into = (angle - a0 + TAU) % TAU;
                if span == 0.0 {
                    r0
                } else {
                    r0 + (r1 - r0) * (into / span)
                }
            })
            .collect();
        Self { radii }
    }

    /// Build a shape from a function of angle in radians, scaled so its widest point touches the box.
    pub fn of(radius: impl Fn(f64) -> f64) -> Self {
        let raw: Vec<f64> = (0..SAMPLES)
            .map(|i| radius(TAU as f64 * i as f64 / SAMPLES as f64))
            .collect();
        let largest = raw.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let scale = if largest > 0.0 && largest.is_finite() {
            largest
        } else {
            1.0
        };
        Self {
            radii: raw.iter().map(|&r| (r / scale) as f32).collect(),
        }
    }

    /// Blend two shapes: 0 is `from`, 1 is `to`.
    pub fn lerp(from: &Self, to: &Self, fraction: f32) -> Self {
        let t = fraction.clamp(0.0, 1.0);
        let radii = if from.radii.len() == to.radii.len() {
            from.radii
                .iter()
                .zip(&to.radii)
                .map(|(&a, &b)| a + (b - a) * t)
                .collect()
        } else {
            let n = from.radii.len().max(to.radii.len()).max(1);
            (0..n)
                .map(|i| {
                    let angle = TAU * i as f32 / n as f32;
                    let a = from.radius_at(angle);
                    let b = to.radius_at(angle);
                    a + (b - a) * t
                })
                .collect()
        };
        Self { radii }
    }

    /// The radius at an angle, interpolated between the stored samples.
    pub fn radius_at(&self, angle: f32) -> f32 {
        let n = self.radii.len();
        if n == 0 {
            return 1.0;
        }
        if n == 1 || !angle.is_finite() {
            return self.radii[0];
        }
        let position = angle.rem_euclid(TAU) / TAU * n as f32;
        let i = position.floor() as usize;
        let fraction = position - i as f32;
        let a = self.radii[i % n];
        let b = self.radii[(i + 1) % n];
        a + (b - a) * fraction
    }

    /// The outline at `rect`, turned by `rotation` radians.
    pub fn outline(&self, rect: Rect, rotation: f32) -> Vec<Pos2> {
        let n = samples_for(rect);
        let center = rect.center();
        let half_width = 0.5 * rect.width();
        let half_height = 0.5 * rect.height();
        if !(half_width > 0.0 && half_height > 0.0) {
            return Vec::new();
        }
        let mut points = Vec::with_capacity(n + 1);
        for i in 0..n {
            let base = TAU * i as f32 / n as f32;
            let angle = base + rotation;
            let r = self.radius_at(base);
            points.push(pos2(
                center.x + angle.cos() * r * half_width,
                center.y + angle.sin() * r * half_height,
            ));
        }
        for point in &mut points {
            *point = rect.clamp(*point);
        }
        // The sample at n wraps to 0; copy the first point so comparisons are exact.
        let first = points[0];
        points.push(first);
        points
    }
}

fn parse_percentages(text: &str) -> Vec<f32> {
    let mut values = Vec::new();
    let mut number = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.' | 'e' | 'E') {
            number.push(ch);
        } else if ch == '%' {
            if let Ok(value) = number.parse::<f32>() {
                values.push(value / 50.0 - 1.0);
            }
            number.clear();
        } else {
            number.clear();
        }
    }
    values
}

/// The nine-lobed cookie for artists, Material's Cookie9Sided.
pub static COOKIE: LazyLock<RadialShape> = LazyLock::new(|| {
    RadialShape::from_polygon(concat!(
        "50.0% 0.0%,52.6% 0.3%,55.1% 1.1%,57.5% 2.5%,59.8% 4.1%,61.8% 5.9%,63.8% 7.5%,65.9% 8.6%,68.4% 8.6%,71.1% 8.6%,73.9% 8.7%,",
        "76.6% 9.1%,79.2% 9.9%,81.4% 11.2%,83.4% 12.9%,84.9% 15.1%,86.0% 17.6%,86.8% 20.2%,87.3% 22.9%,87.7% 25.5%,88.3% 27.9%,",
        "90.1% 29.6%,92.1% 31.3%,94.2% 33.0%,96.1% 35.0%,97.7% 37.2%,98.8% 39.6%,99.4% 42.2%,99.3% 44.8%,98.8% 47.4%,97.7% 50.0%,",
        "96.4% 52.4%,95.1% 54.7%,93.9% 56.9%,93.7% 59.3%,94.1% 61.8%,94.6% 64.5%,94.9% 67.2%,94.9% 70.0%,94.3% 72.6%,93.3% 75.0%,",
        "91.7% 77.1%,89.7% 78.9%,87.4% 80.3%,84.9% 81.4%,82.3% 82.3%,79.9% 83.2%,77.9% 84.5%,76.6% 86.7%,75.3% 89.0%,73.9% 91.3%,",
        "72.2% 93.5%,70.2% 95.3%,67.9% 96.7%,65.4% 97.5%,62.8% 97.7%,60.1% 97.4%,57.4% 96.8%,54.8% 95.8%,52.4% 94.9%,50.0% 94.2%,",
        "47.6% 94.9%,45.2% 95.8%,42.6% 96.8%,39.9% 97.4%,37.2% 97.7%,34.6% 97.5%,32.1% 96.7%,29.8% 95.3%,27.8% 93.5%,26.1% 91.3%,",
        "24.7% 89.0%,23.4% 86.7%,22.1% 84.5%,20.1% 83.2%,17.7% 82.3%,15.1% 81.4%,12.6% 80.3%,10.3% 78.9%,8.3% 77.1%,6.7% 75.0%,",
        "5.7% 72.6%,5.1% 70.0%,5.1% 67.2%,5.4% 64.5%,5.9% 61.8%,6.3% 59.3%,6.1% 56.9%,4.9% 54.7%,3.6% 52.4%,2.3% 50.0%,1.2% 47.4%,",
        "0.7% 44.8%,0.6% 42.2%,1.2% 39.6%,2.3% 37.2%,3.9% 35.0%,5.8% 33.0%,7.9% 31.3%,9.9% 29.6%,11.7% 27.9%,12.3% 25.5%,12.7% 22.9%,",
        "13.2% 20.2%,14.0% 17.6%,15.1% 15.1%,16.6% 12.9%,18.6% 11.2%,20.8% 9.9%,23.4% 9.1%,26.1% 8.7%,28.9% 8.6%,31.6% 8.6%,34.1% 8.6%,",
        "36.2% 7.5%,38.2% 5.9%,40.2% 4.1%,42.5% 2.5%,44.9% 1.1%,47.4% 0.3%",
    ))
});

/// The four-lobed clover for "nothing here yet", Material's Clover4Leaf.
pub static CLOVER: LazyLock<RadialShape> = LazyLock::new(|| {
    RadialShape::from_polygon(concat!(
        "50.0% 4.4%,53.0% 4.2%,56.1% 3.7%,59.4% 2.9%,62.8% 2.1%,66.6% 1.2%,70.5% 0.4%,74.7% 0.0%,78.8% 0.0%,83.0% 0.6%,",
        "86.9% 1.9%,90.5% 3.8%,93.6% 6.4%,96.2% 9.5%,98.1% 13.1%,99.4% 17.0%,100.0% 21.2%,100.0% 25.3%,99.6% 29.5%,98.8% 33.4%,",
        "97.9% 37.2%,97.1% 40.6%,96.3% 43.9%,95.8% 47.0%,95.6% 50.0%,95.8% 53.0%,96.3% 56.1%,97.1% 59.4%,97.9% 62.8%,",
        "98.8% 66.6%,99.6% 70.5%,100.0% 74.7%,100.0% 78.8%,99.4% 83.0%,98.1% 86.9%,96.2% 90.5%,93.6% 93.6%,90.5% 96.2%,",
        "86.9% 98.1%,83.0% 99.4%,78.8% 100.0%,74.7% 100.0%,70.5% 99.6%,66.6% 98.8%,62.8% 97.9%,59.4% 97.1%,56.1% 96.3%,",
        "53.0% 95.8%,50.0% 95.6%,47.0% 95.8%,43.9% 96.3%,40.6% 97.1%,37.2% 97.9%,33.4% 98.8%,29.5% 99.6%,25.3% 100.0%,",
        "21.2% 100.0%,17.0% 99.4%,13.1% 98.1%,9.5% 96.2%,6.4% 93.6%,3.8% 90.5%,1.9% 86.9%,0.6% 83.0%,0.0% 78.8%,0.0% 74.7%,",
        "0.4% 70.5%,1.2% 66.6%,2.1% 62.8%,2.9% 59.4%,3.7% 56.1%,4.2% 53.0%,4.4% 50.0%,4.2% 47.0%,3.7% 43.9%,2.9% 40.6%,",
        "2.1% 37.2%,1.2% 33.4%,0.4% 29.5%,0.0% 25.3%,0.0% 21.2%,0.6% 17.0%,1.9% 13.1%,3.8% 9.5%,6.4% 6.4%,9.5% 3.8%,13.1% 1.9%,",
        "17.0% 0.6%,21.2% 0.0%,25.3% 0.0%,29.5% 0.4%,33.4% 1.2%,37.2% 2.1%,40.6% 2.9%,43.9% 3.7%,47.0% 4.2%",
    ))
});

/// The scalloped badge, Material's Sunny, with eight shallow lobes.
pub static SUNNY: LazyLock<RadialShape> = LazyLock::new(|| {
    RadialShape::from_polygon(concat!(
        "50.0% 0.0%,52.2% 0.3%,54.3% 1.3%,56.2% 2.6%,58.1% 3.9%,60.0% 5.1%,61.8% 5.9%,63.8% 6.1%,66.0% 6.1%,68.3% 5.8%,70.7% 5.7%,",
        "73.0% 5.9%,75.0% 6.7%,76.7% 8.1%,78.1% 9.9%,79.1% 12.0%,80.1% 14.2%,81.1% 16.1%,82.3% 17.7%,83.9% 18.9%,85.8% 19.9%,88.0% 20.9%,",
        "90.1% 21.9%,91.9% 23.3%,93.3% 25.0%,94.1% 27.0%,94.3% 29.3%,94.2% 31.7%,93.9% 34.0%,93.9% 36.2%,94.1% 38.2%,94.9% 40.0%,96.1% 41.9%,",
        "97.4% 43.8%,98.7% 45.7%,99.7% 47.8%,100.0% 50.0%,99.7% 52.2%,98.7% 54.3%,97.4% 56.2%,96.1% 58.1%,94.9% 60.0%,94.1% 61.8%,93.9% 63.8%,",
        "93.9% 66.0%,94.2% 68.3%,94.3% 70.7%,94.1% 73.0%,93.3% 75.0%,91.9% 76.7%,90.1% 78.1%,88.0% 79.1%,85.8% 80.1%,83.9% 81.1%,82.3% 82.3%,",
        "81.1% 83.9%,80.1% 85.8%,79.1% 88.0%,78.1% 90.1%,76.7% 91.9%,75.0% 93.3%,73.0% 94.1%,70.7% 94.3%,68.3% 94.2%,66.0% 93.9%,63.8% 93.9%,",
        "61.8% 94.1%,60.0% 94.9%,58.1% 96.1%,56.2% 97.4%,54.3% 98.7%,52.2% 99.7%,50.0% 100.0%,47.8% 99.7%,45.7% 98.7%,43.8% 97.4%,41.9% 96.1%,",
        "40.0% 94.9%,38.2% 94.1%,36.2% 93.9%,34.0% 93.9%,31.7% 94.2%,29.3% 94.3%,27.0% 94.1%,25.0% 93.3%,23.3% 91.9%,21.9% 90.1%,20.9% 88.0%,",
        "19.9% 85.8%,18.9% 83.9%,17.7% 82.3%,16.1% 81.1%,14.2% 80.1%,12.0% 79.1%,9.9% 78.1%,8.1% 76.7%,6.7% 75.0%,5.9% 73.0%,5.7% 70.7%,",
        "5.8% 68.3%,6.1% 66.0%,6.1% 63.8%,5.9% 61.8%,5.1% 60.0%,3.9% 58.1%,2.6% 56.2%,1.3% 54.3%,0.3% 52.2%,0.0% 50.0%,0.3% 47.8%,",
        "1.3% 45.7%,2.6% 43.8%,3.9% 41.9%,5.1% 40.0%,5.9% 38.2%,6.1% 36.2%,6.1% 34.0%,5.8% 31.7%,5.7% 29.3%,5.9% 27.0%,6.7% 25.0%,",
        "8.1% 23.3%,9.9% 21.9%,12.0% 20.9%,14.2% 19.9%,16.1% 18.9%,17.7% 17.7%,18.9% 16.1%,19.9% 14.2%,20.9% 12.0%,21.9% 9.9%,23.3% 8.1%,",
        "25.0% 6.7%,27.0% 5.9%,29.3% 5.7%,31.7% 5.8%,34.0% 6.1%,36.2% 6.1%,38.2% 5.9%,40.0% 5.1%,41.9% 3.9%,43.8% 2.6%,45.7% 1.3%,47.8% 0.3%",
    ))
});

/// The soft square on Recap's intro card, inset 6.5 percent from its box.
pub static PUFF: LazyLock<RadialShape> = LazyLock::new(|| {
    RadialShape::from_polygon(concat!(
        "50.0% 6.5%,51.9% 6.5%,53.8% 6.5%,55.7% 6.5%,57.7% 6.4%,59.7% 6.4%,61.7% 6.4%,63.7% 6.5%,65.8% 6.6%,67.9% 6.8%,70.0% 7.1%,",
        "72.1% 7.6%,74.2% 8.1%,76.2% 8.8%,78.2% 9.7%,80.2% 10.7%,82.0% 11.8%,83.7% 13.2%,85.4% 14.6%,86.8% 16.3%,88.2% 18.0%,89.3% 19.8%,",
        "90.3% 21.8%,91.2% 23.8%,91.9% 25.8%,92.4% 27.9%,92.9% 30.0%,93.2% 32.1%,93.4% 34.2%,93.5% 36.3%,93.6% 38.3%,93.6% 40.3%,93.6% 42.3%,",
        "93.5% 44.3%,93.5% 46.2%,93.5% 48.1%,93.5% 50.0%,93.5% 51.9%,93.5% 53.8%,93.5% 55.7%,93.6% 57.7%,93.6% 59.7%,93.6% 61.7%,93.5% 63.7%,",
        "93.4% 65.8%,93.2% 67.9%,92.9% 70.0%,92.4% 72.1%,91.9% 74.2%,91.2% 76.2%,90.3% 78.2%,89.3% 80.2%,88.2% 82.0%,86.8% 83.7%,85.4% 85.4%,",
        "83.7% 86.8%,82.0% 88.2%,80.2% 89.3%,78.2% 90.3%,76.2% 91.2%,74.2% 91.9%,72.1% 92.4%,70.0% 92.9%,67.9% 93.2%,65.8% 93.4%,63.7% 93.5%,",
        "61.7% 93.6%,59.7% 93.6%,57.7% 93.6%,55.7% 93.5%,53.8% 93.5%,51.9% 93.5%,50.0% 93.5%,48.1% 93.5%,46.2% 93.5%,44.3% 93.5%,42.3% 93.6%,",
        "40.3% 93.6%,38.3% 93.6%,36.3% 93.5%,34.2% 93.4%,32.1% 93.2%,30.0% 92.9%,27.9% 92.4%,25.8% 91.9%,23.8% 91.2%,21.8% 90.3%,19.8% 89.3%,",
        "18.0% 88.2%,16.3% 86.8%,14.6% 85.4%,13.2% 83.7%,11.8% 82.0%,10.7% 80.2%,9.7% 78.2%,8.8% 76.2%,8.1% 74.2%,7.6% 72.1%,7.1% 70.0%,",
        "6.8% 67.9%,6.6% 65.8%,6.5% 63.7%,6.4% 61.7%,6.4% 59.7%,6.4% 57.7%,6.5% 55.7%,6.5% 53.8%,6.5% 51.9%,6.5% 50.0%,6.5% 48.1%,",
        "6.5% 46.2%,6.5% 44.3%,6.4% 42.3%,6.4% 40.3%,6.4% 38.3%,6.5% 36.3%,6.6% 34.2%,6.8% 32.1%,7.1% 30.0%,7.6% 27.9%,8.1% 25.8%,",
        "8.8% 23.8%,9.7% 21.8%,10.7% 19.8%,11.8% 18.0%,13.2% 16.3%,14.6% 14.6%,16.3% 13.2%,18.0% 11.8%,19.8% 10.7%,21.8% 9.7%,23.8% 8.8%,",
        "25.8% 8.1%,27.9% 7.6%,30.0% 7.1%,32.1% 6.8%,34.2% 6.6%,36.3% 6.5%,38.3% 6.4%,40.3% 6.4%,42.3% 6.4%,44.3% 6.5%,46.2% 6.5%,48.1% 6.5%",
    ))
});

/// The soft burst the loading indicator passes through, Material's Burst.
pub static BURST: LazyLock<RadialShape> = LazyLock::new(|| {
    RadialShape::from_polygon(concat!(
        "50.0% 0.0%,53.2% 0.8%,56.2% 2.9%,58.8% 5.9%,61.0% 8.9%,63.1% 11.5%,65.3% 13.0%,68.0% 13.5%,71.2% 13.2%,75.0% 12.6%,78.9% 12.3%,",
        "82.5% 12.9%,85.4% 14.6%,87.1% 17.5%,87.7% 21.1%,87.4% 25.0%,86.8% 28.7%,86.5% 32.0%,87.0% 34.7%,88.5% 36.9%,91.1% 39.0%,",
        "94.1% 41.2%,97.1% 43.8%,99.2% 46.8%,100.0% 50.0%,99.2% 53.2%,97.1% 56.2%,94.1% 58.8%,91.1% 61.0%,88.5% 63.1%,87.0% 65.3%,",
        "86.5% 68.0%,86.8% 71.2%,87.4% 75.0%,87.7% 78.9%,87.1% 82.5%,85.4% 85.4%,82.5% 87.1%,78.9% 87.7%,75.0% 87.4%,71.2% 86.8%,",
        "68.0% 86.5%,65.3% 87.0%,63.1% 88.5%,61.0% 91.1%,58.8% 94.1%,56.2% 97.1%,53.2% 99.2%,50.0% 100.0%,46.8% 99.2%,43.8% 97.1%,",
        "41.2% 94.1%,39.0% 91.1%,36.9% 88.5%,34.7% 87.0%,32.0% 86.5%,28.8% 86.8%,25.0% 87.4%,21.1% 87.7%,17.5% 87.1%,14.6% 85.4%,",
        "12.9% 82.5%,12.3% 78.9%,12.6% 75.0%,13.2% 71.3%,13.5% 68.0%,13.0% 65.3%,11.5% 63.1%,8.9% 61.0%,5.9% 58.8%,2.9% 56.2%,",
        "0.8% 53.2%,0.0% 50.0%,0.8% 46.8%,2.9% 43.8%,5.9% 41.2%,8.9% 39.0%,11.5% 36.9%,13.0% 34.7%,13.5% 32.0%,13.2% 28.7%,12.6% 25.0%,",
        "12.3% 21.1%,12.9% 17.5%,14.6% 14.6%,17.5% 12.9%,21.1% 12.3%,25.0% 12.6%,28.7% 13.2%,32.0% 13.5%,34.7% 13.0%,36.9% 11.5%,",
        "39.0% 8.9%,41.2% 5.9%,43.8% 2.9%,46.8% 0.8%",
    ))
});

/// A shape with `lobes` scallops, cut to `depth` of the distance to the centre.
pub fn lobed(lobes: u32, depth: f64) -> RadialShape {
    RadialShape::of(|a| 1.0 - depth * (1.0 - (lobes as f64 * a).cos()) / 2.0)
}

/// A polygon with `sides` sides, softened towards a circle by `softness`.
pub fn rounded_polygon(sides: u32, softness: f64) -> RadialShape {
    RadialShape::of(|a| {
        let sector = std::f64::consts::TAU / sides as f64;
        let local = ((a + std::f64::consts::FRAC_PI_2) % sector + sector) % sector - sector / 2.0;
        let polygon = (sector / 2.0).cos() / local.cos();
        polygon * (1.0 - softness) + softness * (sector / 2.0).cos() * 1.08
    })
}

/// A stadium 1 wide and 0.62 tall, set diagonally the way the loader's pill sits.
pub fn pill_shape() -> RadialShape {
    RadialShape::of(|a| {
        let t = a - std::f64::consts::FRAC_PI_4;
        let x = t.cos();
        let y = t.sin();
        let half = 0.62;
        let straight = 1.0 - half;
        let mut low = 0.0;
        let mut high = 2.0;
        for _ in 0..30 {
            let r = (low + high) / 2.0;
            let px = (x * r).abs();
            let py = (y * r).abs();
            let dx = (px - straight).max(0.0);
            let inside = if px <= straight {
                py <= half
            } else {
                dx * dx + py * py <= half * half
            };
            if inside {
                low = r;
            } else {
                high = r;
            }
        }
        low
    })
}

/// The loader's oval, 1 wide and 0.82 tall.
pub fn oval_shape() -> RadialShape {
    RadialShape::of(|a| {
        1.0 / ((a.cos() / 1.0) * (a.cos() / 1.0) + (a.sin() / 0.82) * (a.sin() / 0.82)).sqrt()
    })
}

/// The seven shapes the loading indicator morphs through.
pub static LOADER_SHAPES: LazyLock<[RadialShape; 7]> = LazyLock::new(|| {
    [
        BURST.clone(),
        COOKIE.clone(),
        rounded_polygon(5, 0.35),
        pill_shape(),
        lobed(8, 0.10),
        lobed(4, 0.22),
        oval_shape(),
    ]
});

/// Android's `FastOutSlowInEasing`: the Bézier (0, 0), (0.42, 0), (0.58, 1), (1, 1).
pub fn fast_out_slow_in(time: f32) -> f32 {
    let x = time.clamp(0.0, 1.0);
    if x == 0.0 || x == 1.0 {
        return x;
    }
    let bezier = |u: f32, p1: f32, p2: f32| -> f32 {
        let v = 1.0 - u;
        3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u
    };
    let mut low = 0.0f32;
    let mut high = 1.0f32;
    for _ in 0..24 {
        let u = 0.5 * (low + high);
        if bezier(u, 0.42, 0.58) < x {
            low = u;
        } else {
            high = u;
        }
    }
    bezier(0.5 * (low + high), 0.0, 1.0)
}

/// How long the loader holds one shape before morphing to the next, in milliseconds.
pub const LOADER_STEP_MS: f32 = 650.0;
/// The share of a loader step spent morphing.
pub const LOADER_MORPH_SPAN: f32 = 0.7;

/// The loader's shape index and morph fraction at a time in milliseconds.
pub fn loader_morph(time_ms: f32) -> (usize, f32) {
    if !time_ms.is_finite() || time_ms <= 0.0 {
        return (0, 0.0);
    }
    let step = (time_ms / LOADER_STEP_MS).floor();
    let within = time_ms / LOADER_STEP_MS - step;
    let t = (within / LOADER_MORPH_SPAN).min(1.0);
    (step as usize, fast_out_slow_in(t))
}

/// The loader's rotation in radians at a time in milliseconds.
pub fn loader_rotation(time_ms: f32) -> f32 {
    let (index, morph) = loader_morph(time_ms);
    (time_ms / 1000.0) * 1.6 + index as f32 * (PI / 4.0) + morph * (PI / 4.0)
}

/// The loader's outline at a time in milliseconds, inside the active square.
pub fn loader_outline(time_ms: f32, rect: Rect) -> Vec<Pos2> {
    let (index, morph) = loader_morph(time_ms);
    let shapes = &*LOADER_SHAPES;
    let from = &shapes[index % shapes.len()];
    let to = &shapes[(index + 1) % shapes.len()];
    let shape = RadialShape::lerp(from, to, morph);
    shape.outline(rect, loader_rotation(time_ms))
}

/// The 30dp active square of a contained loader, or 38dp of a bare one, in a 48dp canvas.
pub fn loader_box(canvas: Rect, contained: bool) -> Rect {
    let side =
        canvas.width().min(canvas.height()) * if contained { 30.0 / 48.0 } else { 38.0 / 48.0 };
    Rect::from_center_size(canvas.center(), egui::vec2(side, side))
}

// ---------------------------------------------------------------------------
// egui painting. egui fills only convex paths, so non-convex outlines and
// clipped textures are triangulated as a fan from the centre.
// ---------------------------------------------------------------------------

/// The width of the soft rim added to a triangulated fill, in points.
pub const AA_WIDTH: f32 = 0.5;

fn is_convex(points: &[Pos2]) -> bool {
    let mut winding = 0.0f32;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        let c = points[(i + 2) % points.len()];
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross.abs() < 1e-6 {
            continue;
        }
        let sign = cross.signum();
        if winding == 0.0 {
            winding = sign;
        } else if winding != sign {
            return false;
        }
    }
    true
}

/// Triangulate a closed outline from its centre into a coloured mesh, with a soft rim.
pub fn fill_mesh(outline: &[Pos2], color: Color32) -> Mesh {
    let points = open_points(outline);
    let mut mesh = Mesh::default();
    if points.len() < 3 {
        return mesh;
    }
    let n = points.len();
    let center = Rect::from_points(points).center();
    let rim_color = color.gamma_multiply(0.0);

    mesh.reserve_vertices(2 * n + 1);
    mesh.reserve_triangles(3 * n);
    mesh.colored_vertex(center, color);
    for &point in points {
        mesh.colored_vertex(point, color);
    }
    for &point in points {
        let offset = point - center;
        let distance = offset.length();
        let outer = if distance > 1e-4 {
            center + offset * ((distance + AA_WIDTH) / distance)
        } else {
            point
        };
        mesh.vertices.push(Vertex {
            pos: outer,
            uv: WHITE_UV,
            color: rim_color,
        });
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let a = (i + 1) as u32;
        let b = (j + 1) as u32;
        let outer_a = (n + 1 + i) as u32;
        let outer_b = (n + 1 + j) as u32;
        mesh.add_triangle(0, a, b);
        mesh.add_triangle(a, b, outer_b);
        mesh.add_triangle(a, outer_b, outer_a);
    }
    mesh
}

/// Fill a closed outline. Convex outlines use an anti-aliased `PathShape`; others use a mesh.
pub fn paint_filled(painter: &Painter, outline: &[Pos2], color: Color32) {
    let points = open_points(outline);
    if points.len() < 3 {
        return;
    }
    if is_convex(points) {
        painter.add(PathShape::convex_polygon(
            points.to_vec(),
            color,
            PathStroke::NONE,
        ));
    } else {
        painter.add(fill_mesh(outline, color));
    }
}

/// Stroke a closed outline with egui's anti-aliased path tessellation.
pub fn stroke_shape(painter: &Painter, outline: &[Pos2], stroke: PathStroke) {
    if outline.len() >= 3 {
        painter.add(PathShape::closed_line(
            open_points(outline).to_vec(),
            stroke,
        ));
    }
}

/// Stroke an open path such as an arc. Closing it would join the last point back to the first,
/// and at a sharp angle that join draws a long miter spike out of the shape.
pub fn stroke_open_path(painter: &Painter, points: &[Pos2], stroke: PathStroke) {
    if points.len() >= 2 {
        painter.add(PathShape::line(points.to_vec(), stroke));
    }
}

/// Fill and stroke a closed outline, in that order.
pub fn paint_shape(painter: &Painter, outline: &[Pos2], fill: Color32, stroke: PathStroke) {
    paint_filled(painter, outline, fill);
    stroke_shape(painter, outline, stroke);
}

fn map_uv(point: Pos2, image_rect: Rect, uv: Rect) -> Pos2 {
    let w = image_rect.width();
    let h = image_rect.height();
    let x = if w > 0.0 {
        ((point.x - image_rect.min.x) / w).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let y = if h > 0.0 {
        ((point.y - image_rect.min.y) / h).clamp(0.0, 1.0)
    } else {
        0.5
    };
    pos2(uv.min.x + x * uv.width(), uv.min.y + y * uv.height())
}

/// Build a textured mesh that paints a rectangle of a texture inside a closed outline.
///
/// `image_rect` is where the texture would be drawn; `uv` is the part of it to sample, in 0..1.
pub fn textured_mesh(outline: &[Pos2], image_rect: Rect, uv: Rect, tint: Color32) -> Mesh {
    let points = open_points(outline);
    let mut mesh = Mesh::default();
    if points.len() < 3 {
        return mesh;
    }
    let uv = Rect::from_two_pos(
        pos2(uv.min.x.clamp(0.0, 1.0), uv.min.y.clamp(0.0, 1.0)),
        pos2(uv.max.x.clamp(0.0, 1.0), uv.max.y.clamp(0.0, 1.0)),
    );
    let center = Rect::from_points(points).center();
    mesh.reserve_vertices(points.len() + 1);
    mesh.reserve_triangles(points.len());
    mesh.vertices.push(Vertex {
        pos: center,
        uv: map_uv(center, image_rect, uv),
        color: tint,
    });
    for &point in points {
        mesh.vertices.push(Vertex {
            pos: point,
            uv: map_uv(point, image_rect, uv),
            color: tint,
        });
    }
    for i in 0..points.len() {
        mesh.add_triangle(0, (i + 1) as u32, ((i + 1) % points.len() + 1) as u32);
    }
    mesh
}

/// Paint a texture clipped to a closed outline. egui has no path clipping, so this uses a mesh.
pub fn paint_texture(
    painter: &Painter,
    texture: TextureId,
    outline: &[Pos2],
    image_rect: Rect,
    uv: Rect,
    tint: Color32,
) {
    let mut mesh = textured_mesh(outline, image_rect, uv, tint);
    mesh.texture_id = texture;
    painter.add(mesh);
}

// ---------------------------------------------------------------------------
// The travelling wave from PlayControls.kt.
// ---------------------------------------------------------------------------

/// The distance between wave samples, in points, as in `drawWave`.
pub const WAVE_STEP: f32 = 1.5;
/// The wavelength of a seek or story progress wave, in points.
pub const SEEK_WAVELENGTH: f32 = 32.0;
/// The amplitude of a seek or story progress wave while playing, in points.
pub const SEEK_AMPLITUDE: f32 = 3.5;
/// The wavelength of the small "now playing" mark, in points.
pub const NOW_WAVELENGTH: f32 = 10.0;
/// The amplitude of the small "now playing" mark while playing, in points.
pub const NOW_AMPLITUDE: f32 = 2.0;
/// The stroke width of the small "now playing" mark, in points.
pub const NOW_STROKE: f32 = 2.4;

/// A travelling sine wave. A zero amplitude draws a flat line, which is the paused state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// Where the wave starts, in points.
    pub start_x: f32,
    /// Where the wave ends, in points.
    pub end_x: f32,
    /// The line the wave runs along.
    pub center_y: f32,
    /// The distance the wave travels before repeating.
    pub wavelength: f32,
    /// Half the height of the wave; zero lies flat.
    pub amplitude: f32,
    /// How far the wave has travelled, in cycles.
    pub phase: f32,
    /// The stroke width, in points.
    pub stroke: f32,
}

impl Wave {
    /// The wave's points, from `start_x` to `end_x` at [`WAVE_STEP`] intervals.
    pub fn points(&self) -> Vec<Pos2> {
        wave_points(
            self.start_x,
            self.end_x,
            self.center_y,
            self.wavelength,
            self.amplitude,
            self.phase,
        )
    }

    /// Stroke the wave with egui's anti-aliased, round-capped path tessellation.
    pub fn paint(&self, painter: &Painter, color: Color32) {
        let points = self.points();
        if points.len() > 1 && self.stroke > 0.0 {
            painter.add(PathShape::line(points, PathStroke::new(self.stroke, color)));
        }
    }
}

/// The points of a sine wave: `y = centerY + amplitude * sin(2π((x - startX)/wavelength - phase))`.
pub fn wave_points(
    start_x: f32,
    end_x: f32,
    center_y: f32,
    wavelength: f32,
    amplitude: f32,
    phase: f32,
) -> Vec<Pos2> {
    if !end_x.is_finite()
        || !start_x.is_finite()
        || end_x <= start_x
        || !wavelength.is_finite()
        || wavelength <= 0.0
        || !WAVE_STEP.is_finite()
    {
        return Vec::new();
    }
    let mut points = Vec::new();
    let mut x = start_x;
    while x <= end_x {
        let y = center_y + amplitude * (TAU * ((x - start_x) / wavelength - phase)).sin();
        points.push(pos2(x, y));
        x += WAVE_STEP;
    }
    points
}

/// Advance a phase by an elapsed time. One cycle takes `period_ms`; paused waves keep their phase.
pub fn advance_phase(phase: f32, elapsed_ms: f32, period_ms: f32) -> f32 {
    if !phase.is_finite() || !elapsed_ms.is_finite() || !period_ms.is_finite() || period_ms <= 0.0 {
        return phase;
    }
    (phase + elapsed_ms / period_ms).rem_euclid(1.0)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes() -> Vec<RadialShape> {
        vec![
            COOKIE.clone(),
            CLOVER.clone(),
            SUNNY.clone(),
            PUFF.clone(),
            BURST.clone(),
        ]
    }

    #[test]
    fn corner_tokens_and_rules_match_kotlin() {
        assert_eq!(cover_radius(48.0), SMALL);
        assert_eq!(cover_radius(48.1), MEDIUM);
        assert_eq!(cover_radius(64.0), MEDIUM);
        assert_eq!(cover_radius(64.1), LARGE);
        assert_eq!(cover_radius(128.0), LARGE);
        assert_eq!(cover_radius(180.0), LARGE_INCREASED);
        assert_eq!(cover_radius(180.1), EXTRA_LARGE);
        assert_eq!(on_corner(36.0), 11.0);
        assert_eq!(on_corner(40.0), MEDIUM);
        assert_eq!(on_corner(56.0), LARGE);
        assert_eq!(on_corner(56.1), EXTRA_LARGE);
        assert_eq!(play_corner(36.0), 11.0);
        assert_eq!(play_corner(56.0), 18.0);
        assert_eq!(play_corner(80.0), EXTRA_LARGE);
        let group = group_item_shape(0, 3);
        assert_eq!(group.nw, LARGE_INCREASED);
        assert_eq!(group.se, EXTRA_SMALL);
        let middle = group_item_shape(1, 3);
        assert_eq!(middle, CornerRadii::same(EXTRA_SMALL));
        let last = group_item_shape(2, 3);
        assert_eq!(last.nw, EXTRA_SMALL);
        assert_eq!(last.se, LARGE_INCREASED);
    }

    #[test]
    fn outlines_are_closed_and_inside_their_rect() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(120.0, 90.0));
        let mut outlines = Vec::new();
        for shape in shapes() {
            outlines.push(shape.outline(rect, 0.0));
        }
        outlines.push(loader_outline(300.0, rect));
        outlines.push(cover_outline(rect));
        outlines.push(pill_outline(rect));
        outlines.push(play_outline(rect, true));
        outlines.push(rounded_rect_outline(rect, group_item_shape(0, 2)));
        assert_eq!(outlines.len(), 10);
        for outline in outlines {
            assert!(outline.len() >= 4, "too few points: {}", outline.len());
            assert_eq!(outline.first(), outline.last(), "outline is not closed");
            for &point in &outline {
                assert!(rect.contains(point), "{point:?} is outside {rect:?}");
            }
        }
    }

    #[test]
    fn radial_outlines_are_symmetric() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(100.0, 100.0));
        // The cookie is not symmetric: its top lobe reaches the box and its bottom does not.
        for shape in [CLOVER.clone(), SUNNY.clone(), PUFF.clone(), BURST.clone()] {
            let outline = shape.outline(rect, 0.0);
            let center = rect.center();
            let mirrored = |p: Pos2, flip_x: bool, flip_y: bool| {
                pos2(
                    if flip_x { 2.0 * center.x - p.x } else { p.x },
                    if flip_y { 2.0 * center.y - p.y } else { p.y },
                )
            };
            for &point in &outline {
                for (flip_x, flip_y) in [(true, false), (false, true)] {
                    let target = mirrored(point, flip_x, flip_y);
                    // The source burst polygon has one 0.1 percent asymmetry, so allow 0.05 points.
                    let nearest = outline
                        .iter()
                        .map(|q| ((q.x - target.x).powi(2) + (q.y - target.y).powi(2)).sqrt())
                        .fold(f32::INFINITY, f32::min);
                    assert!(nearest < 0.05, "no mirror of {point:?} within 0.05 points");
                }
            }
        }
    }

    #[test]
    fn point_counts_scale_with_size() {
        let small = Rect::from_min_size(Pos2::ZERO, egui::vec2(40.0, 40.0));
        let large = Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 200.0));
        assert_eq!(samples_for(small), 320);
        assert!(samples_for(large) > samples_for(small));
        let few = COOKIE.outline(small, 0.0);
        let many = COOKIE.outline(large, 0.0);
        assert_eq!(few.len(), samples_for(small) + 1);
        assert_eq!(many.len(), samples_for(large) + 1);
        let mut longest = 0.0f32;
        for pair in many.windows(2) {
            longest = longest.max((pair[0] - pair[1]).length());
        }
        assert!(longest < 1.0, "segment of {longest} is too long for 2x");
    }

    #[test]
    fn rotation_turns_the_shape_without_resampling_it() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(100.0, 100.0));
        let plain = COOKIE.outline(rect, 0.0);
        let turned = COOKIE.outline(rect, PI / 4.0);
        assert_eq!(plain.len(), turned.len());
        assert_ne!(plain[0], turned[0]);
        let center = rect.center();
        let radius = |p: Pos2| ((p.x - center.x).powi(2) + (p.y - center.y).powi(2)).sqrt();
        assert!((radius(plain[0]) - radius(turned[0])).abs() < 1e-3);
    }

    #[test]
    fn loader_morphs_between_shapes_on_the_kit_timeline() {
        assert_eq!(loader_morph(0.0), (0, 0.0));
        let (index, morph) = loader_morph(LOADER_STEP_MS * 0.7);
        assert_eq!(index, 0);
        assert!((morph - 1.0).abs() < 1e-3);
        let (index, morph) = loader_morph(LOADER_STEP_MS + 1.0);
        assert_eq!(index, 1);
        assert!(morph < 0.01);
        assert_eq!(fast_out_slow_in(0.0), 0.0);
        assert!((fast_out_slow_in(1.0) - 1.0).abs() < 1e-3);
        assert!(fast_out_slow_in(0.5) > 0.4 && fast_out_slow_in(0.5) < 0.6);
        assert_eq!(LOADER_SHAPES.len(), 7);
    }

    #[test]
    fn textured_mesh_uvs_stay_inside_the_texture() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(64.0, 64.0));
        let outline = COOKIE.outline(rect, 0.0);
        let mesh = textured_mesh(
            &outline,
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        assert!(mesh.is_valid());
        assert_eq!(mesh.indices.len(), 3 * (outline.len() - 1));
        for vertex in &mesh.vertices {
            assert!((0.0..=1.0).contains(&vertex.uv.x), "{:?}", vertex.uv);
            assert!((0.0..=1.0).contains(&vertex.uv.y), "{:?}", vertex.uv);
        }
        let sub = textured_mesh(
            &outline,
            rect,
            Rect::from_min_max(pos2(0.25, 0.25), pos2(0.75, 0.75)),
            Color32::WHITE,
        );
        for vertex in &sub.vertices {
            assert!((0.25..=0.75).contains(&vertex.uv.x), "{:?}", vertex.uv);
            assert!((0.25..=0.75).contains(&vertex.uv.y), "{:?}", vertex.uv);
        }
    }

    #[test]
    fn non_convex_fills_are_triangulated() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(64.0, 64.0));
        let outline = COOKIE.outline(rect, 0.0);
        let mesh = fill_mesh(&outline, Color32::WHITE);
        assert!(mesh.is_valid());
        assert_eq!(mesh.indices.len(), 9 * (outline.len() - 1));
        assert!(is_convex(open_points(&cover_outline(rect))));
        assert!(!is_convex(open_points(&outline)));
    }

    #[test]
    fn wave_flattens_when_paused_and_advances_with_phase() {
        let moving = wave_points(0.0, 40.0, 10.0, SEEK_WAVELENGTH, SEEK_AMPLITUDE, 0.0);
        let flat = wave_points(0.0, 40.0, 10.0, SEEK_WAVELENGTH, 0.0, 0.0);
        assert!(moving.len() > 20);
        assert_eq!(moving.len(), flat.len());
        assert!(moving.iter().any(|p| (p.y - 10.0).abs() > 1.0));
        assert!(flat.iter().all(|p| p.y == 10.0));
        let shifted = wave_points(0.0, 40.0, 10.0, SEEK_WAVELENGTH, SEEK_AMPLITUDE, 0.25);
        assert!((moving[0].y - shifted[0].y).abs() > 1.0);
        assert_eq!(
            wave_points(10.0, 10.0, 10.0, SEEK_WAVELENGTH, 1.0, 0.0).len(),
            0
        );
        assert!((advance_phase(0.9, 200.0, 1000.0) - 0.1).abs() < 1e-6);
    }
}
