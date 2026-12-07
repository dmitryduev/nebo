use nebo::app::{App, compass, how_far, thousands};
use nebo::astro::*;
use nebo::catalog::{FIGURES, MESSIER, STAR_NAMES, STARS};
use nebo::ephem::{Body, Sky, pass};
use nebo::location::{self, Location, Request};
use nebo::objects::{Object, names_a_fixed_thing, search, search_all};
use nebo::render::{Layers, Palette, Scene, View};
use nebo::rocks::LUNAR_DISTANCE_KM;
use nebo::sats::STALE_DAYS;
use nebo::store::Store;
use nebo::traffic::{Feed, SatSet, Set, load_rocks, plain};
use nebo::{export, render};
use ratatui::buffer::Buffer;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind, MouseEventKind};
use ratatui::crossterm::{execute, terminal};
use ratatui::layout::Rect;
use std::io::{IsTerminal, stdout};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

const USAGE: &str = "\
nebo: a sky atlas for the terminal

  nebo                          the sky, here and now
  nebo info OBJECT [--json]     where an object is and when it rises and sets (a satellite: its passes), then exit
  nebo --once                   print one frame and exit
  nebo update [--check]         install the latest release over this one, if the installer put this one
                                here (--check only says whether there is a newer one)

where (default: worked out from your IP address, else from your time zone; the screen says which)
  --lat DEG --lon DEG           latitude and east longitude; --elev M for the height in metres,
                                --name NAME to call the place something
  --city NAME                   one of 12,467 cities: \"Cape Town\", \"Birmingham, US\", \"Pasadena, CA\"
                                (the largest of a name, unless you add its country, its region, or both)
  --save                        remember this place
  --offline                     never ask the network where you are (or for anything else: see below)
  --locate                      ask again, forgetting the remembered place

when (default: now, running)
  --time WHEN                   2026-12-25T20:00 (UTC), or with an offset: 2026-12-25T20:00-07:00.
                                Gregorian calendar throughout, also before 1582

what
  --at OBJECT                   centre on: vega, jupiter, m31, orion, \"alpha cen\", \"HIP 87937\", iss
  --look AZ,ALT                 centre on an azimuth and altitude, degrees
  --fov DEG                     width of the view, 2 to 240 (default 110)
  --show LIST, --hide LIST      figures, names, stars, messier, ground, altaz, equatorial, ecliptic, refraction,
                                satellites, rocks
  --utc                         no local time on the screen

traffic (satellite elements from CelesTrak, passing rocks from JPL: fetched in the background, kept in
~/.cache/nebo/traffic; they are sent the names of the lists and who is asking (nebo, its version, its
repository), never where you are, though like any server they see the IP address you ask from)
  --sats SET                    bright: the stations and the 150 brightest (default); starlink: those and
                                every Starlink; active: every working satellite
  --offline                     ask for nothing: draw what the cache has, and say how old it is.
                                NEBO_OFFLINE=true in the environment is --offline on every run

