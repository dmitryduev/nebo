//! The picture: a stereographic view of the sky from an alt-az mount, in braille dots and a few glyphs.
//!
//! A terminal cell is about twice as tall as wide and a braille character is 2 x 4 dots, so the dots are
//! nearly square: every star, line and grid is plotted on that dot grid, eight times finer than the cells.
//! Bright things that deserve a body (planets, the brightest stars) and all text take a whole cell.

use crate::astro::*;
use crate::catalog::*;
use crate::ephem::{BODIES, Body, Sky};
use crate::objects::Object;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::f64::consts::{PI, TAU};

type Rgb = [u8; 3];

/// Where the mount points (azimuth from north through east, altitude) and the horizontal field of view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub az: f64,
    pub alt: f64,
    pub fov: f64,
}

pub const FOV_MIN: f64 = 2.0 * PI / 180.0;
pub const FOV_MAX: f64 = 240.0 * PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layers {
    pub figures: bool,
    pub figure_names: bool,
    pub star_names: bool,
    pub messier: bool,
    pub ground: bool,
    pub altaz_grid: bool,
    pub equatorial_grid: bool,
    pub ecliptic: bool,
    pub refraction: bool,
    /// Satellites, and rocks and spacecraft passing the Earth: drawn if the sky carries any.
    pub satellites: bool,
    pub rocks: bool,
    /// Magnitudes added to the automatic limit.
    pub deeper: f32,
}

