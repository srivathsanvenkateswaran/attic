//! Hue, chroma and tone: the colour space Material's tonal palettes are built in. Port of
//! `ui/expressive/Hct.kt`.

use egui::Color32;
use std::sync::OnceLock;

/// Hue, chroma and tone. Hue and chroma are CAM16's under the default sRGB viewing conditions;
/// tone is CIE L*, so two colours' contrast ratio depends on their tones alone.
///
/// This follows material-color-utilities, with a simpler iterative solver in place of its
/// closed-form one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hct {
    /// CAM16 hue in degrees.
    pub hue: f64,
    /// CAM16 chroma.
    pub chroma: f64,
    /// CIE L* lightness.
    pub tone: f64,
}

impl Hct {
    /// Reads an opaque colour's hue, chroma and tone. Alpha is ignored.
    pub fn from_color(color: Color32) -> Self {
        let [r, g, b, _] = color.to_srgba_unmultiplied();
        let xyz = color_math::xyz_from_argb(r, g, b);
        let cam = Cam16::from_xyz(xyz[0], xyz[1], xyz[2]);
        Self {
            hue: cam.hue,
            chroma: cam.chroma,
            tone: color_math::lstar_from_y(xyz[1]),
        }
    }

    /// Reads a `0xAARRGGBB` colour's hue, chroma and tone. Alpha is ignored.
    pub fn from_argb(argb: u32) -> Self {
        Self::from_color(argb_to_color(argb))
    }

    /// The sRGB colour closest to this one, as opaque ARGB. Chroma drops until the colour fits in
    /// sRGB; tone is kept.
    pub fn to_argb(self) -> u32 {
        solver::solve(self.hue, self.chroma, self.tone)
    }

    /// The sRGB colour closest to this one, as an opaque `Color32`.
    pub fn to_color(self) -> Color32 {
        argb_to_color(self.to_argb())
    }
}

/// WCAG contrast ratio between two opaque colours, from 1 to 21.
pub fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    let [ar, ag, ab, _] = a.to_srgba_unmultiplied();
    let [br, bg, bb, _] = b.to_srgba_unmultiplied();
    let ya = color_math::y_from_argb(ar, ag, ab);
    let yb = color_math::y_from_argb(br, bg, bb);
    (ya.max(yb) + 5.0) / (ya.min(yb) + 5.0)
}

fn argb_to_color(argb: u32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        ((argb >> 16) & 0xff) as u8,
        ((argb >> 8) & 0xff) as u8,
        (argb & 0xff) as u8,
        255,
    )
}

mod color_math {
    const E: f64 = 216.0 / 24389.0;
    const KAPPA: f64 = 24389.0 / 27.0;
    pub(super) const WHITE_POINT_D65: [f64; 3] = [95.047, 100.0, 108.883];
    const SRGB_TO_XYZ: [[f64; 3]; 3] = [
        [0.41233895, 0.35762064, 0.18051042],
        [0.2126, 0.7152, 0.0722],
        [0.01932141, 0.11916382, 0.95034478],
    ];
    const XYZ_TO_SRGB: [[f64; 3]; 3] = [
        [
            3.241_377_479_238_868_5,
            -1.537_665_240_285_185_1,
            -0.498_853_668_462_680_53,
        ],
        [
            -0.969_145_251_300_532_1,
            1.875_885_345_106_787_2,
            0.041_565_856_169_120_61,
        ],
        [
            0.055_620_936_896_913_05,
            -0.203_955_245_647_421_23,
            1.057_179_911_122_033_5,
        ],
    ];

    /// 0–255 channel to linear RGB on a 0–100 scale.
    fn linearized(channel: u8) -> f64 {
        let n = f64::from(channel) / 255.0;
        if n <= 0.040_449_936 {
            n / 12.92 * 100.0
        } else {
            ((n + 0.055) / 1.055).powf(2.4) * 100.0
        }
    }

