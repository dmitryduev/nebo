//! What else is up there: satellites and passing rocks, loaded while nebo runs and placed in the sky of
//! one instant. The element sets and tracks come through the cache (`store`); nothing here knows about
//! the screen.

use crate::astro::*;
use crate::ephem::{Body, Sky};
use crate::rocks::{self, Rock};
use crate::sats::{self, Lookout, Sat, SatPlace};
use crate::store::{Resource, Store};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime};

/// The three everybody asks for, under the names everybody uses: (catalogue number, name, what to type).
const NAMED: [(u32, &str, &[&str]); 3] = [
    (25544, "ISS", &["iss", "spacestation", "internationalspacestation", "zarya"]),
    (48274, "Tiangong", &["tiangong", "css", "tianhe", "chinesespacestation"]),
    (20580, "Hubble", &["hubble", "hst", "hubblespacetelescope"]),
];

/// Which satellites: the stations and the hundred and fifty brightest; those and every Starlink; or every
/// active satellite there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Bright,
    Starlink,
    Active,
}

impl Set {
    pub const ALL: [Set; 3] = [Set::Bright, Set::Starlink, Set::Active];
    /// CelesTrak's groups that make it up.
    fn groups(self) -> &'static [&'static str] {
        match self {
            Set::Bright => &["stations", "visual"],
            Set::Starlink => &["stations", "visual", "starlink"],
            Set::Active => &["stations", "visual", "active"],
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Set::Bright => "bright",
            Set::Starlink => "starlink",
            Set::Active => "active",
        }
    }
    pub fn next(self) -> Set {
        Set::ALL[(Set::ALL.iter().position(|s| *s == self).unwrap() + 1) % 3]
    }
}

fn group(name: &str) -> Resource {
    Resource {
        url: format!("https://celestrak.org/NORAD/elements/gp.php?GROUP={name}&FORMAT=csv"),
        file: format!("gp-{name}.csv"),
        // CelesTrak makes new sets every two hours and refuses to hand the same one out twice
        max_age: Duration::from_secs(2 * 3600),
        // the table, with at least one satellite in it: not a page that says why there is no table
        valid: |text| text.starts_with("OBJECT_NAME") && text.lines().nth(1).is_some(),
    }
}

/// Lower-case letters and digits only: "STARLINK-1234", "starlink 1234" and "Starlink1234" are one name.
pub fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A loaded set of satellites.
#[derive(Default)]
pub struct SatSet {
    pub sats: Vec<Sat>,
    keys: Vec<String>,
    by_id: HashMap<u32, u32>,
    /// When the oldest of its groups was fetched.
    pub fetched: Option<SystemTime>,
    /// The epoch of the middle one of its element sets, JD UTC: how old "the elements" are.
    pub epoch: f64,
    /// Every group of the set that was asked for is in it (a big one may not have come yet).
    pub complete: bool,
}

