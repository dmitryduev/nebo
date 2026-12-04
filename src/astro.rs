//! Time scales, Earth orientation and frame changes. Angles are radians unless a name says otherwise.
//!
//! The models are the lean classical ones (IAU 1976 precession, the 13 largest IAU 1980 nutation terms, the
//! IAU 1982 sidereal time), not the IAU 2006/2000A set: `tests/oracle.rs` measures what that costs against
//! ERFA and JPL Horizons, and docs/accuracy.md quotes the result.

use std::f64::consts::{PI, TAU};

pub type V3 = [f64; 3];
pub type M3 = [[f64; 3]; 3];

pub const J2000: f64 = 2_451_545.0;
pub const AU_KM: f64 = 149_597_870.7;
/// The speed of light in au per day.
pub const C_AU_DAY: f64 = 299_792.458 * 86_400.0 / AU_KM;
pub const ARCSEC: f64 = PI / 648_000.0;
/// Mean obliquity of the ecliptic at J2000 (IAU 1976), which turns VSOP87's ecliptic frame into the equator's.
pub const EPS_J2000: f64 = 84_381.448 * ARCSEC;

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V3) -> V3 {
    scale(a, 1.0 / norm(a))
}
pub fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}
pub fn transpose(m: &M3) -> M3 {
    [[m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]], [m[0][2], m[1][2], m[2][2]]]
}
pub fn matmul(a: &M3, b: &M3) -> M3 {
    let bt = transpose(b);
    [
        [dot(a[0], bt[0]), dot(a[0], bt[1]), dot(a[0], bt[2])],
        [dot(a[1], bt[0]), dot(a[1], bt[1]), dot(a[1], bt[2])],
        [dot(a[2], bt[0]), dot(a[2], bt[1]), dot(a[2], bt[2])],
    ]
}
/// Frame rotations (the SOFA convention: the axes turn by `a`, the vector's components change accordingly).
pub fn rx(a: f64) -> M3 {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]]
}
pub fn ry(a: f64) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]]
}
pub fn rz(a: f64) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]]
}
/// Unit vector from a longitude-like and a latitude-like angle.
pub fn from_sph(lon: f64, lat: f64) -> V3 {
    let (sl, cl) = lon.sin_cos();
    let (sb, cb) = lat.sin_cos();
    [cb * cl, cb * sl, sb]
}
/// (longitude in 0..2pi, latitude) of a vector.
pub fn to_sph(v: V3) -> (f64, f64) {
    (v[1].atan2(v[0]).rem_euclid(TAU), v[2].atan2(v[0].hypot(v[1])))
}
/// Angle between two vectors, good at both small and large separations.
pub fn sep(a: V3, b: V3) -> f64 {
    norm(cross(a, b)).atan2(dot(a, b))
}

// ---------------------------------------------------------------------------------------------- time

/// Julian date of a proleptic Gregorian calendar date; `day` may carry a fraction.
pub fn jd_from_ymd(y: i32, m: u32, day: f64) -> f64 {
    let (y, m) = if m <= 2 { (y - 1, m + 12) } else { (y, m) };
    let a = (y as f64 / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (y as f64 + 4716.0)).floor() + (30.6001 * (m as f64 + 1.0)).floor() + day + b - 1524.5
}

/// Gregorian (year, month, day, hour, minute, second) of a Julian date, rounded to the nearest second.
pub fn ymdhms(jd: f64) -> (i32, u32, u32, u32, u32, u32) {
    let secs = ((jd + 0.5) * 86_400.0).round(); // seconds since JD -0.5, i.e. since a midnight
    let days = (secs / 86_400.0).floor();
    let sod = (secs - days * 86_400.0) as u32;
    let z = days;
    let alpha = ((z - 1_867_216.25) / 36_524.25).floor();
    let a = z + 1.0 + alpha - (alpha / 4.0).floor();
    let b = a + 1524.0;
    let c = ((b - 122.1) / 365.25).floor();
    let d = (365.25 * c).floor();
    let e = ((b - d) / 30.6001).floor();
    let day = (b - d - (30.6001 * e).floor()) as u32;
    let month = if e < 14.0 { e - 1.0 } else { e - 13.0 } as u32;
    let year = if month > 2 { c - 4716.0 } else { c - 4715.0 } as i32;
    (year, month, day, sod / 3600, sod / 60 % 60, sod % 60)
}