    /// Linear RGB on a 0–100 scale to a 0–255 channel.
    fn delinearized(linear: f64) -> u8 {
        let n = linear / 100.0;
        let d = if n <= 0.0031308 {
            n * 12.92
        } else {
            1.055 * n.powf(1.0 / 2.4) - 0.055
        };
        (d * 255.0).round().clamp(0.0, 255.0) as u8
    }

    pub(super) fn xyz_from_argb(r: u8, g: u8, b: u8) -> [f64; 3] {
        let rgb = [linearized(r), linearized(g), linearized(b)];
        std::array::from_fn(|i| {
            SRGB_TO_XYZ[i][0] * rgb[0] + SRGB_TO_XYZ[i][1] * rgb[1] + SRGB_TO_XYZ[i][2] * rgb[2]
        })
    }

    pub(super) fn linear_rgb_from_xyz(xyz: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| {
            XYZ_TO_SRGB[i][0] * xyz[0] + XYZ_TO_SRGB[i][1] * xyz[1] + XYZ_TO_SRGB[i][2] * xyz[2]
        })
    }

    pub(super) fn argb_from_linear_rgb(rgb: [f64; 3]) -> u32 {
        0xFF00_0000
            | (u32::from(delinearized(rgb[0])) << 16)
            | (u32::from(delinearized(rgb[1])) << 8)
            | u32::from(delinearized(rgb[2]))
    }

    pub(super) fn y_from_argb(r: u8, g: u8, b: u8) -> f64 {
        xyz_from_argb(r, g, b)[1]
    }

    pub(super) fn y_from_lstar(lstar: f64) -> f64 {
        100.0 * lab_inv_f((lstar + 16.0) / 116.0)
    }

    pub(super) fn lstar_from_y(y: f64) -> f64 {
        116.0 * lab_f(y / 100.0) - 16.0
    }

    pub(super) fn argb_from_lstar(lstar: f64) -> u32 {
        let c = u32::from(delinearized(y_from_lstar(lstar)));
        0xFF00_0000 | (c << 16) | (c << 8) | c
    }

    fn lab_f(t: f64) -> f64 {
        if t > E {
            t.cbrt()
        } else {
            (KAPPA * t + 16.0) / 116.0
        }
    }

    fn lab_inv_f(ft: f64) -> f64 {
        let cube = ft * ft * ft;
        if cube > E {
            cube
        } else {
            (116.0 * ft - 16.0) / KAPPA
        }
    }
}

/// The default viewing conditions: sRGB white, 200/π lux adapting luminance, a mid-grey background,
/// average surround.
struct ViewingConditions {
    n: f64,
    aw: f64,
    nbb: f64,
    ncb: f64,
    c: f64,
    nc: f64,
    rgb_d: [f64; 3],
    fl: f64,
    z: f64,
}

static CONDITIONS: OnceLock<ViewingConditions> = OnceLock::new();

