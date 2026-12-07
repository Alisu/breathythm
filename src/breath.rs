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

/// A theme turns (level, phase, seconds since start) into shapes, painted in order.
/// Only Wave uses the time, for motion that goes on whatever the breath does.
pub type Theme = fn(f32, Phase, f32) -> Vec<Shape>;

/// (name, theme, phase-label color 0xRRGGBB picked for contrast with its background).
pub const THEMES: &[(&str, Theme, u32)] = &[
    ("Pentagon", |l, ph, _| outline(pentagon(l), ph), 0xd1d5db), // light gray on near-black
    ("Circles", |l, ph, _| outline(circles(l), ph), 0xd1d5db),
    ("Face", |l, ph, _| face(l, ph), 0x2b2b2b), // satin black on the bright phase colors
    ("Wave", wave, 0xd1d5db),
];

/// Outline themes: fixed outer line, inner shape tinted by phase.
fn outline((outer, inner): (Vec<Pt>, Vec<Pt>), phase: Phase) -> Vec<Shape> {
    let c = phase_color(phase);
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

/// 0xRRGGBB shared by all themes.
fn phase_color(phase: Phase) -> u32 {
    match phase {
        Phase::In => 0x4ade80,   // green
        Phase::Hold => 0xfacc15, // yellow
        Phase::Out => 0xd946ef,  // pink-violet
    }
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
/// Expression by phase: in = calm closed smile, hold = swollen cheeks with a `)-(` mouth, out = "o" mouth.
fn face(level: f32, phase: Phase) -> Vec<Shape> {
    const MIN: f32 = 0.4;
    const FEATURE: u32 = 0xe0482aff;
    let r = (MIN * MIN + (1.0 - MIN * MIN) * level.clamp(0.0, 1.0)).sqrt();
    let at = |x: f32, y: f32| (x * r, y * r);
    let mut v = vec![
        Shape {
            pts: vec![(-4.0, -4.0), (4.0, -4.0), (4.0, 4.0), (-4.0, 4.0)],
            closed: true,
            fill: Some(phase_color(phase) << 8 | 0xff),
            stroke: None,
        },
        // Max-inhale ring: a lighter tint of the phase color.
        disc((0.0, 0.0), 1.0, 0xffffff4d),
        disc((0.0, 0.0), r, 0xffa63dff),
    ];
    let hold = phase == Phase::Hold;
    for sx in [-1.0, 1.0] {
        if hold {
            // Puffed cheeks swell past the face outline.
            v.push(disc(at(sx * 0.64, 0.18), 0.4 * r, 0xffa63dff));
        }
        let (cx, cy, cr) = if hold {
            (0.62, 0.2, 0.17)
        } else {
            (0.5, 0.12, 0.11)
        };
        v.push(disc(at(sx * cx, cy), cr * r, 0xff6f61aa));
        v.extend(line(
            arc(at(sx * 0.3, -0.14), 0.13 * r, 20.0, 160.0, 24),
            0.055 * r,
            FEATURE,
        ));
    }
    match phase {
        Phase::In => v.extend(line(
            arc(at(0.0, 0.1), 0.08 * r, 30.0, 150.0, 16),
            0.05 * r,
            FEATURE,
        )),
        // `)-(`: flat mouth between two rounded cheek creases (a rounded `>-<`).
        Phase::Hold => {
            v.extend(line(
                vec![at(-0.06, 0.24), at(0.06, 0.24)],
                0.05 * r,
                FEATURE,
            ));
            v.extend(line(
                arc(at(-0.24, 0.24), 0.1 * r, -55.0, 55.0, 12),
                0.045 * r,
                FEATURE,
            ));
            v.extend(line(
                arc(at(0.24, 0.24), 0.1 * r, 125.0, 235.0, 12),
                0.045 * r,
                FEATURE,
            ));
        }
        Phase::Out => v.push(disc(at(0.0, 0.22), 0.09 * r, FEATURE)),
    }
    v
}

/// Water in a round glass: breathing in raises it, breathing out lowers it.
/// The water's mean area goes from MIN to MAX of the disc as `level` goes 0..1, so it still
/// tracks lung volume, with some water left when empty and room for the crests when full.
/// Two rolling sine waves on the surface keep moving with `t`, the hold included.
/// A back wave in a lighter tint gives depth; a faint line marks the full-inhale level.
fn wave(level: f32, phase: Phase, t: f32) -> Vec<Shape> {
    const MIN: f32 = 0.08;
    const MAX: f32 = 0.85;
    let c = phase_color(phase);
    let mean = water_line(MIN + (MAX - MIN) * level.clamp(0.0, 1.0));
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
                for l in [0.0, 0.5, 1.0] {
                    let shapes = theme(l, ph, 1.3);
                    assert!(
                        !shapes.is_empty() && shapes.iter().all(|s| s.pts.len() >= 2),
                        "{name}"
                    );
                }
            }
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
