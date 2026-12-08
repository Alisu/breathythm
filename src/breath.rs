//! Breathing rhythm and themes (shapes + colors as plain data). No GPUI here.
//!
//! Rhythm: 6 breaths/min (10 s cycle), the slow-paced breathing rate used in
//! resonance-frequency / HRV research (Lehrer & Gevirtz 2014; Laborde et al. 2021).
//! Inhale shorter than exhale: Van Diest et al. 2014 found a low inhale/exhale
//! ratio (0.42 at 6/min, i.e. ~3 s in / ~7 s out) gave more relaxation and
//! stress reduction than a high ratio. Here the ~7 s "out" part is split into a
//! 1 s end-inspiratory hold (the hold the UI asks for) plus a 6 s exhale.
//! The slow pace is 15 s (4 breaths/min): 1.5x standard is 4.5 / 1.5 / 9, rounded to whole
//! seconds as 4 / 2 / 9 with the spare second added to the hold. Inhale/exhale 4/9 = 0.44,
//! still close to Van Diest's 0.42.

use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    In,
    Hold,
    Out,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub name: &'static str,
    pub inhale: f32,
    pub hold: f32,
    pub exhale: f32,
}

pub const PACES: &[Pace] = &[
    Pace {
        name: "Standard",
        inhale: 3.0,
        hold: 1.0,
        exhale: 6.0,
    }, // 10 s = 6 breaths/min
    Pace {
        name: "Slow",
        inhale: 4.0,
        hold: 2.0,
        exhale: 9.0,
    }, // 15 s = 4 breaths/min
];

/// Session length, whatever the pace. Five minutes is the most common single-session
/// length in slow-breathing studies (You, Laborde et al. 2021) and the daily dose in
/// Balban et al. 2023 (Cell Reports Medicine).
pub const SESSION_SECS: f32 = 300.0;

impl Pace {
    pub fn cycle(&self) -> f32 {
        self.inhale + self.hold + self.exhale
    }

    /// Cycles that fill `secs` (at least 1): 300 s gives 30 standard or 20 slow cycles.
    pub fn cycles_for(&self, secs: f32) -> u32 {
        ((secs / self.cycle()).round() as u32).max(1)
    }

    /// Phase at `t` seconds since start.
    pub fn phase(&self, t: f32) -> Phase {
        let t = t.rem_euclid(self.cycle());
        if t < self.inhale {
            Phase::In
        } else if t < self.inhale + self.hold {
            Phase::Hold
        } else {
            Phase::Out
        }
    }

    /// Everything a theme needs at `t` seconds into a session of `cycles` breaths.
    /// The session starts pure In and ends pure Out: nothing blends in before the first
    /// inhale or out after the last exhale. Once done, it rests empty in Out.
    pub fn frame(&self, t: f32, cycles: u32) -> Frame {
        let end = cycles as f32 * self.cycle();
        if t >= end {
            return Frame {
                level: 0.0,
                phase: Phase::Out,
                t,
                tint: COLORS[2],
                expression: [0.0, 0.0, 1.0],
            };
        }
        let c = t.rem_euclid(self.cycle());
        let phase = self.phase(t);
        let since = match phase {
            Phase::In => c,
            Phase::Hold => c - self.inhale,
            Phase::Out => c - self.inhale - self.hold,
        };
        let (first, last) = (t < self.cycle(), t >= end - self.cycle());
        Frame {
            level: self.level(t),
            phase,
            t,
            tint: self.tint(phase, since, first, last),
            expression: if first && phase == Phase::In {
                [1.0, 0.0, 0.0]
            } else {
                weights(phase, since)
            },
        }
    }