impl ViewingConditions {
    fn get() -> &'static Self {
        CONDITIONS.get_or_init(Self::new)
    }

    fn new() -> Self {
        let white = color_math::WHITE_POINT_D65;
        let adapting_luminance =
            200.0 / std::f64::consts::PI * color_math::y_from_lstar(50.0) / 100.0;
        let r_w = white[0] * 0.401288 + white[1] * 0.650173 + white[2] * -0.051461;
        let g_w = white[0] * -0.250268 + white[1] * 1.204414 + white[2] * 0.045854;
        let b_w = white[0] * -0.002079 + white[1] * 0.048952 + white[2] * 0.953127;
        let f = 1.0; // average surround: 0.8 + 2.0 / 10
        let c = 0.69;
        let nc = f;
        let d =
            (f * (1.0 - (1.0 / 3.6) * ((-adapting_luminance - 42.0) / 92.0).exp())).clamp(0.0, 1.0);
        let rgb_d = [
            d * (100.0 / r_w) + 1.0 - d,
            d * (100.0 / g_w) + 1.0 - d,
            d * (100.0 / b_w) + 1.0 - d,
        ];
        let k = 1.0 / (5.0 * adapting_luminance + 1.0);
        let k4 = k * k * k * k;
        let k4_f = 1.0 - k4;
        let fl = k4 * adapting_luminance + 0.1 * k4_f * k4_f * (5.0 * adapting_luminance).cbrt();
        let n = color_math::y_from_lstar(50.0) / white[1];
        let z = 1.48 + n.sqrt();
        let nbb = 0.725 / n.powf(0.2);
        let factors = [
            (fl * rgb_d[0] * r_w / 100.0).powf(0.42),
            (fl * rgb_d[1] * g_w / 100.0).powf(0.42),
            (fl * rgb_d[2] * b_w / 100.0).powf(0.42),
        ];
        let rgb_a = factors.map(|factor| 400.0 * factor / (factor + 27.13));
        let aw = (2.0 * rgb_a[0] + rgb_a[1] + 0.05 * rgb_a[2]) * nbb;
        Self {
            n,
            aw,
            nbb,
            ncb: nbb,
            c,
            nc,
            rgb_d,
            fl,
            z,
        }
    }
}

struct Cam16 {
    hue: f64,
    chroma: f64,
}

impl Cam16 {
    fn from_xyz(x: f64, y: f64, z: f64) -> Self {
        let vc = ViewingConditions::get();
        let r_c = 0.401288 * x + 0.650173 * y - 0.051461 * z;
        let g_c = -0.250268 * x + 1.204414 * y + 0.045854 * z;
        let b_c = -0.002079 * x + 0.048952 * y + 0.953127 * z;
        let r_a = Self::adapt(vc.rgb_d[0] * r_c);
        let g_a = Self::adapt(vc.rgb_d[1] * g_c);
        let b_a = Self::adapt(vc.rgb_d[2] * b_c);
        let a: f64 = (11.0 * r_a - 12.0 * g_a + b_a) / 11.0;
        let b: f64 = (r_a + g_a - 2.0 * b_a) / 9.0;
        let u = (20.0 * r_a + 20.0 * g_a + 21.0 * b_a) / 20.0;
        let p2 = (40.0 * r_a + 20.0 * g_a + b_a) / 20.0;
        let hue = normalize_hue(b.atan2(a).to_degrees());
        let ac = p2 * vc.nbb;
        let j = 100.0 * (ac / vc.aw).powf(vc.c * vc.z);
        let hue_prime = if hue < 20.14 { hue + 360.0 } else { hue };
        let e_hue = 0.25 * ((hue_prime.to_radians() + 2.0).cos() + 3.8);
        let p1 = 50_000.0 / 13.0 * e_hue * vc.nc * vc.ncb;
        let t = p1 * a.hypot(b) / (u + 0.305);
        let alpha = t.powf(0.9) * (1.64 - 0.29_f64.powf(vc.n)).powf(0.73);
        let chroma = alpha * (j / 100.0).sqrt();
        Self { hue, chroma }
    }

