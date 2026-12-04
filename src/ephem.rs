//! The Sun, the Moon and the planets, and the sky of one instant at one site.
//!
//! Planets: VSOP87A (Bretagnon & Francou 1988), cut by `tools/build_data.py` to 4,351 terms; light-time and
//! annual aberration applied, light deflection not. The Moon: the truncated ELP-2000/82 of `moon.rs`.
//! Everything is topocentric: the observer stands on the WGS84 ellipsoid, not at the Earth's centre.

use crate::astro::*;
use crate::catalog::Star;
use crate::moon;
use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Body {
    Sun,
    Moon,
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
}

pub const BODIES: [Body; 9] = [
    Body::Sun,
    Body::Moon,
    Body::Mercury,
    Body::Venus,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
];

impl Body {
    pub fn name(self) -> &'static str {
        ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune"][self as usize]
    }
    /// Index into the VSOP87 asset (which also holds the Earth, at 2).
    fn vsop(self) -> usize {
        [usize::MAX, usize::MAX, 0, 1, 3, 4, 5, 6, 7][self as usize]
    }
    /// Equatorial radius in km (IAU 2015).
    fn radius_km(self) -> f64 {
        [695_700.0, 1_737.4, 2_440.5, 6_051.8, 3_396.2, 71_492.0, 60_268.0, 25_559.0, 24_764.0][self as usize]
    }
}

struct Series {
    coord: usize,
    power: i32,
    terms: Vec<[f64; 3]>,
}

static VSOP: LazyLock<[Vec<Series>; 8]> = LazyLock::new(|| {
    let raw = include_bytes!("../assets/vsop87a.bin");
    let u32_at = |i: usize| u32::from_le_bytes(raw[i..i + 4].try_into().unwrap()) as usize;
    let f64_at = |i: usize| f64::from_le_bytes(raw[i..i + 8].try_into().unwrap());
    let mut out: [Vec<Series>; 8] = Default::default();
    let mut at = 4;
    for _ in 0..u32_at(0) {
        let (body, coord, power, n) = (raw[at] as usize, raw[at + 1] as usize, raw[at + 2] as i32, u32_at(at + 4));
        at += 8;
        let terms = (0..n).map(|k| [f64_at(at + 24 * k), f64_at(at + 24 * k + 8), f64_at(at + 24 * k + 16)]).collect();
        at += 24 * n;
        out[body].push(Series { coord, power, terms });
    }
    out
});

/// Heliocentric position in the mean equator and equinox of J2000, in au. `body`: 0 Mercury .. 7 Neptune,
/// with the Earth at 2.
fn heliocentric(body: usize, jd_tt: f64) -> V3 {
    let t = (jd_tt - J2000) / 365_250.0;
    let mut p = [0.0; 3];
    for s in &VSOP[body] {
        let sum: f64 = s.terms.iter().map(|[a, b, c]| a * (b + c * t).cos()).sum();
        p[s.coord] += sum * t.powi(s.power);
    }
    let (se, ce) = EPS_J2000.sin_cos();
    [p[0], p[1] * ce - p[2] * se, p[1] * se + p[2] * ce]
}

/// Where a body is for an observer, and what it looks like.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    /// Topocentric apparent direction in the true equator and equinox of date, no refraction.
    pub tod: V3,
    /// Topocentric astrometric direction in the J2000 frame: where to look for it among catalogue stars.
    pub j2000: V3,
    /// Topocentric distance in au.
    pub dist: f64,
    pub mag: f64,
    /// Illuminated fraction of the disc, 0 to 1.
    pub phase: f64,
    /// Angle from the Sun; positive east of it (an evening object, a waxing Moon).
    pub elong: f64,
    /// Angular diameter.
    pub diam: f64,
}

/// The Earth's heliocentric state and what follows from it; shared by every body of one instant.
#[derive(Clone, Copy, Debug)]
pub struct Earth {
    pub pos: V3,
    /// Velocity over the speed of light: the aberration vector, J2000 equator.
    pub beta: V3,
}

