//! The traffic layer against its referees. Satellites: Skyfield on the same frozen element sets
//! (`tools/sat_oracle.py`). The fixtures are in the repository: no network, no Python.
//!
//!     cargo test --test traffic -- --nocapture      # prints the numbers quoted in docs/accuracy.md

mod common;

use common::{arcsec, num, table};
use nebo::astro::*;
use nebo::ephem::Sky;
use nebo::sats::{self, Lookout, Sat};
use nebo::store::Store;
use nebo::traffic::{load_rocks, plain};
use std::f64::consts::TAU;

const SITES: [(&str, f64, f64, f64); 4] = [
    ("greenwich", 51.4769, 0.0, 46.0),
    ("kittpeak", 31.9583, -111.5967, 2096.0),
    ("paranal", -24.6272, -70.4042, 2635.0),
    ("lapalma", 28.7606, -17.8816, 2396.0),
];

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/traffic/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn site(name: &str) -> Site {
    let (_, lat, lon, elev) = SITES.iter().find(|s| s.0 == name).unwrap();
    Site::from_deg(*lat, *lon, *elev)
}

fn frozen() -> Vec<Sat> {
    sats::parse(&fixture("gp.csv")).unwrap()
}

/// 0h UTC of 2026-12-01: the tables count seconds from here.
fn t0() -> f64 {
    jd_from_ymd(2026, 12, 1.0)
}

#[test]
fn satellites_match_skyfield() {
    let sats = frozen();
    assert_eq!(sats.len(), 195);
    // [separation in arcsec, range in km] for the low ones and the high ones, then as run (UT1 not known)
    let (mut low, mut high, mut as_run) = ([0.0f64; 2], [0.0f64; 2], 0.0f64);
    let (mut rows, mut shadow_disagreements, mut in_shadow) = (0, Vec::new(), 0);
    for line in fixture("sats_sky.csv").lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let num = |i: usize| f[i].parse::<f64>().unwrap();
        let sat = sats.iter().find(|s| s.id == num(0) as u32).unwrap();
        let jd = t0() + num(1) / 86_400.0;
        let sky = Sky::new(jd, site(f[2]));
        let place = Lookout::new(&sky).place(sat);
        let want = enu(num(3).to_radians(), num(4).to_radians());
        let worst = if sat.revs > 6.0 { &mut low } else { &mut high };
        worst[0] = worst[0].max(arcsec(sep(place.enu, want)));
        worst[1] = worst[1].max((place.range as f64 - num(5)).abs());
        as_run = as_run.max(arcsec(sep(place.enu, enu(num(7).to_radians(), num(8).to_radians()))));
        in_shadow += (f[6] == "0") as usize;
        if place.sunlit != (f[6] == "1") {
            shadow_disagreements.push((sat.name.clone(), num(1)));
        }
        rows += 1;
    }
    println!("\nsatellites against Skyfield: {rows} rows, 195 satellites x 3 sites, 2026-12-01\n");
    println!("low orbits:  direction {:.2} arcsec, range {:.3} km", low[0], low[1]);
    println!("high orbits: direction {:.2} arcsec, range {:.3} km (GPS, geostationary)", high[0], high[1]);
    println!("as run, against Skyfield with the UT1 of its built-in table (UT1-UTC = +0.085 s): {as_run:.1} arcsec");
    println!(
        "sunlit or not: {} of {rows} disagree ({in_shadow} in shadow): {shadow_disagreements:?}",
        shadow_disagreements.len()
    );
    assert_eq!(rows, 2793);
    // the two run the same SGP4 on the same elements: what is left is the turn of the Earth and arithmetic
    assert!(low[0] < 0.25 && high[0] < 0.05 && low[1] < 0.005 && high[1] < 0.005, "{low:?} {high:?}");
    assert!(shadow_disagreements.is_empty(), "{shadow_disagreements:?}");
    // 0.085 s of Earth's turn moves the site 40 m: 20 arcsec for something 400 km overhead (Horizons has
    // UT1-UTC = -0.089 s for that week: the same size the other way)
    assert!(as_run < 35.0, "{as_run}");
}

#[test]
fn passes_match_skyfield() {
    // the ISS, Tiangong and Hubble above 10 degrees from three sites over three days
    let sats = frozen();
    let (mut worst, mut worst_alt, mut n) = ([0.0f64; 3], 0.0f64, 0);
    let mut found: std::collections::HashMap<(u32, String), Vec<sats::SatPass>> = Default::default();
    for line in fixture("sats_passes.csv").lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let (id, seconds, el): (u32, f64, f64) = (f[0].parse().unwrap(), f[3].parse().unwrap(), f[4].parse().unwrap());
        let passes = found.entry((id, f[1].to_string())).or_insert_with(|| {
            let sat = sats.iter().find(|s| s.id == id).unwrap();
            sats::passes(sat, &site(f[1]), t0() - 0.05, 3.1, 10f64.to_radians())
        });
        let (kind, time): (usize, fn(&sats::SatPass) -> f64) = match f[2] {
            "rise" => (0, |p| p.rise),
            "culminate" => (1, |p| p.peak),
            _ => (2, |p| p.set),
        };
        let off = |p: &sats::SatPass| ((time(p) - t0()) * 86_400.0 - seconds).abs();
        let nearest = passes.iter().min_by(|a, b| off(a).total_cmp(&off(b))).expect("no passes at all");
        worst[kind] = worst[kind].max(off(nearest));
        if kind == 1 {
            worst_alt = worst_alt.max((nearest.max_alt.to_degrees() - el).abs());
        }
        n += 1;
    }
    println!(
        "\npasses against Skyfield: {n} events; rise within {:.2} s, culmination {:.2} s, set {:.2} s; top within {:.4} degrees",
        worst[0], worst[1], worst[2], worst_alt
    );
    assert_eq!(n, 300);
    assert!(worst.iter().all(|w| *w < 0.6) && worst_alt < 0.003, "{worst:?} {worst_alt}");
}