pub fn jd_from_unix(secs: f64) -> f64 {
    2_440_587.5 + secs / 86_400.0
}

pub fn jd_now() -> f64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    jd_from_unix(d.as_secs_f64())
}

/// `YYYY-MM-DD HH:MM:SS` in UTC.
pub fn fmt_utc(jd: f64) -> String {
    let (y, mo, d, h, mi, s) = ymdhms(jd);
    let sign = if y < 0 { "-" } else { "" };
    format!("{sign}{:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}", y.abs())
}

/// `HH:MM` of a Julian date, rounded as `fmt_utc` rounds (whatever the year, and however many digits it has).
pub fn fmt_hm(jd: f64) -> String {
    let (_, _, _, h, mi, _) = ymdhms(jd);
    format!("{h:02}:{mi:02}")
}

/// Parses `2026-12-01`, `2026-12-01T22:30`, `2026-12-01 22:30:15Z`, `2026-12-01T22:30+01:00` (or `+0100`,
/// or `+01`), or `now`. A time without an offset is UTC. The calendar is the Gregorian one throughout, also
/// before 1582, with a year 0; a leading '-' makes the year negative.
pub fn parse_time(s: &str) -> Result<f64, String> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("now") {
        return Ok(jd_now());
    }
    let bad = || format!("cannot read the time '{s}': want YYYY-MM-DD[THH:MM[:SS]][Z|+HH:MM] (UTC by default)");
    // digits only: no signs, no "nan", no "1e3"
    let whole = |v: &str, max_len: usize| {
        (!v.is_empty() && v.len() <= max_len && v.bytes().all(|b| b.is_ascii_digit()))
            .then(|| v.parse::<u32>().ok())
            .flatten()
    };
    let (date, rest) = match s.find(['T', 't', ' ']) {
        Some(i) => (&s[..i], s[i + 1..].trim()),
        None => (s, ""),
    };
    let (negative, date) = match date.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, date),
    };
    let mut parts = date.splitn(3, '-');
    let mut field = |max_len: usize| parts.next().and_then(|v| whole(v, max_len)).ok_or_else(bad);
    let y = field(6)? as i32 * if negative { -1 } else { 1 };
    let (mo, d) = (field(2)?, field(2)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=12).contains(&mo) || d < 1 || d > days[mo as usize - 1] {
        return Err(bad());
    }
    let rest = rest.trim_end_matches(['Z', 'z']).trim();
    let (clock, offset_h) = match rest.rfind(['+', '-']) {
        Some(i) => {
            let sign = if rest.as_bytes()[i] == b'-' { -1.0 } else { 1.0 };
            let off = &rest[i + 1..];
            let (oh, om) = match off.split_once(':') {
                Some((h, m)) => (whole(h, 2), whole(m, 2)),
                None if off.len() == 4 && off.is_ascii() => (whole(&off[..2], 2), whole(&off[2..], 2)),
                None => (whole(off, 2), Some(0)),
            };
            let (oh, om) = (oh.ok_or_else(bad)?, om.ok_or_else(bad)?);
            // an offset belongs to a clock time, and no zone is more than 14 hours from Greenwich
            if oh > 14 || om > 59 || rest[..i].trim().is_empty() {
                return Err(bad());
            }
            (rest[..i].trim(), sign * (oh as f64 + om as f64 / 60.0))
        }
        None => (rest, 0.0),
    };
    let mut hms = [0.0f64; 3];
    if !clock.is_empty() {
        for (i, p) in clock.split(':').enumerate() {
            let p = p.trim();
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                return Err(bad());
            }
            *hms.get_mut(i).ok_or_else(bad)? = p.parse().map_err(|_| bad())?;
        }
    }
    if hms[0] >= 24.0 || hms[1] >= 60.0 || hms[2] >= 61.0 {
        return Err(bad());
    }
    let hours = hms[0] + hms[1] / 60.0 + hms[2] / 3600.0 - offset_h;
    Ok(jd_from_ymd(y, mo, d as f64) + hours / 24.0)
}