impl SatSet {
    /// From element-set tables, each with the time it was fetched; a satellite in several is taken once.
    pub fn new(tables: &[(String, SystemTime)]) -> SatSet {
        let mut set = SatSet { fetched: tables.iter().map(|t| t.1).min(), complete: true, ..SatSet::default() };
        for sat in tables.iter().flat_map(|t| sats::parse(&t.0).unwrap_or_default()) {
            if !set.by_id.contains_key(&sat.id) {
                set.by_id.insert(sat.id, set.sats.len() as u32);
                set.keys.push(plain(&sat.name));
                set.sats.push(sat);
            }
        }
        let mut epochs: Vec<f64> = set.sats.iter().map(|s| s.epoch).collect();
        epochs.sort_by(f64::total_cmp);
        set.epoch = epochs.get(epochs.len() / 2).copied().unwrap_or_default();
        set
    }
    pub fn index(&self, id: u32) -> Option<usize> {
        self.by_id.get(&id).map(|i| *i as usize)
    }
    /// The name to show: "ISS" for "ISS (ZARYA)", otherwise CelesTrak's.
    pub fn label(&self, i: usize) -> &str {
        let sat = &self.sats[i];
        NAMED.iter().find(|n| n.0 == sat.id).map_or(sat.name.as_str(), |n| n.1)
    }
    /// Whether it is one of the named three, which are labelled without being asked.
    pub fn named(&self, i: usize) -> bool {
        NAMED.iter().any(|n| n.0 == self.sats[i].id)
    }
    /// Matches for a typed name or catalogue number: (rank as in `objects::search`, index).
    pub fn search(&self, query: &str) -> Vec<(u8, usize)> {
        let q = plain(query);
        if q.is_empty() {
            return Vec::new();
        }
        let long = q.len() >= 3;
        let mut hits: Vec<(u8, usize)> = self
            .keys
            .iter()
            .enumerate()
            .filter_map(|(i, key)| {
                let id = self.sats[i].id;
                let alias = NAMED.iter().find(|n| n.0 == id).is_some_and(|n| n.2.contains(&q.as_str()));
                let rank = if alias || *key == q || id.to_string() == q {
                    0
                } else if key.starts_with(&q) {
                    1
                } else if long && key.contains(&q) {
                    2
                } else {
                    return None;
                };
                Some((rank, i))
            })
            .collect();
        hits.sort();
        hits
    }
    /// From the cache and, where that is stale and the store is online, from CelesTrak: as many of the
    /// set's groups as can be had. None if none can.
    pub fn load(store: &Store, set: Set) -> Option<SatSet> {
        let mut store = store.clone();
        let mut tables = Vec::new();
        for group in set.groups().iter().map(|g| group(g)) {
            tables.extend(store.get(&group).map(|c| (c.text, c.fetched)));
            // CelesTrak wants a program that gets anything but the data to stop asking: once a group has
            // failed (now, or lately enough to be left alone still), the others come from the cache
            store.offline |= store.failure(&group).is_some();
        }
        (!tables.is_empty()).then(|| SatSet { complete: tables.len() == set.groups().len(), ..SatSet::new(&tables) })
    }
    /// Whether `load` would go to the network.
    pub fn stale(store: &Store, set: Set) -> bool {
        set.groups().iter().any(|g| store.stale(&group(g)))
    }
}

/// The two seven-day blocks, counted from midnight UTC, that cover three and a half days either side of a
/// JD: block k is JD 7k + 0.5 to 7k + 7.5.
pub fn weeks(jd: f64) -> [i64; 2] {
    [((jd - 4.0) / 7.0).floor() as i64, ((jd + 3.0) / 7.0).floor() as i64]
}

/// JPL's close-approach list for block `block`, as things stand at `now`; None for a year the list does not
/// cover (it runs from 1900 to 2200; "12000-02-2" is not a date it would understand anyway).
fn cad(block: i64, now: f64) -> Option<Resource> {
    let day = |jd: f64| {
        let (y, m, d, ..) = ymdhms(jd);
        (1900..=2200).contains(&y).then(|| format!("{y:04}-{m:02}-{d:02}"))
    };
    let from = block as f64 * 7.0 + 0.5;
    let (first, last) = (day(from)?, day(from + 7.0)?);
    Some(Resource {
        url: format!(
            "https://ssd-api.jpl.nasa.gov/cad.api?date-min={first}&date-max={last}&dist-max=10LD&fullname=true"
        ),
        file: format!("cad-{block}.json"),
        // new rocks are found every night: a list for these weeks is good for six hours, an old one for a year
        max_age: Duration::from_secs(if (from - now).abs() < 21.0 { 6 * 3600 } else { 400 * 86_400 }),
        valid: |text| text.contains("\"signature\""),
    })
}

/// The Horizons table of a rock's path, as things stand at `now`.
fn track(rock: &Rock, now: f64) -> Resource {
    Resource {
        url: rock.horizons_url(),
        file: format!("track-{}-{:.0}.txt", plain(&rock.name), rock.ca * 10.0),
        // orbits of new rocks are still being refined; one that went by three days ago will not change
        max_age: Duration::from_secs(if rock.ca > now - 3.0 { 86_400 } else { 400 * 86_400 }),
        valid: |text| rocks::parse_vectors(text).is_ok(),
    }
}

