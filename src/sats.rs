//! Satellites: element sets, SGP4, and the geometry from there to the observer's sky.
//!
//! The element sets are CelesTrak's general-perturbations data in the CSV form of the Orbit Mean-Elements
//! Message, not the old two-line form: the catalogue passed number 99,999 in 2026 and a two-line set has
//! five digits for it. The propagator is the `sgp4` crate with the WGS72 constants the elements were
//! fitted with. Its positions are in the TEME frame, which one rotation by the mean sidereal time turns
//! into the Earth-fixed one; from there it is the observer's own east, north and up.
//!
//! Positions are geometric: no light time (5 arcsec for the nearest of them) and no aberration, as in
//! every pass prediction. The elements themselves are good to about a kilometre on the day they were made
//! and lose a kilometre or so a day after that, which at 500 km is several arcminutes.

use crate::astro::*;
use crate::ephem::{Body, Sky};
use std::f64::consts::PI;

/// Equatorial radius of the Earth in km, and its flattening.
const EARTH_KM: f64 = 6_378.137;
const FLATTENING: f64 = 1.0 / 298.257;
/// How far from their epoch elements are used at all, in days.
pub const STALE_DAYS: f64 = 14.0;

pub struct Sat {
    pub name: String,
    /// Catalogue number (NORAD); six digits since 2026.
    pub id: u32,
    /// International designator, "1998-067A": launch year, launch of that year, piece.
    pub launch: String,
    /// Epoch of the elements, JD UTC.
    pub epoch: f64,
    /// Revolutions per day.
    pub revs: f64,
    constants: sgp4::Constants,
}

impl Sat {
    /// Position in the TEME frame, km; None where SGP4 gives up (a decayed orbit), and more than two weeks
    /// from the epoch, where the elements still say what the orbit is but no longer where the satellite is.
    pub fn teme(&self, jd_utc: f64) -> Option<V3> {
        if (jd_utc - self.epoch).abs() > STALE_DAYS {
            return None;
        }
        let minutes = sgp4::MinutesSinceEpoch((jd_utc - self.epoch) * 1440.0);
        self.constants.propagate(minutes).ok().map(|p| p.position)
    }
}

/// The fields of a CSV line; a field with a comma in it comes in double quotes.
fn fields(line: &str) -> Vec<&str> {
    let (mut out, mut start, mut quoted) = (Vec::new(), 0, false);
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                out.push(line[start..i].trim_matches('"'));
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(line[start..].trim_matches('"'));
    out
}

/// Reads CelesTrak's CSV: a header naming the columns, then one satellite per line. Lines that do not parse
/// or that SGP4 will not take are skipped; Err if the text is not that kind of table at all.
pub fn parse(csv: &str) -> Result<Vec<Sat>, String> {
    let mut lines = csv.lines();
    let header = fields(lines.next().unwrap_or_default());
    let col = |name: &str| {
        header.iter().position(|h| *h == name).ok_or(format!("not an element-set table: no {name} column"))
    };
    let (name, launch, epoch, id, bstar) =
        (col("OBJECT_NAME")?, col("OBJECT_ID")?, col("EPOCH")?, col("NORAD_CAT_ID")?, col("BSTAR")?);
    let elements = [
        col("INCLINATION")?,
        col("RA_OF_ASC_NODE")?,
        col("ECCENTRICITY")?,
        col("ARG_OF_PERICENTER")?,
        col("MEAN_ANOMALY")?,
        col("MEAN_MOTION")?,
    ];
    Ok(lines
        .filter_map(|line| {
            let f = fields(line);
            let num = |i: usize| f.get(i)?.trim().parse::<f64>().ok();
            let [incl, node, ecc, peri, anomaly, revs] = elements.map(num);
            let jd = parse_time(f.get(epoch)?).ok()?;
            let orbit = sgp4::Orbit::from_kozai_elements(
                &sgp4::WGS72,
                incl?.to_radians(),
                node?.to_radians(),
                ecc?,
                peri?.to_radians(),
                anomaly?.to_radians(),
                revs? * PI / 720.0,
            )
            .ok()?;
            let constants = sgp4::Constants::new(
                sgp4::WGS72,
                sgp4::iau_epoch_to_sidereal_time,
                (jd - J2000) / 365.25,
                num(bstar)?,
                orbit,
            )
            .ok()?;
            Some(Sat {
                name: f.get(name)?.trim().to_string(),
                id: f.get(id)?.trim().parse().ok()?,
                launch: f.get(launch)?.trim().to_string(),
                epoch: jd,
                revs: revs?,
                constants,
            })
        })
        .collect())
}

/// Whether the Sun's centre is in view from a point: the line from there to the Sun misses the Earth, taken
/// as a sphere of its equatorial radius. Both vectors geocentric, km, in the same frame.
pub fn sunlit(at: V3, sun: V3) -> bool {
    let to_sun = unit(sub(sun, at));
    let along = -dot(at, to_sun); // how far along that line the Earth's centre is
    along < 0.0 || dot(at, at) - along * along > EARTH_KM * EARTH_KM
}