#[test]
fn rocks_match_horizons() {
    // The week's list and the tracks as nebo cached them (a copy of the fixtures is that cache, offline),
    // against Horizons observer tables for the same objects: fifteen instants from two days before the
    // closest approach to two days after, three sites. As for the planets, twice: with the UT1 that Horizons
    // used handed to nebo, and as run.
    let (store, folder) = common::frozen_cache("traffic-horizons");
    println!("\nrocks against JPL Horizons, 15 instants x 3 sites each (arcsec; range as a fraction)\n");
    for (file, name, ca) in [
        ("clipper", "Europa Clipper", 2_461_378.343_19),
        ("2026wj4", "2026 WJ4", 2_461_374.598_61),
        ("2026wk1", "2026 WK1", 2_461_378.029_86),
    ] {
        let mut rocks = Vec::new();
        load_rocks(&store, ca, &|_| false, &mut |list| rocks = list);
        let rock =
            rocks.iter().find(|r| plain(&r.name) == plain(name)).unwrap_or_else(|| panic!("{name} is not on the list"));
        assert!((rock.ca - ca).abs() < 2e-3 && !rock.track.is_empty(), "{name}: {} nodes", rock.track.len());
        // [alt/az given UT1, alt/az as run, astrometric RA/Dec, range]
        let mut worst = [0.0f64; 4];
        for site_name in ["greenwich", "kittpeak", "lapalma"] {
            let site = site(site_name);
            let rows = table(&format!("traffic/obs_{file}_{site_name}.txt"));
            assert_eq!(rows.len(), 15);
            for row in rows {
                let jd = num(&row, "Date_________JDUT");
                let want = enu(num(&row, "Azimuth_(a-app)").to_radians(), num(&row, "Elevation_(a-app)").to_radians());
                let as_run = Sky::new(jd, site);
                let last = num(&row, "L_Ap_Sid_Time") / 24.0 * TAU;
                let d_last = (last - as_run.epoch.last(&site) + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
                let dut1 = d_last / (TAU * 1.002_737_81) * 86_400.0;
                let sky = Sky::at(Epoch::with_delta_t(jd + dut1 / 86_400.0, num(&row, "TDB-UT") - dut1), site);
                let (dir, range) = rock.look(&sky, 0.0).unwrap();
                worst[0] = worst[0].max(arcsec(sep(sky.fixed(dir), want)));
                let (dir_run, _) = rock.look(&as_run, 0.0).unwrap();
                worst[1] = worst[1].max(arcsec(sep(as_run.fixed(dir_run), want)));
                let astrometric =
                    from_sph(num(&row, "R.A.___(ICRF)").to_radians(), num(&row, "DEC____(ICRF)").to_radians());
                worst[2] = worst[2].max(arcsec(sep(dir, astrometric)));
                worst[3] = worst[3].max((range / (num(&row, "delta") * AU_KM) - 1.0).abs());
            }
        }
        println!(
            "{name:<15} {:3} nodes   alt/az given UT1 {:6.2}   as run {:6.2}   J2000 RA/Dec {:6.2}   range {:.0e}",
            rock.track.len(),
            worst[0],
            worst[1],
            worst[2],
            worst[3]
        );
        // about one and a half times the worst measured (0.55, 1.84, 0.52 arcsec, 2e-6)
        assert!(worst[0] < 0.85 && worst[1] < 2.8 && worst[2] < 0.8 && worst[3] < 3e-6, "{name}: {worst:?}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn nobody_above_the_horizon_is_missed_between_sweeps() {
    // The atlas moves only the satellites near the horizon and an eighth of the others each frame. Four
    // frames a second in real time; then from another place (a frame later: everybody has to be moved at
    // once) at twenty and sixty times the speed; then with 40 s between frames, which a round of eight
    // frames may not span, since a satellite climbs the six degrees to the horizon in 90 s. At every frame
    // whoever is up is exactly where a fresh computation of everything puts it.
    use nebo::traffic::{SatSet, Traffic};
    let set = || SatSet::new(&[(fixture("gp.csv"), std::time::SystemTime::UNIX_EPOCH)]);
    let mut rolling = Traffic::default();
    rolling.set_sats(set());
    let (mut jd, mut frames, mut most) = (t0() + 0.7, 0, 0);
    for (step, place) in [(0.25, "kittpeak"), (5.0, "paranal"), (15.0, "paranal"), (40.0, "kittpeak")] {
        for _ in 0..1200 {
            let sky = Sky::new(jd, site(place));
            let now = rolling.now(&sky, true, false);
            let mut fresh = Traffic::default();
            fresh.set_sats(set());
            let all = fresh.now(&sky, true, false);
            assert_eq!(now.up, all.up, "at frame {frames}");
            for (a, b) in now.places.iter().zip(&all.places).filter(|(_, b)| b.up()) {
                assert!(sep(a.enu, b.enu) < 1e-12 && a.sunlit == b.sunlit, "at frame {frames}");
            }
            (jd, frames, most) = (jd + step / 86_400.0, frames + 1, most.max(all.up));
        }
    }
    println!("\n{frames} frames, up to {most} of 195 satellites above the horizon: none missed");
    assert!(most > 5);
}

#[test]
fn traffic_is_found_by_the_names_people_type() {
    use nebo::objects::{Object, search_all};
    use nebo::traffic::{SatSet, Traffic};
    let mut traffic = Traffic::default();
    traffic.set_sats(SatSet::new(&[(fixture("gp.csv"), std::time::SystemTime::UNIX_EPOCH)]));
    let (store, folder) = common::frozen_cache("traffic-names");
    load_rocks(&store, t0() + 2.8, &|_| false, &mut |rocks| traffic.set_rocks(rocks));
    std::fs::remove_dir_all(folder).unwrap();
    let mut sky = Sky::new(t0() + 2.8, site("lapalma"));
    sky.traffic = Some(traffic.now(&sky, true, true));
    let first = |q: &str| search_all(q, 5, &sky).first().map_or("nothing".to_string(), |o| o.name(&sky));
    assert_eq!(first("iss"), "ISS");
    assert_eq!(first("ISS (ZARYA)"), "ISS");
    assert_eq!(first("25544"), "ISS");
    assert_eq!(first("space station"), "ISS");
    assert_eq!(first("tiangong"), "Tiangong");
    assert_eq!(first("hubble"), "Hubble");
    assert_eq!(first("hst"), "Hubble");
    assert_eq!(first("clipper"), "Europa Clipper");
    assert_eq!(first("2026 wk1"), "2026 WK1");
    assert_eq!(first("2026wz4"), "2026 WZ4");
    assert_eq!(first("2026 WJ4"), "nothing"); // it went by on 30 November: more than half a week ago
    // a Starlink of last month's launches by name, by name without the hyphen, and by its six-digit number
    let starlink = sky.traffic.as_ref().unwrap().sats.sats.iter().find(|s| s.name.starts_with("STARLINK")).unwrap();
    assert!(starlink.id > 99_999, "{}", starlink.id);
    assert_eq!(first(&starlink.name), starlink.name);
    assert_eq!(first(&starlink.name.replace('-', " ").to_lowercase()), starlink.name);
    assert_eq!(first(&starlink.id.to_string()), starlink.name);
    // the beginning of a name counts for more than the same letters in the middle of one: "GPS" begins two
    // names here; "goes" is inside two ("EWS-G3 (GOES 14)") and begins none; two letters are only a beginning
    let sats = &sky.traffic.as_ref().unwrap().sats;
    let ranks = |q: &str| sats.search(q).iter().map(|hit| hit.0).collect::<Vec<u8>>();
    assert_eq!((ranks("gps"), ranks("goes"), ranks("sz")), (vec![1, 1], vec![2, 2], vec![1]));
    // the fixed sky still comes first where both match, and nonsense finds nothing
    assert_eq!(first("vega"), "Vega");
    assert_eq!(first("jupiter"), "Jupiter");
    assert_eq!(first("zzzz"), "nothing");
    // a satellite the sky does not carry is somewhere underfoot, not at the screen's centre
    assert!(Object::Sat(1).enu(&sky)[2] < 0.0 && Object::Rock(999).enu(&sky)[2] < 0.0);
    assert_eq!(Object::Sat(1).name(&sky), "satellite 1");
}

#[test]
fn the_tail_is_where_it_was_ten_seconds_ago() {
    // the tail is drawn from the place of ten seconds earlier, seen from the site as it stood then
    let sats = frozen();
    let jd = t0() + 0.8;
    let now = Lookout::new(&Sky::new(jd, site("kittpeak")));
    let then = Lookout::new(&Sky::new(jd - 10.0 / 86_400.0, site("kittpeak")));
    let mut worst = 0.0f64;
    for sat in &sats {
        worst = worst.max(arcsec(sep(now.place(sat).was, then.place(sat).enu)));
    }
    assert!(worst < 0.5, "{worst}"); // the two Julian dates are 40 microseconds apart in their last digit
}

#[test]
fn a_pass_can_be_seen_when_the_satellite_is_lit_and_the_sky_is_dark() {
    // every pass of the three named satellites in three days, three sites: `visible` against the two
    // conditions worked out again here; and all three kinds of pass occur, or the test proves nothing
    let sats = frozen();
    let (mut seen, mut by_day, mut in_shadow) = (0, 0, 0);
    for id in [25544, 48274, 20580] {
        let sat = sats.iter().find(|s| s.id == id).unwrap();
        for name in ["greenwich", "kittpeak", "paranal"] {
            for pass in sats::passes(sat, &site(name), t0(), 3.0, 10f64.to_radians()) {
                let sky = Sky::new(pass.peak, site(name));
                let lit = Lookout::new(&sky).place(sat).sunlit;
                let dark = az_alt(sky.body(nebo::ephem::Body::Sun)).1 < -6f64.to_radians();
                assert_eq!(pass.visible, lit && dark, "{id} from {name} at {}", fmt_utc(pass.peak));
                (seen, by_day, in_shadow) =
                    (seen + (lit && dark) as u32, by_day + !dark as u32, in_shadow + !lit as u32);
            }
        }
    }
    println!("\npasses: {seen} that can be seen, {by_day} by day or in twilight, {in_shadow} in the Earth's shadow");
    assert!(seen > 5 && by_day > 5 && in_shadow > 5);
}

#[test]
fn the_sky_is_dark_when_the_sun_is_six_degrees_down() {
    use nebo::traffic::{SatSet, Traffic};
    let mut traffic = Traffic::default();
    traffic.set_sats(SatSet::new(&[(fixture("gp.csv"), std::time::SystemTime::UNIX_EPOCH)]));
    let (mut dark, mut light, mut twilight) = (0, 0, 0);
    for minute in (0..1440).step_by(3) {
        let sky = Sky::new(t0() + minute as f64 / 1440.0, site("greenwich"));
        let sun = az_alt(sky.body(nebo::ephem::Body::Sun)).1.to_degrees();
        let now = traffic.now(&sky, true, false);
        assert_eq!(now.dark, sun < -6.0, "Sun at {sun:.2}");
        (dark, light, twilight) =
            (dark + now.dark as u32, light + !now.dark as u32, twilight + (sun < 0.0 && !now.dark) as u32);
        // and the count is of those above the horizon that are lit, whatever the sky
        assert_eq!(now.lit, now.places.iter().filter(|p| p.up() && p.sunlit).count());
    }
    assert!(dark > 100 && light > 100 && twilight > 5, "{dark} {light} {twilight}");
}

#[test]
fn passes_under_way_and_passes_without_end() {
    let sats = frozen();
    let find = |name: &str| sats.iter().find(|s| s.name.contains(name)).unwrap();
    let ten = 10f64.to_radians();
    // a geostationary satellite from underneath: one pass, which neither began nor ends
    let under = Site::from_deg(0.0, 61.0, 0.0);
    let goes = sats::passes(find("GOES 14"), &under, t0(), 1.0, ten);
    assert_eq!(goes.len(), 1);
    assert!(goes[0].rise == f64::NEG_INFINITY && goes[0].set == f64::INFINITY && goes[0].max_alt.to_degrees() > 80.0);
    // and from the other side of the Earth: none
    assert!(sats::passes(find("GOES 14"), &Site::from_deg(0.0, -119.0, 0.0), t0(), 1.0, ten).is_empty());
    // a GPS satellite is up for hours: a search begun in the middle of a pass reports it, with its true end
    let gps = sats.iter().find(|s| (1.9..2.1).contains(&s.revs)).unwrap();
    let whole = sats::passes(gps, &site("greenwich"), t0(), 2.0, ten);
    let long = whole.iter().find(|p| p.rise.is_finite() && p.set - p.rise > 2.0 / 24.0).expect("no long pass");
    let middle = (long.rise + long.set) / 2.0;
    let from_the_middle = sats::passes(gps, &site("greenwich"), middle, 1.0, ten);
    assert!(from_the_middle[0].rise == f64::NEG_INFINITY && (from_the_middle[0].set - long.set).abs() < 1e-6);
    // the station, searched from the middle of one of its ten-minute passes
    let iss = find("ISS (ZARYA)");
    let pass = sats::passes(iss, &site("greenwich"), t0(), 1.0, ten)[0];
    let again = sats::passes(iss, &site("greenwich"), pass.peak, 1.0, ten);
    assert!(again[0].rise == f64::NEG_INFINITY && (again[0].set - pass.set).abs() < 1e-6 && again.len() > 1);
    // two weeks from its epoch a satellite has no place, and no passes
    assert!(iss.teme(iss.epoch + 13.9).is_some() && iss.teme(iss.epoch + 14.1).is_none());
    assert!(iss.teme(iss.epoch - 14.1).is_none());
    assert!(sats::passes(iss, &site("greenwich"), iss.epoch + 20.0, 1.0, ten).is_empty());
    let late = Sky::new(iss.epoch + 20.0, site("greenwich"));
    assert!(!Lookout::new(&late).place(iss).known() && !Lookout::new(&late).place(iss).up());
}

#[test]
fn the_weeks_asked_for_cover_the_days_shown() {
    use nebo::traffic::weeks;
    // block k is JD 7k + 0.5 to 7k + 7.5 (midnight to midnight, as the dates of the request are): every
    // instant within three and a half days of the date on the screen is in one of the two blocks asked for
    for step in 0..2000 {
        let jd = 2_461_370.0 + step as f64 * 0.013;
        let [first, last] = weeks(jd);
        assert!(last - first <= 1);
        for t in [jd - 3.5, jd - 1.0, jd, jd + 2.0, jd + 3.4999] {
            let block = ((t - 0.5) / 7.0).floor() as i64;
            assert!((first..=last).contains(&block), "{t} is not in the weeks of {jd}");
        }
    }
    // a rock on the lists is shown for exactly the seven days around its closest approach
    let (store, folder) = common::frozen_cache("traffic-weeks");
    let ca = 2_461_378.029_3; // 2026 WK1
    for (offset, listed) in [(-3.6, false), (-3.4, true), (0.0, true), (3.4, true), (3.6, false)] {
        let mut rocks = Vec::new();
        load_rocks(&store, ca + offset, &|_| false, &mut |list| rocks = list);
        assert_eq!(rocks.iter().any(|r| r.name == "2026 WK1"), listed, "{offset} days from its closest approach");
        let mut names: Vec<&str> = rocks.iter().map(|r| r.name.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), rocks.len(), "a rock twice on the list");
    }
    // a date JPL's list does not reach asks for nothing and lists nothing but the built-in flybys
    let mut rocks = vec![];
    load_rocks(&store, jd_from_ymd(12_000, 3, 1.0), &|_| panic!("asked"), &mut |list| rocks = list);
    assert!(rocks.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

/// A server that is silent, or in trouble, is not asked for the next thing and the next. JPL wants a client
/// to back off, CelesTrak wants one that gets anything but the data to stop asking.
#[cfg(unix)]
#[test]
fn a_server_in_trouble_is_left_alone() {
    use nebo::traffic::{SatSet, Set};
    use std::os::unix::fs::PermissionsExt;
    // the lists of the week, no tracks, no element sets; and a curl of the test's own that writes down what
    // it is asked and then does as `end` says
    let (cached, folder) = common::frozen_cache("traffic-backoff");
    for file in std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()) {
        if !file.file_name().unwrap().to_str().unwrap().starts_with("cad-") {
            std::fs::remove_file(file).unwrap();
        }
    }
    let (curl, calls) = (folder.join("curl"), folder.join("calls"));
    let online = Store { offline: false, curl: curl.to_str().unwrap().to_string().leak(), ..cached };
    let asked = |end: &str, of: &str, ask: &dyn Fn()| {
        let _ = std::fs::remove_file(&calls);
        std::fs::write(&curl, format!("#!/bin/sh\necho \"$@\" >> '{}'\n{end}\n", calls.display())).unwrap();
        std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
        ask();
        std::fs::read_to_string(&calls).unwrap_or_default().lines().filter(|l| l.contains(of)).count()
    };
    // the rocks of the evening of 3 December, whose weeks are lists 351624 and 351625; and how many are listed
    let listed = std::cell::Cell::new(0);
    let rocks = |fetch: &dyn Fn(&nebo::rocks::Rock) -> bool| {
        load_rocks(&online, t0() + 2.8, fetch, &mut |list| listed.set(list.len()))
    };
    let horizons = || std::fs::read_to_string(&calls).unwrap_or_default().matches("horizons.api").count();
    // Horizons: ten on the list that evening, none with a track. No answer to the first, and that is all
    // that is asked
    assert_eq!(asked("exit 7", "horizons.api", &|| rocks(&|_| true)), 1);
    // a quarter of an hour has not passed: the first is not asked for again, the second is, and no third
    assert_eq!(asked("printf 503", "horizons.api", &|| rocks(&|_| true)), 1);
    // refused (4xx) is an answer about that one: the next one wanted is asked for too
    let two = |rock: &nebo::rocks::Rock| rock.name.ends_with("WY4") || rock.name.ends_with("WK1");
    assert_eq!(asked("printf 404", "horizons.api", &|| rocks(&two)), 2);
    // "too many requests" is about all of them
    assert_eq!(asked("printf 429", "horizons.api", &|| rocks(&|_| true)), 1);
    // every one of those said who was asking and wanted the answer compressed; a curl that cannot do that
    // (it says so with exit code 2, having asked nobody) is run a second time without
    let lame = "case \"$*\" in *--compressed*) exit 2;; esac; printf 404";
    let other = |rock: &nebo::rocks::Rock| rock.name.ends_with("WN5");
    assert_eq!(asked(lame, "horizons.api", &|| rocks(&other)), 2);
    let log = std::fs::read_to_string(&calls).unwrap();
    let name = format!(" -A {} --max-time ", nebo::store::USER_AGENT);
    assert!(log.lines().all(|call| call.contains(&name)) && log.matches("--compressed").count() == 1, "{log}");
    // The lists of close approaches themselves. The first week's is gone from the cache and gets no
    // answer: the second week's is still read (nine rocks and Clipper), and JPL is asked for nothing more
    // just then, not even a track, though every one is wanted
    std::fs::remove_file(folder.join("cad-351624.json")).unwrap();
    assert_eq!(asked("exit 7", "cad.api", &|| rocks(&|_| true)), 1);
    assert_eq!((listed.get(), horizons()), (10, 0));
    // nor while the note of that silence is fresh; a quarter of an hour on, the list is asked for again
    assert_eq!(asked("exit 7", "cad.api", &|| rocks(&|_| true)), 0);
    assert_eq!((listed.get(), horizons()), (10, 0));
    common::fetched(&folder.join("cad-351624.json.tried"), 20);
    assert_eq!(asked("exit 7", "cad.api", &|| rocks(&|_| false)), 1);
    // with neither list in the cache: a refusal of the first (404) is an answer about that list, and the
    // second is asked for; no answer to the first, and it is not
    let forget_the_lists = || {
        for file in std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()) {
            if file.file_name().unwrap().to_str().unwrap().starts_with("cad-") {
                std::fs::remove_file(file).unwrap();
            }
        }
    };
    forget_the_lists();
    assert_eq!(asked("printf 404", "cad.api", &|| rocks(&|_| false)), 2);
    forget_the_lists();
    assert_eq!(asked("exit 7", "cad.api", &|| rocks(&|_| false)), 1);
    assert_eq!(listed.get(), 1); // Clipper, which is written into nebo

    // CelesTrak: the three lists of the biggest set, the second of them in the cache. The first is refused
    // and the third is not asked for; the second is still read, and what there is of the set is shown
    std::fs::copy(
        format!("{}/tests/fixtures/traffic/gp.csv", env!("CARGO_MANIFEST_DIR")),
        folder.join("gp-visual.csv"),
    )
    .unwrap();
    let sats = || {
        let part = SatSet::load(&online, Set::Active).expect("the cached list was dropped after another failed");
        assert!(!part.complete && part.sats.len() == 195);
    };
    assert_eq!(asked("printf 403", "gp.php", &sats), 1);
    // nothing is asked while that refusal stands; two hours on, the refused list is asked for again
    assert_eq!(asked("printf 403", "gp.php", &sats), 0);
    common::fetched(&folder.join("gp-stations.csv.tried"), 125);
    assert_eq!(asked("printf 403", "gp.php", &sats), 1);
    std::fs::remove_dir_all(folder).unwrap();
}

/// An app with a worker on a copy of the fixtures laid out as a cache (offline: nothing is ever fetched).
fn app_with_worker(name: &str, jd: f64) -> (nebo::app::App, std::path::PathBuf) {
    use nebo::location::{Location, Source};
    let (store, cache) = common::frozen_cache(&format!("traffic-{name}"));
    let la_palma = Location { site: site("lapalma"), name: "La Palma".into(), source: Source::Flags };
    let mut app = nebo::app::App::new(la_palma, jd, 0.0, nebo::render::Palette::Mono);
    app.local_time = false;
    app.feed = Some(nebo::traffic::Feed::start(store));
    (app, cache)
}

#[test]
fn the_top_line_says_why_the_satellites_are_not_there() {
    // offline, with the worker still at the cache: it is reading, and nobody is being asked
    let (mut app, cache) = app_with_worker("wording", jd_now());
    app.poll();
    assert!(screen(&mut app).contains("reading the bright set"));
    settle(&mut app);
    std::fs::remove_dir_all(&cache).unwrap();
    // online with nothing in the cache and (here) nothing to fetch with: it did not come, and why not is
    // more than nebo knows
    let (mut app, cache) = app_with_worker("wording-online", jd_now());
    for list in ["gp-stations.csv", "gp-visual.csv"] {
        std::fs::remove_file(cache.join(list)).unwrap();
    }
    let online = Store { root: Some(cache.clone()), offline: false, timeout: 1, curl: common::NO_CURL };
    app.feed = Some(nebo::traffic::Feed::start(online));
    settle(&mut app);
    assert!(screen(&mut app).contains("the bright set did not come: nebo will ask again"));
    std::fs::remove_dir_all(&cache).unwrap();
}

/// Polls until the worker has nothing left to do.
fn settle(app: &mut nebo::app::App) {
    for _ in 0..400 {
        app.poll();
        if app.feed.as_ref().unwrap().pending == 0 {
            app.poll();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the worker did not finish");
}

fn screen(app: &mut nebo::app::App) -> String {
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 160, 40));
    app.refresh(app.clock.now());
    app.draw(buf.area, &mut buf);
    nebo::export::text(&buf)
}

#[test]
fn the_worker_is_asked_once_and_again_only_when_the_date_moves() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    // the real clock decides whether today's elements are worth asking for: the app is set to now, the
    // fixtures are from December 2026, and the test only counts requests
    let (mut app, cache) = app_with_worker("asks", jd_now());
    let asked = |app: &nebo::app::App| app.feed.as_ref().unwrap().asked;
    settle(&mut app);
    assert_eq!(asked(&app), 2); // the satellites, and the rocks around this date
    for _ in 0..200 {
        app.poll();
    }
    assert_eq!(asked(&app), 2, "polling again asked again");
    // an hour on: the same lists serve
    app.clock.set(app.clock.now() + 1.0 / 24.0);
    settle(&mut app);
    assert_eq!(asked(&app), 2);
    // a day on: the rocks of that date are asked for (the lists are in the cache: no request goes out)
    app.clock.set(app.clock.now() + 1.0);
    settle(&mut app);
    assert_eq!(asked(&app), 3);
    // the days flying by at an hour a second and faster: nothing is asked for until the clock stops
    app.clock.set_rate(3600.0);
    app.clock.set(app.clock.now() + 30.0);
    settle(&mut app);
    assert_eq!(asked(&app), 3);
    app.clock.set_rate(0.0);
    settle(&mut app);
    assert_eq!(asked(&app), 4);
    // a date that today's elements cannot speak for: the rocks are asked for, the satellites are not
    app.on_key(KeyEvent::new(KeyCode::Char('O'), KeyModifiers::NONE)); // another set is wanted now
    settle(&mut app);
    assert_eq!(asked(&app), 4);
    app.clock.set(jd_now());
    settle(&mut app);
    assert_eq!(asked(&app), 6); // the rocks of today again, and the set that was chosen meanwhile
    // a month back is no nearer to today than a month ahead: the rocks of that date, and no satellites
    app.clock.set(jd_now() - 31.0);
    settle(&mut app);
    assert_eq!(asked(&app), 7);
    app.on_key(KeyEvent::new(KeyCode::Char('O'), KeyModifiers::NONE));
    settle(&mut app);
    assert_eq!(asked(&app), 7);
    app.clock.set(jd_now());
    settle(&mut app);
    assert_eq!(asked(&app), 9);
    // with the layers off nothing is asked for at all
    for key in ['o', 'r'] {
        app.on_key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
    }
    app.clock.set(app.clock.now() + 2.0);
    settle(&mut app);
    assert_eq!(asked(&app), 9);
    std::fs::remove_dir_all(&cache).unwrap();
}

#[test]
fn the_list_of_rocks_follows_the_date_on_the_screen() {
    use nebo::objects::Object;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let key = |app: &mut nebo::app::App, code| app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    // paused on 29 November: Clipper's flyby is four days off and not on the list
    let (mut app, cache) = app_with_worker("rocks", jd_from_ymd(2026, 11, 29.75));
    settle(&mut app);
    let names = |app: &nebo::app::App| app.traffic.rocks.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert!(names(&app).contains(&"2026 WJ4".to_string()) && !names(&app).contains(&"Europa Clipper".to_string()));
    // to the flyby: the list is the one of that date, with Clipper on it and WJ4 gone
    app.clock.set(2_461_378.343);
    settle(&mut app);
    assert!(names(&app).contains(&"Europa Clipper".to_string()) && !names(&app).contains(&"2026 WJ4".to_string()));
    // the week's list, opened with the layer off, turns the layer on; enter goes to the first of them
    key(&mut app, KeyCode::Char('r'));
    assert!(!app.layers.rocks);
    key(&mut app, KeyCode::Char('w'));
    assert!(app.layers.rocks);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.selected, Some(Object::Rock(_))));
    // turning the layer off lets go of the rock that was selected
    key(&mut app, KeyCode::Char('r'));
    assert_eq!(app.selected, None);
    std::fs::remove_dir_all(&cache).unwrap();
}