/// The dates (year, month) at which TAI-UTC stepped, starting from 10 s on 1972-01-01.
const LEAP_SECONDS: [(i32, u32); 28] = [
    (1972, 1),
    (1972, 7),
    (1973, 1),
    (1974, 1),
    (1975, 1),
    (1976, 1),
    (1977, 1),
    (1978, 1),
    (1979, 1),
    (1980, 1),
    (1981, 7),
    (1982, 7),
    (1983, 7),
    (1985, 7),
    (1988, 1),
    (1990, 1),
    (1991, 1),
    (1992, 7),
    (1993, 7),
    (1994, 7),
    (1996, 1),
    (1997, 7),
    (1999, 1),
    (2006, 1),
    (2009, 1),
    (2012, 7),
    (2015, 7),
    (2017, 1),
];

/// TT - UT in seconds. From 1972 on: 32.184 s plus the leap seconds, the last count held for the future
/// (nobody knows the Earth's rotation of 2100; JPL Horizons makes the same choice). Before 1972: the
/// polynomials of Espenak & Meeus (2006), which follow the observed values to a fraction of a second after
/// 1900 and rest on eclipse records back to -500; before that, the tidal parabola.
pub fn delta_t(jd_ut: f64) -> f64 {
    let y = 2000.0 + (jd_ut - J2000) / 365.25;
    if jd_ut >= jd_from_ymd(1972, 1, 1.0) {
        let n = LEAP_SECONDS.iter().filter(|(ly, lm)| jd_ut >= jd_from_ymd(*ly, *lm, 1.0)).count();
        return 32.184 + 9.0 + n as f64;
    }
    let poly = |t: f64, c: &[f64]| c.iter().rev().fold(0.0, |acc, k| acc * t + k);
    if y >= 1961.0 {
        poly(y - 1975.0, &[45.45, 1.067, -1.0 / 260.0, -1.0 / 718.0])
    } else if y >= 1941.0 {
        poly(y - 1950.0, &[29.07, 0.407, -1.0 / 233.0, 1.0 / 2547.0])
    } else if y >= 1920.0 {
        poly(y - 1920.0, &[21.20, 0.84493, -0.0761, 0.0020936])
    } else if y >= 1900.0 {
        poly(y - 1900.0, &[-2.79, 1.494119, -0.0598939, 0.0061966, -0.000197])
    } else if y >= 1860.0 {
        poly(y - 1860.0, &[7.62, 0.5737, -0.251754, 0.01680668, -0.0004473624, 1.0 / 233_174.0])
    } else if y >= 1800.0 {
        poly(
            y - 1800.0,
            &[13.72, -0.332447, 0.0068612, 0.0041116, -0.00037436, 0.0000121272, -0.0000001699, 0.000000000875],
        )
    } else if y >= 1700.0 {
        poly(y - 1700.0, &[8.83, 0.1603, -0.0059285, 0.00013336, -1.0 / 1_174_000.0])
    } else if y >= 1600.0 {
        poly(y - 1600.0, &[120.0, -0.9808, -0.01532, 1.0 / 7129.0])
    } else if y >= 500.0 {
        poly((y - 1000.0) / 100.0, &[1574.2, -556.01, 71.23472, 0.319781, -0.8503463, -0.005050998, 0.0083572073])
    } else if y >= -500.0 {
        poly(y / 100.0, &[10583.6, -1014.41, 33.78311, -5.952053, -0.1798452, 0.022174192, 0.0090316521])
    } else {
        let u = (y - 1820.0) / 100.0;
        -20.0 + 32.0 * u * u
    }
}

// ------------------------------------------------------------------------------- Earth orientation