    /// Phase color, `since` seconds into `phase`. Pure for the middle 80% of each phase;
    /// from the last 10% of one phase to the first 10% of the next, it travels the short
    /// way round the OKLCH hue wheel, smoothstep-eased: green, yellow, coral, pink-violet,
    /// blue, cyan, green. `first`/`last`: the session's first/last cycle, which has
    /// nothing to blend from before the first inhale or into after the last exhale.
    fn tint(&self, phase: Phase, since: f32, first: bool, last: bool) -> u32 {
        let d = [self.inhale, self.hold, self.exhale];
        let j = phase as usize; // In, Hold, Out = 0, 1, 2, as in COLORS
        let (from, x) = if since < 0.1 * d[j] && !(first && phase == Phase::In) {
            let i = (j + 2) % 3;
            (i, (since + 0.1 * d[i]) / (0.1 * (d[i] + d[j])))
        } else if since > 0.9 * d[j] && !(last && phase == Phase::Out) {
            let n = (j + 1) % 3;
            (j, (since - 0.9 * d[j]) / (0.1 * (d[j] + d[n])))
        } else {
            return COLORS[j];
        };
        let k = x.clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let ([l0, c0, h0], [l1, c1, h1]) = (oklch(COLORS[from]), oklch(COLORS[(from + 1) % 3]));
        let dh = (h1 - h0 + 3.0 * PI) % (2.0 * PI) - PI;
        from_oklch(l0 + (l1 - l0) * k, c0 + (c1 - c0) * k, h0 + dh * k)
    }

    /// Lung fill level (volume) in [0, 1] at `t` seconds since start.
    /// Airflow (d level / dt) follows |sin(x)|, with x moving steadily through 0..π in each
    /// inhale and exhale and 0 during the hold. Its integral is the cosine ease below.
    /// Themes map volume to *area*, so the inner line moves fast at first and slows
    /// as it nears the outer one (circle radius = √level).
    pub fn level(&self, t: f32) -> f32 {
        let ease = |p: f32| (1.0 - (std::f32::consts::PI * p).cos()) / 2.0;
        let t = t.rem_euclid(self.cycle());
        if t < self.inhale {
            ease(t / self.inhale)
        } else if t < self.inhale + self.hold {
            1.0
        } else {
            1.0 - ease((t - self.inhale - self.hold) / self.exhale)
        }
    }
}

pub type Pt = (f32, f32);

/// One thing to paint, in unit space [-1, 1] with y down. Colors are 0xRRGGBBAA; stroke width is in units.
pub struct Shape {
    pub pts: Vec<Pt>,
    pub closed: bool,
    pub fill: Option<u32>,
    pub stroke: Option<(f32, u32)>,
}

/// One moment of the breath, as a theme sees it.
pub struct Frame {
    /// Lung fill in [0, 1].
    pub level: f32,
    pub phase: Phase,
    /// Seconds since start; Wave uses it for motion that goes on whatever the breath does.
    pub t: f32,
    /// Phase color 0xRRGGBB, blended along the cycle (`Pace::tint`).
    pub tint: u32,
    /// Face expression weights of [In, Hold, Out], summing to 1 (`weights`).
    pub expression: [f32; 3],
}

/// A theme turns a frame into shapes, painted in order.
pub type Theme = fn(&Frame) -> Vec<Shape>;

/// (name, theme, phase-label color 0xRRGGBB picked for contrast with its background).
pub const THEMES: &[(&str, Theme, u32)] = &[
    ("Pentagon", |f| outline(pentagon(f.level), f), 0xd1d5db), // light gray on near-black
    ("Circles", |f| outline(circles(f.level), f), 0xd1d5db),
    ("Face", face, 0x2b2b2b), // satin black on the bright phase colors
    ("Wave", wave, 0xd1d5db),
];

/// Outline themes: fixed outer line, inner shape tinted by phase.
fn outline((outer, inner): (Vec<Pt>, Vec<Pt>), f: &Frame) -> Vec<Shape> {
    let c = f.tint;
    vec![
        // Stroke too, so the empty (degenerate) shape still shows as a line.
        Shape {
            pts: inner,
            closed: true,
            fill: Some(c << 8 | 0x66),
            stroke: Some((0.012, c << 8 | 0xff)),
        },
        Shape {
            pts: outer,
            closed: true,
            fill: None,
            stroke: Some((0.018, 0xe2e8f0ff)),
        },
    ]
}

/// Seconds over which the Face expression of a new phase morphs in from the previous one.
/// Under half the shortest phase (the 1 s hold), so each expression still shows pure for a while.
const FADE: f32 = 0.5;

/// Weights of [In, Hold, Out], summing to 1, `since` seconds into `phase`: the previous
/// phase hands over to the current one during its first FADE seconds, smoothstep-eased.
fn weights(phase: Phase, since: f32) -> [f32; 3] {
    let x = (since / FADE).clamp(0.0, 1.0);
    let k = x * x * (3.0 - 2.0 * x);
    let (prev, cur) = match phase {
        Phase::In => (2, 0),
        Phase::Hold => (0, 1),
        Phase::Out => (1, 2),
    };
    let mut w = [0.0; 3];
    w[prev] = 1.0 - k;
    w[cur] = k;
    w
}