impl Default for Layers {
    fn default() -> Self {
        Layers {
            figures: true,
            figure_names: true,
            star_names: true,
            messier: false,
            ground: true,
            altaz_grid: false,
            equatorial_grid: false,
            ecliptic: false,
            refraction: true,
            satellites: true,
            rocks: true,
            deeper: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    TrueColor,
    /// The 256-colour cube, for terminals without 24-bit colour.
    Indexed,
    /// No colour at all (NO_COLOR).
    Mono,
}

impl Palette {
    pub fn detect() -> Self {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        if !var("NO_COLOR").is_empty() {
            Palette::Mono
        } else if ["truecolor", "24bit"].contains(&var("COLORTERM").as_str()) {
            Palette::TrueColor
        } else {
            Palette::Indexed
        }
    }
    pub fn color(self, c: Rgb) -> Color {
        match self {
            Palette::TrueColor => Color::Rgb(c[0], c[1], c[2]),
            Palette::Indexed => {
                // the 6x6x6 cube or the 24 greys, whichever is nearer
                let level = |v: u8| if v < 48 { 0 } else if v < 115 { 1 } else { (v as u16 - 35) / 40 } as u8;
                let value = |l: u8| if l == 0 { 0 } else { 55 + 40 * l as i32 };
                let (r, g, b) = (level(c[0]), level(c[1]), level(c[2]));
                let dist = |q: [i32; 3]| (0..3).map(|i| (q[i] - c[i] as i32).pow(2)).sum::<i32>();
                let grey = ((c[0] as i32 + c[1] as i32 + c[2] as i32) / 3 - 8).clamp(0, 230) / 10;
                let gv = 8 + 10 * grey;
                if dist([gv; 3]) < dist([value(r), value(g), value(b)]) {
                    Color::Indexed(232 + grey as u8)
                } else {
                    Color::Indexed(16 + 36 * r + 6 * g + b)
                }
            }
            Palette::Mono => Color::Reset,
        }
    }
}

const BG_NIGHT: Rgb = [6, 9, 18];
const BG_DAY: Rgb = [26, 54, 98];
const GROUND: Rgb = [15, 17, 13];
const HORIZON: Rgb = [120, 110, 72];
/// The lines drawn over the sky, each at night and by day: a brighter sky takes a lighter line.
const FIGURE: [Rgb; 2] = [[54, 86, 146], [84, 118, 178]];
const GRID_ALTAZ: [Rgb; 2] = [[26, 88, 80], [54, 118, 112]];
const GRID_EQUATORIAL: [Rgb; 2] = [[102, 46, 126], [124, 88, 148]];
const ECLIPTIC: [Rgb; 2] = [[122, 100, 44], [168, 140, 70]];
const FIGURE_NAME: Rgb = [92, 120, 170];
const LABEL: Rgb = [150, 158, 172];
pub const ACCENT: Rgb = [255, 104, 84];
const DSO: Rgb = [96, 176, 164];
/// A satellite you could see (in sunlight, the sky dark), one in sunlight by day, one in the Earth's shadow.
const SAT_SEEN: Rgb = [206, 255, 140];
const SAT_LIT: Rgb = [112, 160, 96];
const SAT_SHADE: Rgb = [66, 80, 76];
const ROCK: Rgb = [255, 170, 110];
const CRAFT: Rgb = [120, 220, 255];
pub const TEXT: Rgb = [200, 205, 214];
pub const DIM: Rgb = [112, 120, 136];

fn body_color(b: Body) -> Rgb {
    match b {
        Body::Sun => [255, 220, 70],
        Body::Moon => [236, 236, 222],
        Body::Mercury => [186, 180, 170],
        Body::Venus => [255, 246, 214],
        Body::Mars => [255, 124, 76],
        Body::Jupiter => [242, 214, 166],
        Body::Saturn => [232, 208, 136],
        Body::Uranus => [156, 224, 228],
        Body::Neptune => [116, 156, 255],
    }
}

/// The colour of a star of a B-V index: blue-white through white and yellow to orange, more saturated than
/// the true colours so that it survives a terminal.
fn star_color(bv: f32) -> Rgb {
    const RAMP: [(f32, Rgb); 7] = [
        (-0.4, [140, 170, 255]),
        (0.0, [190, 208, 255]),
        (0.3, [236, 240, 255]),
        (0.6, [255, 244, 220]),
        (1.0, [255, 208, 150]),
        (1.5, [255, 166, 96]),
        (2.0, [255, 130, 70]),
    ];
    if bv.is_nan() {
        return [222, 228, 238];
    }
    let bv = bv.clamp(-0.4, 2.0);
    let i = RAMP.iter().rposition(|(x, _)| *x <= bv).unwrap().min(RAMP.len() - 2);
    let ((x0, a), (x1, b)) = (RAMP[i], RAMP[i + 1]);
    mix(a, b, (bv - x0) / (x1 - x0))
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// How much of the day a Sun altitude gives the sky: none below -18 degrees, all of it above the horizon.
fn daylight(sun_alt: f64) -> f32 {
    ((sun_alt.to_degrees() + 18.0) / 18.0).clamp(0.0, 1.0) as f32
}

/// The Moon as a glyph: new, crescent, half, and full from gibbous on. `lit_right`: the bright limb is on the
/// right of the screen, as for a waxing Moon in the south seen from mid-northern latitudes.
pub fn moon_glyph(phase: f64, lit_right: bool) -> char {
    match (phase, lit_right) {
        (p, _) if p < 0.03 => '○',
        (p, true) if p < 0.35 => '☽',
        (p, false) if p < 0.35 => '☾',
        (p, true) if p < 0.65 => '◑',
        (p, false) if p < 0.65 => '◐',
        _ => '●',
    }
}

/// Faintest magnitude drawn: 6.0 at 0.3 degrees per dot (120 degrees across 200 columns), one magnitude
/// deeper for each halving of the scale.
pub fn limiting_mag(view: &View, cols: u16, deeper: f32) -> f32 {
    let deg_per_dot = view.fov.to_degrees() / (2.0 * cols.max(1) as f64);
    (6.0 - 3.32 * (deg_per_dot / 0.3).log10() as f32 + deeper).clamp(0.0, 15.0)
}

/// The mapping between directions (east-north-up) and dots.
#[derive(Clone, Copy, Debug)]
pub struct Projection {
    right: V3,
    up: V3,
    forward: V3,
    /// Dots per unit of the stereographic plane.
    scale: f64,
    /// Size in dots.
    w: f64,
    h: f64,
}

impl Projection {
    pub fn new(view: &View, cols: u16, rows: u16) -> Self {
        let forward = enu(view.az, view.alt);
        let right = [view.az.cos(), -view.az.sin(), 0.0];
        let (w, h) = (2.0 * cols as f64, 4.0 * rows as f64);
        Projection { right, up: cross(right, forward), forward, scale: w / 2.0 / (2.0 * (view.fov / 4.0).tan()), w, h }
    }
    /// Dot coordinates (x to the right, y down) of a direction; None behind the viewer.
    pub fn project(&self, v: V3) -> Option<(f64, f64)> {
        let d = dot(v, self.forward);
        if d < -0.8 {
            return None; // within 37 degrees of the antipode the plane runs away
        }
        let k = 2.0 * self.scale / (1.0 + d);
        Some((self.w / 2.0 + k * dot(v, self.right), self.h / 2.0 - k * dot(v, self.up)))
    }
    /// The direction at a dot.
    pub fn unproject(&self, x: f64, y: f64) -> V3 {
        let (px, py) = ((x - self.w / 2.0) / self.scale, (self.h / 2.0 - y) / self.scale);
        let r2 = px * px + py * py;
        let d = (4.0 - r2) / (4.0 + r2);
        let k = (1.0 + d) / 2.0;
        add(add(scale(self.right, px * k), scale(self.up, py * k)), scale(self.forward, d))
    }
    /// Angle from the centre to a corner of the frame.
    fn radius(&self) -> f64 {
        2.0 * (self.w.hypot(self.h) / 2.0 / self.scale / 2.0).atan()
    }
    /// Radians per dot at the centre.
    pub fn dot_size(&self) -> f64 {
        1.0 / self.scale
    }
}

/// Drawing priorities within a cell: a higher one replaces a lower one, equals share the cell.
const P_GRID: u8 = 1;
const P_FAINT: u8 = 2;
const P_FIGURE: u8 = 3;
const P_HORIZON: u8 = 4;
const P_STAR: u8 = 5;
const P_MARK: u8 = 6;

/// The dot grid: per cell, the braille bits lit, their colour and their priority.
struct Canvas {
    cols: usize,
    rows: usize,
    bits: Vec<u8>,
    prio: Vec<u8>,
    color: Vec<Rgb>,
}

impl Canvas {
    fn new(cols: usize, rows: usize) -> Self {
        let n = cols * rows;
        Canvas { cols, rows, bits: vec![0; n], prio: vec![0; n], color: vec![[0; 3]; n] }
    }
    fn dot(&mut self, x: i64, y: i64, color: Rgb, prio: u8) {
        if x < 0 || y < 0 || x >= 2 * self.cols as i64 || y >= 4 * self.rows as i64 {
            return;
        }
        // braille dot numbering: columns 1-2-3-7 and 4-5-6-8, top to bottom
        const BIT: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
        let i = (y as usize / 4) * self.cols + x as usize / 2;
        let bit = BIT[y as usize % 4][x as usize % 2];
        if prio > self.prio[i] {
            (self.bits[i], self.prio[i], self.color[i]) = (bit, prio, color);
        } else if prio == self.prio[i] {
            self.bits[i] |= bit;
            let lum = |c: Rgb| c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32;
            if lum(color) > lum(self.color[i]) {
                self.color[i] = color;
            }
        }
    }
    fn line(&mut self, a: (f64, f64), b: (f64, f64), color: Rgb, prio: u8) {
        let (w, h) = (2.0 * self.cols as f64, 4.0 * self.rows as f64);
        let off = |p: (f64, f64)| p.0 < -w || p.0 > 2.0 * w || p.1 < -h || p.1 > 2.0 * h;
        if off(a) || off(b) {
            return; // a segment that leaves the frame by more than its size is a projection runaway
        }
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0);
        for i in 0..=n as i64 {
            let t = i as f64 / n;
            self.dot((a.0 + (b.0 - a.0) * t).floor() as i64, (a.1 + (b.1 - a.1) * t).floor() as i64, color, prio);
        }
    }
}

/// One frame's worth of what to draw.
pub struct Scene<'a> {
    pub sky: &'a Sky,
    pub view: View,
    pub layers: Layers,
    pub selected: Option<Object>,
    pub palette: Palette,
}

impl Scene<'_> {
    /// Where a direction appears: lifted by refraction if that is on.
    pub fn apparent(&self, v: V3) -> V3 {
        if self.layers.refraction { refract(v) } else { v }
    }