/// IAU 1976 precession, mean equator and equinox of J2000 to those of date; `t` in Julian centuries TT.
pub fn precession(t: f64) -> M3 {
    let zeta = (2306.2181 * t + 0.30188 * t * t + 0.017998 * t * t * t) * ARCSEC;
    let z = (2306.2181 * t + 1.09468 * t * t + 0.018203 * t * t * t) * ARCSEC;
    let theta = (2004.3109 * t - 0.42665 * t * t - 0.041833 * t * t * t) * ARCSEC;
    matmul(&rz(-z), &matmul(&ry(theta), &rz(-zeta)))
}

/// The 13 largest terms of the IAU 1980 nutation series: multipliers of (D, M, M', F, Omega), then the
/// longitude coefficient and its rate, the obliquity coefficient and its rate, in 0.0001 arcsec (per century).
const NUTATION: [([i8; 5], f64, f64, f64, f64); 13] = [
    ([0, 0, 0, 0, 1], -171_996.0, -174.2, 92_025.0, 8.9),
    ([-2, 0, 0, 2, 2], -13_187.0, -1.6, 5_736.0, -3.1),
    ([0, 0, 0, 2, 2], -2_274.0, -0.2, 977.0, -0.5),
    ([0, 0, 0, 0, 2], 2_062.0, 0.2, -895.0, 0.5),
    ([0, 1, 0, 0, 0], 1_426.0, -3.4, 54.0, -0.1),
    ([0, 0, 1, 0, 0], 712.0, 0.1, -7.0, 0.0),
    ([-2, 1, 0, 2, 2], -517.0, 1.2, 224.0, -0.6),
    ([0, 0, 0, 2, 1], -386.0, -0.4, 200.0, 0.0),
    ([0, 0, 1, 2, 2], -301.0, 0.0, 129.0, -0.1),
    ([-2, -1, 0, 2, 2], 217.0, -0.5, -95.0, 0.3),
    ([-2, 0, 1, 0, 0], -158.0, 0.0, 0.0, 0.0),
    ([-2, 0, 0, 2, 1], 129.0, 0.1, -70.0, 0.0),
    ([0, 0, -1, 2, 2], 123.0, 0.0, -53.0, 0.0),
];

/// (nutation in longitude, nutation in obliquity, mean obliquity of date); `t` in Julian centuries TT.
pub fn nutation(t: f64) -> (f64, f64, f64) {
    let deg = PI / 180.0;
    let args = [
        297.85036 + 445_267.111_480 * t - 0.001_914_2 * t * t,
        357.52772 + 35_999.050_340 * t - 0.000_160_3 * t * t,
        134.96298 + 477_198.867_398 * t + 0.008_697_2 * t * t,
        93.27191 + 483_202.017_538 * t - 0.003_682_5 * t * t,
        125.04452 - 1_934.136_261 * t + 0.002_070_8 * t * t,
    ];
    let (mut dpsi, mut deps) = (0.0, 0.0);
    for (k, s0, s1, c0, c1) in NUTATION {
        let a: f64 = (0..5).map(|i| k[i] as f64 * args[i]).sum::<f64>() * deg;
        dpsi += (s0 + s1 * t) * a.sin();
        deps += (c0 + c1 * t) * a.cos();
    }
    let eps0 = (84_381.448 - 46.8150 * t - 0.00059 * t * t + 0.001_813 * t * t * t) * ARCSEC;
    (dpsi * 1e-4 * ARCSEC, deps * 1e-4 * ARCSEC, eps0)
}

/// Greenwich mean sidereal time (IAU 1982) for a UT1 Julian date.
pub fn gmst(jd_ut: f64) -> f64 {
    let d = jd_ut - J2000;
    let t = d / 36_525.0;
    let deg = 280.460_618_37 + 360.985_647_366_29 * d + 0.000_387_933 * t * t - t * t * t / 38_710_000.0;
    (deg * PI / 180.0).rem_euclid(TAU)
}

/// An observing site: geodetic latitude, east longitude, height above the WGS84 ellipsoid in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub lat: f64,
    pub lon: f64,
    pub elev: f64,
}