/// Phase colors 0xRRGGBB: In green, Hold yellow, Out pink-violet.
const COLORS: [u32; 3] = [0x4ade80, 0xfacc15, 0xd946ef];

/// 0xRRGGBB to OKLCH [lightness, chroma, hue in radians] (Björn Ottosson's OKLab).
#[allow(clippy::excessive_precision)] // the published OKLab constants, kept as is
fn oklch(rgb: u32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|sh| {
        let c = ((rgb >> sh) & 0xff) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        a.hypot(bb),
        bb.atan2(a),
    ]
}

/// OKLCH back to 0xRRGGBB, clamped into sRGB.
#[allow(clippy::excessive_precision)] // the published OKLab constants, kept as is
fn from_oklch(lum: f32, chroma: f32, hue: f32) -> u32 {
    let (a, b) = (chroma * hue.cos(), chroma * hue.sin());
    let l = (lum + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (lum - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (lum - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
    .iter()
    .fold(0, |rgb, &c| {
        let c = if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        rgb << 8 | (c.clamp(0.0, 1.0) * 255.0).round() as u32
    })
}

/// `rgba` with its alpha scaled by `w` in [0, 1].
fn fade(rgba: u32, w: f32) -> u32 {
    rgba & !0xff | ((rgba & 0xff) as f32 * w).round() as u32
}

fn arc(c: Pt, r: f32, from_deg: f32, to_deg: f32, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| {
            let a = (from_deg + (to_deg - from_deg) * i as f32 / n as f32).to_radians();
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect()
}

fn disc(c: Pt, r: f32, rgba: u32) -> Shape {
    Shape {
        pts: arc(c, r, 0.0, 360.0, 64),
        closed: true,
        fill: Some(rgba),
        stroke: None,
    }
}

/// Open stroke with round ends (lyon caps are not exposed by gpui, so draw end dots).
fn line(pts: Vec<Pt>, w: f32, rgba: u32) -> Vec<Shape> {
    let ends = [pts[0], pts[pts.len() - 1]].map(|p| disc(p, w / 2.0, rgba));
    let mut v = vec![Shape {
        pts,
        closed: false,
        fill: None,
        stroke: Some((w, rgba)),
    }];
    v.extend(ends);
    v
}

/// Sleepy face on a growing warm circle inside a fixed "max inhale" ring.
/// Face keeps its warm colors; background and ring take the phase color.
/// Face area grows with `level` from a minimum size, so it stays visible when empty.
/// Expression by phase: in = happy ∩ eyes and a smile, hold = nearly flat ∩ eyes, swollen
/// cheeks and a `)-(` mouth, out = sleepy U eyes and an "o" mouth. Eyes and mouth morph in
/// place by phase weight, so one expression flows into the next instead of jumping.
fn face(f: &Frame) -> Vec<Shape> {
    const MIN: f32 = 0.4;
    const FEATURE: u32 = 0xe0482aff;
    let [wi, wh, wo] = f.expression;
    let r = (MIN * MIN + (1.0 - MIN * MIN) * f.level.clamp(0.0, 1.0)).sqrt();
    let at = |x: f32, y: f32| (x * r, y * r);
    let mut v = vec![
        Shape {
            pts: vec![(-4.0, -4.0), (4.0, -4.0), (4.0, 4.0), (-4.0, 4.0)],
            closed: true,
            fill: Some(f.tint << 8 | 0xff),
            stroke: None,
        },
        // Max-inhale ring: a lighter tint of the phase color.
        disc((0.0, 0.0), 1.0, 0xffffff4d),
        Shape {
            // Faint outline: the background passes orange on its way from yellow to pink.
            stroke: Some((0.02, 0xc2410c66)),
            ..disc((0.0, 0.0), r, 0xffa63dff)
        },
    ];
    let on = |w: f32| w > 0.01;
    let mix = |a: f32, b: f32| a + (b - a) * wh;
    for sx in [-1.0, 1.0] {
        if on(wh) {
            // Puffed cheeks swell past the face outline.
            v.push(disc(at(sx * 0.64, 0.18), 0.4 * r * wh, 0xffa63dff));
        }
        // Blush moves out and grows as the cheeks puff.
        v.push(disc(
            at(sx * mix(0.5, 0.62), mix(0.12, 0.2)),
            mix(0.11, 0.17) * r,
            0xff6f61aa,
        ));
        // Closed eye: corners fixed, only the middle bends. ∩ (happy) breathing in,
        // nearly flat ∩ holding, U (sleepy) breathing out; y is down, so +bend sags.
        let bend = 0.086 * (-wi - 0.3 * wh + wo);
        v.extend(line(
            (0..=16)
                .map(|i| {
                    let x = i as f32 / 8.0 - 1.0;
                    at(sx * 0.3 + 0.122 * x, -0.096 + bend * (1.0 - x * x))
                })
                .collect(),
            0.055 * r,
            FEATURE,
        ));
        // Hold: cheek creases `)` `(` grow along their own arc, where they sit.
        if on(wh) {
            let mid = if sx < 0.0 { 0.0 } else { 180.0 };
            v.extend(line(
                arc(
                    at(sx * 0.24, 0.24),
                    0.1 * r,
                    mid - 55.0 * wh,
                    mid + 55.0 * wh,
                    12,
                ),
                0.045 * r * wh,
                fade(FEATURE, wh),
            ));
        }
    }
    // Mouth: one filled oval, bent and resized in place. Thin U smile breathing in,
    // short flat dash holding (between the creases: `)-(`), round "o" breathing out.
    let w3 = |i: f32, h: f32, o: f32| wi * i + wh * h + wo * o;
    let (cy, rx, ry, sag) = (
        w3(0.15, 0.24, 0.22),
        w3(0.075, 0.065, 0.09),
        w3(0.024, 0.024, 0.09),
        w3(0.045, 0.0, 0.0),
    );
    v.push(Shape {
        pts: (0..48)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 48.0;
                let c = a.cos();
                at(rx * c, cy + ry * a.sin() + sag * (1.0 - c * c) - sag / 2.0)
            })
            .collect(),
        closed: true,
        fill: Some(FEATURE),
        stroke: None,
    });
    v
}

/// Water in a round glass: breathing in raises it, breathing out lowers it.
/// The water's mean area goes from MIN to MAX of the disc as `level` goes 0..1, so it still
/// tracks lung volume, with some water left when empty and room for the crests when full.
/// Two rolling sine waves on the surface keep moving with `t`, the hold included.
/// A back wave in a lighter tint gives depth; a faint line marks the full-inhale level.
fn wave(f: &Frame) -> Vec<Shape> {
    const MIN: f32 = 0.08;
    const MAX: f32 = 0.85;
    let (c, t) = (f.tint, f.t);
    let mean = water_line(MIN + (MAX - MIN) * f.level.clamp(0.0, 1.0));
    let (back, _) = water(mean - 0.05, 0.8 - 0.7 * t);
    let (front, surface) = water(mean, t);
    let top = water_line(MAX);
    let half = (1.0 - top * top).sqrt();
    vec![
        Shape {
            pts: back,
            closed: true,
            fill: Some(c << 8 | 0x33),
            stroke: None,
        },
        Shape {
            pts: front,
            closed: true,
            fill: Some(c << 8 | 0x66),
            stroke: None,
        },
        Shape {
            pts: surface,
            closed: false,
            fill: None,
            stroke: Some((0.012, c << 8 | 0xff)),
        },
        Shape {
            pts: vec![(-half, top), (half, top)],
            closed: false,
            fill: None,
            stroke: Some((0.008, 0xffffff4d)),
        },
        disc_ring(),
    ]
}

/// Height y (down) of a flat water line that leaves `frac` of the unit disc below it.
fn water_line(frac: f32) -> f32 {
    // Segment below y = d holds (acos d - d√(1-d²)) / π of the disc, falling with d: bisect.
    let below = |d: f32| (d.acos() - d * (1.0 - d * d).sqrt()) / std::f32::consts::PI;
    let (mut lo, mut hi) = (-1.0f32, 1.0f32);
    for _ in 0..32 {
        let m = (lo + hi) / 2.0;
        if below(m) > frac {
            lo = m;
        } else {
            hi = m;
        }
    }
    hi
}

/// Water polygon in the unit disc under a wavy surface around `mean`, plus that surface
/// as an open line. `s` moves the waves: two sines of different length and speed.
fn water(mean: f32, s: f32) -> (Vec<Pt>, Vec<Pt>) {
    const N: usize = 96;
    // x = -cos θ packs samples near the rim, where the circle bends fastest.
    let xs: Vec<f32> = (0..=N)
        .map(|i| -(std::f32::consts::PI * i as f32 / N as f32).cos())
        .collect();
    let surface: Vec<Pt> = xs
        .iter()
        .map(|&x| {
            let y = mean + 0.07 * (2.6 * x - 1.7 * s).sin() + 0.035 * (4.3 * x + 1.1 * s).sin();
            let b = (1.0 - x * x).max(0.0).sqrt();
            (x, y.clamp(-b, b))
        })
        .collect();
    let mut poly: Vec<Pt> = xs
        .iter()
        .map(|&x| (x, (1.0 - x * x).max(0.0).sqrt()))
        .collect();
    poly.extend(surface.iter().rev());
    (poly, surface)
}

/// Fixed rim, the same outer line as the outline themes.
fn disc_ring() -> Shape {
    Shape {
        pts: arc((0.0, 0.0), 1.0, 0.0, 360.0, 96),
        closed: true,
        fill: None,
        stroke: Some((0.018, 0xe2e8f0ff)),
    }
}

/// Concentric circles. Inner area is proportional to `level`, so radius = √level.
fn circles(level: f32) -> (Vec<Pt>, Vec<Pt>) {
    let ring = |r: f32| -> Vec<Pt> {
        (0..96)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 96.0;
                (r * a.cos(), r * a.sin())
            })
            .collect()
    };
    (ring(1.0), ring(level.clamp(0.0, 1.0).sqrt()))
}

