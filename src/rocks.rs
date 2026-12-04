//! Rocks and spacecraft passing the Earth: the week's close approaches from JPL's CNEOS list, each with a
//! short table of geocentric positions from JPL Horizons, turned into a place in the observer's sky here.
//!
//! Nothing about the observer goes to JPL: the tables are geocentric, and the parallax (a degree and more
//! for something inside the Moon's orbit) is worked out locally from the site.

use crate::astro::*;
use crate::ephem::Sky;

pub const LUNAR_DISTANCE_KM: f64 = 384_400.0;
const C_KM_S: f64 = 299_792.458;

/// A geocentric position and velocity at an instant: JD TDB, km and km/s in the ICRF.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub t: f64,
    pub r: V3,
    pub v: V3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rock {
    /// "2026 WK1", or "Europa Clipper".
    pub name: String,
    /// What Horizons calls it: "DES=2026 WK1;" or "-159".
    pub command: String,
    pub craft: bool,
    /// Closest approach to the Earth's centre: JD UTC, km, km/s.
    pub ca: f64,
    pub dist: f64,
    pub speed: f64,
    /// Absolute magnitude, from which a size can be guessed.
    pub h: Option<f64>,
    /// Its path past the Earth; empty until the table has been fetched.
    pub track: Vec<Node>,
}

/// Spacecraft that swing past the Earth: no service lists these, so they are written down here.
/// (name, Horizons id, closest approach as JD UTC, km from the Earth's centre, km/s), from Horizons.
const FLYBYS: [(&str, &str, f64, f64, f64); 1] = [("Europa Clipper", "-159", 2_461_378.343_19, 9_607.0, 14.72)];

/// The built-in spacecraft flybys within `days` of a time.
pub fn flybys(jd: f64, days: f64) -> Vec<Rock> {
    FLYBYS
        .iter()
        .filter(|f| (f.2 - jd).abs() <= days)
        .map(|f| Rock {
            name: f.0.into(),
            command: f.1.into(),
            craft: true,
            ca: f.2,
            dist: f.3,
            speed: f.4,
            h: None,
            track: Vec::new(),
        })
        .collect()
}

/// The strings and nulls of one JSON array, starting at its '['; and what follows it.
fn array(json: &str) -> Option<(Vec<Option<String>>, &str)> {
    let mut out = Vec::new();
    let mut rest = json.trim_start().strip_prefix('[')?;
    loop {
        rest = rest.trim_start().trim_start_matches(',').trim_start();
        if let Some(after) = rest.strip_prefix(']') {
            return Some((out, after));
        } else if let Some(after) = rest.strip_prefix("null") {
            out.push(None);
            rest = after;
        } else {
            let body = rest.strip_prefix('"')?;
            let end = body.char_indices().find(|(i, c)| *c == '"' && !body[..*i].ends_with('\\'))?.0;
            out.push(Some(body[..end].to_string()));
            rest = &body[end + 1..];
        }
    }
}

/// Reads the reply of JPL's close-approach API (`cad.api`): {"fields": [...], "data": [[...], ...]}, every
/// value a string or null. An empty week has no "data" at all.
pub fn parse_cad(json: &str) -> Result<Vec<Rock>, String> {
    let bad = || "not a close-approach list".to_string();
    if !json.contains("\"signature\"") {
        return Err(bad());
    }
    let Some(at) = json.find("\"fields\"") else { return Ok(Vec::new()) };
    let (fields, _) = array(json[at + 8..].trim_start().strip_prefix(':').ok_or_else(bad)?).ok_or_else(bad)?;
    let col = |name: &str| fields.iter().position(|f| f.as_deref() == Some(name)).ok_or_else(bad);
    let (des, jd, dist, v_rel, h) = (col("des")?, col("jd")?, col("dist")?, col("v_rel")?, col("h")?);
    let full = col("fullname").ok(); // there if asked for
    let at = json.find("\"data\"").ok_or_else(bad)?;
    let mut rest = json[at + 6..]
        .trim_start()
        .strip_prefix(':')
        .ok_or_else(bad)?
        .trim_start()
        .strip_prefix('[')
        .ok_or_else(bad)?;
    let mut rocks = Vec::new();
    while let Some((row, after)) = array(rest.trim_start().trim_start_matches(',')) {
        let text = |i: usize| row.get(i).cloned().flatten();
        let num = |i: usize| text(i)?.trim().parse::<f64>().ok();
        if let (Some(des), Some(jd), Some(au), Some(speed)) = (text(des), num(jd), num(dist), num(v_rel)) {
            // Horizons finds a numbered asteroid by its number alone, an unnumbered one by "DES=" and its
            // designation. A numbered one has more of a name than its number: "99942 Apophis (2004 MN4)".
            let numbered = des.chars().all(|c| c.is_ascii_digit());
            let name = full.and_then(text).map(|n| n.trim().to_string()).filter(|n| numbered && !n.is_empty());
            rocks.push(Rock {
                command: if numbered { format!("{des};") } else { format!("DES={des};") },
                name: name.unwrap_or(des),
                craft: false,
                ca: jd - delta_t(jd) / 86_400.0, // the list's instants are TDB
                dist: au * AU_KM,
                speed,
                h: num(h),
                track: Vec::new(),
            });
        }
        rest = after;
    }
    Ok(rocks)
}