one frame
  --once                        print it and exit; --size WxH (default: the terminal's, or 120x40)
  --svg, --text, --ansi         as a picture, as plain characters, with colour (default on a terminal)

  --bench                       measure this machine: catalogue load, ephemeris, frame times
  -h, --help    -V, --version

Keys in the atlas: ? shows them all. Accuracy, data and credits: https://github.com/dmitryduev/nebo
";

#[derive(Default)]
struct Args {
    place: Request,
    save: bool,
    time: Option<f64>,
    at: Option<String>,
    look: Option<(f64, f64)>,
    fov: Option<f64>,
    show: Vec<String>,
    hide: Vec<String>,
    utc: bool,
    once: bool,
    size: Option<(u16, u16)>,
    format: Option<String>,
    bench: bool,
    update: bool,
    check: bool,
    info: Option<String>,
    json: bool,
    sats: Option<Set>,
}

/// `NEBO_OFFLINE=true` (or `1`) in the environment is `--offline` on every run. A value that is neither a
/// yes nor a no is refused rather than guessed at: somebody who wrote it meant to keep nebo off the network.
fn offline_by_env() -> Result<bool, String> {
    match std::env::var("NEBO_OFFLINE").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "" | "false" | "0" => Ok(false),
        other => Err(format!("NEBO_OFFLINE is '{other}': set it to true (or 1) to keep nebo off the network")),
    }
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut a = Args::default();
    let mut words: Vec<String> = Vec::new();
    // args() would panic on an argument that is not UTF-8; say so instead
    let all: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string().map_err(|a| format!("cannot read the argument {a:?}: not UTF-8")))
        .collect::<Result<_, _>>()?;
    let mut it = all.into_iter();
    while let Some(arg) = it.next() {
        // --key=value and --key value are the same thing
        let (key, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = || inline.clone().or_else(|| it.next()).ok_or(format!("{key} needs a value"));
        // "nan" and "inf" parse as numbers, and are not
        let finite = |v: &str| v.trim().parse::<f64>().ok().filter(|x| x.is_finite());
        let number = |v: String| finite(&v).ok_or(format!("{key}: '{v}' is not a number"));
        let pair = |v: String, sep: char| {
            let bad = || format!("{key}: want two numbers, like 180{sep}30");
            let (x, y) = v.split_once(sep).ok_or_else(bad)?;
            Ok::<_, String>((finite(x).ok_or_else(bad)?, finite(y).ok_or_else(bad)?))
        };
        match key.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("nebo {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--lat" => a.place.lat = Some(number(value()?)?),
            "--lon" => a.place.lon = Some(number(value()?)?),
            "--elev" => a.place.elev = Some(number(value()?)?),
            "--name" => a.place.name = Some(value()?),
            "--city" => a.place.city = Some(value()?),
            "--offline" => a.place.offline = true,
            "--locate" => a.place.locate = true,
            "--save" => a.save = true,
            "--time" => a.time = Some(parse_time(&value()?)?),
            "--at" => a.at = Some(value()?),
            "--look" => a.look = Some(pair(value()?, ',')?),
            "--fov" => a.fov = Some(number(value()?)?),
            "--show" => a.show.extend(value()?.split(',').map(str::to_string)),
            "--hide" => a.hide.extend(value()?.split(',').map(str::to_string)),
            "--utc" => a.utc = true,
            "--sats" => {
                let v = value()?;
                let set = Set::ALL.into_iter().find(|s| s.name() == v.trim());
                a.sats = Some(set.ok_or(format!("--sats: bright, starlink or active, not '{v}'"))?);
            }
            "--once" => a.once = true,
            "--size" => {
                let (w, h) = pair(value()?, 'x')?;
                if !(20.0..=1000.0).contains(&w) || !(5.0..=500.0).contains(&h) {
                    return Err("--size: from 20x5 to 1000x500".into());
                }
                a.size = Some((w as u16, h as u16));
            }
            "--svg" | "--text" | "--ansi" => a.format = Some(key[2..].to_string()),
            "--bench" => a.bench = true,
            "--check" => a.check = true,
            "--json" => a.json = true,
            _ if key.starts_with('-') && key.len() > 1 && key.parse::<f64>().is_err() => {
                return Err(format!("unknown option {key}; nebo --help lists them"));
            }
            _ => words.push(arg),
        }
    }
    a.place.offline |= offline_by_env()?;
    match words.split_first() {
        Some((first, rest)) if first == "update" && rest.is_empty() => a.update = true,
        Some((first, _)) if first == "update" => return Err("nebo update takes nothing but --check".into()),
        _ if a.check => return Err("--check goes with update: nebo update --check".into()),
        None => {}
        Some((first, rest)) if first == "info" && !rest.is_empty() => a.info = Some(rest.join(" ")),
        Some((first, _)) if first == "info" => return Err("nebo info WHAT? For example: nebo info jupiter".into()),
        Some((first, _)) => return Err(format!("unexpected '{first}'; nebo --help shows what I understand")),
    }
    Ok(Some(a))
}

/// The location to use when there will be no second frame to correct the first: wait for the network's
/// answer, but not for long.
fn settle(place: (Location, Option<Receiver<Location>>)) -> Location {
    match place.1.and_then(|rx| rx.recv_timeout(Duration::from_millis(3500)).ok()) {
        Some(found) => found,
        None => place.0,
    }
}

/// Satellites and rocks for an app that has no worker (or before it has one): from the cache, and, if
/// `fetch`, from the network where the cache is stale. Of the rocks' tracks only the one called `wanted` is
/// fetched (a week of them is twenty requests, a second apart: the atlas does that in the background).
fn load_traffic(app: &mut App, store: &Store, fetch: bool, wanted: Option<&str>) {
    // half a minute: CelesTrak took nine seconds over its Starlink list the one time it was timed, and a
    // download cut short is not handed out again for two hours
    let store = Store { offline: store.offline || !fetch, timeout: 30, ..store.clone() };
    // today's elements say nothing about a date weeks away: for one of those, only what the cache has
    let today = (app.clock.now() - jd_now()).abs() < STALE_DAYS;
    let elements = Store { offline: store.offline || !today, ..store.clone() };
    if app.layers.satellites
        && let Some(sats) = SatSet::load(&elements, app.set)
    {
        app.set_sats(app.set, sats);
    }
    if app.layers.rocks {
        let wanted = wanted.map(plain).filter(|w| !w.is_empty());
        let mut list = Vec::new();
        load_rocks(
            &store,
            app.clock.now(),
            &|rock| wanted.as_ref().is_some_and(|w| plain(&rock.name).contains(w.as_str())),
            &mut |rocks| list = rocks,
        );
        app.set_rocks(list);
    }
    app.refresh(app.clock.now());
}