fn lerp(a: Pt, b: Pt, s: f32) -> Pt {
    (a.0 + (b.0 - a.0) * s, a.1 + (b.1 - a.1) * s)
}

/// Shoelace area of a simple polygon, convex or not.
fn area(p: &[Pt]) -> f32 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f32>()
        .abs()
        / 2.0
}

/// Regular pentagon, flat bottom side: top, upper-right, bottom-right, bottom-left, upper-left.
fn pentagon_corners() -> [Pt; 5] {
    [-90.0f32, -18.0, 54.0, 126.0, 198.0].map(|deg| {
        let r = deg.to_radians();
        (r.cos(), r.sin())
    })
}

/// Inner shape at growth step `u` in [0, 3], built on the pentagon's bottom side:
/// 0..1: apex rises from the side's middle to an equilateral triangle;
/// 1..2: apex splits in two, moving out and up into a square;
/// 2..3: a middle point joins the square's top; the 3 top points move to the
///       pentagon's upper-left, top and upper-right corners.
fn pentagon_grow(u: f32) -> Vec<Pt> {
    let [top, ur, br, bl, ul] = pentagon_corners();
    let side = br.0 - bl.0;
    let tri_apex = (0.0, bl.1 - side * 3f32.sqrt() / 2.0);
    let (sq_l, sq_r) = ((bl.0, bl.1 - side), (br.0, br.1 - side));
    let sq_mid = lerp(sq_l, sq_r, 0.5);
    let u = u.clamp(0.0, 3.0);
    if u <= 1.0 {
        vec![bl, br, lerp(lerp(bl, br, 0.5), tri_apex, u)]
    } else if u <= 2.0 {
        let k = u - 1.0;
        vec![bl, br, lerp(tri_apex, sq_r, k), lerp(tri_apex, sq_l, k)]
    } else {
        let k = u - 2.0;
        vec![
            bl,
            br,
            lerp(sq_r, ur, k),
            lerp(sq_mid, top, k),
            lerp(sq_l, ul, k),
        ]
    }
}