    fn hidden(&self, v: V3) -> bool {
        self.layers.ground && v[2] < 0.0
    }

    pub fn draw(&self, area: Rect, buf: &mut Buffer) {
        let (cols, rows) = (area.width as usize, area.height as usize);
        if cols == 0 || rows == 0 {
            return;
        }
        let sky = self.sky;
        let proj = Projection::new(&self.view, area.width, area.height);
        let mut canvas = Canvas::new(cols, rows);
        // the background runs from night to a muted day, and the lines over it with it
        let day = daylight(az_alt(sky.body(Body::Sun)).1);
        let bg = mix(BG_NIGHT, BG_DAY, day);
        let [ink_figure, grid_altaz, grid_equatorial, ink_ecliptic] =
            [FIGURE, GRID_ALTAZ, GRID_EQUATORIAL, ECLIPTIC].map(|c| mix(c[0], c[1], day));
        let m_lim = limiting_mag(&self.view, area.width, self.layers.deeper);
        // things that take a whole cell, drawn after the dots:
        // (rank: lower claims its room first, column, row, glyph, colour, label, label colour)
        let mut glyphs: Vec<(f32, i64, i64, char, Rgb, String, Rgb)> = Vec::new();
        let cell = |p: (f64, f64)| ((p.0 / 2.0).floor() as i64, (p.1 / 4.0).floor() as i64);

        // --- grids: lines of constant altitude and azimuth, of declination and right ascension, the ecliptic
        let step = if self.view.fov < 50f64.to_radians() { 10.0 } else { 15.0f64 }.to_radians();
        let curve = |canvas: &mut Canvas, points: &mut dyn Iterator<Item = V3>, color: Rgb, prio: u8| {
            let mut last: Option<(f64, f64)> = None;
            for v in points {
                let here = if self.hidden(v) && prio != P_HORIZON { None } else { proj.project(v) };
                if let (Some(a), Some(b)) = (last, here) {
                    canvas.line(a, b, color, prio);
                }
                last = here;
            }
        };
        let arc = |n: usize| (0..=n).map(move |i| i as f64 / n as f64);
        if self.layers.altaz_grid {
            for k in -5..=5 {
                let alt = k as f64 * step;
                if alt.abs() < 85f64.to_radians() && k != 0 {
                    curve(&mut canvas, &mut arc(180).map(|t| enu(t * TAU, alt)), grid_altaz, P_GRID);
                }
            }
            for k in 0..(TAU / step / 2.0).round() as i32 * 2 {
                let az = k as f64 * step;
                curve(&mut canvas, &mut arc(90).map(|t| enu(az, (t - 0.5) * 0.98 * PI)), grid_altaz, P_GRID);
            }
        }
        if self.layers.equatorial_grid {
            let of_date = |ra: f64, dec: f64| mul(&sky.hor, from_sph(ra, dec));
            for k in -5..=5 {
                let dec = k as f64 * step;
                if dec.abs() < 85f64.to_radians() {
                    curve(&mut canvas, &mut arc(180).map(|t| of_date(t * TAU, dec)), grid_equatorial, P_GRID);
                }
            }
            for k in 0..24 {
                let ra = k as f64 * TAU / 24.0;
                if k % 2 == 0 || step < 0.2 {
                    curve(
                        &mut canvas,
                        &mut arc(90).map(|t| of_date(ra, (t - 0.5) * 0.98 * PI)),
                        grid_equatorial,
                        P_GRID,
                    );
                }
            }
        }
        if self.layers.ecliptic {
            let (se, ce) = sky.epoch.eps.sin_cos();
            let ecliptic = |t: f64| {
                let (s, c) = (t * TAU).sin_cos();
                mul(&sky.hor, [c, s * ce, s * se])
            };
            curve(
                &mut canvas,
                &mut arc(360).filter(|t| (t * 180.0) as i64 % 2 == 0).map(ecliptic),
                ink_ecliptic,
                P_GRID,
            );
        }

        // --- constellation figures
        let star_at = |i: u32| self.apparent(sky.star(&STARS[i as usize]));
        if self.layers.figures {
            for figure in FIGURES.iter() {
                for line in &figure.lines {
                    curve(&mut canvas, &mut line.iter().map(|s| star_at(*s)), ink_figure, P_FIGURE);
                }
            }
        }

        // --- the horizon: a dotted line where the ground is transparent or cannot be coloured; otherwise the
        // ground itself draws it, below
        let solid_ground = self.layers.ground && self.palette != Palette::Mono;
        if !solid_ground {
            curve(&mut canvas, &mut arc(360).map(|t| enu(t * TAU, 0.0)), HORIZON, P_HORIZON);
        }

        // --- stars
        let centre = sky.unfixed(proj.forward);
        let cos_cull = (proj.radius() + 0.03).min(PI).cos();
        let lit = |color: Rgb, b: f32| mix(bg, color, 0.42 + 0.58 * (b / 2.2));
        for (i, s) in STARS[..brighter_than(m_lim)].iter().enumerate() {
            if dot(s.pos, centre) < cos_cull {
                continue;
            }
            let v = self.apparent(sky.star(s));
            if self.hidden(v) {
                continue;
            }
            let Some(p) = proj.project(v) else { continue };
            let (x, y) = (p.0.floor() as i64, p.1.floor() as i64);
            let b = m_lim - s.mag; // magnitudes above the limit
            let color = star_color(s.bv);
            if b > 4.6 {
                // the few brightest get a body and, if they have one, a name
                let (cx, cy) = cell(p);
                let name = if self.layers.star_names {
                    star_name(i as u32).map_or(String::new(), |n| n.label())
                } else {
                    String::new()
                };
                glyphs.push((s.mag, cx, cy, if b > 5.6 { '●' } else { '•' }, color, name, LABEL));
            } else if b > 3.3 {
                // a fat dot: two by two
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    canvas.dot(x + dx - (x & 1), y + dy - (y & 1), color, P_STAR);
                }
            } else if b > 2.2 {
                canvas.dot(x, y, color, P_STAR);
                canvas.dot(x ^ 1, y, color, P_STAR);
            } else {
                canvas.dot(x, y, lit(color, b), if b > 1.0 { P_STAR } else { P_FAINT });
            }
        }