/// The object of a name. A star or a planet named outright needs no traffic and no network; anything else
/// is looked for among the satellites and rocks, which are loaded for it if they are not yet (`fetch`: from
/// the network too). A star that merely has the letters in it ("iss" is in Meissa) is not an answer.
fn find(name: &str, app: &mut App, store: &Store, fetch: bool) -> Result<Object, String> {
    if names_a_fixed_thing(name) {
        return Ok(search(name, 1)[0]);
    }
    let traffic = |o: &Object| matches!(o, Object::Sat(_) | Object::Rock(_));
    if app.sky.traffic.is_none() {
        // the satellites first; the rocks, and with them JPL, only for a name that is no satellite's: nobody
        // is asked for more than the question needs
        let rocks = std::mem::take(&mut app.layers.rocks);
        load_traffic(app, store, fetch, Some(name));
        app.layers.rocks = rocks;
        if rocks && !search_all(name, 8, &app.sky).iter().any(traffic) {
            load_traffic(app, store, fetch, Some(name));
        }
    }
    if let Some(o) = search_all(name, 8, &app.sky).into_iter().find(traffic) {
        return Ok(o);
    }
    let offline = if store.offline { " (offline: only what is in the cache)" } else { "" };
    let near = search(name, 1).first().map(|o| format!("; did you mean {}?", o.name(&app.sky))).unwrap_or_default();
    Err(format!(
        "nothing called '{name}' among the stars and planets, the satellites of the {} set or the week's rocks{offline}{near}",
        app.set.name()
    ))
}

fn layers(args: &Args) -> Result<Layers, String> {
    let mut l = Layers::default();
    for (names, on) in [(&args.show, true), (&args.hide, false)] {
        for name in names {
            *match name.trim() {
                "figures" => &mut l.figures,
                "names" => &mut l.figure_names,
                "stars" => &mut l.star_names,
                "messier" => &mut l.messier,
                "ground" => &mut l.ground,
                "altaz" => &mut l.altaz_grid,
                "equatorial" => &mut l.equatorial_grid,
                "ecliptic" => &mut l.ecliptic,
                "refraction" => &mut l.refraction,
                "satellites" => &mut l.satellites,
                "rocks" => &mut l.rocks,
                other => return Err(format!("no layer called '{other}'; nebo --help lists them")),
            } = on;
        }
    }
    Ok(l)
}

/// The app as the arguments want it. `wait`: there will be one frame only, so fetch what is stale now.
fn build_app(args: &Args, location: Location, store: &Store, wait: bool) -> Result<App, String> {
    // a given time starts paused: you asked for that instant, not for the one a second later
    let mut app = App::new(
        location,
        args.time.unwrap_or_else(jd_now),
        if args.time.is_some() { 0.0 } else { 1.0 },
        Palette::detect(),
    );
    app.layers = layers(args)?;
    app.local_time = !args.utc;
    app.set = args.sats.unwrap_or(Set::Bright);
    // the atlas has a worker for this, and its first frame waits for nothing; one frame has to wait
    if wait {
        load_traffic(&mut app, store, true, args.at.as_deref());
    }
    if let Some(fov) = args.fov {
        if !(2.0..=240.0).contains(&fov) {
            return Err("--fov: from 2 to 240 degrees".into());
        }
        app.view.fov = fov.to_radians();
    }
    if let Some(name) = &args.at {
        // one frame fetches what the name needs; the atlas looks in the cache and leaves the rest to its
        // worker, which may yet bring it: its first frame waits for nobody
        match find(name, &mut app, store, wait) {
            Ok(o) if wait || o.enu(&app.sky)[2] > -1.0 => {
                app.selected = Some(o);
                let (az, alt) = az_alt(o.enu(&app.sky));
                (app.view.az, app.view.alt) = (az, alt);
            }
            Err(e) if wait || store.offline => return Err(e),
            _ => app.wanted = Some(name.clone()),
        }
    }
    // with both, --at selects and --look decides where the view points
    if let Some((az, alt)) = args.look {
        if !(-90.0..=90.0).contains(&alt) {
            return Err("--look: the altitude is -90 to 90 degrees".into());
        }
        (app.view.az, app.view.alt) = (az.to_radians().rem_euclid(std::f64::consts::TAU), alt.to_radians());
    }
    Ok(app)
}

fn once(args: &Args, mut app: App) -> Result<(), String> {
    let tty = stdout().is_terminal();
    // on a terminal: its size, less a row for the prompt that comes back, so that the top line stays on screen
    let fit = || terminal::size().ok().filter(|_| tty).map(|(w, h)| (w.max(20), h.saturating_sub(1).max(5)));
    let (w, h) = args.size.or_else(fit).unwrap_or((120, 40));
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    let format = args.format.as_deref().unwrap_or(if tty { "ansi" } else { "text" });
    if format == "svg" {
        app.palette = Palette::TrueColor; // a picture has every colour, whatever this terminal can do
    }
    app.refresh(app.clock.now());
    app.draw(buf.area, &mut buf);
    print!(
        "{}",
        match format {
            "svg" => export::svg(&buf),
            "text" => export::text(&buf),
            _ => export::ansi(&buf),
        }
    );
    Ok(())
}