/// Area grows with `level`, so the shape tracks lung volume evenly.
fn pentagon(level: f32) -> (Vec<Pt>, Vec<Pt>) {
    let target = level.clamp(0.0, 1.0) * area(&pentagon_grow(3.0));
    // Area rises monotonically with u (see tests): bisect for the u that hits `target`.
    let (mut lo, mut hi) = (0.0f32, 3.0f32);
    for _ in 0..32 {
        let m = (lo + hi) / 2.0;
        if area(&pentagon_grow(m)) < target {
            lo = m;
        } else {
            hi = m;
        }
    }
    (pentagon_corners().to_vec(), pentagon_grow(hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rhythm() {
        let [std, slow] = PACES else { panic!() };
        assert_eq!((std.cycle(), slow.cycle()), (10.0, 15.0));
        assert_eq!(
            (std.cycles_for(SESSION_SECS), slow.cycles_for(SESSION_SECS)),
            (30, 20)
        );
        for p in PACES {
            assert!(p.level(0.0).abs() < 1e-6);
            assert!((p.level(p.inhale) - 1.0).abs() < 1e-6);
            assert_eq!(p.level(p.inhale + p.hold / 2.0), 1.0);
            assert!(p.level(p.cycle() - 1e-3) < 1e-3);
            assert!((p.level(p.inhale / 2.0) - 0.5).abs() < 1e-5);
            // Airflow follows |sin(x)|, x steady over each phase: compare the numeric derivative.
            let dt = 1e-3;
            let pi = std::f32::consts::PI;
            for k in 1..10 {
                let x = k as f32 / 10.0; // fraction of the phase
                let vin = (p.level(x * p.inhale + dt) - p.level(x * p.inhale - dt)) / (2.0 * dt);
                assert!(
                    (vin - (pi * x).sin() * pi / 2.0 / p.inhale).abs() < 1e-2,
                    "in {x}"
                );
                let te = p.inhale + p.hold + x * p.exhale;
                let vout = (p.level(te + dt) - p.level(te - dt)) / (2.0 * dt);
                assert!(
                    (vout + (pi * x).sin() * pi / 2.0 / p.exhale).abs() < 1e-2,
                    "out {x}"
                );
            }
            assert_eq!(p.phase(0.1), Phase::In);
            assert_eq!(p.phase(p.inhale + p.hold / 2.0), Phase::Hold);
            assert_eq!(p.phase(p.cycle() - 0.1), Phase::Out);
        }
    }

    #[test]
    fn themes_paint_something() {
        for (name, theme, _) in THEMES {
            for ph in [Phase::In, Phase::Hold, Phase::Out] {
                for (level, expression) in [
                    (0.0, [1.0, 0.0, 0.0]),
                    (0.5, [0.0, 0.3, 0.7]),
                    (1.0, [0.0, 1.0, 0.0]),
                ] {
                    let shapes = theme(&Frame {
                        level,
                        phase: ph,
                        t: 1.3,
                        tint: COLORS[1],
                        expression,
                    });
                    assert!(
                        !shapes.is_empty() && shapes.iter().all(|s| s.pts.len() >= 2),
                        "{name}"
                    );
                }
            }
        }
    }

    #[test]
    fn phase_changes_blend() {
        // OKLab distance: perceptual, unlike sRGB channels, which move fast near black.
        let lab = |c: u32| {
            let [l, ch, h] = oklch(c);
            [l, ch * h.cos(), ch * h.sin()]
        };
        for p in PACES {
            // A 3-breath session: first, middle and last cycle, then done.
            let n = 3;
            let end = n as f32 * p.cycle();
            let at = |t: f32| p.frame(t, n);
            let dt = 1e-3;
            let mut t = 0.0;
            while t < end + 1.0 {
                let (a, b) = (at(t), at(t + dt));
                let (wa, wb) = (a.expression, b.expression);
                assert!((wa.iter().sum::<f32>() - 1.0).abs() < 1e-5, "sum at {t}");
                // No jump anywhere: phase boundaries, cycle wraps and the session end.
                for i in 0..3 {
                    assert!((wa[i] - wb[i]).abs() < 0.01, "expression jump at {t}");
                }
                let (ca, cb) = (lab(a.tint), lab(b.tint));
                let d = (0..3).map(|i| (ca[i] - cb[i]).powi(2)).sum::<f32>().sqrt();
                assert!(d < 5e-3, "color jump at {t}: {d}");
                t += dt;
            }
            // The session opens pure In and closes pure Out, then rests there.
            assert_eq!(
                (at(0.0).tint, at(0.0).expression),
                (COLORS[0], [1.0, 0.0, 0.0])
            );
            assert_eq!(at(end - dt).tint, COLORS[2]);
            let done = at(end + 5.0);
            assert_eq!(
                (done.level, done.phase, done.tint),
                (0.0, Phase::Out, COLORS[2])
            );
            assert_eq!(done.expression, [0.0, 0.0, 1.0]);
            // Each expression ends fully itself: no morphing into the next one ahead of time.
            assert_eq!(at(p.inhale - 0.01).expression, [1.0, 0.0, 0.0]);
            // Color, in the middle cycle: pure for the middle 80% of each phase, blending
            // only around the boundaries.
            let e = 1e-3;
            let c0 = p.cycle();
            for (start, d, c) in [
                (c0, p.inhale, COLORS[0]),
                (c0 + p.inhale, p.hold, COLORS[1]),
                (c0 + p.inhale + p.hold, p.exhale, COLORS[2]),
            ] {
                assert_eq!(at(start + 0.1 * d + e).tint, c);
                assert_eq!(at(start + 0.9 * d - e).tint, c);
                assert_ne!(at(start + 0.05 * d).tint, c, "blending in");
                assert_ne!(at(start + 0.95 * d).tint, c, "blending out");
            }
            // Out to In goes the short way round, through blue/cyan (hue ~ -120°), not
            // gray and not back through yellow.
            let mid = 2.0 * c0 - 0.1 * p.exhale + 0.05 * (p.exhale + p.inhale);
            let [_, chroma, hue] = oklch(at(mid).tint);
            assert!(
                chroma > 0.1 && (-2.8..-1.4).contains(&hue),
                "{hue} {chroma}"
            );
        }
        assert_eq!(fade(0xe0482aff, 0.5), 0xe0482a80);
        for c in COLORS {
            let [l, ch, h] = oklch(c);
            assert_eq!(from_oklch(l, ch, h), c, "{c:06x}");
        }
    }

    #[test]
    fn circle_area_tracks_level() {
        let full = area(&circles(1.0).0);
        for i in 1..=20 {
            let f = i as f32 / 20.0;
            assert!((area(&circles(f).1) / full - f).abs() < 1e-4, "level {f}");
        }
    }

    #[test]
    fn wave_rises_with_level() {
        let disc = std::f32::consts::PI;
        assert!((water_line(0.5)).abs() < 1e-5, "half full at the middle");
        for k in 0..40 {
            let t = k as f32 * 0.37;
            let mut last = 0.0;
            for i in 0..=20 {
                let f = i as f32 / 20.0;
                let (poly, _) = water(water_line(0.08 + 0.77 * f), t);
                let a = area(&poly) / disc;
                // Waves add and remove a little water; the mean stays near the target.
                assert!((a - (0.08 + 0.77 * f)).abs() < 0.03, "level {f} t {t}: {a}");
                assert!(a >= last - 0.01, "rises with level, t {t}");
                last = a;
            }
        }
        let (a, b) = (water(0.0, 0.0).1, water(0.0, 1.0).1);
        assert!(
            a.iter().zip(&b).any(|(p, q)| (p.1 - q.1).abs() > 0.01),
            "waves move"
        );
    }

    #[test]
    fn pentagon_area_tracks_level() {
        let (outer, empty) = pentagon(0.0);
        let full = area(&outer);
        assert!(area(&empty) < 1e-6, "starts as a line");
        assert_eq!(pentagon(1.0).1.len(), 5);
        // Area must rise with u, or the bisection in `pentagon` is wrong.
        for i in 1..=300 {
            let (a, b) = (
                pentagon_grow((i - 1) as f32 / 100.0),
                pentagon_grow(i as f32 / 100.0),
            );
            assert!(area(&b) >= area(&a), "u {i}");
        }
        let d = |a: Pt, b: Pt| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
        let t = pentagon_grow(1.0);
        assert!((d(t[0], t[2]) - d(t[0], t[1])).abs() < 1e-5, "equilateral");
        assert!((d(t[1], t[2]) - d(t[0], t[1])).abs() < 1e-5, "equilateral");
        let q = pentagon_grow(2.0);
        assert!((d(q[1], q[2]) - d(q[0], q[1])).abs() < 1e-5, "square");
        assert!(
            (q[2].0 - q[1].0).abs() < 1e-6 && (q[3].1 - q[2].1).abs() < 1e-6,
            "square"
        );
        for i in 1..=20 {
            let f = i as f32 / 20.0;
            assert!((area(&pentagon(f).1) / full - f).abs() < 1e-4, "level {f}");
        }
    }
}