/// The week's rocks around a time: the close-approach list of the blocks that cover three and a half days
/// either side, and the spacecraft flybys written into nebo; nearest first. Each comes with its track if the
/// cache has it, or the network gives it and `fetch` wants it (asked again before every request, so that a
/// caller can change its mind); `each` is told the list as it fills.
pub fn load_rocks(store: &Store, jd: f64, fetch: &dyn Fn(&Rock) -> bool, each: &mut dyn FnMut(Vec<Rock>)) {
    const WINDOW: f64 = 3.5;
    let now = jd_now();
    let mut list = rocks::flybys(jd, WINDOW);
    // JPL wants a client to back off when it is silent, in trouble or says "too many requests". From such
    // an answer on (and while the note of it stands) nothing more is asked of JPL here, neither the other
    // list nor any track: the lists and Horizons have two host names, but they are one JPL. What the cache
    // has still serves.
    let mut jpl = store.clone();
    for week in weeks(jd).iter().filter_map(|block| cad(*block, now)) {
        let copy = jpl.get(&week);
        list.extend(copy.and_then(|c| rocks::parse_cad(&c.text).ok()).unwrap_or_default());
        jpl.offline |= jpl.unwell(&week);
    }
    list.retain(|r| (r.ca - jd).abs() <= WINDOW);
    list.sort_by(|a, b| a.dist.total_cmp(&b.dist));
    // the same approach may be on both lists
    let mut seen = std::collections::HashSet::new();
    list.retain(|r| seen.insert((r.name.clone(), (r.ca * 100.0).round() as i64)));
    // first what the cache has, at once; then the rest, one request at a time with a pause, as JPL asks
    for rock in &mut list {
        rock.track =
            store.cached(&track(rock, now)).and_then(|c| rocks::parse_vectors(&c.text).ok()).unwrap_or_default();
    }
    each(list.clone());
    let mut asked_before = false;
    for i in 0..list.len() {
        let resource = track(&list[i], now);
        if jpl.stale(&resource) && fetch(&list[i]) {
            if asked_before {
                std::thread::sleep(Duration::from_secs(1));
            }
            asked_before = true;
            if let Some(nodes) = jpl.get(&resource).and_then(|c| rocks::parse_vectors(&c.text).ok()) {
                list[i].track = nodes;
                each(list.clone());
            }
            // each is asked for again when the week is next loaded, one at a time
            if jpl.unwell(&resource) {
                break;
            }
        }
    }
}

/// A rock as seen from the site at one instant.
#[derive(Clone, Debug)]
pub struct RockPlace {
    /// East-north-up direction, no refraction.
    pub enu: V3,
    /// Astrometric direction in the J2000 frame.
    pub j2000: V3,
    /// Distance from the site, km.
    pub range: f64,
    /// Where it was and will be against the stars, half an hour either side, a minute apart.
    pub trail: Vec<V3>,
}

/// Everything in the traffic layer at one instant, for one site.
#[derive(Default)]
pub struct Now {
    pub sats: Arc<SatSet>,
    /// One per satellite of `sats`.
    pub places: Vec<SatPlace>,
    pub rocks: Arc<Vec<Rock>>,
    /// One per rock; None while its track has not come, or outside it.
    pub rock_places: Vec<Option<RockPlace>>,
    /// Satellites above the horizon, and how many of those are in sunlight.
    pub up: usize,
    pub lit: usize,
    /// The Sun is more than 6 degrees down: a satellite in sunlight can be seen.
    pub dark: bool,
}

impl std::fmt::Debug for Now {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Now({} satellites, {} rocks)", self.sats.sats.len(), self.rocks.len())
    }
}

/// The loaded traffic and the bookkeeping that keeps a frame cheap. The satellites near the horizon or
/// above it are propagated every frame; of the rest an eighth, in turn, so that a frame never has to move
/// them all. Only after a jump in time (or a new set, or a new site) is everything moved at once.
#[derive(Default)]
pub struct Traffic {
    pub sats: Arc<SatSet>,
    pub rocks: Arc<Vec<Rock>>,
    last: Option<Arc<Now>>,
    /// When the present round through the catalogue began, and for which site.
    round: Option<(f64, Site)>,
    /// How far the round has got, and who is near the horizon or above it.
    cursor: usize,
    near: Vec<u32>,
    /// A satellite to move every frame wherever it is: the selected one, whose numbers are on the screen.
    pub watch: Option<u32>,
}

/// Seconds of sky time a round may take. A low satellite at the horizon is 2,300 km away and crosses 0.19
/// degrees a second at most: in this long it cannot climb from below `NEAR` to the horizon unnoticed.
const SWEEP: f64 = 15.0;
const NEAR: f32 = -0.105; // the sine of -6 degrees
const SLICES: usize = 8;

impl Traffic {
    pub fn set_sats(&mut self, sats: SatSet) {
        (self.sats, self.round) = (Arc::new(sats), None);
    }
    pub fn set_rocks(&mut self, rocks: Vec<Rock>) {
        self.rocks = Arc::new(rocks);
    }

