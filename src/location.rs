//! Where on Earth: asked, remembered, or worked out. And the wall clock's offset from UTC.
//!
//! In order: `--lat`/`--lon` or `--city`; the saved config; the IP address (one HTTPS request to a public
//! geolocation service, through `curl`, remembered for a day, a failure for five minutes; never with
//! `--offline`); the reference city
//! of the system's time zone. The screen always says which one it was.
//!
//! macOS's own location service is not on the list: it refuses a command-line program that is not a signed
//! app bundle (kCLErrorDenied, without ever asking).

use crate::astro::Site;
use crate::catalog;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Flags,
    City,
    Saved,
    Ip,
    TimeZone,
    Nowhere,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub site: Site,
    pub name: String,
    pub source: Source,
}

impl Location {
    /// A place, if the numbers describe one. Everything that comes from outside (flags, files, the network)
    /// goes through here: latitude -90..90, east longitude -180..180 (0..360 is folded into that), height
    /// -500..9000 m, and a name of at most 40 printable characters.
    pub fn new(lat: f64, lon: f64, elev: f64, name: &str, source: Source) -> Option<Self> {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=360.0).contains(&lon) || !(-500.0..=9000.0).contains(&elev) {
            return None; // which also turns away NaN
        }
        let lon = if lon > 180.0 { lon - 360.0 } else { lon };
        let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
        Some(Location { site: Site::from_deg(lat, lon, elev), name: name.trim().to_string(), source })
    }

    /// "Greenwich 51.48°N 0.00°E".
    pub fn label(&self) -> String {
        let (lat, lon) = (self.site.lat.to_degrees(), self.site.lon.to_degrees());
        let coords = format!(
            "{:.2}°{} {:.2}°{}",
            lat.abs(),
            if lat < 0.0 { 'S' } else { 'N' },
            lon.abs(),
            if lon < 0.0 { 'W' } else { 'E' }
        );
        if self.name.is_empty() { coords } else { format!("{} {coords}", self.name) }
    }
    /// Where the location came from, and how good that is.
    pub fn note(&self) -> &'static str {
        match self.source {
            Source::Flags => "as given",
            Source::City => "city centre",
            Source::Saved => "saved",
            Source::Ip => "from your IP address: city-level",
            Source::TimeZone => "guessed from your time zone: can be 1000 km off",
            Source::Nowhere => "no location found: Greenwich it is",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub elev: Option<f64>,
    /// What to call the place given by `lat` and `lon`.
    pub name: Option<String>,
    pub city: Option<String>,
    /// Never touch the network.
    pub offline: bool,
    /// Ask the network again even if yesterday's answer is still around.
    pub locate: bool,
}

/// A location to start with at once, and, if one was asked for over the network, where the answer will
/// arrive.
pub fn resolve(req: &Request) -> Result<(Location, Option<mpsc::Receiver<Location>>), String> {
    let elev = req.elev.unwrap_or(0.0);
    if !(-500.0..=9000.0).contains(&elev) {
        return Err(format!("--elev {elev}: metres above the sea, from -500 to 9000"));
    }
    match (req.lat, req.lon) {
        (Some(lat), Some(lon)) => {
            let name = req.name.as_deref().unwrap_or("");
            let place = Location::new(lat, lon, elev, name, Source::Flags).ok_or(format!(
                "--lat {lat} --lon {lon}: latitude is -90..90, longitude -180..180 or 0..360 (east positive)"
            ))?;
            return Ok((place, None));
        }
        (None, None) => {}
        _ => return Err("--lat and --lon come as a pair".into()),
    }
    if let Some(city) = &req.city {
        let (name, lat, lon) = find_city(city).ok_or_else(|| {
            format!("no city like '{city}' among the {} I know; try --lat and --lon", catalog::cities().count())
        })?;
        return Ok((Location { site: Site::from_deg(lat, lon, elev), name, source: Source::City }, None));
    }
    if !req.locate
        && let Some(saved) = config_file().and_then(|path| read(&path, Source::Saved, None))
    {
        return Ok((saved, None));
    }
    let fallback = from_time_zone().unwrap_or(Location {
        site: Site::from_deg(51.4769, 0.0, 46.0),
        name: "Greenwich".into(),
        source: Source::Nowhere,
    });
    // yesterday's answer from the network is good for a day; offline, it is good until replaced
    let max_age = (!req.offline).then_some(Duration::from_secs(86_400));
    if !req.locate
        && let Some(cached) = cache_file().and_then(|path| read(&path, Source::Ip, max_age))
    {
        return Ok((cached, None));
    }
    if req.offline {
        return Ok((fallback, None));
    }
    // one attempt in five minutes: a lookup that failed, or whose answer the program did not stay to hear,
    // is not repeated on every call (`--locate` insists)
    let tried = cache_file().map(|path| path.with_file_name("ip-tried"));
    let age = |path: &PathBuf| path.metadata().ok()?.modified().ok()?.elapsed().ok();
    if !req.locate && tried.as_ref().and_then(age).is_some_and(|age| age < Duration::from_secs(300)) {
        return Ok((fallback, None));
    }
    if let Some(path) = &tried {
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(path, "");
    }
    // ask in the background: the first frame does not wait for the network
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Some(found) = from_ip() {
            if let Some(path) = cache_file() {
                let _ = write(&path, &found);
            }
            let _ = tx.send(found);
        }
    });
    Ok((fallback, Some(rx)))
}