#[test]
fn a_selected_satellite_keeps_its_numbers_honest() {
    use nebo::objects::{Object, search_all};
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    // not through the worker (that would need today's date to be the fixtures'): the set is put in by hand
    let (mut app, cache) = app_with_worker("selected", jd_from_ymd(2026, 12, 1.0) + 19.0 / 24.0);
    app.feed = None;
    app.set_sats(
        nebo::traffic::Set::Bright,
        nebo::traffic::SatSet::new(&[(fixture("gp.csv"), std::time::SystemTime::UNIX_EPOCH)]),
    );
    app.refresh(app.clock.now());
    let place = |name: &str| nebo::location::Location {
        site: site(name),
        name: name.into(),
        source: nebo::location::Source::Flags,
    };
    app.set_location(place("greenwich"));
    let noon = jd_from_ymd(2026, 12, 1.0);
    app.clock.set(noon + 11.0 / 24.0);
    app.refresh(app.clock.now());
    let iss = search_all("iss", 1, &app.sky)[0];
    app.selected = Some(iss);
    let pass_line = |app: &mut nebo::app::App| screen(app).lines().last().unwrap().trim().to_string();
    // Skyfield has it up through 10 degrees at 11:13:45, highest (23.3 degrees) at 11:16:28, down at 11:19:11,
    // and at azimuth 173 a minute before the top: a low pass through the south, west to east
    let first = pass_line(&mut app);
    assert!(first.starts_with("next pass: 11:13 S, highest 23° SE at 11:16, down 11:19 E UTC"), "{first}");
    // during it
    app.clock.set(noon + (11.0 + 15.0 / 60.0) / 24.0);
    let during = pass_line(&mut app);
    assert!(during.starts_with("passing: highest 23° SE at 11:16, down 11:19 E UTC"), "{during}");
    // after it the line is about the next one (12:49:34 by Skyfield): a pass that is over does not stay
    app.clock.set(noon + 11.5 / 24.0);
    let later = pass_line(&mut app);
    assert!(later.starts_with("next pass: 12:49 "), "{later}");
    // from another place it is another pass
    app.set_location(place("kittpeak"));
    let elsewhere = pass_line(&mut app);
    assert!(elsewhere.contains("pass") && elsewhere != later, "{elsewhere}");
    // far below the horizon the selected one still moves every frame: its numbers are on the screen
    let where_now = |app: &nebo::app::App| az_alt(Object::Sat(25544).enu(&app.sky));
    let mut jd = (0..200)
        .map(|k| noon + 0.5 + k as f64 / 1440.0)
        .find(|jd| {
            app.refresh(*jd);
            where_now(&app).1.to_degrees() < -30.0
        })
        .expect("the station is never far below the horizon");
    app.clock.set(jd);
    for _ in 0..12 {
        let before = where_now(&app);
        jd += 0.25 / 86_400.0;
        app.refresh(jd);
        assert!(where_now(&app) != before, "the selected satellite stood still for a frame");
    }
    // two weeks on there is no position to show, and no pass
    app.clock.set(jd_from_ymd(2026, 12, 20.0));
    let stale = screen(&mut app);
    let lines: Vec<&str> = stale.lines().rev().take(2).collect();
    assert!(lines[1].contains("its elements do not reach this moment") && !lines[1].contains("az "), "{}", lines[1]);
    assert!(!lines[0].contains("pass"), "{}", lines[0]);
    // the layer goes, and the selection with it
    app.on_key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));
    assert_eq!(app.selected, None);
    std::fs::remove_dir_all(&cache).unwrap();
}

