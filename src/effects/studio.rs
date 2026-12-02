use super::*;

fn fill(p: &mut Pixmap, points: impl IntoIterator<Item = Pt>, color: Rgb, alpha: u8) {
    if let Some(shape) = path(points, true) {
        p.fill_path(
            &shape,
            &ink(color, alpha),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}
fn segment(p: &mut Pixmap, a: Pt, b: Pt, color: Rgb, alpha: u8, width: f32) {
    if let Some(s) = path([a, b], false) {
        line(p, &s, color, alpha, width);
    }
}

pub(super) fn synthwave(p: &mut Pixmap, f: &Field) {
    f.dust(p, 26);
    let horizon = f.h * 0.57;
    let (cx, cy) = (f.w * 0.52, horizon - f.s * 0.095);
    let r = f.s * (0.175 + 0.048 * f.freq(0.12));
    let warm = blend([255, 191, 112], f.c, 0.28);
    let sunset = blend([249, 91, 144], f.alt, 0.40);
    dot(p, cx, cy, r * 1.10, sunset, 16);
    for i in 0..18 {
        let v = i as f32 / 18.;
        let top = -1. + 2. * v;
        let bottom = (top + 2. / 18. * (1. - 0.65 * v * v)).min(1.);
        let chord = |k: usize, sign: f32| {
            let y = top + (bottom - top) * k as f32 / 5.;
            (cx + sign * r * (1. - y * y).max(0.).sqrt(), cy + y * r)
        };
        fill(
            p,
            (0..=5)
                .map(|k| chord(k, 1.))
                .chain((0..=5).rev().map(|k| chord(k, -1.))),
            blend(warm, sunset, v),
            245,
        );
    }
    let ridge: Vec<_> = (0..=44)
        .map(|i| {
            let x = i as f32 / 44.;
            let side = (x * 2. - 1.).abs();
            let h = (0.026 + 0.055 * random(i + 33) + 0.084 * f.freq(x)) * side;
            (x * f.w, horizon - h * f.s)
        })
        .collect();
    fill(
        p,
        ridge.iter().copied().chain([(f.w, horizon), (0., horizon)]),
        [10, 12, 25],
        225,
    );
    if let Some(edge) = path(ridge, false) {
        line(p, &edge, blend(f.alt, sunset, 0.3), 165, f.s * 0.003);
    }
    for i in -8..=8 {
        let bottom_x = f.w * (0.5 + i as f32 * 0.19);
        let x0 = cx + (bottom_x - cx) * 0.035;
        segment(p, (x0, horizon), (bottom_x, f.h), f.c, 140, f.s * 0.0034);
    }
    for i in 0..9 {
        let z = (i as f32 + (f.t * 0.69).fract()) / 9.;
        let y = horizon + (f.h - horizon) * z * z;
        segment(
            p,
            (0., y),
            (f.w, y),
            blend(f.alt, f.c, z),
            (80. + 140. * z) as u8,
            f.s * (0.002 + 0.003 * z),
        );
    }
    segment(p, (0., horizon), (f.w, horizon), f.bright, 205, f.s * 0.004);
}

pub(super) fn kaleidoscope(p: &mut Pixmap, f: &Field) {
    let turn = f.t * 0.13;
    let sectors = 8;
    let step = TAU / sectors as f32;
    let violet = blend(f.alt, [179, 107, 242], 0.33);
    let light = blend(f.c, [255, 224, 175], 0.48);
    let outer = 0.335 + 0.085 * f.freq(0.16);
    let shoulder = 0.211 + 0.065 * f.freq(0.47);
    let core = 0.078 + 0.046 * f.freq(0.73);
    let center = f.polar(0., 0.);
    for n in 0..sectors {
        let a = turn + n as f32 * step;
        let tip = f.polar(a, outer);
        let middle = f.polar(a, 0.18 + 0.047 * f.level());
        let next = f.polar(a + step * 0.5, shoulder);
        let prev = f.polar(a - step * 0.5, shoulder);
        let inside = f.polar(a + step * 0.5, core);
        let prior = f.polar(a - step * 0.5, core);
        let shine = (0.5 + 0.5 * (2. * a - f.t * 0.57).cos()) * 0.72;
        fill(
            p,
            [tip, next, middle],
            blend(f.c, f.bright, shine * 0.67),
            212,
        );
        fill(
            p,
            [tip, middle, prev],
            blend(violet, f.c, 0.16 + 0.45 * shine),
            166,
        );
        fill(p, [middle, next, inside], violet, 205);
        fill(p, [prev, middle, prior], blend(light, violet, shine), 229);
        fill(p, [prior, middle, inside], blend(f.c, violet, 0.48), 172);
        fill(
            p,
            [center, prior, inside],
            blend(light, f.bright, shine),
            224,
        );
        segment(p, tip, next, f.bright, 162, f.s * 0.0033);
        segment(p, tip, prior, f.c, 126, f.s * 0.0024);
        let shard = f.polar(a + step * 0.5, shoulder + 0.046 + 0.037 * f.freq(0.34));
        fill(
            p,
            [
                shard,
                f.polar(a + step * 0.45, shoulder + 0.024),
                f.polar(a + step * 0.55, shoulder + 0.024),
            ],
            f.bright,
            192,
        );
    }
}

pub(super) fn vinyl(p: &mut Pixmap, f: &Field) {
    let (cx, cy) = (f.w * 0.5 - f.s * 0.048, f.h * 0.51);
    let r = f.s * 0.36;
    let polar = |a: f32, size: f32| (cx + r * size * a.cos(), cy + r * size * a.sin());
    dot(p, cx, cy, r * 1.026, blend(f.alt, f.c, 0.55), 194);
    dot(p, cx, cy, r, [16, 20, 29], 252);
    for i in 0..13 {
        let size = 0.375 + i as f32 * 0.047;
        let groove = path((0..=80).map(|k| polar(k as f32 / 80. * TAU, size)), true).unwrap();
        line(
            p,
            &groove,
            blend(f.c, [126, 137, 156], 0.67),
            if i % 3 == 0 { 105 } else { 54 },
            f.s * 0.0022,
        );
        for offset in [0., PI] {
            let glint = path(
                (0..=16).map(|k| {
                    polar(
                        offset + 3.69 + k as f32 / 16. * 0.69 + 0.045 * (f.t * 0.7).sin(),
                        size,
                    )
                }),
                false,
            )
            .unwrap();
            line(
                p,
                &glint,
                f.bright,
                (68. + f.freq(i as f32 / 12.) * 105.) as u8,
                f.s * 0.0038,
            );
        }
    }
    let label = 0.30 + 0.04 * f.level();
    dot(p, cx, cy, r * label, blend(f.c, [249, 213, 147], 0.28), 255);
    let spin = f.t * 1.75;
    let wedge = std::iter::once((cx, cy))
        .chain((0..=24).map(|i| polar(spin + 0.88 * PI * i as f32 / 24., label)));
    fill(p, wedge, blend(f.alt, f.c, 0.18), 236);
    let (x, y) = polar(spin + PI * 1.37, label * 0.67);
    dot(p, x, y, r * 0.045, f.bright, 240);
    dot(p, cx, cy, r * 0.064, blend(f.c, [22, 26, 32], 0.8), 255);
    dot(p, cx, cy, r * 0.023, [228, 231, 228], 252);
    for n in 0..38 {
        let a = n as f32 / 38. * TAU;
        let amp = f.freq((a * 0.5).sin());
        segment(
            p,
            polar(a, 1.04),
            polar(a, 1.044 + 0.09 * amp),
            f.c,
            (70. + 110. * amp) as u8,
            f.s * 0.003,
        );
    }
    let pivot = (cx + 1.12 * r, cy - 0.81 * r);
    let elbow = (cx + 1.01 * r, cy + 0.02 * r);
    let needle = (cx + r * (0.71 - 0.027 * f.level()), cy + 0.34 * r);
    dot(p, pivot.0, pivot.1, r * 0.155, [38, 43, 53], 255);
    dot(
        p,
        pivot.0,
        pivot.1,
        r * 0.095,
        blend(f.c, f.bright, 0.64),
        255,
    );
    if let Some(arm) = path([pivot, elbow, needle], false) {
        line(p, &arm, [15, 19, 23], 240, f.s * 0.024);
        line(p, &arm, [208, 217, 221], 255, f.s * 0.013);
    }
    segment(
        p,
        needle,
        (needle.0 - r * 0.07, needle.1 + r * 0.08),
        f.c,
        255,
        f.s * 0.029,
    );
}

pub(super) fn terrain(p: &mut Pixmap, f: &Field) {
    const ROWS: usize = 15;
    let mut previous = [(0., 0.); BANDS];
    for row in 0..ROWS {
        let z = row as f32 / (ROWS - 1) as f32;
        let baseline = f.h * (0.34 + 0.57 * z.powf(1.38));
        let spread = f.w * (0.32 + 0.64 * z);
        let history = &f.sig.history[row * 47 / (ROWS - 1)];
        let points: [Pt; BANDS] = std::array::from_fn(|i| {
            let u = i as f32 / (BANDS - 1) as f32;
            let x = f.w * 0.50 + (u - 0.5) * spread;
            let natural = (u * PI).sin() * (0.030 + 0.017 * (u * 13. + z * 4.3 + f.t * 0.32).cos());
            let amp = if row + 1 == ROWS {
                f.freq(u)
            } else {
                history[i] as f32 / 255. * f.amount
            };
            (
                x,
                baseline - f.h * (natural + amp.min(1.4) * (0.082 + 0.19 * z)),
            )
        });
        let shade = blend([13, 15, 30], f.alt, 0.13 * z);
        fill(
            p,
            points.into_iter().chain([
                (points[BANDS - 1].0, baseline + 1.),
                (points[0].0, baseline + 1.),
            ]),
            shade,
            185,
        );
        let color = blend(f.alt, f.c, z);
        if row > 0 {
            for i in (0..BANDS).step_by(3) {
                segment(p, previous[i], points[i], color, 82, f.s * 0.002);
            }
        }
        let edge = path(points, false).unwrap();
        line(
            p,
            &edge,
            color,
            (128. + 122. * z) as u8,
            f.s * (0.0032 + 0.0040 * z),
        );
        if row + 1 == ROWS {
            line(p, &edge, f.bright, 155, f.s * 0.003);
        }
        previous = points;
    }
}

pub(super) fn meteors(p: &mut Pixmap, f: &Field) {
    f.dust(p, 72);
    for i in 0..29 {
        let seed = random(7 * i + 11);
        let depth = 0.30 + 0.70 * random(7 * i + 3);
        let freq = f.freq(random(7 * i + 6));
        // Three staggered foreground streaks keep the shower legible at thumbnail size.
        let (phase, x, length, width) = if i >= 26 {
            let lane = (i - 26) as f32;
            let phase = (0.35 + lane / 3. + f.t * 0.14).fract();
            (
                phase,
                f.w * 0.5 + f.s * (0.39 + 0.12 * lane - 0.98 * phase),
                f.s * (0.24 + 0.15 * freq + 0.11 * f.level()),
                f.s * (0.008 + 0.004 * freq),
            )
        } else {
            let phase = (seed + f.t * (0.062 + 0.10 * depth)).fract();
            (
                phase,
                f.w * (0.03 + 1.48 * random(7 * i + 2)) - phase * f.s * 0.90,
                f.s * depth * (0.092 + 0.126 * freq + 0.044 * f.level()),
                f.s * (0.0022 + 0.0036 * depth),
            )
        };
        let y = f.h * (-0.29 + 1.63 * phase);
        let head = (x, y);
        let tail = |u: f32| (x + length * u * 0.77, y - length * u * (0.57 + 0.12 * seed));
        let c = blend(f.c, f.alt, seed);
        for j in (0..7).rev() {
            let u = j as f32 / 7.;
            let a = tail(u);
            let b = tail((j + 1) as f32 / 7.);
            segment(p, a, b, c, ((1. - u) * 65.) as u8, width * (3. - u));
            segment(
                p,
                a,
                b,
                blend(c, f.bright, (1. - u) * 0.64),
                ((1. - u) * 221.) as u8,
                width * (1. - 0.6 * u),
            );
        }
        let r = width * (0.95 + 0.82 * freq);
        dot(p, head.0, head.1, r * 2.7, c, 28);
        dot(p, head.0, head.1, r, f.bright, 250);
        if depth > 0.72 || i >= 26 {
            let size = r * (2.2 + freq);
            segment(p, (x - size, y), (x + size, y), f.bright, 147, width * 0.62);
            segment(p, (x, y - size), (x, y + size), f.bright, 147, width * 0.62);
        }
    }
}

pub(super) fn helix(p: &mut Pixmap, f: &Field) {
    let point = |u: f32, side: f32| {
        let a = (1.68 * u) * TAU + f.t * 0.87;
        let wide = (0.139 + 0.054 * f.freq(u) + 0.026 * f.level()) * f.s;
        let x = f.w * 0.5 + (u - 0.5) * f.s * 0.21 + side * a.cos() * wide;
        let y = f.h * (0.08 + 0.84 * u) + side * a.sin() * f.s * 0.023;
        ((x, y), side * a.sin())
    };
    for side in [-1., 1.] {
        let strand = path((0..=85).map(|i| point(i as f32 / 85., side).0), false).unwrap();
        line(
            p,
            &strand,
            if side < 0. { f.alt } else { f.c },
            31,
            f.s * 0.029,
        );
    }
    for n in 0..24 {
        let u = (n as f32 + 0.5) / 24.;
        let a = point(u, -1.).0;
        let b = point(u, 1.).0;
        let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        let alpha = (115. + 68. * f.freq(u)) as u8;
        segment(p, a, mid, f.alt, alpha, f.s * 0.007);
        segment(p, mid, b, f.c, alpha, f.s * 0.007);
    }
    for front in [false, true] {
        for side in [-1., 1.] {
            for n in 0..80 {
                let u = n as f32 / 80.;
                let (a, depth) = point(u, side);
                if (depth >= 0.) != front {
                    continue;
                }
                let (b, _) = point((n + 1) as f32 / 80., side);
                let tint = if side > 0. { f.c } else { f.alt };
                segment(
                    p,
                    a,
                    b,
                    blend(tint, f.bright, 0.32 * depth.max(0.)),
                    (183. + 69. * depth) as u8,
                    f.s * (0.014 + 0.004 * depth),
                );
                if n % 4 == 0 && front {
                    dot(
                        p,
                        a.0,
                        a.1,
                        f.s * (0.007 + 0.004 * f.freq(u)),
                        f.bright,
                        233,
                    );
                }
            }
        }
    }
}