        // --- Messier objects
        if self.layers.messier {
            for (i, m) in MESSIER.iter().enumerate() {
                let v = self.apparent(sky.fixed(m.pos));
                if self.hidden(v) {
                    continue;
                }
                if let Some(p) = proj.project(v) {
                    let glyph = match m.class {
                        "galaxy" => '○',
                        "globular cluster" => '⊕',
                        "open cluster" => '◌',
                        "planetary nebula" => '⊙',
                        "asterism" => '∴',
                        _ => '□',
                    };
                    // names only once there is room for them
                    let named = self.view.fov < 70f64.to_radians()
                        || m.mag < 5.0
                        || self.selected == Some(Object::Messier(i as u8));
                    let (cx, cy) = cell(p);
                    let name = if named { format!("M{}", m.number) } else { String::new() };
                    glyphs.push((m.mag - 3.0, cx, cy, glyph, DSO, name, DSO));
                }
            }
        }

        // --- the Sun, the Moon, the planets
        for b in BODIES {
            let v = self.apparent(sky.body(b));
            if self.hidden(v) {
                continue;
            }
            if let Some(p) = proj.project(v) {
                let place = &sky.places[b as usize];
                let glyph = match b {
                    Body::Moon => {
                        // the bright limb faces the Sun: take a small step from the Moon towards it and see which
                        // way that goes on the screen (it depends on the latitude and on how the view is turned)
                        let sun = self.apparent(sky.body(Body::Sun));
                        let step = unit(add(v, scale(sub(sun, scale(v, dot(sun, v))), 0.02)));
                        moon_glyph(place.phase, proj.project(step).is_some_and(|q| q.0 > p.0))
                    }
                    Body::Uranus | Body::Neptune => '•',
                    _ => '●',
                };
                let (cx, cy) = cell(p);
                glyphs.push((
                    -40.0 + b as u8 as f32,
                    cx,
                    cy,
                    glyph,
                    body_color(b),
                    b.name().to_string(),
                    body_color(b),
                ));
            }
        }