#[test]
fn a_name_from_the_command_line_is_found_when_the_worker_brings_it() {
    use nebo::objects::Object;
    // `nebo --at "europa clipper"` on an atlas whose cache is read by the worker, not by the first frame
    let (mut app, cache) = app_with_worker("wanted", jd_from_ymd(2026, 12, 3.0) + (20.0 + 12.0 / 60.0) / 24.0);
    app.wanted = Some("europa clipper".into());
    assert!(screen(&mut app).contains("looking for europa clipper"));
    settle(&mut app);
    let Some(Object::Rock(i)) = app.selected else { panic!("not selected: {:?}", app.selected) };
    assert_eq!(app.traffic.rocks[i as usize].name, "Europa Clipper");
    let (az, alt) = az_alt(app.selected.unwrap().enu(&app.sky));
    assert!((app.view.az - az).abs() < 0.01 && (app.view.alt - alt).abs() < 0.01 && app.wanted.is_none());
    // one that never comes is given up when the worker has nothing more to do, and the screen says so once
    app.wanted = Some("nostromo".into());
    app.clock.set(app.clock.now() + 1.0); // something for the worker to do
    settle(&mut app);
    assert!(app.wanted.is_none());
    assert!(screen(&mut app).contains("nothing called 'nostromo' has come"));
    app.on_key(ratatui::crossterm::event::KeyEvent::new(
        ratatui::crossterm::event::KeyCode::Char('x'),
        ratatui::crossterm::event::KeyModifiers::NONE,
    ));
    assert!(!screen(&mut app).contains("nostromo"));
    std::fs::remove_dir_all(&cache).unwrap();
}