/// A satellite as seen from the site at one instant.
#[derive(Clone, Copy, Debug, Default)]
pub struct SatPlace {
    /// East-north-up direction, no refraction; zero if SGP4 gave no position.
    pub enu: V3,
    /// Where it was ten seconds earlier: the tail that says which way it is going.
    pub was: V3,
    /// Distance from the site, km.
    pub range: f32,
    /// Height above the ellipsoid, km (to a few hundred metres: along the radius, not the vertical).
    pub height: f32,
    pub sunlit: bool,
}

/// Farther than a low orbit gets: one 2,000 km up is 5,400 km away at the horizon. Past this a satellite is
/// too faint for the eye in any light: the same body is 36 times fainter here than at 1,000 km, and over a
/// thousand times at the geostationary belt.
pub const FAR_KM: f32 = 6000.0;

impl SatPlace {
    pub fn up(&self) -> bool {
        self.enu[2] > 0.0
    }
    /// In sunlight and near enough that sunlight could show it: the navigation satellites and the
    /// geostationary belt are lit nearly always, and nobody sees them.
    pub fn bright(&self) -> bool {
        self.sunlit && self.range < FAR_KM
    }
    /// Whether there is a position at all: not for a satellite SGP4 gave up on, or far from its elements.
    pub fn known(&self) -> bool {
        self.enu != [0.0; 3]
    }
}

/// The site and the Sun, ready for many satellites at one instant.
pub struct Lookout {
    jd: f64,
    gmst: M3,
    site: V3,
    horizon: M3,
    /// Geocentric, km, in the true equator and equinox of date. The satellites' TEME frame is turned from
    /// that by the equation of the equinoxes, 17 arcsec at most: nothing to a shadow 12,700 km wide.
    sun: V3,
}

impl Lookout {
    pub fn new(sky: &Sky) -> Self {
        let sun = &sky.places[Body::Sun as usize];
        Lookout {
            jd: sky.epoch.jd_ut,
            gmst: rz(gmst(sky.epoch.jd_ut)),
            site: sky.site.ecef(),
            horizon: sky.site.enu(),
            sun: scale(sun.tod, sun.dist * AU_KM),
        }
    }
    /// East-north-up vector from the site, km, of a TEME position at this instant shifted by `dt` seconds.
    fn topo(&self, teme: V3, dt: f64) -> V3 {
        let turn = if dt == 0.0 { self.gmst } else { rz(gmst(self.jd + dt / 86_400.0)) };
        mul(&self.horizon, sub(mul(&turn, teme), self.site))
    }
    pub fn place(&self, sat: &Sat) -> SatPlace {
        let Some(teme) = sat.teme(self.jd) else { return SatPlace::default() };
        let topo = self.topo(teme, 0.0);
        let was = sat.teme(self.jd - 10.0 / 86_400.0).map_or(topo, |r| self.topo(r, -10.0));
        SatPlace {
            enu: unit(topo),
            was: unit(was),
            range: norm(topo) as f32,
            height: (norm(teme) - EARTH_KM * (1.0 - FLATTENING * (teme[2] / norm(teme)).powi(2))) as f32,
            sunlit: sunlit(teme, self.sun),
        }
    }
}

/// One passage above `min_alt`: when it comes up through it, culminates and goes down (JD UTC), how high it
/// gets, the azimuths of the three, and whether it could be seen: in sunlight at the top, the Sun 6 degrees
/// down. `rise` is minus infinity for one that was already up when the search began, `set` is infinity for
/// one still up a day after the search ended (a geostationary satellite is both).
#[derive(Clone, Copy, Debug)]
pub struct SatPass {
    pub rise: f64,
    pub peak: f64,
    pub set: f64,
    pub max_alt: f64,
    pub az: [f64; 3],
    pub visible: bool,
}