impl Site {
    pub fn from_deg(lat: f64, lon: f64, elev: f64) -> Self {
        Site { lat: lat.to_radians(), lon: lon.to_radians(), elev }
    }
    /// Geocentric position in the Earth-fixed frame, km (WGS84).
    pub fn ecef(&self) -> V3 {
        const A: f64 = 6_378.137;
        const E2: f64 = 0.006_694_379_990_14;
        let (sp, cp) = self.lat.sin_cos();
        let n = A / (1.0 - E2 * sp * sp).sqrt();
        let h = self.elev / 1000.0;
        let (sl, cl) = self.lon.sin_cos();
        [(n + h) * cp * cl, (n + h) * cp * sl, (n * (1.0 - E2) + h) * sp]
    }
    /// Earth-fixed to the site's horizon: rows are east, north, up.
    pub fn enu(&self) -> M3 {
        let (sl, cl) = self.lon.sin_cos();
        let (sp, cp) = self.lat.sin_cos();
        [[-sl, cl, 0.0], [-sp * cl, -sp * sl, cp], [cp * cl, cp * sl, sp]]
    }
}

/// Everything about the Earth at one instant that the sky needs.
#[derive(Clone, Debug)]
pub struct Epoch {
    pub jd_ut: f64,
    pub jd_tt: f64,
    /// Julian centuries TT from J2000.
    pub t: f64,
    /// Mean equator and equinox of J2000 to the true ones of date.
    pub np: M3,
    pub dpsi: f64,
    /// True obliquity of date.
    pub eps: f64,
    /// Greenwich apparent sidereal time.
    pub gast: f64,
}

impl Epoch {
    pub fn new(jd_ut: f64) -> Self {
        Self::with_delta_t(jd_ut, delta_t(jd_ut))
    }
    pub fn with_delta_t(jd_ut: f64, delta_t: f64) -> Self {
        let jd_tt = jd_ut + delta_t / 86_400.0;
        let t = (jd_tt - J2000) / 36_525.0;
        let (dpsi, deps, eps0) = nutation(t);
        let eps = eps0 + deps;
        let n = matmul(&rx(-eps), &matmul(&rz(-dpsi), &rx(eps0)));
        let np = matmul(&n, &precession(t));
        let gast = (gmst(jd_ut) + dpsi * eps.cos()).rem_euclid(TAU);
        Epoch { jd_ut, jd_tt, t, np, dpsi, eps, gast }
    }
    /// Local apparent sidereal time.
    pub fn last(&self, site: &Site) -> f64 {
        (self.gast + site.lon).rem_euclid(TAU)
    }
    /// True equator and equinox of date to the site's horizon: rows are east, north, up.
    pub fn horizon(&self, site: &Site) -> M3 {
        let (st, ct) = self.last(site).sin_cos();
        let (sp, cp) = site.lat.sin_cos();
        [[-st, ct, 0.0], [-sp * ct, -sp * st, cp], [cp * ct, cp * st, sp]]
    }
    /// The site's geocentric position in the true equator of date, in au (WGS84).
    pub fn observer(&self, site: &Site) -> V3 {
        scale(mul(&rz(-self.gast), site.ecef()), 1.0 / AU_KM)
    }
}

/// (azimuth from north through east in 0..2pi, altitude) of an east-north-up vector.
pub fn az_alt(enu: V3) -> (f64, f64) {
    (enu[0].atan2(enu[1]).rem_euclid(TAU), enu[2].atan2(enu[0].hypot(enu[1])))
}

/// East-north-up unit vector of an azimuth and an altitude.
pub fn enu(az: f64, alt: f64) -> V3 {
    let (sa, ca) = az.sin_cos();
    let (sh, ch) = alt.sin_cos();
    [ch * sa, ch * ca, sh]
}

/// Atmospheric refraction to add to a true altitude (Saemundsson 1986; 1010 hPa, 10 C, yellow light).
/// Half an arcminute at the horizon is the honest uncertainty: the real atmosphere does not read papers.
pub fn refraction(alt: f64) -> f64 {
    let h = alt.to_degrees().max(-1.0); // below -1 degree the formula is meaningless: hold its last value
    let arcmin = 1.02 / (h + 10.3 / (h + 5.11)).to_radians().tan();
    (arcmin / 60.0).to_radians()
}