#[test]
fn on_a_narrow_terminal_the_position_is_the_last_thing_to_go() {
    use nebo::objects::search_all;
    let (mut app, cache) = app_with_worker("narrow", jd_from_ymd(2026, 12, 3.0) + (20.0 + 12.0 / 60.0) / 24.0);
    app.set_sats(
        nebo::traffic::Set::Bright,
        nebo::traffic::SatSet::new(&[(fixture("gp.csv"), std::time::SystemTime::UNIX_EPOCH)]),
    );
    settle(&mut app);
    app.refresh(app.clock.now());
    for name in ["europa clipper", "2026 wk1", "goes 14", "iss", "hubble"] {
        let o = search_all(name, 1, &app.sky)[0];
        app.selected = Some(o);
        let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 80, 24));
        app.refresh(app.clock.now());
        app.draw(buf.area, &mut buf);
        let text = nebo::export::text(&buf);
        let line = text.lines().rev().nth(1).unwrap().trim_end();
        let alt = line.split(" alt ").nth(1).unwrap_or_else(|| panic!("{name}: no altitude in '{line}'"));
        assert!(alt.ends_with('°') || alt.ends_with("horizon"), "{name}: '{line}'");
        assert!(line.contains(" az "), "{name}: '{line}'");
    }
    std::fs::remove_dir_all(&cache).unwrap();
}