/// The most populous city whose name is, starts with, or contains the query. What follows a comma narrows
/// it: a country ("Birmingham, US"), a region by its code or its name ("Pasadena, CA", "London, Ontario"),
/// or both, as the name nebo gives a city back is written.
pub fn find_city(query: &str) -> Option<(String, f64, f64)> {
    let fold = |s: &str| crate::objects::unaccent(&s.to_lowercase()).replace(['-', '\''], " ").replace('.', "");
    let parts: Vec<String> = query.split(',').map(|p| fold(p.trim())).collect();
    if parts.iter().any(String::is_empty) {
        return None;
    }
    // two cities carry commas in their names: as many of the parts as will be are taken for the narrowing
    let found = (1..=parts.len()).find_map(|n| {
        let (q, narrow) = (parts[..n].join(", "), &parts[n..]);
        let within = |c: &catalog::City| {
            let is = |t: &String| {
                t.eq_ignore_ascii_case(c.cc) || t.eq_ignore_ascii_case(c.region.0) || *t == fold(c.region.1)
            };
            narrow.iter().all(is)
        };
        let ranked = catalog::cities().filter(within).filter_map(|c| {
            let name = fold(c.name);
            let rank = if name == q {
                0
            } else if name.starts_with(&q) {
                1
            } else if name.contains(&q) {
                2
            } else {
                return None;
            };
            Some((rank, c))
        });
        // the list is sorted by population, and min_by_key keeps the first of equals
        ranked.min_by_key(|(rank, _)| *rank).map(|(_, c)| c)
    })?;
    // a name that several cities of one country carry is given with its region: the code in the United
    // States, where everybody knows them, the name elsewhere
    let shared = catalog::cities().filter(|c| c.cc == found.cc && fold(c.name) == fold(found.name)).count() > 1;
    let region = if found.cc == "US" || found.region.1.is_empty() { found.region.0 } else { found.region.1 };
    let name = match region {
        "" => format!("{}, {}", found.name, found.cc),
        _ if !shared => format!("{}, {}", found.name, found.cc),
        region => format!("{}, {region}, {}", found.name, found.cc),
    };
    Some((name, found.lat, found.lon))
}

/// `nebo/` under the XDG directory, else under the home directory's default for it, else under %APPDATA%;
/// None where there is no such place (then nothing is remembered).
pub fn base_dir(xdg: &str, fallback: &str) -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    Some(var(xdg).or_else(|| var("HOME").map(|h| h.join(fallback))).or_else(|| var("APPDATA"))?.join("nebo"))
}

/// Where `--save` writes: `~/.config/nebo/location`.
pub fn config_file() -> Option<PathBuf> {
    base_dir("XDG_CONFIG_HOME", ".config").map(|d| d.join("location"))
}

/// Where the network's last answer is kept: `~/.cache/nebo/ip-location`. Never the same file as the saved
/// place, even where both directories are the same one.
fn cache_file() -> Option<PathBuf> {
    base_dir("XDG_CACHE_HOME", ".cache").map(|d| d.join("ip-location"))
}

/// Four lines of `key = value`: lat, lon, elev, name.
pub fn write(path: &std::path::Path, loc: &Location) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let (lat, lon) = (loc.site.lat.to_degrees(), loc.site.lon.to_degrees());
    std::fs::write(path, format!("lat = {lat:.4}\nlon = {lon:.4}\nelev = {:.0}\nname = {}\n", loc.site.elev, loc.name))
}