/// Raises an east-north-up unit vector by the refraction at its altitude.
pub fn refract(v: V3) -> V3 {
    let rho = v[0].hypot(v[1]);
    if rho < 1e-12 {
        return v;
    }
    let alt = v[2].atan2(rho);
    let (s, c) = (alt + refraction(alt)).sin_cos();
    [v[0] * c / rho, v[1] * c / rho, s]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_round_trip() {
        assert_eq!(jd_from_ymd(2000, 1, 1.5), J2000);
        assert_eq!(jd_from_ymd(1957, 10, 4.81), 2_436_116.31); // Meeus, example 7.a
        for jd in [2_433_282.5, 2_451_544.5, 2_461_375.123, 2_488_069.999_99] {
            let (y, mo, d, h, mi, s) = ymdhms(jd);
            let back = jd_from_ymd(y, mo, d as f64) + (h as f64 * 3600.0 + mi as f64 * 60.0 + s as f64) / 86_400.0;
            assert!((back - jd).abs() < 0.6 / 86_400.0, "{jd} -> {y}-{mo}-{d} {h}:{mi}:{s}");
        }
        assert_eq!(fmt_utc(jd_from_unix(0.0)), "1970-01-01 00:00:00");
        assert_eq!(fmt_utc(2_451_545.0 - 0.4 / 86_400.0), "2000-01-01 12:00:00"); // rounds, never 11:59:60
    }

    #[test]
    fn time_parsing() {
        let jd = jd_from_ymd(2026, 12, 1.0);
        assert_eq!(parse_time("2026-12-01").unwrap(), jd);
        assert!((parse_time("2026-12-01T22:30:00Z").unwrap() - (jd + 22.5 / 24.0)).abs() < 1e-9);
        assert!((parse_time("2026-12-01 22:30").unwrap() - (jd + 22.5 / 24.0)).abs() < 1e-9);
        assert!((parse_time("2026-12-01T22:30+01:00").unwrap() - (jd + 21.5 / 24.0)).abs() < 1e-9);
        assert!((parse_time("2026-12-01T22:30-07").unwrap() - (jd + 29.5 / 24.0)).abs() < 1e-9);
        assert!((parse_time("2026-12-01T22:30+0100").unwrap() - (jd + 21.5 / 24.0)).abs() < 1e-9);
        assert!((parse_time("2026-12-01T22:30:00-0700").unwrap() - (jd + 29.5 / 24.0)).abs() < 1e-9);
        assert!((parse_time("2026-12-01T22:30:15.5").unwrap() - (jd + (22.5 + 15.5 / 3600.0) / 24.0)).abs() < 1e-9);
        assert_eq!(parse_time("2024-02-29").unwrap(), jd_from_ymd(2024, 2, 29.0));
        assert_eq!(parse_time("-0500-03-01").unwrap(), jd_from_ymd(-500, 3, 1.0));
        for nonsense in [
            "yesterday",
            "2026-13-01",
            "2026-12-01T25:00",
            "2026-02-30",
            "2025-02-29",
            "2026-00-10",
            "2026-12-01Tnan",
            "2026-12-01T1e1:00",
            "2026-12-01T22:30+01:99",
            "2026-12-01T22:30-25:00",
            "2026-12-01T22:30+123",
            "2026-12-01T22:30+é1é",
            "2026-12-01T-5:00",
            "2026-12-01T10:00:00:00",
            "99999999-01-01",
            "2026-12",
            "",
        ] {
            assert!(parse_time(nonsense).is_err(), "{nonsense}");
        }
        assert_eq!(fmt_utc(jd_from_ymd(-500, 3, 1.0)), "-0500-03-01 00:00:00");
        assert_eq!(fmt_hm(jd_from_ymd(-500, 3, 1.0) + 12.57 / 24.0), "12:34");
        assert_eq!(fmt_hm(jd_from_ymd(12_000, 3, 1.0) + 12.57 / 24.0), "12:34");
    }

    #[test]
    fn delta_t_known_values() {
        assert_eq!(delta_t(jd_from_ymd(2026, 1, 1.0)), 69.184);
        assert_eq!(delta_t(jd_from_ymd(1972, 1, 1.0)), 42.184);
        assert_eq!(delta_t(jd_from_ymd(1999, 6, 1.0)), 64.184);
        // observed: 1950.0 29.15 s, 1900.0 -2.72 s (Astronomical Almanac, table K8)
        assert!((delta_t(jd_from_ymd(1950, 1, 1.0)) - 29.15).abs() < 0.3);
        assert!((delta_t(jd_from_ymd(1900, 1, 1.0)) + 2.72).abs() < 0.3);
        // no step where the polynomials meet the leap-second table, or each other
        assert!((delta_t(jd_from_ymd(1971, 12, 31.0)) - 42.184).abs() < 0.2);
        for year in [-500, 500, 1600, 1700, 1800, 1860, 1900, 1920, 1941, 1961] {
            let jd = jd_from_ymd(year, 1, 1.0) + if year < 1582 { 0.0 } else { 0.5 };
            let step = delta_t(jd + 1.0) - delta_t(jd - 1.0);
            assert!(step.abs() < if year == -500 { 60.0 } else { 1.0 }, "{year}: a step of {step} s");
        }
        // Espenak & Meeus tabulate 1574 s for the year 1000 and 10584 s for the year 0
        assert!((delta_t(jd_from_ymd(1000, 1, 1.0)) - 1574.0).abs() < 2.0);
        assert!((delta_t(jd_from_ymd(0, 1, 1.0)) - 10584.0).abs() < 5.0);
    }

    #[test]
    fn sidereal_time_and_nutation() {
        // Meeus, example 12.a: 1987-04-10 0h UT, mean sidereal time 13h10m46.3668s
        let g = gmst(jd_from_ymd(1987, 4, 10.0)).to_degrees() / 15.0;
        assert!((g - (13.0 + 10.0 / 60.0 + 46.3668 / 3600.0)).abs() < 1e-7);
        // Meeus, example 22.a: 1987-04-10 0h TD, dpsi -3.788", deps +9.443", eps0 23d26'27.407"
        let (dpsi, deps, eps0) = nutation((jd_from_ymd(1987, 4, 10.0) - J2000) / 36_525.0);
        assert!((dpsi / ARCSEC + 3.788).abs() < 0.03, "{}", dpsi / ARCSEC);
        assert!((deps / ARCSEC - 9.443).abs() < 0.03, "{}", deps / ARCSEC);
        assert!((eps0.to_degrees() - (23.0 + 26.0 / 60.0 + 27.407 / 3600.0)).abs() < 1e-6);
    }

    #[test]
    fn horizon_frame() {
        let e = Epoch::new(J2000);
        let site = Site::from_deg(52.0, 5.0, 0.0);
        let h = e.horizon(&site);
        // the pole of date stands due north at the altitude of the latitude
        let (az, alt) = az_alt(mul(&h, [0.0, 0.0, 1.0]));
        assert!(az.min(TAU - az) < 1e-12 && (alt.to_degrees() - 52.0).abs() < 1e-9);
        // a rotation: east x north = up
        assert!(norm(sub(cross(h[0], h[1]), h[2])) < 1e-12);
        // the observer is one Earth radius from the centre and, nearly, under their own zenith
        let o = e.observer(&site);
        assert!((norm(o) * AU_KM - 6364.9).abs() < 1.0);
        assert!(sep(o, h[2]).to_degrees() < 0.2);
    }

    #[test]
    fn refraction_values() {
        let r = |deg: f64| refraction(deg.to_radians()).to_degrees() * 60.0;
        assert!((r(0.0) - 29.0).abs() < 1.0); // the classic 34' is for the apparent horizon, 29' for the true one
        assert!((r(10.0) - 5.3).abs() < 0.3);
        assert!((r(45.0) - 1.0).abs() < 0.05);
        assert!(r(90.0).abs() < 0.01);
        let v = refract(enu(1.0, 0.1));
        assert!((az_alt(v).0 - 1.0).abs() < 1e-12 && az_alt(v).1 > 0.1);
    }
}