        // --- traffic: satellites with a tail that says where they are going, rocks with half an hour of
        // track either side against the stars
        if let Some(now) = sky.traffic.as_deref() {
            for (i, place) in now.places.iter().enumerate().filter(|_| self.layers.satellites) {
                let v = self.apparent(place.enu);
                if place.enu == [0.0; 3] || self.hidden(v) {
                    continue;
                }
                let Some(p) = proj.project(v) else { continue };
                let (x, y) = (p.0.floor() as i64, p.1.floor() as i64);
                // a far one (a navigation satellite, the geostationary belt) is in sunlight nearly always and
                // too faint to see in it: one small dot, like one in the shadow
                let bright = place.bright();
                let seen = bright && now.dark;
                let color = if seen {
                    SAT_SEEN
                } else if place.sunlit {
                    SAT_LIT
                } else {
                    SAT_SHADE
                };
                if bright && let Some(was) = proj.project(self.apparent(place.was)) {
                    canvas.line(was, p, mix(bg, color, 0.55), P_FIGURE);
                }
                // in the shadow or far away one dot, low and in sunlight two, where it could be seen a fat one:
                // no colour needed
                canvas.dot(x, y, color, if bright { P_STAR } else { P_FAINT });
                if bright {
                    canvas.dot(x ^ 1, y, color, P_STAR);
                }
                if seen {
                    canvas.dot(x, y ^ 1, color, P_STAR);
                    canvas.dot(x ^ 1, y ^ 1, color, P_STAR);
                }
                if now.sats.named(i) {
                    let (cx, cy) = cell(p);
                    glyphs.push((-30.0, cx, cy, '◆', color, now.sats.label(i).to_string(), SAT_SEEN));
                }
            }
            for (rock, place) in now.rocks.iter().zip(&now.rock_places).filter(|_| self.layers.rocks) {
                let Some(place) = place else { continue };
                let color = if rock.craft { CRAFT } else { ROCK };
                curve(&mut canvas, &mut place.trail.iter().map(|v| self.apparent(*v)), mix(bg, color, 0.8), P_HORIZON);
                let v = self.apparent(place.enu);
                if !self.hidden(v)
                    && let Some(p) = proj.project(v)
                {
                    let (cx, cy) = cell(p);
                    glyphs.push((-35.0, cx, cy, if rock.craft { '◈' } else { '◇' }, color, rock.name.clone(), color));
                }
            }
        }

        // --- the selection: a ring around it
        let selected = self.selected.map(|o| self.apparent(o.enu(sky)));
        if let Some(p) = selected.and_then(|v| proj.project(v)) {
            for k in 0..40 {
                let (s, c) = (k as f64 / 40.0 * TAU).sin_cos();
                canvas.dot((p.0 + 6.5 * c).floor() as i64, (p.1 + 6.5 * s).floor() as i64, ACCENT, P_MARK);
            }
        }

        // --- compose: background and ground first, then dots, then glyphs and text
        let ground = mix(GROUND, bg, 0.25);
        let (fg_of, bg_of) = (|c: Rgb| self.palette.color(c), |c: Rgb| self.palette.color(c));
        let mut taken = vec![false; cols * rows];
        // the sine of the altitude at every corner of every cell: where the ground is
        let corner = |col: usize, row: usize| proj.unproject(2.0 * col as f64, 4.0 * row as f64)[2];
        let mut above: Vec<f64> = (0..=cols).map(|col| corner(col, 0)).collect();
        for row in 0..rows {
            let below: Vec<f64> = (0..=cols).map(|col| corner(col, row + 1)).collect();
            for col in 0..cols {
                let i = row * cols + col;
                let c = &mut buf[(area.x + col as u16, area.y + row as u16)];
                let z = [above[col], above[col + 1], below[col], below[col + 1]];
                if !solid_ground || z.iter().all(|z| *z >= 0.0) {
                    c.set_bg(bg_of(bg));
                } else if z.iter().all(|z| *z < 0.0) {
                    c.set_bg(bg_of(ground)).set_char(' ');
                    continue;
                } else {
                    // the horizon crosses this cell: an eighth-block glyph puts the edge where it belongs
                    let (top, bottom, left, right) =
                        ((z[0] + z[1]) / 2.0, (z[2] + z[3]) / 2.0, (z[0] + z[2]) / 2.0, (z[1] + z[3]) / 2.0);
                    let eighths = |from: f64, to: f64| ((from / (from - to)).clamp(0.0, 1.0) * 8.0).round() as u32;
                    // (glyph, its colour, the colour of the rest): lower blocks fill from the bottom, left blocks from the left
                    let (n, glyph_base, filled, rest) = if (top - bottom).abs() >= (left - right).abs() {
                        if top >= bottom {
                            (8 - eighths(top, bottom), 0x2580, ground, bg)
                        } else {
                            (eighths(bottom, top), 0x2580, bg, ground)
                        }
                    } else if left >= right {
                        (eighths(left, right), 0x2590, bg, ground)
                    } else {
                        (8 - eighths(right, left), 0x2590, ground, bg)
                    };
                    match n {
                        0 => c.set_bg(bg_of(rest)).set_char(' '),
                        8 => c.set_bg(bg_of(filled)).set_char(' '),
                        // U+2581..2587 are the lower eighths; U+258F..2589 the left ones, widest first
                        _ => c.set_bg(bg_of(rest)).set_fg(fg_of(filled)).set_char(
                            char::from_u32(if glyph_base == 0x2580 { 0x2580 + n } else { 0x2590 - n }).unwrap(),
                        ),
                    };
                    taken[i] = true;
                    continue;
                }
                if canvas.bits[i] != 0 {
                    c.set_char(char::from_u32(0x2800 + canvas.bits[i] as u32).unwrap()).set_fg(fg_of(canvas.color[i]));
                } else {
                    c.set_char(' ');
                }
            }
            above = below;
        }
        let inside = |x: i64, y: i64| x >= 0 && y >= 0 && x < cols as i64 && y < rows as i64;
        let put = |buf: &mut Buffer, taken: &mut [bool], x: i64, y: i64, text: &str, color: Rgb, force: bool| {
            let n = text.chars().count() as i64;
            if n == 0 || !inside(x, y) || !inside(x + n - 1, y) {
                return false;
            }
            let span = (y as usize * cols + x as usize)..(y as usize * cols + (x + n) as usize);
            if !force && taken[span.clone()].iter().any(|t| *t) {
                return false;
            }
            for (k, ch) in text.chars().enumerate() {
                buf[(area.x + x as u16 + k as u16, area.y + y as u16)].set_char(ch).set_fg(fg_of(color));
            }
            taken[span].fill(true);
            true
        };