impl Earth {
    pub fn new(jd_tt: f64) -> Self {
        // ponytail: a central difference over one day instead of the differentiated series; its error is
        // 1e-5 of 20 arcsec
        let vel = sub(heliocentric(2, jd_tt + 0.5), heliocentric(2, jd_tt - 0.5));
        Earth { pos: heliocentric(2, jd_tt), beta: scale(vel, 1.0 / C_AU_DAY) }
    }
}

/// Saturn's north pole, J2000 (IAU 2015: RA 40.589, Dec 83.537 degrees); the rings lie in its equator.
const SATURN_POLE: V3 = [0.085_476_9, 0.073_235_3, 0.993_645_2];

pub fn place(body: Body, e: &Epoch, earth: &Earth, site: &Site) -> Place {
    let obs = e.observer(site);
    let sun_geo = scale(earth.pos, -1.0);
    // geocentric vector, light-time corrected, J2000; heliocentric distance; whether aberration applies
    let (geo, r, aberrate) = match body {
        Body::Sun => (sun_geo, 0.0, true),
        Body::Moon => {
            // the series gives the apparent place of date, light-time included; take it back to J2000
            let (lon, lat, km) = moon::position(e.t);
            let ecl = scale(from_sph(lon + e.dpsi, lat), km / AU_KM);
            let (se, ce) = e.eps.sin_cos();
            let tod = [ecl[0], ecl[1] * ce - ecl[2] * se, ecl[1] * se + ecl[2] * ce];
            (mul(&transpose(&e.np), tod), 1.0, false)
        }
        _ => {
            let mut tau = 0.0;
            let mut helio = [0.0; 3];
            for _ in 0..3 {
                helio = heliocentric(body.vsop(), e.jd_tt - tau);
                tau = norm(sub(helio, earth.pos)) / C_AU_DAY;
            }
            (sub(helio, earth.pos), norm(helio), true)
        }
    };
    let d = norm(geo);
    let apparent = if aberrate { scale(unit(add(unit(geo), earth.beta)), d) } else { geo };
    let topo_tod = sub(mul(&e.np, apparent), obs);
    // the Moon shares the Earth's motion, so its "astrometric" place among the (unaberrated) catalogue
    // stars is its apparent place with the stars' aberration taken back out
    let astro = if aberrate { geo } else { scale(unit(sub(unit(geo), earth.beta)), d) };
    let topo_j2000 = sub(astro, mul(&transpose(&e.np), obs));
    let dist = norm(topo_tod);

    // phase angle (Sun - body - Earth) and elongation, geocentric
    let rs = norm(sun_geo);
    let psi = sep(sun_geo, geo);
    let phase_angle = match body {
        Body::Sun => 0.0,
        Body::Moon => (rs * psi.sin()).atan2(d - rs * psi.cos()),
        _ => ((r * r + d * d - rs * rs) / (2.0 * r * d)).clamp(-1.0, 1.0).acos(),
    };
    let i = phase_angle.to_degrees();
    let log = 5.0 * (r * d).log10();
    let mag = match body {
        Body::Sun => -26.74 + 5.0 * d.log10(),
        Body::Moon => -12.73 + 0.026 * i + 4e-9 * i.powi(4),
        Body::Mercury => -0.42 + log + 0.0380 * i - 0.000_273 * i * i + 0.000_002 * i * i * i,
        Body::Venus => -4.40 + log + 0.0009 * i + 0.000_239 * i * i - 0.000_000_65 * i * i * i,
        Body::Mars => -1.52 + log + 0.016 * i,
        Body::Jupiter => -9.40 + log + 0.005 * i,
        Body::Saturn => {
            let sin_b = dot(SATURN_POLE, unit(geo)).abs(); // tilt of the rings towards us
            -8.88 + log + 0.044 * i - 2.60 * sin_b + 1.25 * sin_b * sin_b
        }
        Body::Uranus => -7.19 + log,
        Body::Neptune => -6.87 + log,
    };
    // east of the Sun = further along the ecliptic, whose pole in the J2000 equator is (0, -sin eps, cos eps)
    let pole = [0.0, -EPS_J2000.sin(), EPS_J2000.cos()];
    let east = dot(cross(sun_geo, geo), pole) >= 0.0;
    Place {
        tod: unit(topo_tod),
        j2000: unit(topo_j2000),
        dist,
        mag,
        phase: if body == Body::Sun { 1.0 } else { (1.0 + phase_angle.cos()) / 2.0 },
        elong: if east { psi } else { -psi },
        diam: 2.0 * (body.radius_km() / AU_KM / dist).asin(),
    }
}