    /// The traffic of the sky's instant. `sats` and `rocks`: which of the two are wanted at all.
    pub fn now(&mut self, sky: &Sky, sats: bool, rocks: bool) -> Arc<Now> {
        let look = Lookout::new(sky);
        let jd = sky.epoch.jd_ut;
        let mut now = Now {
            sats: if sats { self.sats.clone() } else { Arc::default() },
            rocks: if rocks { self.rocks.clone() } else { Arc::default() },
            dark: az_alt(sky.body(Body::Sun)).1 < -6f64.to_radians(),
            ..Now::default()
        };
        let all = &now.sats.sats;
        let near = |p: &SatPlace| p.enu[2] as f32 > NEAR;
        let in_time = self.round.is_some_and(|(at, site)| (jd - at).abs() * 86_400.0 < SWEEP && site == sky.site);
        match &self.last {
            Some(last) if in_time && last.places.len() == all.len() => {
                now.places = last.places.clone();
                for i in &self.near {
                    now.places[*i as usize] = look.place(&all[*i as usize]);
                }
                if let Some(i) = self.watch.and_then(|id| now.sats.index(id)) {
                    now.places[i] = look.place(&all[i]);
                }
                // the next eighth of the rest; whoever has come near the horizon joins the ones watched
                let end = (self.cursor + all.len().div_ceil(SLICES)).min(all.len());
                for (i, sat) in all.iter().enumerate().take(end).skip(self.cursor) {
                    if !near(&last.places[i]) {
                        now.places[i] = look.place(sat);
                        if near(&now.places[i]) {
                            self.near.push(i as u32);
                        }
                    }
                }
                self.cursor = end;
                if end == all.len() {
                    // the round is done: forget the ones that have gone down, and begin again
                    self.near.retain(|i| near(&now.places[*i as usize]));
                    (self.cursor, self.round) = (0, Some((jd, sky.site)));
                }
            }
            _ => {
                now.places = all.iter().map(|s| look.place(s)).collect();
                self.near = (0..all.len() as u32).filter(|i| near(&now.places[*i as usize])).collect();
                (self.cursor, self.round) = (0, Some((jd, sky.site)));
            }
        }
        now.up = now.places.iter().filter(|p| p.up()).count();
        now.lit = now.places.iter().filter(|p| p.up() && p.sunlit).count();
        now.rock_places = now.rocks.iter().map(|r| rock_place(r, sky)).collect();
        let now = Arc::new(now);
        self.last = Some(now.clone());
        now
    }
}

fn rock_place(rock: &Rock, sky: &Sky) -> Option<RockPlace> {
    let (j2000, range) = rock.look(sky, 0.0)?;
    let trail = (-30..=30).filter_map(|m| rock.look(sky, m as f64 * 60.0)).map(|(dir, _)| sky.fixed(dir)).collect();
    Some(RockPlace { enu: sky.fixed(j2000), j2000, range, trail })
}

/// What to ask the worker for.
pub enum Want {
    Sats(Set),
    /// The rocks around this JD.
    Rocks(f64),
}

pub enum Got {
    Sats(Set, SatSet),
    Rocks(Vec<Rock>),
}

/// The worker: one thread that reads the cache and talks to the network, so that the screen never waits.
pub struct Feed {
    want: Sender<Want>,
    replies: Receiver<Reply>,
    /// Requests sent and not yet finished; and how many were ever sent.
    pub pending: usize,
    pub asked: usize,
    /// The worker reads the cache only.
    pub offline: bool,
    /// The JD (its bits) of the newest request for rocks: an older one stops fetching tracks.
    newest: Arc<std::sync::atomic::AtomicU64>,
}

enum Reply {
    Got(Got),
    /// A request has been dealt with, whatever came of it.
    Done,
}

impl Feed {
    pub fn start(store: Store) -> Feed {
        let (want, wanted) = mpsc::channel::<Want>();
        let (reply, replies) = mpsc::channel::<Reply>();
        let offline = store.offline;
        let newest = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let latest = newest.clone();
        // named, so that a panic in it can be told from one in the atlas (which must give the terminal back)
        let worker = std::thread::Builder::new().name("traffic".into());
        let _ = worker.spawn(move || {
            while let Ok(mut want) = wanted.recv() {
                // of several requests for rocks in a row only the last matters: the clock has run on
                while let Ok(next) = wanted.try_recv() {
                    if !matches!((&want, &next), (Want::Rocks(_), Want::Rocks(_))) {
                        serve(&store, want, &reply, &latest);
                    } else if reply.send(Reply::Done).is_err() {
                        return;
                    }
                    want = next;
                }
                serve(&store, want, &reply, &latest);
            }
        });
        Feed { want, replies, pending: 0, asked: 0, offline, newest }
    }
    pub fn ask(&mut self, want: Want) {
        if let Want::Rocks(jd) = want {
            self.newest.store(jd.to_bits(), std::sync::atomic::Ordering::Release);
        }
        if self.want.send(want).is_ok() {
            (self.pending, self.asked) = (self.pending + 1, self.asked + 1);
        }
    }
    /// The next thing that has arrived, if anything has.
    pub fn poll(&mut self) -> Option<Got> {
        loop {
            match self.replies.try_recv() {
                Ok(Reply::Got(got)) => return Some(got),
                Ok(Reply::Done) => self.pending = self.pending.saturating_sub(1),
                Err(mpsc::TryRecvError::Empty) => return None,
                // the worker is gone: nothing more will come, and nothing is waited for
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = 0;
                    return None;
                }
            }
        }
    }
}

