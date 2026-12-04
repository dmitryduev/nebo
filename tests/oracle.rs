//! nebo against JPL Horizons (DE441): the Sun, the Moon and the planets from three sites at twenty instants
//! between 1950 and 2100, and two weeks of risings and settings. The tables were fetched once by
//! `tools/fetch_horizons.py` and are committed, so this needs no network.
//!
//!     cargo test --test oracle -- --nocapture      # prints the error table quoted in docs/accuracy.md

mod common;

use common::{arcsec, num};
use nebo::astro::*;
use nebo::ephem::*;
use std::collections::HashMap;
use std::f64::consts::TAU;

const SITES: [(&str, f64, f64, f64); 3] = [
    ("greenwich", 51.4769, 0.0, 46.0),
    ("kittpeak", 31.9583, -111.5967, 2096.0),
    ("paranal", -24.6272, -70.4042, 2635.0),
];

fn table(name: &str) -> Vec<HashMap<String, String>> {
    common::table(&format!("horizons/{name}.txt"))
}

#[test]
fn positions_match_horizons() {
    // Horizons turns UTC into UT1 with the measured UT1-UTC (up to 0.9 s, that is 13.5 arcsec of sky), which
    // nebo does not carry. Its sidereal-time column gives that offset away, so the comparison is made twice:
    // with the offset handed to nebo (what the ephemerides and frames are worth), and without (what you see).
    println!(
        "\nworst error against JPL Horizons over 3 sites x 20 instants, 1950-2100 (arcsec unless said otherwise)\n"
    );
    println!(
        "| body | alt/az, given UT1 | alt/az, as run | J2000 RA/Dec | magnitude | lit fraction | diameter | distance |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    let mut failures = Vec::new();
    let (mut worst_dut1, mut worst_gast) = (0.0f64, 0.0f64);
    let mut at_the_limit = (0.0f64, ""); // with UTC the full 0.9 s from UT1 that the rules allow
    for body in BODIES {
        let name = body.name().to_lowercase();
        // [alt/az given UT1, alt/az as run, astrometric, mag, illuminated fraction, diameter, distance (both relative)]
        let mut worst = [0.0f64; 7];
        for (site_name, lat, lon, elev) in SITES {
            let site = Site::from_deg(lat, lon, elev);
            let rows = table(&format!("{name}_{site_name}"));
            assert_eq!(rows.len(), 20);
            for row in rows {
                let jd = num(&row, "Date_________JDUT");
                let want = enu(num(&row, "Azimuth_(a-app)").to_radians(), num(&row, "Elevation_(a-app)").to_radians());
                let as_run = Sky::new(jd, site);
                let last = num(&row, "L_Ap_Sid_Time") / 24.0 * TAU;
                let d_last = (last - as_run.epoch.last(&site) + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
                let dut1 = d_last / (TAU * 1.002_737_81) * 86_400.0; // seconds
                if jd < jd_from_ymd(1962, 1, 1.0) {
                    worst_gast = worst_gast.max(arcsec(d_last.abs())); // before 1962 Horizons' UT is UT1 itself
                } else {
                    worst_dut1 = worst_dut1.max(dut1.abs());
                }
                let sky = Sky::at(Epoch::with_delta_t(jd + dut1 / 86_400.0, num(&row, "TDB-UT") - dut1), site);
                for limit in [-0.9, 0.9] {
                    let epoch = Epoch::with_delta_t(jd + (dut1 + limit) / 86_400.0, num(&row, "TDB-UT") - dut1 - limit);
                    let err = arcsec(sep(Sky::at(epoch, site).body(body), want));
                    if err > at_the_limit.0 {
                        at_the_limit = (err, body.name());
                    }
                }
                let p = sky.places[body as usize];
                worst[0] = worst[0].max(arcsec(sep(sky.body(body), want)));
                worst[1] = worst[1].max(arcsec(sep(as_run.body(body), want)));
                let astrometric =
                    from_sph(num(&row, "R.A.___(ICRF)").to_radians(), num(&row, "DEC____(ICRF)").to_radians());
                worst[2] = worst[2].max(arcsec(sep(p.j2000, astrometric)));
                worst[3] = worst[3].max((p.mag - num(&row, "APmag")).abs());
                worst[4] = worst[4].max((p.phase - num(&row, "Illu%") / 100.0).abs());
                worst[5] = worst[5].max((arcsec(p.diam) / num(&row, "Ang-diam") - 1.0).abs());
                worst[6] = worst[6].max((p.dist / num(&row, "delta") - 1.0).abs());
            }
        }
        println!(
            "| {} | {:.1} | {:.1} | {:.1} | {:.2} mag | {:.3} | {:.2}% | {:.0e} |",
            body.name(),
            worst[0],
            worst[1],
            worst[2],
            worst[3],
            worst[4],
            worst[5] * 100.0,
            worst[6]
        );
        // the gates: about 1.5 times the measured worst case, so that a slip of a few arcseconds anywhere in
        // the chain fails here. "As run" is the README's sentence: within 10 arcsec in every case tested.
        let (gate, distance) = match body {
            Body::Moon => (7.0, 2e-4),
            Body::Uranus | Body::Neptune => (4.0, 5e-6),
            _ => (1.2, 2e-6),
        };
        let limits = [gate, 10.0, gate, 0.3, 0.01, 5e-4, distance];
        for (i, what) in
            ["alt/az given UT1", "alt/az as run", "J2000 RA/Dec", "magnitude", "lit fraction", "diameter", "distance"]
                .iter()
                .enumerate()
        {
            if worst[i].is_nan() || worst[i] >= limits[i] {
                failures.push(format!("{name}: {what} off by {:.3} (limit {})", worst[i], limits[i]));
            }
        }
    }
    println!("\napparent sidereal time against Horizons before 1962 (its UT is UT1 there): {worst_gast:.2} arcsec");
    println!("UT1-UTC that Horizons applied and nebo does not: up to {worst_dut1:.2} s");
    println!("had it been the full 0.9 s either way: up to {:.1} arcsec ({})", at_the_limit.0, at_the_limit.1);
    // the README says: can reach 17 arcsec for the Moon, and that this is less than a dot (18) at the deepest zoom
    assert!(at_the_limit.0 < 18.0, "{at_the_limit:?}");
    assert!(worst_gast < 0.6, "sidereal time off by {worst_gast:.2} arcsec");
    assert!(worst_dut1 < 0.95, "implied UT1-UTC of {worst_dut1:.2} s: more than UTC allows");
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn delta_t_follows_horizons() {
    // nebo's TT-UT against the one Horizons used, at the instants of the tables
    let mut worst: f64 = 0.0;
    for row in table("sun_greenwich") {
        let jd = num(&row, "Date_________JDUT");
        let d = delta_t(jd) - num(&row, "TDB-UT");
        println!("{}  TT-UT {:7.3} s  nebo - Horizons {:+.3} s", &fmt_utc(jd)[..10], delta_t(jd), d);
        worst = worst.max(d.abs());
    }
    assert!(worst < 0.6, "{worst}"); // measured: 0.43 s, in 1957
}

/// The events of a rise/transit/set table: (kind, JD UT to the minute).
fn events(name: &str) -> Vec<(char, f64)> {
    table(name)
        .iter()
        .filter_map(|row| {
            let kind =
                row.values().find_map(|v| matches!(v.as_str(), "r" | "t" | "s").then(|| v.chars().next().unwrap()))?;
            Some((kind, num(row, "Date_________JDUT")))
        })
        .collect()
}

#[test]
fn rise_transit_set_match_horizons() {
    println!("\nrise, transit and set against JPL Horizons: 3 sea-level sites x 2 weeks, tabulated to the minute\n");
    for body in [Body::Sun, Body::Moon, Body::Jupiter] {
        let (mut worst, mut n) = ([0.0f64; 3], 0);
        for (site_name, lat, lon, elev) in SITES {
            let _ = elev; // the tables are for sea level: Horizons adds the horizon's dip for a raised site
            let site = Site::from_deg(lat, lon, 0.0);
            for label in ["1990", "2026"] {
                for (kind, jd) in events(&format!("rts_{}_{site_name}_{label}", body.name().to_lowercase())) {
                    let pass = pass(Target::Body(body), jd, &site);
                    let (i, got) = match kind {
                        'r' => (0, pass.rise),
                        't' => (1, Some(pass.transit)),
                        _ => (2, pass.set),
                    };
                    let got =
                        got.unwrap_or_else(|| panic!("{body:?} at {site_name}: no '{kind}' near {}", fmt_utc(jd)));
                    // Horizons flags the first tabulated minute after the event: expect to be 0 to 60 s early
                    let early = (jd - got) * 86_400.0;
                    worst[i] = worst[i].max((early - 30.0).abs());
                    n += 1;
                }
            }
        }
        println!(
            "{:<8} {n:3} events: rise within {:.1} s, transit {:.1} s, set {:.1} s of the middle of Horizons' minute",
            body.name(),
            worst[0],
            worst[1],
            worst[2]
        );
        assert!(n >= 60, "{body:?}: only {n} events");
        // inside the minute is 30 s from its middle; the worst measured is 31.3 s
        assert!(worst.iter().all(|w| *w < 32.0), "{body:?}: {worst:?}");
    }
}

#[test]
fn refraction_matches_horizons() {
    // the Sun through the longest day at Greenwich: Horizons' refracted elevation minus its airless one,
    // against nebo's model at the same airless elevation
    let airless = table("refraction_sun_greenwich_airless");
    let refracted = table("refraction_sun_greenwich_refracted");
    let mut worst: f64 = 0.0;
    for (a, r) in airless.iter().zip(&refracted) {
        let (h, h_app) = (num(a, "Elevation_(a-app)"), num(r, "Elevation_(r-app)"));
        if h > 0.0 {
            let d = (refraction(h.to_radians()).to_degrees() - (h_app - h)) * 60.0;
            worst = worst.max(d.abs());
        }
    }
    println!("refraction above the horizon: within {worst:.3} arcmin of Horizons");
    assert!(worst < 0.05, "{worst}");
}

#[test]
fn stars_match_erfa() {
    // 120 of nebo's stars (the 60 brightest, 52 at random, 8 fast or awkward ones) through ERFA's
    // IAU 2006/2000A chain: the price of the lean precession and nutation, and a check of the catalogue decoding
    use nebo::catalog::STARS;
    use nebo::objects::Object;
    let text =
        std::fs::read_to_string(format!("{}/tests/fixtures/stars_erfa.csv", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut worst: Vec<(f64, f64)> = Vec::new(); // per instant: (JD, arcsec)
    let mut sky: Option<(f64, &str, Sky)> = None;
    let mut rows = 0;
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let (index, hip, jd): (usize, u32, f64) = (f[0].parse().unwrap(), f[1].parse().unwrap(), f[2].parse().unwrap());
        if !matches!(&sky, Some((j, s, _)) if *j == jd && *s == f[3]) {
            let (_, lat, lon, elev) = SITES.iter().find(|s| s.0 == f[3]).unwrap();
            sky = Some((jd, f[3], Sky::new(jd, Site::from_deg(*lat, *lon, *elev))));
        }
        let sky = &sky.as_ref().unwrap().2;
        let star = &STARS[index];
        assert_eq!(star.hip, hip, "the fixture is for another stars.bin: rerun tools/star_oracle.py");
        // the app's own path: what the screen draws and the info line prints, proper motion included
        let object = Object::Star(index as u32);
        let got = object.enu(sky);
        assert!(sep(sky.fixed(object.j2000(sky)), got) < 1e-12, "the info line and the screen disagree");
        let want = enu(f[4].parse::<f64>().unwrap().to_radians(), f[5].parse::<f64>().unwrap().to_radians());
        let err = arcsec(sep(got, want));
        match worst.last_mut() {
            Some((j, w)) if *j == jd => *w = w.max(err),
            _ => worst.push((jd, err)),
        }
        rows += 1;
    }
    assert_eq!(rows, 2520);
    println!("\nstars against ERFA (IAU 2006/2000A), 120 stars x 3 sites, worst alt/az error per instant\n");
    for (jd, w) in &worst {
        println!("{}  {w:.2} arcsec", &fmt_utc(*jd)[..10]);
    }
    // measured: 0.37 arcsec
    assert!(worst.iter().all(|(_, w)| *w < 0.6), "{worst:?}");
}

#[test]
fn fast_stars_drift_by_what_the_page_says() {
    // the same ERFA chain, now with the parallax and radial velocity of the eight awkward stars: nebo carries
    // neither, so a nearby star that is approaching (and so speeding up across the sky) slowly leaves it behind
    use nebo::catalog::STARS;
    use nebo::objects::Object;
    let text =
        std::fs::read_to_string(format!("{}/tests/fixtures/fast_stars_erfa.csv", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut worst: Vec<(usize, f64, f64, f64)> = Vec::new(); // (star, worst arcsec, its JD, arcsec in 2026)
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let (index, jd): (usize, f64) = (f[0].parse().unwrap(), f[2].parse().unwrap());
        let (_, lat, lon, elev) = SITES.iter().find(|s| s.0 == f[3]).unwrap();
        let sky = Sky::new(jd, Site::from_deg(*lat, *lon, *elev));
        let got = Object::Star(index as u32).enu(&sky);
        let want = enu(f[4].parse::<f64>().unwrap().to_radians(), f[5].parse::<f64>().unwrap().to_radians());
        let err = arcsec(sep(got, want));
        if !worst.iter().any(|w| w.0 == index) {
            worst.push((index, 0.0, jd, 0.0));
        }
        let w = worst.iter_mut().find(|w| w.0 == index).unwrap();
        if err > w.1 {
            (w.1, w.2) = (err, jd);
        }
        if (jd - jd_from_ymd(2026, 12, 1.0)).abs() < 1.0 {
            w.3 = w.3.max(err);
        }
    }
    assert_eq!(worst.len(), 8);
    println!("\nstars with parallax and radial velocity (ERFA) against nebo's straight-line motion, 1950-2100\n");
    worst.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (index, err, jd, now) in &worst {
        println!(
            "{:<16} {err:5.2} arcsec in {}, {now:.2} in 2026",
            Object::Star(*index as u32).name(&Sky::new(J2000, Site::from_deg(0.0, 0.0, 0.0))),
            &fmt_utc(*jd)[..4]
        );
    }
    // docs/accuracy.md quotes these: Barnard's star 6 arcsec by 2100, half an arcsecond today; nothing worse
    // among these eight. Pairs in orbit (alpha Centauri above all) are worse, and are not in this table.
    let barnard = worst.iter().find(|w| STARS[w.0].hip == 87937).unwrap();
    assert!((5.5..7.5).contains(&barnard.1) && (0.3..0.8).contains(&barnard.3), "{barnard:?}");
    assert!(worst.iter().all(|w| w.1 <= barnard.1));
}

/// Alpha Centauri B from A, (east, north) in arcsec, at a calendar year: the visual orbit of Akeson et al.
/// (2021, AJ 162, 14).
fn alpha_cen_orbit(year: f64) -> [f64; 2] {
    let (period, a, e, t_peri) = (79.762, 17.493, 0.51947, 1875.66);
    let (i, node, peri) = (79.243f64.to_radians(), 205.073f64.to_radians(), 231.519f64.to_radians());
    let m = TAU * ((year - t_peri) / period).rem_euclid(1.0);
    let ea = (0..60).fold(m, |ea, _| m + e * ea.sin()); // Kepler's equation
    let (x, y) = (ea.cos() - e, (1.0 - e * e).sqrt() * ea.sin());
    let north = x * (peri.cos() * node.cos() - peri.sin() * node.sin() * i.cos())
        - y * (peri.sin() * node.cos() + peri.cos() * node.sin() * i.cos());
    let east = x * (peri.cos() * node.sin() + peri.sin() * node.cos() * i.cos())
        - y * (peri.sin() * node.sin() - peri.cos() * node.cos() * i.cos());
    [a * east, a * north]
}

#[test]
fn alpha_centauri_is_a_pair_in_orbit() {
    // Hipparcos caught the two mid-orbit, so each one's proper motion includes its orbital velocity of 1991,
    // and nebo keeps both on those straight lines. What that costs, with no barycentre needed: where nebo
    // puts B from A, against the orbit.
    use nebo::catalog::STARS;
    let star = |hip| STARS.iter().find(|s| s.hip == hip).unwrap();
    let (a, b) = (star(71683), star(71681));
    let nebo = |year: f64| {
        let (pa, pb) = (a.at(year - 2000.0), b.at(year - 2000.0));
        let east = unit(cross([0.0, 0.0, 1.0], pa));
        let d = sub(pb, pa);
        [arcsec(dot(d, east)), arcsec(dot(d, cross(pa, east)))]
    };
    let polar = |v: [f64; 2]| (v[0].hypot(v[1]), v[0].atan2(v[1]).to_degrees().rem_euclid(360.0));
    let off = |year: f64| {
        let (n, o) = (nebo(year), alpha_cen_orbit(year));
        (n[0] - o[0]).hypot(n[1] - o[1])
    };
    println!("\nalpha Centauri B from A: nebo's two straight lines against the orbit (Akeson et al. 2021)\n");
    for year in [1950.0, 1975.0, 1991.25, 2000.0, 2026.92, 2050.0, 2075.0, 2100.0] {
        let ((sn, pn), (so, po)) = (polar(nebo(year)), polar(alpha_cen_orbit(year)));
        println!(
            "{year:7.2}  nebo {sn:5.1} arcsec at {pn:3.0} deg   orbit {so:5.1} at {po:3.0}   apart {:5.1}",
            off(year)
        );
    }
    // the orbit and the catalogue agree when Hipparcos looked, which checks the elements as typed
    assert!(off(1991.25) < 0.3, "{}", off(1991.25));
    // docs/accuracy.md quotes these: 17 arcsec in 2026, 43 in 1950, under 30 for the rest of the range
    assert!((16.0..19.0).contains(&off(2026.92)), "{}", off(2026.92));
    assert!((40.0..46.0).contains(&off(1950.0)), "{}", off(1950.0));
    assert!((1975..=2100).all(|y| off(y as f64) < 30.0));
}