impl Rock {
    /// The instants (JD TDB) to ask Horizons for: close together at the closest approach, where the path
    /// bends, and 20% further apart with each step away from it, out to three and a half days either side.
    pub fn node_times(&self) -> Vec<f64> {
        let mut offsets = vec![0.0];
        let (mut at, mut step) = (0.0, (self.dist / self.speed).max(160.0) / 8.0);
        while at < 3.5 * 86_400.0 {
            at += step;
            offsets.push(at);
            step *= 1.2;
        }
        let ca = self.ca + delta_t(self.ca) / 86_400.0;
        let before = offsets[1..].iter().rev().map(|o| ca - o / 86_400.0);
        before.chain(offsets.iter().map(|o| ca + o / 86_400.0)).collect()
    }

    /// The Horizons request for its track: geocentric state vectors in the ICRF, km and km/s, as CSV.
    pub fn horizons_url(&self) -> String {
        // the quotes and spaces of Horizons' own syntax, percent-encoded by hand
        let quote = |s: &str| format!("%27{}%27", s.replace(' ', "%20").replace(';', "%3B").replace('@', "%40"));
        let times: Vec<String> = self.node_times().iter().map(|t| format!("{t:.6}")).collect();
        format!(
            "https://ssd.jpl.nasa.gov/api/horizons.api?format=text&COMMAND={}&OBJ_DATA=NO&MAKE_EPHEM=YES\
             &EPHEM_TYPE=VECTORS&CENTER={}&REF_PLANE=FRAME&VEC_TABLE=2&VEC_CORR=NONE&OUT_UNITS=KM-S&CSV_FORMAT=YES\
             &TLIST_TYPE=JD&TIME_TYPE=TDB&TLIST={}",
            quote(&self.command),
            quote("500@399"),
            quote(&times.join(" "))
        )
    }

    /// Geocentric position (km, ICRF) at a JD TDB, by cubic Hermite interpolation between the nodes; None
    /// outside the table.
    pub fn at(&self, tdb: f64) -> Option<V3> {
        let i = self.track.partition_point(|n| n.t <= tdb);
        let (a, b) = (self.track.get(i.checked_sub(1)?)?, self.track.get(i)?);
        let h = (b.t - a.t) * 86_400.0;
        let s = (tdb - a.t) / (b.t - a.t);
        let (s2, s3) = (s * s, s * s * s);
        let w = [2.0 * s3 - 3.0 * s2 + 1.0, (s3 - 2.0 * s2 + s) * h, -2.0 * s3 + 3.0 * s2, (s3 - s2) * h];
        Some([0, 1, 2].map(|k| w[0] * a.r[k] + w[1] * a.v[k] + w[2] * b.r[k] + w[3] * b.v[k]))
    }

    /// Where it is from the site `dt` seconds from the sky's instant: the astrometric direction in the J2000
    /// frame (light-time allowed for; what to compare with the catalogue stars) and the distance in km.
    pub fn look(&self, sky: &Sky, dt: f64) -> Option<(V3, f64)> {
        const EARTH_TURN: f64 = 7.292_115_0e-5; // rad per second of UT1
        let e = &sky.epoch;
        let site = mul(&transpose(&e.np), mul(&rz(-(e.gast + EARTH_TURN * dt)), sky.site.ecef()));
        let tdb = e.jd_tt + dt / 86_400.0;
        let mut topo = sub(self.at(tdb)?, site);
        for _ in 0..2 {
            topo = sub(self.at(tdb - norm(topo) / C_KM_S / 86_400.0)?, site);
        }
        // The table is relative to the Earth, which went on moving while the light was under way: what came
        // out is where the thing appears, aberration and all. Among the catalogue stars (which nebo aberrates
        // itself) it belongs where it would be without the Earth's own motion.
        let astrometric = sub(topo, scale(sky.earth.beta, norm(topo)));
        Some((unit(astrometric), norm(astrometric)))
    }