fn serve(store: &Store, want: Want, reply: &Sender<Reply>, latest: &std::sync::atomic::AtomicU64) {
    match want {
        Want::Sats(set) => {
            // what the cache has, at once; then, if that was stale, what CelesTrak has now
            let cache = Store { offline: true, ..store.clone() };
            let stale = SatSet::stale(store, set);
            if let Some(sats) = SatSet::load(&cache, set) {
                let _ = reply.send(Reply::Got(Got::Sats(set, sats)));
            }
            if stale && let Some(sats) = SatSet::load(store, set) {
                let _ = reply.send(Reply::Got(Got::Sats(set, sats)));
            }
        }
        // tracks are fetched while this is still the date that is wanted: the clock may have been moved on
        Want::Rocks(jd) => load_rocks(
            store,
            jd,
            &|_| latest.load(std::sync::atomic::Ordering::Acquire) == jd.to_bits(),
            &mut |rocks| {
                let _ = reply.send(Reply::Got(Got::Rocks(rocks)));
            },
        ),
    }
    let _ = reply.send(Reply::Done);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_of_the_house() {
        // CelesTrak makes new element sets every two hours and refuses to give one out twice: a set is not
        // asked for again sooner, and what comes must be a table with a satellite in it
        let stations = group("stations");
        assert_eq!(stations.max_age, Duration::from_secs(7200));
        assert_eq!(stations.url, "https://celestrak.org/NORAD/elements/gp.php?GROUP=stations&FORMAT=csv");
        assert!((stations.valid)("OBJECT_NAME,OBJECT_ID\nISS (ZARYA),1998-067A\n"));
        assert!(!(stations.valid)("OBJECT_NAME,OBJECT_ID\n"));
        assert!(!(stations.valid)("GP data has not updated since your last successful download of GROUP=stations"));
        // every set holds the stations and the brightest, so that the named three are always there
        for set in Set::ALL {
            assert!(set.groups().starts_with(&["stations", "visual"]) && set.next() != set);
        }
        assert_eq!(plain("STARLINK-1234 (x)"), "starlink1234x");
        // JPL's close-approach list: new rocks are found every night, so the list of a week near today is
        // good for six hours, and that of a week long gone or far ahead for more than a year. Block 351625
        // is 1 to 8 December 2026.
        let now = 2_461_376.0;
        let hours = |r: &Resource| r.max_age.as_secs_f64() / 3600.0;
        let near = cad(351_625, now).unwrap();
        assert_eq!(
            near.url,
            "https://ssd-api.jpl.nasa.gov/cad.api?date-min=2026-12-01&date-max=2026-12-08&dist-max=10LD&fullname=true"
        );
        assert_eq!((near.file.as_str(), hours(&near)), ("cad-351625.json", 6.0));
        assert_eq!(hours(&cad(351_625 - 2, now).unwrap()), 6.0);
        assert_eq!(hours(&cad(351_625 + 4, now).unwrap()), 400.0 * 24.0);
        assert_eq!(hours(&cad(351_625 - 5, now).unwrap()), 400.0 * 24.0);
        assert!(cad(351_625 + 600_000, now).is_none(), "a week of the year 13500 was asked for");
        // a track is good for a day while the orbit may still be refined, and for good once the rock went by
        // three days ago
        let clipper = &rocks::flybys(2_461_378.0, 3.5)[0];
        assert_eq!(hours(&track(clipper, clipper.ca - 10.0)), 24.0);
        assert_eq!(hours(&track(clipper, clipper.ca + 2.9)), 24.0);
        assert_eq!(hours(&track(clipper, clipper.ca + 3.1)), 400.0 * 24.0);
        assert_eq!(track(clipper, now).file, "track-europaclipper-24613783.txt");
    }
}