/// The sky of one instant at one site: the frames, and the nine bodies.
#[derive(Clone, Debug)]
pub struct Sky {
    pub epoch: Epoch,
    pub site: Site,
    /// True equator and equinox of date to east-north-up.
    pub hor: M3,
    /// Mean equator and equinox of J2000 to east-north-up.
    pub to_enu: M3,
    pub earth: Earth,
    pub places: [Place; 9],
    /// Satellites and passing rocks at this instant, if any are loaded (`traffic::Traffic::now`).
    pub traffic: Option<std::sync::Arc<crate::traffic::Now>>,
}

impl Sky {
    pub fn new(jd_ut: f64, site: Site) -> Self {
        Self::at(Epoch::new(jd_ut), site)
    }
    pub fn at(epoch: Epoch, site: Site) -> Self {
        let earth = Earth::new(epoch.jd_tt);
        let hor = epoch.horizon(&site);
        let to_enu = matmul(&hor, &epoch.np);
        let places = BODIES.map(|b| place(b, &epoch, &earth, &site));
        Sky { epoch, site, hor, to_enu, earth, places, traffic: None }
    }
    /// East-north-up direction, no refraction, of a fixed J2000 direction (a star, with its proper motion
    /// already applied): annual aberration, precession, nutation, the Earth's rotation.
    pub fn fixed(&self, p: V3) -> V3 {
        mul(&self.to_enu, unit(add(p, self.earth.beta)))
    }
    /// Julian years from J2000.0: what a star's proper motion is multiplied by.
    pub fn years(&self) -> f64 {
        (self.epoch.jd_tt - J2000) / 365.25
    }
    /// East-north-up direction, no refraction, of a catalogue star: `fixed`, after its proper motion. The
    /// screen, the info line and the ERFA test all come through here.
    pub fn star(&self, s: &Star) -> V3 {
        self.fixed(s.at(self.years()))
    }
    /// East-north-up direction, no refraction, of a body.
    pub fn body(&self, b: Body) -> V3 {
        mul(&self.hor, self.places[b as usize].tod)
    }
    /// The J2000 direction that appears at an east-north-up direction (the inverse of `fixed`).
    pub fn unfixed(&self, enu: V3) -> V3 {
        unit(sub(mul(&transpose(&self.to_enu), enu), self.earth.beta))
    }
}

/// What rises and sets: a body, or a fixed J2000 direction.
#[derive(Clone, Copy, Debug)]
pub enum Target {
    Body(Body),
    Fixed(V3),
}

/// The pass nearest to an instant: upper transit, and the rising before and the setting after it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pass {
    pub rise: Option<f64>,
    pub transit: f64,
    pub transit_alt: f64,
    pub set: Option<f64>,
    /// With no rising or setting: true if it never sets, false if it never rises.
    pub always_up: bool,
}