/// The passes above `min_alt` that are under way at `from` or begin within `days` of it.
pub fn passes(sat: &Sat, site: &Site, from: f64, days: f64, min_alt: f64) -> Vec<SatPass> {
    let (ecef, horizon) = (site.ecef(), site.enu());
    let look = |jd: f64| sat.teme(jd).map(|r| unit(mul(&horizon, sub(mul(&rz(gmst(jd)), r), ecef))));
    let alt = |jd: f64| look(jd).map_or(-PI, |v| v[2].asin()) - min_alt;
    // where alt changes sign between a and b, to 10 ms
    let crossing = |mut a: f64, mut b: f64| {
        let rising = alt(a) < 0.0;
        while b - a > 1e-7 {
            let mid = (a + b) / 2.0;
            if (alt(mid) < 0.0) == rising { a = mid } else { b = mid }
        }
        (a + b) / 2.0
    };
    let (step, last) = (20.0 / 86_400.0, from + days + 1.0); // the shortest pass above 10 degrees lasts minutes
    let pass = |rise: f64, set: f64| {
        // the top: golden-section search over the part of the pass that was searched
        let (mut a, mut b) = (rise.max(from), set.min(last));
        let ends = [a, b];
        while b - a > 1e-7 {
            let (m1, m2) = (a + (b - a) * 0.382, a + (b - a) * 0.618);
            if alt(m1) < alt(m2) { a = m1 } else { b = m2 }
        }
        let peak = (a + b) / 2.0;
        let az = [ends[0], peak, ends[1]].map(|jd| look(jd).map_or(0.0, |v| az_alt(v).0));
        let sky = Sky::new(peak, *site);
        let lit = sat.teme(peak).is_some_and(|r| sunlit(r, Lookout::new(&sky).sun));
        let dark = az_alt(sky.body(Body::Sun)).1 < -6f64.to_radians();
        SatPass { rise, peak, set, max_alt: alt(peak) + min_alt, az, visible: lit && dark }
    };
    let mut out = Vec::new();
    let mut above = alt(from) > 0.0;
    let (mut t, mut rise) = (from, above.then_some(f64::NEG_INFINITY));
    while t < from + days || rise.is_some() {
        if t >= last {
            out.extend(rise.map(|r| pass(r, f64::INFINITY))); // it is not coming down
            break;
        }
        let now = alt(t + step) > 0.0;
        match (above, now) {
            (false, true) => rise = Some(crossing(t, t + step)),
            (true, false) => out.extend(rise.take().map(|r| pass(r, crossing(t, t + step)))),
            _ => {}
        }
        (above, t) = (now, t + step);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "OBJECT_NAME,OBJECT_ID,EPOCH,MEAN_MOTION,ECCENTRICITY,INCLINATION,RA_OF_ASC_NODE,ARG_OF_PERICENTER,MEAN_ANOMALY,EPHEMERIS_TYPE,CLASSIFICATION_TYPE,NORAD_CAT_ID,ELEMENT_SET_NO,REV_AT_EPOCH,BSTAR,MEAN_MOTION_DOT,MEAN_MOTION_DDOT
ISS (ZARYA),1998-067A,2026-11-30T21:04:01.149312,15.49664959,.00074238,51.6310,195.1610,82.3738,277.8093,0,U,25544,999,59759,.81087833E-4,.4122E-4,0
\"TWO, WITH A COMMA\",2026-247A,2026-11-30T16:12:06.100704,14.97043413,.00064922,42.0139,73.5963,94.9026,265.2540,0,U,101257,999,419,.19808113E-3,.2141E-4,0
not a satellite at all
BROKEN,2026-001A,2026-11-30T00:00:00,15.0,1.5,42.0,73.0,94.0,265.0,0,U,7,999,419,0,0,0
";

    #[test]
    fn the_table_is_read_and_the_bad_lines_are_dropped() {
        let sats = parse(TABLE).unwrap();
        assert_eq!(sats.len(), 2);
        assert_eq!((sats[0].name.as_str(), sats[0].id, sats[0].launch.as_str()), ("ISS (ZARYA)", 25544, "1998-067A"));
        assert_eq!((sats[1].name.as_str(), sats[1].id), ("TWO, WITH A COMMA", 101_257));
        assert!((sats[0].epoch - (jd_from_ymd(2026, 11, 30.0) + 75_841.149_312 / 86_400.0)).abs() < 1e-9);
        // a page that is not the table (CelesTrak's refusal, a login page) is an error, not zero satellites
        assert!(parse("GP data has not updated since your last successful\ndownload").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn the_station_is_where_a_station_should_be() {
        // 15.5 revolutions a day is 420 km up at 7.66 km/s, whatever the frame
        let iss = &parse(TABLE).unwrap()[0];
        let (r0, r1) = (iss.teme(iss.epoch).unwrap(), iss.teme(iss.epoch + 1.0 / 86_400.0).unwrap());
        assert!((norm(r0) - EARTH_KM - 420.0).abs() < 15.0, "{}", norm(r0) - EARTH_KM);
        assert!((norm(sub(r1, r0)) - 7.66).abs() < 0.02, "{}", norm(sub(r1, r0)));
        // the inclination: it never goes north of 51.6 degrees (plus a little: the Earth is not round)
        let north = (0..93).map(|m| iss.teme(iss.epoch + m as f64 / 1440.0).unwrap()).map(|r| (r[2] / norm(r)).asin());
        let max = north.fold(0.0, f64::max).to_degrees();
        assert!((max - 51.63).abs() < 0.3, "{max}");
    }

    #[test]
    fn the_shadow_is_behind_the_earth() {
        let sun = [AU_KM, 0.0, 0.0];
        assert!(sunlit([7000.0, 0.0, 0.0], sun)); // between the Earth and the Sun
        assert!(!sunlit([-7000.0, 0.0, 0.0], sun)); // right behind
        assert!(sunlit([0.0, 7000.0, 0.0], sun)); // over the terminator
        assert!(!sunlit([-7000.0, 6000.0, 0.0], sun) && sunlit([-7000.0, 6400.0, 0.0], sun)); // the edge is at 6378 km
        assert!(sunlit([-42_164.0, 0.0, 8000.0], sun)); // a geostationary one, away from the equinoxes
    }
}