/// `nebo info` for a satellite or a rock: where it is, and what it will do next.
fn info_traffic(args: &Args, o: Object, app: &App, location: &Location) -> Result<(), String> {
    let (sky, jd) = (&app.sky, app.sky.epoch.jd_ut);
    let now = sky.traffic.as_deref().ok_or("no traffic loaded")?;
    let iso = |jd: f64| fmt_utc(jd).replace(' ', "T") + "Z";
    let (az, alt) = az_alt(o.enu(sky));
    let seen = az_alt(refract(o.enu(sky))).1;
    let quoted = |s: String| s.replace('"', "'").replace('\\', "/"); // names, inside JSON strings
    let mut json = format!(
        "{{\"name\":\"{}\",\"kind\":\"{}\",\"time_utc\":\"{}\",\"lat_deg\":{:.4},\"lon_deg\":{:.4},\"elev_m\":{:.0},\
         \"location_source\":\"{}\",\"az_deg\":{:.4},\"alt_deg\":{:.4}",
        quoted(o.name(sky)),
        quoted(o.describe(sky)),
        iso(jd),
        location.site.lat.to_degrees(),
        location.site.lon.to_degrees(),
        location.site.elev,
        location.note(),
        az.to_degrees(),
        alt.to_degrees()
    );
    // printed once there is something to say under it: an error is the only output of a run that fails
    let head = || {
        println!("{}: {}", o.name(sky), o.describe(sky));
        println!("  from      {} ({})", location.label(), location.note());
        println!("  at        {} UTC", fmt_utc(jd));
    };
    let where_in_sky = if seen < 0.0 {
        format!("  sky       azimuth {:.2}°   altitude {:+.2}°: below the horizon", az.to_degrees(), alt.to_degrees())
    } else {
        format!("  sky       azimuth {:.2}°   altitude {:+.2}°", az.to_degrees(), seen.to_degrees())
    };
    match o {
        Object::Sat(id) => {
            let i = now.sats.index(id).ok_or("that satellite is not in the loaded set")?;
            let (sat, place) = (&now.sats.sats[i], now.places[i]);
            let (epoch, days) = (&fmt_utc(sat.epoch)[..16], (jd - sat.epoch).abs());
            if !place.known() && days < STALE_DAYS {
                return Err(format!(
                    "SGP4 gives no position for {} at this moment from its elements of {epoch} UTC: \
                     by them it has come down",
                    o.name(sky)
                ));
            } else if !place.known() {
                return Err(format!(
                    "the elements of {} are of {epoch} UTC, {days:.0} days from this moment: they no longer say \
                     where it is (nebo fetches new ones from CelesTrak when it may)",
                    o.name(sky)
                ));
            }
            // from half an hour ago, so that a pass under way is found, to three days from now
            let passes = nebo::sats::passes(sat, &location.site, jd - 0.02, 3.02, 10f64.to_radians());
            let passes: Vec<_> = passes.into_iter().filter(|p| p.set > jd).collect();
            // the elements are not used more than two weeks from their epoch: the list may stop short
            let span = match sat.epoch + STALE_DAYS {
                end if end < jd + 3.0 => format!("until its elements run out on {} UTC", &fmt_utc(end)[..16]),
                _ => "in the next three days".to_string(),
            };
            // a pass may have begun before the search did, and may not end within it
            let utc = |jd: f64| if jd.is_finite() { format!("\"{}\"", iso(jd)) } else { "null".to_string() };
            json += &format!(
                ",\"range_km\":{:.1},\"height_km\":{:.1},\"sunlit\":{},\"elements_epoch_utc\":\"{}\",\"passes\":[{}]",
                place.range,
                place.height,
                place.sunlit,
                iso(sat.epoch),
                passes
                    .iter()
                    .map(|p| format!(
                        "{{\"rise_utc\":{},\"peak_utc\":\"{}\",\"set_utc\":{},\"max_alt_deg\":{:.2},\
                         \"rise_az_deg\":{:.1},\"set_az_deg\":{:.1},\"visible\":{}}}",
                        utc(p.rise),
                        iso(p.peak),
                        utc(p.set),
                        p.max_alt.to_degrees(),
                        p.az[0].to_degrees(),
                        p.az[2].to_degrees(),
                        p.visible
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            if args.json {
                println!("{json}}}");
                return Ok(());
            }
            head();
            println!("{where_in_sky}");
            println!(
                "  range     {} km   height {} km   {}",
                thousands(place.range as f64),
                thousands(place.height as f64),
                if place.sunlit { "in sunlight" } else { "in the Earth's shadow" }
            );
            println!(
                "  elements  of {epoch} UTC, {:.0} h {} this moment (CelesTrak)",
                days * 24.0,
                if jd >= sat.epoch { "before" } else { "after" }
            );
            if passes.is_empty() {
                println!("  no pass above 10° {span}");
            } else {
                println!("  passes above 10° {span}, UTC (* in sunlight with the Sun 6° down: look up)");
                for p in passes {
                    let star = if p.visible { '*' } else { ' ' };
                    let top = format!("{:>2.0}° {:<2}", p.max_alt.to_degrees(), compass(p.az[1]));
                    match (p.rise.is_finite(), p.set.is_finite()) {
                        (false, false) => {
                            println!("  {star} up throughout, {top} at the most (a high orbit that does not set here)")
                        }
                        (rose, sets) => println!(
                            "  {star} {}  up {:<2}  {} at {top}  down {} {}",
                            if rose { fmt_utc(p.rise)[..19].to_string() } else { "already up         ".into() },
                            compass(p.az[0]),
                            &fmt_utc(p.peak)[11..19],
                            if sets { fmt_utc(p.set)[11..19].to_string() } else { "not within three days".into() },
                            if sets { compass(p.az[2]) } else { "" }
                        ),
                    }
                }
            }
        }
        Object::Rock(i) => {
            let rock = now.rocks.get(i as usize).ok_or("that rock is not on the week's list")?;
            let place = now.rock_places[i as usize].as_ref().ok_or(format!(
                "no track of {} for this moment: it comes from JPL Horizons, and nebo keeps a week of it",
                rock.name
            ))?;
            let (ra, dec) = to_sph(place.j2000);
            json += &format!(
                ",\"ra_j2000_deg\":{:.5},\"dec_j2000_deg\":{:.5},\"range_km\":{:.0},\"closest_utc\":\"{}\",\
                 \"closest_km\":{:.0},\"closest_lunar_distances\":{:.4},\"speed_km_s\":{:.2}",
                ra.to_degrees(),
                dec.to_degrees(),
                place.range,
                iso(rock.ca),
                rock.dist,
                rock.dist / LUNAR_DISTANCE_KM,
                rock.speed
            );
            if args.json {
                println!("{json}}}");
                return Ok(());
            }
            head();
            println!("  J2000     RA {:.4}°   Dec {:+.4}°", ra.to_degrees(), dec.to_degrees());
            println!("{where_in_sky}");
            // both units once the Moon's distance means something
            let far = |km: f64| match km / LUNAR_DISTANCE_KM {
                ld if ld < 0.1 => how_far(km),
                _ => format!("{} km ({})", thousands(km), how_far(km)),
            };
            println!("  distance  {} from here", far(place.range));
            println!(
                "  closest   {} UTC: {} from the Earth's centre at {:.1} km/s",
                &fmt_utc(rock.ca)[..16],
                far(rock.dist),
                rock.speed
            );
        }
        _ => unreachable!("info_traffic is for satellites and rocks"),
    }
    Ok(())
}

fn info(args: &Args, name: &str, location: &Location, store: &Store) -> Result<(), String> {
    let jd = args.time.unwrap_or_else(jd_now);
    let mut app = App::new(location.clone(), jd, 0.0, Palette::Mono);
    app.set = args.sats.unwrap_or(Set::Bright);
    app.layers = layers(args)?;
    let o = find(name, &mut app, store, true)?;
    if matches!(o, Object::Sat(_) | Object::Rock(_)) {
        return info_traffic(args, o, &app, location);
    }
    let sky = Sky::new(jd, location.site);
    let (ra, dec) = to_sph(o.j2000(&sky));
    let airless = o.enu(&sky);
    let (az, alt) = az_alt(airless);
    let seen = az_alt(refract(airless)).1;
    let p = pass(o.target(&sky), jd, &location.site);
    let iso = |jd: f64| fmt_utc(jd).replace(' ', "T") + "Z";
    let body = match o {
        Object::Body(b) => Some((b, sky.places[b as usize])),
        _ => None,
    };
    if args.json {
        let opt = |t: Option<f64>| t.map_or("null".to_string(), |t| format!("\"{}\"", iso(t)));
        let mut out = format!(
            "{{\"name\":\"{}\",\"kind\":\"{}\",\"time_utc\":\"{}\",\"lat_deg\":{:.4},\"lon_deg\":{:.4},\"elev_m\":{:.0},\"location_source\":\"{}\",\
             \"ra_j2000_deg\":{:.5},\"dec_j2000_deg\":{:.5},\"az_deg\":{:.4},\"alt_deg\":{:.4},\"alt_refracted_deg\":{},\"mag\":{},\
             \"rise_utc\":{},\"transit_utc\":\"{}\",\"transit_alt_deg\":{:.3},\"set_utc\":{},\"always_up\":{}",
            o.name(&sky).replace('"', "'"),
            o.describe(&sky).replace('"', "'"),
            iso(jd),
            location.site.lat.to_degrees(),
            location.site.lon.to_degrees(),
            location.site.elev,
            location.note(),
            ra.to_degrees(),
            dec.to_degrees(),
            az.to_degrees(),
            alt.to_degrees(),
            // refraction is a property of the air above the horizon: below it there is nothing to quote
            if seen < 0.0 { "null".to_string() } else { format!("{:.4}", seen.to_degrees()) },
            o.mag(&sky).map_or("null".to_string(), |m| format!("{m:.2}")),
            opt(p.rise),
            iso(p.transit),
            p.transit_alt.to_degrees(),
            opt(p.set),
            p.always_up
        );
        if let Some((_, place)) = body {
            out += &format!(
                ",\"distance_au\":{:.7},\"illuminated\":{:.4},\"elongation_deg\":{:.3},\"diameter_arcsec\":{:.2}",
                place.dist,
                place.phase,
                place.elong.to_degrees(),
                place.diam.to_degrees() * 3600.0
            );
        }
        println!("{out}}}");
        return Ok(());
    }
    // round first, split after: never "32m 60.0s"
    let hms = |ra: f64| {
        let t = (ra.to_degrees() / 15.0 * 36_000.0).round() as u64 % 864_000; // tenths of a second of time
        format!("{:02}h {:02}m {:02}.{}s", t / 36_000, t / 600 % 60, t / 10 % 60, t % 10)
    };
    let dms = |dec: f64| {
        let t = (dec.to_degrees().abs() * 3600.0).round() as u64; // arcseconds
        format!("{}{:02}° {:02}′ {:02}″", if dec < 0.0 { '-' } else { '+' }, t / 3600, t / 60 % 60, t % 60)
    };
    println!("{}: {}", o.name(&sky), o.describe(&sky));
    println!("  from      {} ({})", location.label(), location.note());
    println!("  at        {} UTC", fmt_utc(jd));
    println!("  J2000     RA {}   Dec {}", hms(ra), dms(dec));
    if seen < 0.0 {
        println!("  sky       azimuth {:.2}°   altitude {:+.2}°: below the horizon", az.to_degrees(), alt.to_degrees());
    } else {
        println!(
            "  sky       azimuth {:.2}°   altitude {:+.2}° ({:+.2}° without refraction)",
            az.to_degrees(),
            seen.to_degrees(),
            alt.to_degrees()
        );
    }
    if let Some(m) = o.mag(&sky) {
        println!("  magnitude {:.1}", (m * 10.0).round() / 10.0 + 0.0); // no "-0.0"
    }
    if let Some((b, place)) = body {
        let far =
            if b == Body::Moon { format!("{:.0} km", place.dist * AU_KM) } else { format!("{:.5} au", place.dist) };
        println!("  distance  {far}   diameter {:.1}″", place.diam.to_degrees() * 3600.0);
        if b != Body::Sun {
            let side = if place.elong > 0.0 { "east" } else { "west" };
            println!(
                "  phase     {:.0}% lit, {:.1}° {side} of the Sun",
                place.phase * 100.0,
                place.elong.abs().to_degrees()
            );
        }
    }
    match (p.rise, p.set) {
        _ if p.always_up => println!("  never sets here"),
        (None, None) => println!("  never rises here"),
        (r, s) => {
            if let Some(r) = r {
                println!("  rises     {} UTC", fmt_utc(r));
            }
            println!("  transits  {} UTC at {:.1}°", fmt_utc(p.transit), p.transit_alt.to_degrees());
            if let Some(s) = s {
                println!("  sets      {} UTC", fmt_utc(s));
            }
        }
    }
    Ok(())
}

/// Prints the timings; false if the speed gates are missed.
fn bench(started: Instant) {
    // every number is a median: the machine has other things on its mind
    fn median(n: usize, mut f: impl FnMut()) -> f64 {
        let mut t: Vec<f64> = (0..n)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        t.sort_by(f64::total_cmp);
        t[n / 2]
    }
    let t = Instant::now();
    let counts = (STARS.len(), STAR_NAMES.len(), FIGURES.len(), MESSIER.len());
    let load = t.elapsed().as_secs_f64() * 1e3;
    let site = Site::from_deg(51.4769, 0.0, 46.0);
    let jd = jd_from_ymd(2026, 12, 1.0) + 22.0 / 24.0;
    let t = Instant::now();
    let sky = Sky::new(jd, site);
    let first_sky = t.elapsed().as_secs_f64() * 1e3;
    let frame = |w: u16, h: u16, fov: f64, deeper: f32| {
        let view = View { az: std::f64::consts::PI, alt: 27f64.to_radians(), fov: fov.to_radians() };
        let layers = Layers { deeper, ..Layers::default() };
        let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
        let n = nebo::catalog::brighter_than(render::limiting_mag(&view, w, deeper));
        (
            n,
            median(201, || {
                Scene { sky: &sky, view, layers, selected: None, palette: Palette::TrueColor }.draw(buf.area, &mut buf)
            }),
        )
    };
    let t = Instant::now();
    let mut buf = Buffer::empty(Rect::new(0, 0, 200, 60));
    let mut app = App::new(
        Location { site, name: "Greenwich".into(), source: location::Source::Flags },
        jd,
        0.0,
        Palette::TrueColor,
    );
    app.draw(buf.area, &mut buf);
    let first_frame = t.elapsed().as_secs_f64() * 1e3;
    let since_main = started.elapsed().as_secs_f64() * 1e3;
    println!(
        "catalogues        {load:7.2} ms   {} stars, {} names, {} figures, {} Messier objects decoded",
        counts.0, counts.1, counts.2, counts.3
    );
    println!(
        "first ephemeris   {first_sky:7.2} ms   Sun, Moon, 7 planets, frames (first call: reads the VSOP87 series)"
    );
    println!(
        "ephemeris         {:7.3} ms",
        median(201, || {
            std::hint::black_box(Sky::new(jd, site));
        })
    );
    println!("first frame       {first_frame:7.2} ms   200x60, whole screen");
    println!("to first frame    {since_main:7.2} ms   from the start of main(): catalogues + ephemeris + frame");
    let mut opening_view = f64::INFINITY;
    for (label, w, h, fov, deeper) in [
        ("default view", 200, 60, 110.0, 0.0),
        ("every star", 200, 60, 110.0, 15.0),
        ("default view", 80, 24, 110.0, 0.0),
        ("zoomed to 10°", 200, 60, 10.0, 0.0),
    ] {
        let (n, ms) = frame(w, h, fov, deeper);
        println!("frame {w:>3}x{h:<3}     {ms:7.2} ms   {label}: {n} stars considered");
        opening_view = opening_view.min(if (w, deeper) == (200, 0.0) && fov > 100.0 { ms } else { f64::INFINITY });
    }
    println!(
        "search            {:7.2} ms   \"betelgeuse\" among {} names",
        median(51, || {
            std::hint::black_box(search("betelgeuse", 8));
        }),
        counts.1 + 9 + 110 + 88
    );
    // the traffic layer, with whatever the cache holds: the largest set of satellites it has
    let cache = Store { offline: true, ..Store::open(true) };
    let t = Instant::now();
    match Set::ALL.into_iter().rev().find_map(|set| Some((set, SatSet::load(&cache, set)?))) {
        Some((set, sats)) => {
            let n = sats.sats.len();
            println!(
                "element sets      {:7.2} ms   {n} satellites ({} set, from the cache) read and set up for SGP4",
                t.elapsed().as_secs_f64() * 1e3,
                set.name()
            );
            // half a day after the elements were made, from Greenwich, four frames a second for a minute
            let epoch = sats.epoch + 0.5;
            let mut traffic = nebo::traffic::Traffic::default();
            traffic.set_sats(sats);
            let view = View { az: std::f64::consts::PI, alt: 27f64.to_radians(), fov: 110f64.to_radians() };
            let mut buf = Buffer::empty(Rect::new(0, 0, 200, 60));
            let (mut frames, mut up) = (Vec::new(), 0);
            for k in 0..240 {
                let t = Instant::now();
                let mut sky = Sky::new(epoch + k as f64 * 0.25 / 86_400.0, site);
                let now = traffic.now(&sky, true, false);
                up = now.up;
                sky.traffic = Some(now);
                let layers = Layers::default();
                Scene { sky: &sky, view, layers, selected: None, palette: Palette::TrueColor }.draw(buf.area, &mut buf);
                frames.push(t.elapsed().as_secs_f64() * 1e3);
            }
            let first = frames[0];
            let slowest = frames[1..].iter().copied().fold(0.0, f64::max);
            frames.sort_by(f64::total_cmp);
            println!(
                "frame 200x60      {:7.2} ms   with those satellites, {up} of them up: the ephemeris, the ones near the \
                 horizon or above it and an eighth of the rest moved, the frame drawn",
                frames[frames.len() / 2]
            );
            println!("                  {slowest:7.2} ms   the slowest of 240 such frames");
            println!("                  {first:7.2} ms   the first one, or after a jump in time: all {n} moved");
        }
        None => {
            println!("element sets            -      none in the cache: run nebo (or nebo --sats active) once, online")
        }
    }
    if let Ok(meta) = std::env::current_exe().and_then(std::fs::metadata) {
        println!("binary            {:7.2} MB", meta.len() as f64 / 1e6);
    }
    // what "fast" was meant to mean, in a release build. Reported, not enforced: a busy machine can take
    // 50 ms to start anything at all
    println!(
        "gates             {}: first frame under 50 ms, opening-view frame under 4 ms",
        if since_main < 50.0 && opening_view < 4.0 { "met" } else { "MISSED" }
    );
}

fn atlas(mut app: App, mut pending: Option<Receiver<Location>>) -> std::io::Result<()> {
    // the mouse must be let go of even if something panics; ratatui's own hook then restores the screen
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableMouseCapture, Show);
        hook(info);
    }));
    let mut term = ratatui::init();
    // a panic in the worker (a file from the network that nobody foresaw) is not the atlas's: the sky goes on
    // without the traffic, and keeps the screen
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().name() != Some("traffic") {
            hook(info);
        }
    }));
    execute!(stdout(), EnableMouseCapture)?;
    // killed from outside (kill, a closing window, a shutdown): hand the terminal back first
    #[cfg(unix)]
    if let Ok(mut signals) =
        signal_hook::iterator::Signals::new([libc::SIGTERM, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT])
    {
        std::thread::spawn(move || {
            if let Some(signal) = signals.forever().next() {
                let _ = execute!(stdout(), DisableMouseCapture, Show);
                ratatui::restore();
                std::process::exit(128 + signal);
            }
        });
    }
    let result = (|| -> std::io::Result<()> {
        // draw only when something changed or the clock has moved the sky; then sleep until a key or until
        // the picture is stale. Paused and untouched, that is forever.
        let mut dirty = true;
        let mut stale: Option<Instant> = None;
        let mut zone_shown = !app.local_time || location::time_zone_known();
        loop {
            // while the network is still being asked where we are, look in on it ten times a second
            match pending.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(found)) => {
                    app.set_location(found);
                    (pending, dirty) = (None, true);
                }
                Some(Err(TryRecvError::Disconnected)) => pending = None, // no answer is coming
                _ => {}
            }
            // and on what the worker has fetched; it is asked here too for whatever a key has just changed
            dirty |= app.poll();
            // the local time joins the top line when the system has said which zone this is
            if !zone_shown && location::time_zone_known() {
                (zone_shown, dirty) = (true, true);
            }
            if dirty || stale.is_some_and(|at| Instant::now() >= at) {
                app.refresh(app.clock.now());
                term.draw(|f| app.draw(f.area(), f.buffer_mut()))?;
                dirty = false;
                stale = app.idle().map(|d| Instant::now() + d);
            }
            let mut wait = stale.map(|at| at.saturating_duration_since(Instant::now()));
            if pending.is_some() || app.feed.as_ref().is_some_and(|f| f.pending > 0) || !zone_shown {
                wait = Some(wait.unwrap_or(Duration::MAX).min(Duration::from_millis(100)));
            }
            if wait.is_some_and(|w| !event::poll(w).unwrap_or(true)) {
                continue;
            }
            loop {
                match event::read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => {
                        if app.on_key(key) {
                            return Ok(());
                        }
                        dirty = true;
                    }
                    // the terminal reports every twitch of the pointer: not a reason to redraw
                    Event::Mouse(ev) if ev.kind != MouseEventKind::Moved => {
                        app.on_mouse(ev);
                        dirty = true;
                    }
                    Event::Resize(..) => dirty = true,
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break; // drained: a drag sends dozens of events between frames
                }
            }
        }
    })();
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run(started: Instant) -> Result<(), String> {
    let Some(args) = parse_args()? else { return Ok(()) };
    // before anything that might ask where this is: an update is about the program, not the sky
    if args.update {
        // decided first, with no request made: a nebo that is not the installer's is told so, offline or not
        nebo::update::installed()?;
        if args.place.offline {
            return Err("`nebo update` asks GitHub for the latest release, and this nebo is offline \
                        (--offline, or NEBO_OFFLINE)"
                .into());
        }
        // update hands the installer to sh through a pipe. If sh stops reading, that is for update to say,
        // not for nebo to die of: main asked for that death, so that `nebo --help | head -1` ends quietly
        // SAFETY: the disposition of one signal is changed and changed back; no handler is installed.
        #[cfg(unix)]
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        }
        let said = nebo::update::update(args.check);
        #[cfg(unix)]
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        }
        println!("{}", said?);
        return Ok(());
    }
    if args.bench {
        std::thread::spawn(location::learn_time_zone); // as the real start does, below
        bench(started);
        return Ok(());
    }
    let place = location::resolve(&args.place)?;
    if args.save {
        let found = settle(place);
        // a guess is not worth remembering: saved, it would never be improved on
        if matches!(found.source, location::Source::TimeZone | location::Source::Nowhere) {
            return Err("--save: I do not know where you are; say it with --lat and --lon, or --city".into());
        }
        let path = location::config_file().ok_or("--save: no home directory to save into")?;
        location::write(&path, &found).map_err(|e| format!("cannot save to {}: {e}", path.display()))?;
        eprintln!("saved {} to {}", found.label(), path.display());
        return run_with(&args, (Location { source: location::Source::Saved, ..found }, None));
    }
    run_with(&args, place)
}