        // cardinal points sit on the horizon; with the ground off they still say where it is
        let points = [
            ("N", 0.0),
            ("NE", 45.0),
            ("E", 90.0),
            ("SE", 135.0),
            ("S", 180.0),
            ("SW", 225.0),
            ("W", 270.0),
            ("NW", 315.0),
        ];
        for (name, az) in points {
            if (name.len() == 1 || self.view.fov < 150f64.to_radians())
                && let Some(p) = proj.project(enu(f64::to_radians(az), 0.0))
            {
                let (cx, cy) = cell(p);
                put(buf, &mut taken, cx - (name.len() as i64 - 1) / 2, cy, name, ACCENT, true);
            }
        }
        // bodies, then the rest by brightness: the important ones claim their room first. Text may cover dots
        // but not other text.
        glyphs.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, x, y, glyph, color, _, _) in glyphs.iter().rev() {
            put(buf, &mut taken, *x, *y, &glyph.to_string(), *color, true);
        }
        for (_, x, y, _, _, label, color) in &glyphs {
            let n = label.chars().count() as i64;
            let _ = put(buf, &mut taken, x + 2, *y, label, *color, false)
                || put(buf, &mut taken, x - 1 - n, *y, label, *color, false);
        }
        if self.layers.figures && self.layers.figure_names {
            for (i, figure) in FIGURES.iter().enumerate() {
                let v = self.apparent(sky.fixed(figure.anchor));
                if !self.hidden(v)
                    && let Some(p) = proj.project(v)
                {
                    let name = CONSTELLATIONS[i].1;
                    let (cx, cy) = cell(p);
                    put(buf, &mut taken, cx - name.chars().count() as i64 / 2, cy, name, FIGURE_NAME, false);
                }
            }
        }
        // the selection is always named, even where the layer that would name it is off
        if let (Some(o), Some(p)) = (self.selected, selected.and_then(|v| proj.project(v))) {
            let (cx, cy) = cell(p);
            let name = o.name(sky);
            let already = glyphs.iter().any(|g| g.1 == cx && g.2 == cy && g.5 == name);
            if !already && !matches!(o, Object::Constellation(_)) {
                let _ = put(buf, &mut taken, cx + 4, cy, &name, ACCENT, false)
                    || put(buf, &mut taken, cx + 4, cy - 1, &name, ACCENT, true);
            }
        }
    }

    /// What is under a cell: a body within two and a half cells, else a Messier object (if shown) within
    /// two, else the brightest star within one and a half.
    pub fn pick(&self, area: Rect, col: u16, row: u16) -> Option<Object> {
        let proj = Projection::new(&self.view, area.width, area.height);
        let at = (2.0 * (col - area.x) as f64 + 1.0, 4.0 * (row - area.y) as f64 + 2.0);
        // what the ground hides cannot be clicked on either
        let near = |v: V3, cells: f64| {
            let v = self.apparent(v);
            !self.hidden(v) && proj.project(v).is_some_and(|p| ((p.0 - at.0) / 2.0).hypot((p.1 - at.1) / 4.0) <= cells)
        };
        if let Some(b) = BODIES.into_iter().find(|b| near(self.sky.body(*b), 2.5)) {
            return Some(Object::Body(b));
        }
        if let Some(now) = self.sky.traffic.as_deref() {
            let rocks = now.rock_places.iter().enumerate().filter(|_| self.layers.rocks);
            if let Some((i, _)) = rocks.filter_map(|(i, p)| Some((i, p.as_ref()?))).find(|(_, p)| near(p.enu, 2.0)) {
                return Some(Object::Rock(i as u16));
            }
            // of several satellites under the pointer, one that can be seen before one that cannot
            let sats = now.places.iter().enumerate();
            let sats = sats.filter(|(_, p)| self.layers.satellites && p.enu != [0.0; 3] && near(p.enu, 1.5));
            if let Some((i, _)) = sats.max_by_key(|(_, p)| p.sunlit) {
                return Some(Object::Sat(now.sats.sats[i].id));
            }
        }
        if self.layers.messier
            && let Some(i) = MESSIER.iter().position(|m| near(self.sky.fixed(m.pos), 2.0))
        {
            return Some(Object::Messier(i as u8));
        }
        let here = self.sky.unfixed(proj.unproject(at.0, at.1));
        let cos_near = (8.0 * proj.dot_size() + 0.02).cos();
        let n = brighter_than(limiting_mag(&self.view, area.width, self.layers.deeper));
        // brightest first, so the first hit is the brightest
        STARS[..n]
            .iter()
            .position(|s| dot(s.pos, here) > cos_near && near(self.sky.star(s), 1.5))
            .map(|i| Object::Star(i as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_stand_off_the_sky_from_night_to_day() {
        // contrast as WCAG counts it: 1 is the sky's own colour. Every line is between 2 and 4 against the sky
        // under it at every degree of twilight (subtle, never lost), and in 256 colours never the sky's colour
        let lum = |c: Rgb| {
            let f = |v: u8| if v < 11 { v as f32 / 3294.6 } else { ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
        };
        assert_eq!((daylight(-0.5), daylight(0.5)), (0.0, 1.0));
        for degree in -18..=0 {
            let day = daylight((degree as f64).to_radians());
            let bg = mix(BG_NIGHT, BG_DAY, day);
            for line in [FIGURE, GRID_ALTAZ, GRID_EQUATORIAL, ECLIPTIC] {
                let c = mix(line[0], line[1], day);
                let contrast = (lum(c) + 0.05) / (lum(bg) + 0.05);
                assert!((2.0..4.0).contains(&contrast), "{line:?} with the Sun at {degree}: {contrast:.2}");
                assert_ne!(Palette::Indexed.color(c), Palette::Indexed.color(bg), "{line:?} with the Sun at {degree}");
            }
        }
        // the figures and the two grids cross each other: three colours in 256 as well, by night and by day
        for i in 0..2 {
            let [f, a, e] = [FIGURE, GRID_ALTAZ, GRID_EQUATORIAL].map(|c| Palette::Indexed.color(c[i]));
            assert!(f != a && a != e && e != f, "{f:?} {a:?} {e:?}");
        }
    }

    #[test]
    fn projection_round_trips_and_keeps_the_zenith_up() {
        let view = View { az: 2.0, alt: 0.5, fov: 2.0 };
        let p = Projection::new(&view, 200, 60);
        let c = p.project(enu(2.0, 0.5)).unwrap();
        assert!((c.0 - 200.0).abs() < 1e-9 && (c.1 - 120.0).abs() < 1e-9);
        // higher altitude is up the screen (smaller y); greater azimuth is to the right
        assert!(p.project(enu(2.0, 0.6)).unwrap().1 < c.1);
        assert!(p.project(enu(2.1, 0.5)).unwrap().0 > c.0);
        for (x, y) in [(0.0, 0.0), (399.0, 239.0), (17.5, 201.25), (200.0, 120.0)] {
            let back = p.project(p.unproject(x, y)).unwrap();
            assert!((back.0 - x).abs() < 1e-9 && (back.1 - y).abs() < 1e-9);
        }
        // the field of view spans the width
        let (l, r) = (p.unproject(0.0, 120.0), p.unproject(400.0, 120.0));
        assert!((sep(l, r) - 2.0).abs() < 1e-9);
        assert!(p.project(scale(enu(2.0, 0.5), -1.0)).is_none());
    }

    #[test]
    fn the_indexed_palette_stays_close() {
        let to_rgb = |c: Color| match c {
            Color::Indexed(i) if i >= 232 => [8 + 10 * (i - 232); 3],
            Color::Indexed(i) => {
                let v = |l: u8| if l == 0 { 0 } else { 55 + 40 * l };
                [v((i - 16) / 36), v((i - 16) / 6 % 6), v((i - 16) % 6)]
            }
            _ => unreachable!(),
        };
        // never much further (in squared RGB distance) than the nearest of the 240 colours on offer
        let d2 = |a: Rgb, b: Rgb| (0..3).map(|i| (a[i] as i32 - b[i] as i32).pow(2)).sum::<i32>();
        for c in
            [BG_NIGHT, BG_DAY, FIGURE[0], ACCENT, TEXT, [255, 255, 255], [0, 0, 0], [128, 128, 128], [255, 130, 70]]
        {
            let got = d2(to_rgb(Palette::Indexed.color(c)), c);
            let best = (16..=255u8).map(|i| d2(to_rgb(Color::Indexed(i)), c)).min().unwrap();
            assert!(got <= best + 200, "{c:?}: {got} against the best possible {best}");
        }
        assert_eq!(Palette::Mono.color(ACCENT), Color::Reset);
    }

    #[test]
    fn a_far_satellite_is_one_small_dot_in_any_light() {
        use crate::sats::{FAR_KM, SatPlace};
        use crate::traffic::{Now, SatSet};
        use std::sync::Arc;
        let table = include_str!("../tests/fixtures/traffic/gp.csv").to_string();
        let set = Arc::new(SatSet::new(&[(table, std::time::SystemTime::UNIX_EPOCH)]));
        // two in sunlight, half a radian up either side of south: one in a low orbit, one just past them all
        let at =
            |az: f64, range: f32| SatPlace { enu: enu(az, 0.5), was: enu(az, 0.5), range, height: 0.0, sunlit: true };
        let n = set.sats.len();
        let mut places = vec![SatPlace::default(); n];
        places.splice(n - 2.., [at(PI - 0.2, 800.0), at(PI + 0.2, FAR_KM + 1.0)]);
        assert!(!set.named(n - 2) && !set.named(n - 1)); // a named one would be a glyph and its name
        let mut sky = Sky::new(jd_from_ymd(2026, 12, 2.0), Site::from_deg(51.4769, 0.0, 46.0));
        // the dots each of the two adds to the picture, fewest first
        let mut added = |dark: bool| {
            let mut count = |satellites: bool| {
                let now = Now { sats: set.clone(), places: places.clone(), dark, ..Now::default() };
                sky.traffic = Some(Arc::new(now));
                let layers = Layers { satellites, figures: false, deeper: -10.0, ..Layers::default() };
                let view = View { az: PI, alt: 0.5, fov: 2.0 };
                let mut buf = Buffer::empty(Rect::new(0, 0, 120, 40));
                Scene { sky: &sky, view, layers, selected: None, palette: Palette::TrueColor }.draw(buf.area, &mut buf);
                let bits = |c: &ratatui::buffer::Cell| match c.symbol().chars().next().unwrap() {
                    ch @ '\u{2800}'..='\u{28ff}' => (ch as u32 - 0x2800).count_ones(),
                    _ => 0,
                };
                buf.content.iter().map(bits).collect::<Vec<u32>>()
            };
            let (with, without) = (count(true), count(false));
            let mut more: Vec<u32> = with.iter().zip(&without).filter(|(a, b)| a != b).map(|(a, b)| a - b).collect();
            more.sort();
            more
        };
        // under a dark sky the low one is fat and the far one a single dot; by day two dots and one
        assert_eq!(added(true), [1, 4]);
        assert_eq!(added(false), [1, 2]);
    }

    #[test]
    fn the_ground_has_a_smooth_edge_and_hides_what_is_below() {
        let sky = Sky::new(jd_from_ymd(2026, 12, 1.0) + 22.0 / 24.0, Site::from_deg(51.4769, 0.0, 46.0));
        let view = View { az: PI, alt: 0.3, fov: 2.0 };
        let draw = |layers: Layers, palette: Palette| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 120, 40));
            Scene { sky: &sky, view, layers, selected: None, palette }.draw(buf.area, &mut buf);
            buf
        };
        let dots = |buf: &Buffer, y: u16| {
            (0..120)
                .filter(|x| ('\u{2801}'..='\u{28ff}').contains(&buf[(*x, y)].symbol().chars().next().unwrap()))
                .count()
        };
        // in colour: eighth blocks along the horizon, bare ground under it
        let buf = draw(Layers::default(), Palette::TrueColor);
        let blocks = buf.content.iter().filter(|c| ('▁'..='▇').contains(&c.symbol().chars().next().unwrap())).count();
        assert!(blocks > 60, "{blocks}");
        assert_eq!(dots(&buf, 39), 0);
        assert_ne!(buf[(60, 39)].bg, buf[(60, 0)].bg);
        // without colour there is nothing to fill with: a dotted line instead, and still nothing below it
        let mono = draw(Layers::default(), Palette::Mono);
        assert!(mono.content.iter().all(|c| !('▁'..='▇').contains(&c.symbol().chars().next().unwrap())));
        assert_eq!(dots(&mono, 39), 0);
        // the ground switched off: the stars below the horizon are there
        let through = draw(Layers { ground: false, ..Layers::default() }, Palette::TrueColor);
        assert!(dots(&through, 39) > 5);
        assert_eq!(through[(60, 39)].bg, through[(60, 0)].bg);
    }

    #[test]
    fn the_moon_is_lit_on_the_side_of_the_sun() {
        // (latitude, when, expected glyph): the Moon centred, the view upright
        let cases = [
            // Greenwich, a waxing Moon in the evening south-west: lit on the right, the classic
            (51.4769, "2026-03-25T19:30", '◑'),
            // 10 N, the same evening: the Moon passes north of the zenith, the Sun is to its left
            (10.0, "2026-03-25T18:40", '◐'),
            // 10 S in September: the mirror image
            (-10.0, "2026-09-18T18:30", '◑'),
            // Paranal, a waxing Moon in the north-west: lit on the left, as the southern hemisphere knows it
            (-24.6272, "2026-03-25T23:30", '◐'),
        ];
        for (lat, when, want) in cases {
            let sky =
                Sky::new(parse_time(when).unwrap(), Site::from_deg(lat, if lat < -20.0 { -70.4042 } else { 0.0 }, 0.0));
            let (az, alt) = az_alt(sky.body(Body::Moon));
            assert!(alt > 0.2, "{lat} {when}: the Moon is only {:.0} degrees up", alt.to_degrees());
            let phase = sky.places[Body::Moon as usize].phase;
            assert!((0.35..0.65).contains(&phase), "{lat} {when}: {phase:.2} lit is not a half Moon");
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
            let view = View { az, alt, fov: 1.0 };
            Scene { sky: &sky, view, layers: Layers::default(), selected: None, palette: Palette::Mono }
                .draw(buf.area, &mut buf);
            let text = crate::export::text(&buf);
            assert!(text.contains(&format!("{want} Moon")), "{lat} {when}: wanted {want}\n{text}");
        }
    }

    #[test]
    fn limiting_magnitude_deepens_with_zoom() {
        let wide = View { az: 0.0, alt: 0.0, fov: 120f64.to_radians() };
        assert!((limiting_mag(&wide, 200, 0.0) - 6.0).abs() < 1e-4);
        assert!((limiting_mag(&View { fov: 60f64.to_radians(), ..wide }, 200, 0.0) - 7.0).abs() < 1e-3);
        assert!((limiting_mag(&wide, 100, 0.0) - 5.0).abs() < 1e-3);
        assert!((limiting_mag(&wide, 200, 1.5) - 7.5).abs() < 1e-4);
    }

    #[test]
    fn moon_glyphs() {
        assert_eq!(moon_glyph(0.01, true), '○');
        assert_eq!(moon_glyph(0.2, true), '☽');
        assert_eq!(moon_glyph(0.2, false), '☾');
        assert_eq!(moon_glyph(0.5, true), '◑');
        assert_eq!(moon_glyph(0.9, false), '●');
    }
}