    /// Its diameter in metres if it reflects 25% of the light, and if 5%: the usual bracket for a rock known
    /// only by its brightness. None for a spacecraft.
    pub fn size(&self) -> Option<(f64, f64)> {
        let h = self.h?;
        let metres = |albedo: f64| 1_329_000.0 / albedo.sqrt() * 10f64.powf(-0.2 * h);
        Some((metres(0.25), metres(0.05)))
    }
}

/// The state vectors of a Horizons table: the lines between $$SOE and $$EOE, "JDTDB, date, X, Y, Z, VX, VY, VZ,".
/// Only a table that says it is what was asked for: instants in TDB, vectors in the ICRF. The same numbers
/// in UT would put a fast one a thousand kilometres along its path, and in the ecliptic frame 23 degrees off.
pub fn parse_vectors(text: &str) -> Result<Vec<Node>, String> {
    let bad = || "not a Horizons vector table".to_string();
    let (start, end) = (text.find("$$SOE").ok_or_else(bad)?, text.find("$$EOE").ok_or_else(bad)?);
    let head = &text[..start];
    let icrf = head.lines().any(|l| l.starts_with("Reference frame") && l.trim_end().ends_with("ICRF"));
    if !icrf || !head.contains("JDTDB,") {
        return Err(bad());
    }
    let mut nodes: Vec<Node> = text
        .get(start + 5..end)
        .ok_or_else(bad)?
        .lines()
        .filter_map(|line| {
            let f: Vec<f64> = line.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            (f.len() >= 7).then(|| Node { t: f[0], r: [f[1], f[2], f[3]], v: [f[4], f[5], f[6]] })
        })
        .collect();
    nodes.sort_by(|a, b| a.t.total_cmp(&b.t));
    if nodes.len() < 2 { Err(bad()) } else { Ok(nodes) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAD: &str = r#"{"signature":{"source":"NASA/JPL SBDB Close Approach Data API","version":"1.5"},"count":2,"fields":["des","orbit_id","jd","cd","dist","dist_min","dist_max","v_rel","v_inf","t_sigma_f","h","diameter","diameter_sigma","fullname"],"data":[["2026 WF5","1","2461371.533295706","2026-Nov-27 00:48","0.0180539896090033","0.0179481100421741","0.0181598669847755","9.92729160378349","9.91241396735146","00:02","28.264",null,null,"       (2026 WF5)"],["2026 WK3","3","2461372.951680575","2026-Nov-28 10:50","0.00379559892949408","0.00378969432236057","0.00380150327213591","9.23030083112281","9.15393193255765","< 00:01","26.835",null,null,"       (2026 WK3)"]]}"#;

    #[test]
    fn the_list_is_read() {
        let rocks = parse_cad(CAD).unwrap();
        assert_eq!(rocks.len(), 2);
        let r = &rocks[1];
        assert_eq!((r.name.as_str(), r.command.as_str(), r.craft), ("2026 WK3", "DES=2026 WK3;", false));
        // 0.0037956 au is 567,814 km, 1.48 lunar distances; the tag is TDB, 69 s ahead of UTC
        assert!((r.dist - 567_814.0).abs() < 2.0 && (r.dist / LUNAR_DISTANCE_KM - 1.477).abs() < 0.001, "{}", r.dist);
        assert_eq!(fmt_utc(r.ca), "2026-11-28 10:49:16");
        // the speed is the one relative to the Earth at that moment (the next column is the speed far away)
        assert!((r.speed - 9.2303).abs() < 1e-4, "{}", r.speed);
        // H = 26.8 is 11 m across if it is bright, 26 m if dark
        let (small, large) = r.size().unwrap();
        assert!((small - 11.4).abs() < 0.2 && (large - 25.6).abs() < 0.3, "{small} {large}");
        // a numbered one: Horizons wants the number alone, and the list has its name
        let numbered =
            CAD.replace("2026 WF5\",", "99942\",").replace("       (2026 WF5)", "    99942 Apophis (2004 MN4)");
        let apophis = &parse_cad(&numbered).unwrap()[0];
        assert_eq!((apophis.name.as_str(), apophis.command.as_str()), ("99942 Apophis (2004 MN4)", "99942;"));
        assert!(apophis.horizons_url().contains("COMMAND=%2799942%3B%27"), "{}", apophis.horizons_url());
        // an empty week, and a page that is something else
        assert_eq!(parse_cad(r#"{"signature":{"version":"1.5"},"count":0}"#).unwrap(), Vec::new());
        assert!(parse_cad("<html>Service unavailable</html>").is_err());
    }

    #[test]
    fn the_request_is_dense_where_the_path_bends() {
        let clipper = &flybys(2_461_378.0, 3.5)[0];
        let times = clipper.node_times();
        // 653 s is the distance over the speed: steps of 82 s at the closest approach, hours at the ends
        let steps: Vec<f64> = times.windows(2).map(|w| (w[1] - w[0]) * 86_400.0).collect();
        let middle = steps[steps.len() / 2];
        assert!((middle - 81.6).abs() < 0.5, "{middle}");
        assert!(steps[0] > 12.0 * 3600.0 && steps.windows(2).all(|w| (w[1] / w[0] - 1.0).abs() < 0.21));
        assert!(times.len() < 90 && (times[times.len() - 1] - times[0]) > 7.0, "{}", times.len());
        // the request, whole: what it is, from the Earth's centre, in the ICRF, positions and velocities as
        // they are (no light time), km and km/s, at instants given in TDB
        let url = clipper.horizons_url();
        let asked = "https://ssd.jpl.nasa.gov/api/horizons.api?format=text&COMMAND=%27-159%27&OBJ_DATA=NO\
                     &MAKE_EPHEM=YES&EPHEM_TYPE=VECTORS&CENTER=%27500%40399%27&REF_PLANE=FRAME&VEC_TABLE=2\
                     &VEC_CORR=NONE&OUT_UNITS=KM-S&CSV_FORMAT=YES&TLIST_TYPE=JD&TIME_TYPE=TDB&TLIST=%27";
        let first = format!("{:.6}%20", times[0]);
        assert!(url.len() < 2000 && url.ends_with("%27"), "{url}");
        assert_eq!(url.strip_prefix(asked).map(|rest| &rest[..first.len()]), Some(first.as_str()), "{url}");
        assert!(flybys(2_461_378.0 + 30.0, 3.5).is_empty());
    }

    #[test]
    fn a_table_in_another_time_scale_or_frame_is_not_a_track() {
        let table = "Reference frame : ICRF\n            JDTDB,            Calendar Date (TDB),  X, Y, Z, VX, VY, VZ,\n\
                     $$SOE\n2461378.0, A.D. 2026-Dec-03 12:00:00.0000, 1.0, 2.0, 3.0, 0.1, 0.2, 0.3,\n\
                     2461378.5, A.D. 2026-Dec-04 00:00:00.0000, 4.0, 5.0, 6.0, 0.1, 0.2, 0.3,\n$$EOE\n";
        let nodes = parse_vectors(table).unwrap();
        assert_eq!(
            (nodes.len(), nodes[1].t, nodes[1].r, nodes[0].v),
            (2, 2_461_378.5, [4.0, 5.0, 6.0], [0.1, 0.2, 0.3])
        );
        // what Horizons sends for TIME_TYPE=UT and for REF_PLANE=ECLIPTIC, and a table with one row
        assert!(parse_vectors(&table.replace("JDTDB", "JDUT")).is_err());
        assert!(parse_vectors(&table.replace(": ICRF", ": Ecliptic of J2000.0")).is_err());
        assert!(parse_vectors(&table.replace("2461378.5, A.D.", "x, A.D.")).is_err());
    }

    #[test]
    fn interpolation_follows_a_curve() {
        // a circle of 10,000 km gone round in 5,000 s, sampled every 300 s, that is every 0.377 rad: a cubic
        // through positions and velocities is off by the radius times that to the fourth over 384, 0.526 km
        let w = std::f64::consts::TAU / 5000.0;
        let state = |s: f64| Node {
            t: 2_461_378.0 + s / 86_400.0,
            r: [1e4 * (w * s).cos(), 1e4 * (w * s).sin(), 0.0],
            v: [-1e4 * w * (w * s).sin(), 1e4 * w * (w * s).cos(), 0.0],
        };
        let rock =
            Rock { track: (0..10).map(|k| state(300.0 * k as f64)).collect(), ..flybys(2_461_378.0, 9.0)[0].clone() };
        let worst =
            (0..2700).map(|s| norm(sub(rock.at(state(s as f64).t).unwrap(), state(s as f64).r))).fold(0.0, f64::max);
        assert!((worst - 0.526).abs() < 0.01, "{worst} km");
        assert!(rock.at(state(-1.0).t).is_none() && rock.at(state(2701.0).t).is_none());
    }
}