fn run_with(args: &Args, place: (Location, Option<Receiver<Location>>)) -> Result<(), String> {
    let store = Store::open(args.place.offline);
    if let Some(name) = &args.info {
        return info(args, name, &settle(place), &store);
    }
    // which time zone this is: asked on the side, while the catalogues load. The atlas draws without the
    // local time until the answer is in; one frame waits for it
    if !args.utc {
        std::thread::spawn(location::learn_time_zone);
    }
    if args.once {
        let app = build_app(args, settle(place), &store, true)?;
        if !args.utc {
            location::learn_time_zone();
        }
        return once(args, app);
    }
    if !stdout().is_terminal() || !std::io::stdin().is_terminal() {
        return Err("not a terminal: use --once for one frame, or `nebo info OBJECT`".into());
    }
    let mut app = build_app(args, place.0, &store, false)?;
    // the cache is the user's own folder here, never a test's fixtures: old files may go
    let cache = store.clone();
    std::thread::spawn(move || cache.tidy());
    app.feed = Some(Feed::start(store));
    atlas(app, place.1).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    // `nebo --help | head -1` should end quietly, as cat does, not with a panic about a broken pipe
    // SAFETY: restoring the default action of a signal, before any thread exists.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    match run(Instant::now()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nebo: {e}");
            ExitCode::FAILURE
        }
    }
}