fn read(path: &std::path::Path, source: Source, max_age: Option<Duration>) -> Option<Location> {
    if let Some(max) = max_age {
        let age = SystemTime::now().duration_since(std::fs::metadata(path).ok()?.modified().ok()?).ok()?;
        if age > max {
            return None;
        }
    }
    let text = std::fs::read_to_string(path).ok()?;
    let get = |key: &str| {
        text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()))
    };
    let (lat, lon): (f64, f64) = (get("lat")?.parse().ok()?, get("lon")?.parse().ok()?);
    let elev = get("elev").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    // a file is no more to be trusted than a flag
    Location::new(lat, lon, elev, get("name").unwrap_or(""), source)
}

/// The number (bare or quoted) and the string that follow `"key":` in a JSON text.
fn json_number(json: &str, key: &str) -> Option<f64> {
    let rest = &json[json.find(&format!("\"{key}\""))? + key.len() + 2..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start().trim_start_matches('"');
    let end =
        rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn json_string(json: &str, key: &str) -> Option<String> {
    let rest = &json[json.find(&format!("\"{key}\""))? + key.len() + 2..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}

fn parse_ip_reply(json: &str) -> Option<Location> {
    let (lat, lon) = (json_number(json, "latitude")?, json_number(json, "longitude")?);
    if lat == 0.0 && lon == 0.0 {
        return None; // "unknown", in the dialect of these services
    }
    Location::new(lat, lon, 0.0, &json_string(json, "city").unwrap_or_default(), Source::Ip)
}

/// One request to ipwho.is, and one to geojs.io if that fails. They see the IP address the request comes
/// from, as any server does, nebo's name and version, and nothing else.
fn from_ip() -> Option<Location> {
    // ponytail: curl instead of an HTTP and TLS stack in the binary; it ships with macOS, Windows and nearly
    // every Linux. Without it this step is skipped and the time zone decides.
    ["https://ipwho.is/?fields=success,latitude,longitude,city", "https://get.geojs.io/v1/ip/geo.json"].iter().find_map(
        |url| {
            let out = std::process::Command::new("curl")
                .args(["-fsS", "-A", crate::store::USER_AGENT, "--max-time", "3", url])
                .stderr(std::process::Stdio::null())
                .output()
                .ok()?;
            out.status.success().then(|| parse_ip_reply(&String::from_utf8_lossy(&out.stdout))).flatten()
        },
    )
}

/// The IANA name of the system's time zone: `TZ`, or where /etc/localtime points.
fn zone_name() -> Option<String> {
    let tz = std::env::var("TZ").unwrap_or_default();
    let tz = tz.trim_start_matches(':');
    if tz.contains('/') && !tz.starts_with('/') {
        return Some(tz.to_string());
    }
    let link = std::fs::read_link("/etc/localtime").ok()?;
    let link = link.to_str()?;
    Some(link[link.find("zoneinfo/")? + "zoneinfo/".len()..].to_string())
}

fn from_time_zone() -> Option<Location> {
    let zone = zone_name()?;
    let (lat, lon) = catalog::zone(&zone)?;
    let city = zone.rsplit('/').next()?.replace('_', " ");
    Some(Location { site: Site::from_deg(lat, lon, 0.0), name: city, source: Source::TimeZone })
}

static ZONE_KNOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The first question to the system's time-zone machinery is the slow one: tens of milliseconds on a busy
/// Mac, now and then far more. It is asked once, here; the atlas does it on a side thread and shows UTC
/// alone until the answer is in, so that no frame waits for it.
pub fn learn_time_zone() {
    local_offset(0);
    ZONE_KNOWN.store(true, std::sync::atomic::Ordering::Release);
}

pub fn time_zone_known() -> bool {
    ZONE_KNOWN.load(std::sync::atomic::Ordering::Acquire)
}

/// The local clock's offset from UTC in seconds at a Unix time, and the zone's abbreviation; None where the
/// system cannot say (then nebo shows UTC only).
#[cfg(unix)]
pub fn local_offset(unix: i64) -> Option<(i64, String)> {
    // SAFETY: localtime_r writes into the tm we own; tm_zone points into libc's static zone-name storage,
    // which outlives the copy made on the next line.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let t = unix as libc::time_t;
        if libc::localtime_r(&t, &mut tm).is_null() || tm.tm_zone.is_null() {
            return None;
        }
        #[allow(clippy::unnecessary_cast)] // a C long: 64 bits here, 32 on some other platform
        let offset = tm.tm_gmtoff as i64;
        Some((offset, std::ffi::CStr::from_ptr(tm.tm_zone).to_string_lossy().into_owned()))
    }
}

#[cfg(not(unix))]
pub fn local_offset(_unix: i64) -> Option<(i64, String)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_cities_and_bad_input() {
        let ask = |lat, lon, city: Option<&str>| {
            resolve(&Request { lat, lon, city: city.map(str::to_string), offline: true, ..Default::default() })
        };
        let (loc, pending) = ask(Some(52.81), Some(6.4), None).unwrap();
        assert_eq!((loc.label().as_str(), loc.source.clone()), ("52.81°N 6.40°E", Source::Flags));
        assert!(pending.is_none());
        assert_eq!(ask(Some(-24.63), Some(-70.4), None).unwrap().0.label(), "24.63°S 70.40°W");
        assert!(ask(Some(52.0), None, None).is_err());
        assert!(ask(Some(95.0), Some(0.0), None).is_err());
        assert!(ask(Some(f64::NAN), Some(0.0), None).is_err());
        assert!(ask(Some(0.0), Some(400.0), None).is_err());
        assert_eq!(ask(Some(-24.63), Some(289.6), None).unwrap().0.label(), "24.63°S 70.40°W"); // 0..360 folds
        let high = |elev| {
            resolve(&Request { lat: Some(0.0), lon: Some(0.0), elev: Some(elev), offline: true, ..Default::default() })
        };
        assert!(
            high(5640.0).is_ok() && high(f64::NAN).is_err() && high(f64::INFINITY).is_err() && high(40_000.0).is_err()
        );
        let named = Location::new(1.0, 2.0, 0.0, "  Mauna\x1b[31m Kea  \n", Source::Flags).unwrap();
        assert_eq!(named.name, "Mauna[31m Kea");
        assert_eq!(Location::new(1.0, 2.0, 0.0, &"x".repeat(500), Source::Flags).unwrap().name.len(), 40);
        // accents are optional on the way in and present on the way out
        assert_eq!(find_city("zurich").unwrap().0, "Zürich, CH");
        assert_eq!(find_city("Zürich").unwrap().0, "Zürich, CH");
        assert_eq!(find_city("São Paulo").unwrap().0, "São Paulo, BR");
        assert_eq!(find_city("sao paulo").unwrap().0, "São Paulo, BR");
        let (loc, _) = ask(None, None, Some("amsterdam")).unwrap();
        assert_eq!((loc.label().as_str(), loc.source.clone()), ("Amsterdam, NL 52.37°N 4.89°E", Source::City));
        // the bigger one wins, a country narrows it down, a prefix is enough
        assert_eq!(find_city("birmingham").unwrap().0, "Birmingham, GB");
        assert_eq!(find_city("Birmingham, US").unwrap().0, "Birmingham, US");
        assert!(find_city("Perth, GB").is_none_or(|c| c.0 == "Perth, GB"));
        assert_eq!(find_city("Perth").unwrap().0, "Perth, AU");
        assert_eq!(find_city("buenos air").unwrap().0, "Buenos Aires, AR");
        assert!(ask(None, None, Some("Xyzzyville")).is_err()); // Atlantis, it turns out, is in South Africa
        // one name, two cities of one country: the larger, unless a region is given by its code or its name;
        // and the name that comes back says which it is
        assert_eq!(find_city("Pasadena").unwrap(), ("Pasadena, TX, US".to_string(), 29.69, -95.21));
        for q in ["Pasadena, CA", "pasadena, california", "Pasadena, CA, US", "Pasadena, California, US"] {
            assert_eq!(find_city(q).unwrap(), ("Pasadena, CA, US".to_string(), 34.15, -118.14), "{q}");
        }
        assert_eq!(find_city("London, Ontario").unwrap(), ("London, CA".to_string(), 42.98, -81.23));
        assert_eq!(find_city("Jinzhou").unwrap().0, "Jinzhou, Liaoning, CN");
        assert_eq!(find_city("Washington, D.C.").unwrap().0, "Washington, US");
        // a name with a comma of its own, alone and narrowed
        assert_eq!(find_city("Mianzhu, Deyang, Sichuan").unwrap().0, "Mianzhu, Deyang, Sichuan, CN");
        assert_eq!(find_city("Mianzhu, Deyang, Sichuan, CN").unwrap().0, "Mianzhu, Deyang, Sichuan, CN");
        for nowhere in ["Pasadena, FR", "Pasadena, Texas, CA", "Pasadena,", ", CA", ","] {
            assert!(find_city(nowhere).is_none(), "{nowhere}");
        }
    }

    #[test]
    fn a_city_that_shares_its_name_is_found_by_its_region_and_by_the_name_it_is_given() {
        use std::collections::HashMap;
        let key = |c: &catalog::City| (crate::objects::unaccent(&c.name.to_lowercase()), c.cc);
        let mut count: HashMap<_, usize> = HashMap::new();
        catalog::cities().for_each(|c| *count.entry(key(&c)).or_default() += 1);
        let shared: Vec<catalog::City> = catalog::cities().filter(|c| count[&key(c)] > 1).collect();
        // asked for with its region, each is found, and found again by the name nebo gives it; all but the
        // few that share the region too with a larger one, which only --lat and --lon reach
        let mut lost = Vec::new();
        for c in &shared {
            let region = if c.region.0.is_empty() { String::new() } else { format!(", {}", c.region.0) };
            let (name, lat, lon) = find_city(&format!("{}{region}, {}", c.name, c.cc)).unwrap();
            if (lat, lon) == (c.lat, c.lon) {
                assert_eq!(find_city(&name).unwrap(), (name.clone(), lat, lon), "{name}");
            } else {
                lost.push(c.name);
            }
        }
        let names = count.values().filter(|n| **n > 1).count();
        println!("{names} names are shared by {} cities of one country; out of reach: {lost:?}", shared.len());
        assert_eq!((names, shared.len(), lost.len()), (183, 388, 18), "{lost:?}");
    }

    #[test]
    fn a_saved_location_round_trips() {
        let path = std::env::temp_dir().join(format!("nebo-test-{}", std::process::id())).join("location");
        let loc = Location {
            site: Site::from_deg(31.9583, -111.5967, 2096.0),
            name: "Kitt Peak".into(),
            source: Source::Saved,
        };
        write(&path, &loc).unwrap();
        let back = read(&path, Source::Saved, None).unwrap();
        assert_eq!(back.label(), "Kitt Peak 31.96°N 111.60°W");
        assert!((back.site.elev - 2096.0).abs() < 1e-9 && (back.site.lat - loc.site.lat).abs() < 1e-6);
        assert!(read(&path, Source::Ip, Some(Duration::from_secs(60))).is_some());
        assert!(read(&path, Source::Ip, Some(Duration::ZERO)).is_none());
        std::fs::write(&path, "lat = 123\nlon = 4\n").unwrap();
        assert!(read(&path, Source::Saved, None).is_none());
        // a file that someone else wrote: nonsense numbers are refused, the name is cleaned
        std::fs::write(&path, "lat = 1\nlon = 2\nelev = NaN\n").unwrap();
        assert!(read(&path, Source::Saved, None).is_none());
        std::fs::write(&path, "lat = 1\nlon = 2\nname = evil\x1b]0;title\x07\n").unwrap();
        assert_eq!(read(&path, Source::Saved, None).unwrap().name, "evil]0;title");
        assert_ne!(
            config_file().map(|p| p.file_name().unwrap().to_owned()),
            cache_file().map(|p| p.file_name().unwrap().to_owned())
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn ip_replies_parse() {
        // the shapes of ipwho.is and geojs.io, with a place nobody lives in
        let a = parse_ip_reply(r#"{"success":true,"latitude":52.8125,"longitude":6.3961,"city":"Dwingeloo"}"#).unwrap();
        assert_eq!((a.label().as_str(), a.source.clone()), ("Dwingeloo 52.81°N 6.40°E", Source::Ip));
        let b = parse_ip_reply(r#"{"longitude":"-111.5967","city":"Kitt Peak","latitude":"31.9583","ip":"192.0.2.1"}"#)
            .unwrap();
        assert_eq!(b.label(), "Kitt Peak 31.96°N 111.60°W");
        assert!(parse_ip_reply(r#"{"success":false,"message":"limit"}"#).is_none());
        assert!(parse_ip_reply(r#"{"latitude":0,"longitude":0}"#).is_none());
        assert!(parse_ip_reply("<html>captive portal</html>").is_none());
        assert_eq!(parse_ip_reply(r#"{"latitude":1,"longitude":2,"city":"A\u0007B"}"#).unwrap().name, "A\\u0007B");
    }
}