    /// The XYZ colour with this lightness J, chroma and hue.
    fn xyz_from_jch(j: f64, chroma: f64, hue: f64) -> [f64; 3] {
        let vc = ViewingConditions::get();
        let alpha = if chroma == 0.0 || j == 0.0 {
            0.0
        } else {
            chroma / (j / 100.0).sqrt()
        };
        let t = (alpha / (1.64 - 0.29_f64.powf(vc.n)).powf(0.73)).powf(1.0 / 0.9);
        let h_rad = hue.to_radians();
        let e_hue = 0.25 * ((h_rad + 2.0).cos() + 3.8);
        let ac = vc.aw * (j / 100.0).powf(1.0 / vc.c / vc.z);
        let p1 = e_hue * (50_000.0 / 13.0) * vc.nc * vc.ncb;
        let p2 = ac / vc.nbb;
        let h_sin = h_rad.sin();
        let h_cos = h_rad.cos();
        let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * h_cos + 108.0 * t * h_sin);
        let a = gamma * h_cos;
        let b = gamma * h_sin;
        let r_a = (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0;
        let g_a = (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0;
        let b_a = (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0;
        let r_f = Self::unadapt(r_a) / vc.rgb_d[0];
        let g_f = Self::unadapt(g_a) / vc.rgb_d[1];
        let b_f = Self::unadapt(b_a) / vc.rgb_d[2];
        [
            1.86206786 * r_f - 1.01125463 * g_f + 0.14918677 * b_f,
            0.38752654 * r_f + 0.62144744 * g_f - 0.00897398 * b_f,
            -0.01584150 * r_f - 0.03412294 * g_f + 1.04996444 * b_f,
        ]
    }

    fn adapt(component: f64) -> f64 {
        let af = (ViewingConditions::get().fl * component.abs() / 100.0).powf(0.42);
        component.signum() * 400.0 * af / (af + 27.13)
    }

    fn unadapt(adapted: f64) -> f64 {
        let base = (27.13 * adapted.abs() / (400.0 - adapted.abs())).max(0.0);
        adapted.signum() * (100.0 / ViewingConditions::get().fl) * base.powf(1.0 / 0.42)
    }
}

fn normalize_hue(hue: f64) -> f64 {
    if hue < 0.0 {
        hue + 360.0
    } else if hue >= 360.0 {
        hue - 360.0
    } else {
        hue
    }
}

/// Finds the sRGB colour for a hue, chroma and tone. For a given chroma it bisects CAM16 lightness J
/// until the colour's luminance matches the tone; if that colour falls outside sRGB it bisects chroma
/// down to the most that fits. Tone is always met exactly (up to 8-bit rounding).
mod solver {
    use super::{Cam16, color_math};

    const GAMUT_SLACK: f64 = 0.01;

    pub(super) fn solve(hue: f64, chroma: f64, tone: f64) -> u32 {
        if chroma < 0.0001 || !(0.0001..=99.9999).contains(&tone) {
            return color_math::argb_from_lstar(tone);
        }
        let h = ((hue % 360.0) + 360.0) % 360.0;
        let target_y = color_math::y_from_lstar(tone);
        if let Some(rgb) = in_gamut(h, chroma, target_y) {
            return color_math::argb_from_linear_rgb(rgb);
        }
        let mut low = 0.0;
        let mut high = chroma;
        let mut best = None;
        for _ in 0..22 {
            let mid = (low + high) / 2.0;
            if let Some(rgb) = in_gamut(h, mid, target_y) {
                best = Some(rgb);
                low = mid;
            } else {
                high = mid;
            }
        }
        best.map_or_else(
            || color_math::argb_from_lstar(tone),
            color_math::argb_from_linear_rgb,
        )
    }

    /// Linear RGB for the hue and chroma at luminance [target_y], or `None` if it is outside sRGB.
    fn in_gamut(hue: f64, chroma: f64, target_y: f64) -> Option<[f64; 3]> {
        let mut low = 0.0;
        let mut high = 100.0;
        let mut xyz = Cam16::xyz_from_jch(50.0, chroma, hue);
        for _ in 0..36 {
            let j = (low + high) / 2.0;
            xyz = Cam16::xyz_from_jch(j, chroma, hue);
            if xyz[1] < target_y {
                low = j;
            } else {
                high = j;
            }
        }
        if (xyz[1] - target_y).abs() > 0.05 * target_y.max(1.0) {
            return None;
        }
        let rgb = color_math::linear_rgb_from_xyz(xyz);
        rgb.iter()
            .all(|channel| (-GAMUT_SLACK..=100.0 + GAMUT_SLACK).contains(channel))
            .then_some(rgb)
    }
}