/// (airless altitude, hour angle in -pi..pi, altitude at which the upper limb touches the refracted horizon)
fn alt_ha(target: Target, jd_ut: f64, site: &Site) -> (f64, f64, f64) {
    let e = Epoch::new(jd_ut);
    let earth = Earth::new(e.jd_tt);
    let (tod, semi) = match target {
        Target::Body(b) => {
            let p = place(b, &e, &earth, site);
            (p.tod, if matches!(b, Body::Sun | Body::Moon) { p.diam / 2.0 } else { 0.0 })
        }
        Target::Fixed(p) => (mul(&e.np, unit(add(p, earth.beta))), 0.0),
    };
    let ha = (e.last(site) - tod[1].atan2(tod[0]) + PI).rem_euclid(TAU) - PI;
    let alt = az_alt(mul(&e.horizon(site), tod)).1;
    (alt, ha, -(34.0 / 60.0f64).to_radians() - semi)
}

/// Rise, transit and set around `jd_ut`, to a few seconds of time (the horizon is the sea-level one with the
/// standard 34 arcmin of refraction; hills, and the dip from a mountain top, are yours to add).
pub fn pass(target: Target, jd_ut: f64, site: &Site) -> Pass {
    const SIDEREAL: f64 = TAU * 1.002_737_909_35; // radians of hour angle per day, for a fixed star
    let mut transit = jd_ut;
    for _ in 0..6 {
        transit -= alt_ha(target, transit, site).1 / SIDEREAL; // the Moon lags 3.6% per step: still converges
    }
    let (transit_alt, _, h0) = alt_ha(target, transit, site);
    let above = |jd: f64| {
        let (alt, _, h0) = alt_ha(target, jd, site);
        alt - h0
    };
    // between a lower and an upper culmination the altitude is monotonic: bisect
    let cross = |mut lo: f64, mut hi: f64| {
        let up_lo = above(lo) > 0.0;
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if (above(mid) > 0.0) == up_lo { lo = mid } else { hi = mid }
        }
        (lo + hi) / 2.0
    };
    if transit_alt < h0 {
        return Pass { transit, transit_alt, ..Default::default() };
    }
    let (before, after) = (above(transit - 0.5) > 0.0, above(transit + 0.5) > 0.0);
    Pass {
        rise: (!before).then(|| cross(transit - 0.5, transit)),
        set: (!after).then(|| cross(transit, transit + 0.5)),
        transit,
        transit_alt,
        always_up: before && after,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vsop_asset_reads() {
        assert_eq!(VSOP.iter().map(|b| b.iter().map(|s| s.terms.len()).sum::<usize>()).sum::<usize>(), 4351);
        // the Earth at J2000: 0.9833 au from the Sun, three days before perihelion, the Sun in Sagittarius
        let e = heliocentric(2, J2000);
        assert!((norm(e) - 0.983_327).abs() < 1e-5, "{}", norm(e));
        let (ra, dec) = to_sph(scale(e, -1.0));
        assert!((ra.to_degrees() - 281.29).abs() < 0.05 && (dec.to_degrees() + 23.03).abs() < 0.05);
    }

    #[test]
    fn a_fixed_direction_round_trips() {
        let sky = Sky::new(2_461_375.3, Site::from_deg(31.9583, -111.5967, 2096.0));
        let p = from_sph(1.234, -0.3);
        assert!(sep(sky.unfixed(sky.fixed(p)), p) < 1e-8);
    }

    #[test]
    fn polaris_never_sets_and_canopus_never_rises_at_greenwich() {
        let site = Site::from_deg(51.4769, 0.0, 46.0);
        let polaris = pass(Target::Fixed(from_sph(37.95f64.to_radians(), 89.26f64.to_radians())), 2_461_375.3, &site);
        assert!(polaris.rise.is_none() && polaris.set.is_none() && polaris.always_up);
        let canopus = pass(Target::Fixed(from_sph(95.99f64.to_radians(), -52.70f64.to_radians())), 2_461_375.3, &site);
        assert!(canopus.rise.is_none() && canopus.set.is_none() && !canopus.always_up);
    }
}
