//! The interactive atlas: a clock, a view, what is selected, and what the keys and the mouse do to them.

use crate::astro::*;
use crate::ephem::{Body, Pass, Sky, pass};
use crate::location::{Location, local_offset, time_zone_known};
use crate::objects::{Object, search_all, size_range};
use crate::render::*;
use crate::rocks::{LUNAR_DISTANCE_KM, Rock};
use crate::sats::{self, SatPass};
use crate::traffic::{Feed, Got, Set, Traffic, Want};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::time::{Duration, Instant, SystemTime};

/// Simulated time: a Julian date (UT) that runs at `rate` simulated seconds per real second. Real seconds
/// are the wall clock's, so that "real time" is still the time after the lid has been shut for an hour.
pub struct Clock {
    base_jd: f64,
    base: SystemTime,
    pub rate: f64,
    /// The rate to go back to after a pause.
    resume: f64,
}

const RATES: [f64; 6] = [1.0, 10.0, 60.0, 600.0, 3600.0, 86_400.0];

impl Clock {
    pub fn new(jd: f64, rate: f64) -> Self {
        Clock { base_jd: jd, base: SystemTime::now(), rate, resume: if rate == 0.0 { 1.0 } else { rate } }
    }
    pub fn now(&self) -> f64 {
        self.base_jd + self.rate * self.base.elapsed().unwrap_or_default().as_secs_f64() / 86_400.0
    }
    pub fn set(&mut self, jd: f64) {
        (self.base_jd, self.base) = (jd, SystemTime::now());
    }
    pub fn set_rate(&mut self, rate: f64) {
        self.set(self.now());
        if rate != 0.0 {
            self.resume = rate;
        }
        self.rate = rate;
    }
    pub fn toggle(&mut self) {
        self.set_rate(if self.rate == 0.0 { self.resume } else { 0.0 });
    }
    /// One step up (+1) or down (-1) the ladder -86400x .. -1x, 1x .. 86400x.
    pub fn shift(&mut self, by: i32) {
        let current = if self.rate == 0.0 { self.resume } else { self.rate };
        let i = RATES.iter().position(|r| *r >= current.abs()).unwrap_or(RATES.len() - 1) as i32;
        let rung = if current > 0.0 { i } else { -1 - i } + by; // ..., -2: -10x, -1: -1x, 0: 1x, 1: 10x, ...
        let rung = rung.clamp(-(RATES.len() as i32), RATES.len() as i32 - 1);
        self.set_rate(if rung >= 0 { RATES[rung as usize] } else { -RATES[(-1 - rung) as usize] });
    }
    fn label(&self) -> String {
        match self.rate {
            0.0 => "paused".into(),
            1.0 => "real time".into(),
            r if r.abs() >= 86_400.0 => format!("{:+} d/s", r / 86_400.0),
            r if r.abs() >= 3_600.0 => format!("{:+} h/s", r / 3_600.0),
            r if r.abs() >= 60.0 => format!("{:+} min/s", r / 60.0),
            r => format!("{r:+} s/s"),
        }
    }
}

pub enum Mode {
    Normal,
    Search {
        query: String,
        hits: Vec<Object>,
        cursor: usize,
    },
    Time {
        input: String,
        error: String,
    },
    /// The week's close approaches, as a list.
    Week {
        cursor: usize,
    },
    Help,
}

pub struct App {
    pub location: Location,
    pub clock: Clock,
    pub view: View,
    pub layers: Layers,
    pub selected: Option<Object>,
    /// Keep the selection in the middle as the sky turns.
    pub track: bool,
    pub mode: Mode,
    pub palette: Palette,
    /// Show the system's local time next to UTC.
    pub local_time: bool,
    pub sky: Sky,
    /// Satellites and passing rocks: what is loaded, which satellites are wanted, and the worker that
    /// reads the cache and the network for them (none: nothing is fetched, as in `--once` and the tests).
    pub traffic: Traffic,
    pub set: Set,
    pub feed: Option<Feed>,
    /// What the worker was last asked for, and when: the set; the rocks around a date.
    asked_set: Option<(Set, Instant)>,
    asked_rocks: Option<(f64, Instant)>,
    /// A satellite or rock named on the command line that has not been found yet: the worker is fetching.
    pub wanted: Option<String>,
    /// Something to say once, at the top of the sky, until the next key.
    note: Option<String>,
    /// The set whose satellites are loaded.
    loaded: Option<Set>,
    pass: Option<(Object, f64, Pass)>,
    /// The next pass of the selected satellite: (its number, when this was worked out, the pass).
    sat_pass: Option<(u32, f64, Option<SatPass>)>,
    sky_area: Rect,
    press: Option<(u16, u16, bool)>,
}

const BAR: [u8; 3] = [14, 18, 30];
// 78 characters: it has to fit a terminal of 80
const KEYS: &str = "/ search  arrows pan  +/- zoom  space pause  , . speed  : date  ? help  q quit";
const HELP: &[(&str, &str)] = &[
    ("look", ""),
    ("arrows, h j k l", "pan (faster: shift, or H J K L); or drag the mouse"),
    ("+ -, wheel", "zoom"),
    ("home", "back to the opening view"),
    ("/", "search: a star, a planet, M31, a constellation"),
    ("click, enter", "select what is under the pointer, or at the centre"),
    ("t", "track the selection; esc lets go of it"),
    ("time", ""),
    ("space", "pause, resume"),
    (", .", "slower, faster; through zero runs backwards"),
    ("[ ]  { }", "back, forward an hour; a day"),
    ("n", "now, in real time"),
    (":", "go to a date (UTC)"),
    ("show", ""),
    ("c v s m", "figures, their names, star names, Messier objects"),
    ("a e x", "alt-az grid, equatorial grid, ecliptic"),
    ("g f", "the ground, refraction"),
    ("9 0", "fewer, more stars"),
    ("o O", "satellites; the next set: bright, Starlink, all"),
    ("r w", "passing rocks; the week's list (enter goes there)"),
    ("", ""),
    ("q", "quit"),
];

fn hms(ra: f64) -> String {
    let s = (ra.rem_euclid(TAU) / TAU * 86_400.0).round() as u32 % 86_400;
    format!("{:02}h{:02}m{:02}s", s / 3600, s / 60 % 60, s % 60)
}

/// "9,607": kilometres with their thousands apart.
pub fn thousands(km: f64) -> String {
    let digits = format!("{:.0}", km.abs());
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A distance from the Earth in the unit that suits it: kilometres close in, lunar distances further out.
pub fn how_far(km: f64) -> String {
    match km / LUNAR_DISTANCE_KM {
        ld if ld < 0.1 => format!("{} km", thousands(km)),
        ld if ld < 10.0 => format!("{ld:.2} lunar distances"),
        ld => format!("{ld:.0} lunar distances"),
    }
}

/// "Thu  3 Dec 20:14" (UTC), the day of the month two wide so that a list of them lines up.
fn day_and_time(jd: f64) -> String {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, month, day, h, mi, _) = ymdhms(jd);
    let weekday = ((jd + 0.5).floor() as i64).rem_euclid(7) as usize; // JD 0 was a Monday
    format!("{} {day:>2} {} {h:02}:{mi:02}", DAYS[weekday], MONTHS[month as usize - 1])
}

/// The eight winds.
pub fn compass(az: f64) -> &'static str {
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][(az.to_degrees() / 45.0).round().rem_euclid(8.0) as usize]
}

/// How one line of the week's list reads.
fn approach(rock: &Rock) -> String {
    let what = match rock.size() {
        Some((small, large)) => format!("{} m", size_range(small, large)),
        None => "spacecraft".into(),
    };
    format!("{}  {:<15} {:<21} {what}", day_and_time(rock.ca), rock.name, how_far(rock.dist))
}

fn dms(dec: f64) -> String {
    let a = (dec.to_degrees().abs() * 60.0).round() as u32;
    format!("{}{:02}°{:02}′", if dec < 0.0 { '-' } else { '+' }, a / 60, a % 60)
}

impl App {
    pub fn new(location: Location, jd: f64, rate: f64, palette: Palette) -> Self {
        let sky = Sky::new(jd, location.site);
        let view = Self::opening_view(&location);
        App {
            location,
            clock: Clock::new(jd, rate),
            view,
            layers: Layers::default(),
            selected: None,
            track: false,
            mode: Mode::Normal,
            palette,
            local_time: true,
            sky,
            traffic: Traffic::default(),
            set: Set::Bright,
            feed: None,
            asked_set: None,
            asked_rocks: None,
            wanted: None,
            note: None,
            loaded: None,
            pass: None,
            sat_pass: None,
            sky_area: Rect::default(),
            press: None,
        }
    }

    /// Takes in what the worker has fetched and asks it for what is wanted now; true if anything came.
    pub fn poll(&mut self) -> bool {
        let Some(feed) = &mut self.feed else { return false };
        let before = feed.pending;
        let mut arrived = Vec::new();
        while let Some(got) = feed.poll() {
            arrived.push(got);
        }
        // a request that ended with nothing changes what the top line says, too
        let changed = !arrived.is_empty() || feed.pending != before;
        let jd = self.clock.now();
        // satellites: only for a date that today's elements can say something about
        if self.layers.satellites && (jd - jd_now()).abs() < sats::STALE_DAYS {
            // a set made more than two hours ago has been replaced at CelesTrak; ask at most every quarter of an hour
            let fetched = self.traffic.sats.fetched;
            let old = self.loaded != Some(self.set)
                || fetched.is_none_or(|t| t.elapsed().unwrap_or_default() > Duration::from_secs(7200));
            let again = Duration::from_secs(900);
            if !self.asked_set.is_some_and(|(set, at)| set == self.set && (!old || at.elapsed() < again)) {
                feed.ask(Want::Sats(self.set));
                self.asked_set = Some((self.set, Instant::now()));
            }
        }
        // rocks: when the date on the screen has moved half a day from the one they were asked for, and every
        // six hours anyway (the list grows, orbits are refined); not while the days fly by
        let due =
            |(at_jd, at): (f64, Instant)| (jd - at_jd).abs() > 0.5 || at.elapsed() > Duration::from_secs(6 * 3600);
        if self.layers.rocks && self.clock.rate.abs() <= 600.0 && self.asked_rocks.is_none_or(due) {
            feed.ask(Want::Rocks(jd));
            self.asked_rocks = Some((jd, Instant::now()));
        }
        let idle = feed.pending == 0;
        for got in arrived {
            match got {
                Got::Sats(set, sats) if set == self.set => self.set_sats(set, sats),
                Got::Sats(..) => {}
                Got::Rocks(rocks) => self.set_rocks(rocks),
            }
        }
        // what `--at` named, once it has come and has a place in the sky
        if changed && let Some(name) = self.wanted.clone() {
            self.refresh(jd);
            let placed = |o: &Object| matches!(o, Object::Sat(_) | Object::Rock(_)) && o.enu(&self.sky)[2] > -1.0;
            let found = search_all(&name, 8, &self.sky).into_iter().find(placed);
            if let Some(o) = found {
                self.select(o, true);
            }
            if found.is_none() && idle {
                self.note = Some(format!("nothing called '{name}' has come"));
            }
            if found.is_some() || idle {
                self.wanted = None;
            }
        }
        changed
    }

    /// The satellites of a set, loaded.
    pub fn set_sats(&mut self, set: Set, sats: crate::traffic::SatSet) {
        self.loaded = sats.complete.then_some(set);
        self.traffic.set_sats(sats);
    }

    /// A new list of rocks; the selected one, if it is still on it, stays selected.
    pub fn set_rocks(&mut self, rocks: Vec<Rock>) {
        if let Some(Object::Rock(i)) = self.selected {
            let name = self.traffic.rocks.get(i as usize).map(|r| r.name.as_str());
            self.selected = rocks.iter().position(|r| Some(r.name.as_str()) == name).map(|i| Object::Rock(i as u16));
        }
        self.traffic.set_rocks(rocks);
    }

    /// The rocks of the sky's instant in the order of their closest approaches: (index, rock).
    fn week(&self) -> Vec<(usize, &Rock)> {
        let mut week: Vec<(usize, &Rock)> = self.traffic.rocks.iter().enumerate().collect();
        week.sort_by(|a, b| a.1.ca.total_cmp(&b.1.ca));
        week
    }

    /// The line over the sky that counts the traffic, in pieces: most wanted first.
    fn traffic_line(&self) -> Vec<String> {
        let mut parts: Vec<String> = self.note.iter().cloned().collect();
        parts.extend(self.wanted.iter().map(|name| format!("looking for {name}")));
        let fetching = self.feed.as_ref().is_some_and(|f| f.pending > 0);
        // why the set that is wanted is not the one on the screen
        let set = self.set.name();
        let missing = |some: bool| match &self.feed {
            _ if self.loaded == Some(self.set) => None,
            Some(feed) if fetching && feed.offline => Some(format!("reading the {set} set")),
            Some(_) if fetching => Some(format!("fetching the {set} set")),
            Some(feed) if feed.offline => Some(format!("the {set} set is not in the cache")),
            // no answer is asked about again in a quarter of an hour, a refusal when the set is due again
            Some(_) => Some(format!("the {set} set did not come: nebo will ask again")),
            // one frame and no worker: what is here is all that could be had
            None if some => Some(format!("part of the {set} set is missing")),
            None => None,
        };
        if self.layers.satellites {
            match self.sky.traffic.as_deref().filter(|now| !now.sats.sats.is_empty()) {
                // two weeks from their epoch the elements say where the orbit is, not where the satellite is
                Some(now) if (self.sky.epoch.jd_ut - now.sats.epoch).abs() > sats::STALE_DAYS => {
                    parts.push("satellites: the elements are more than two weeks from this date".into())
                }
                Some(now) => {
                    // "look up" is for the ones the eye has a chance with: not the far ones, lit as they are
                    let chance = now.dark && now.places.iter().any(|p| p.up() && p.bright());
                    let lit = if chance { "in sunlight: look up" } else { "in sunlight" };
                    parts.push(format!("{} satellites up, {} {lit}", now.up, now.lit));
                    // the epoch of the elements, which is when the orbit was measured and not when nebo
                    // fetched it: a set fetched this minute is half a day old by its epochs
                    let days = self.sky.epoch.jd_ut - now.sats.epoch;
                    let when = if days > 0.0 { "ago" } else { "later" };
                    parts.push(match days.abs() {
                        d if d < 1.0 / 24.0 => "orbits measured this hour".into(),
                        d if d < 2.0 => format!("orbits measured {:.0} h {when}", d * 24.0),
                        d => format!("orbits measured {d:.0} d {when}"),
                    });
                    parts.extend(missing(true));
                }
                None => parts.extend(missing(false)),
            }
        }
        if self.layers.rocks && !self.traffic.rocks.is_empty() {
            parts.push(format!("{} passing the Earth this week (w)", self.traffic.rocks.len()));
        }
        parts
    }

    /// Towards the equator (where the planets are), the horizon in the lower part of the frame.
    fn opening_view(location: &Location) -> View {
        let az = if location.site.lat >= 0.0 { 180f64 } else { 0.0 };
        View { az: az.to_radians(), alt: 27f64.to_radians(), fov: 110f64.to_radians() }
    }

    pub fn set_location(&mut self, location: Location) {
        // a new hemisphere turns the opening view around, but not a view the user has already moved
        if self.view == Self::opening_view(&self.location) {
            self.view = Self::opening_view(&location);
        }
        self.location = location;
        (self.pass, self.sat_pass) = (None, None);
    }

    /// Recomputes the sky for a time; call before `draw`.
    pub fn refresh(&mut self, jd: f64) {
        self.sky = Sky::new(jd, self.location.site);
        self.traffic.watch = match self.selected {
            Some(Object::Sat(id)) => Some(id),
            _ => None,
        };
        if !self.traffic.sats.sats.is_empty() || !self.traffic.rocks.is_empty() {
            self.sky.traffic = Some(self.traffic.now(&self.sky, self.layers.satellites, self.layers.rocks));
        }
        if let Some(o) = self.selected {
            if self.track {
                let (az, alt) = az_alt(self.scene().apparent(o.enu(&self.sky)));
                (self.view.az, self.view.alt) = (az, alt);
            }
            match o {
                // the next pass holds until it is over (or the clock is turned back)
                Object::Sat(id) => {
                    let known = |(of, at, pass): (u32, f64, Option<SatPass>)| {
                        of == id && jd >= at && jd - at < 0.5 && pass.is_none_or(|p| p.set > jd)
                    };
                    if !self.sat_pass.is_some_and(known) {
                        let sat = self.traffic.sats.index(id).map(|i| &self.traffic.sats.sats[i]);
                        let passes =
                            sat.map(|s| sats::passes(s, &self.location.site, jd - 0.02, 1.0, 10f64.to_radians()));
                        self.sat_pass = Some((id, jd, passes.and_then(|p| p.into_iter().find(|p| p.set > jd))));
                    }
                }
                Object::Rock(_) => {}
                // rising and setting move by seconds per minute at most: once a minute of simulated time is plenty
                _ if !self.pass.is_some_and(|(of, at, _)| of == o && (at - jd).abs() < 1.0 / 1440.0) => {
                    self.pass = Some((o, jd, pass(o.target(&self.sky), jd, &self.location.site)));
                }
                _ => {}
            }
        }
    }

    fn scene(&self) -> Scene<'_> {
        Scene { sky: &self.sky, view: self.view, layers: self.layers, selected: self.selected, palette: self.palette }
    }

    /// How long the event loop may sleep before the picture is stale; None: until a key is pressed.
    pub fn idle(&self) -> Option<Duration> {
        match self.clock.rate.abs() {
            0.0 => None,
            r if r <= 1.0 => {
                // real time: wake when the clock's seconds digit turns
                let frac = (self.clock.now() * 86_400.0).rem_euclid(1.0);
                let tick = if self.clock.rate > 0.0 { 1.0 - frac } else { frac };
                // a satellite overhead crosses a degree a second: four frames a second while any are up
                let moving = self.layers.satellites && self.sky.traffic.as_ref().is_some_and(|now| now.up > 0);
                Some(Duration::from_secs_f64(if moving { tick.min(0.25) } else { tick }.clamp(0.02, 1.0)))
            }
            _ => Some(Duration::from_millis(40)),
        }
    }

    fn select(&mut self, o: Object, centre: bool) {
        self.selected = Some(o);
        self.pass = None;
        self.track = false;
        if centre {
            let (az, alt) = az_alt(self.scene().apparent(o.enu(&self.sky)));
            (self.view.az, self.view.alt) = (az, alt);
        }
        self.refresh(self.sky.epoch.jd_ut);
    }

    fn pan(&mut self, d_az: f64, d_alt: f64) {
        self.track = false;
        self.view.alt = (self.view.alt + d_alt).clamp(-FRAC_PI_2, FRAC_PI_2);
        self.view.az = (self.view.az + d_az / self.view.alt.cos().max(0.2)).rem_euclid(TAU);
    }

    fn zoom(&mut self, factor: f64) {
        self.view.fov = (self.view.fov * factor).clamp(FOV_MIN, FOV_MAX);
    }

    /// Handles a key; true means quit.
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return true;
        }
        self.note = None;
        // ctrl-u and alt-x are commands to somebody, not letters
        let typing = !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match &mut self.mode {
            Mode::Help => self.mode = Mode::Normal,
            Mode::Search { query, hits, cursor } => match key.code {
                KeyCode::Esc => self.mode = Mode::Normal,
                KeyCode::Enter => {
                    let hit = hits.get(*cursor).copied();
                    self.mode = Mode::Normal;
                    if let Some(o) = hit {
                        self.select(o, true);
                    }
                }
                KeyCode::Up => *cursor = cursor.saturating_sub(1),
                KeyCode::Down | KeyCode::Tab => *cursor = (*cursor + 1).min(hits.len().saturating_sub(1)),
                KeyCode::Backspace | KeyCode::Char(_) if !typing => {}
                KeyCode::Backspace | KeyCode::Char(_) => {
                    match key.code {
                        // no name is longer than this, and a pasted page should not be searched for
                        KeyCode::Char(c) if query.chars().count() < 40 => query.push(c),
                        KeyCode::Char(_) => {}
                        _ => drop(query.pop()),
                    }
                    (*hits, *cursor) = (search_all(query, 8, &self.sky), 0);
                }
                _ => {}
            },
            Mode::Week { cursor } => match key.code {
                KeyCode::Up => *cursor = cursor.saturating_sub(1),
                KeyCode::Down | KeyCode::Tab => *cursor = (*cursor + 1).min(self.traffic.rocks.len().saturating_sub(1)),
                KeyCode::Enter => {
                    // to the moment it is closest, and look at it
                    let at = *cursor;
                    let chosen = self.week().get(at).map(|(i, rock)| (*i, rock.ca));
                    self.mode = Mode::Normal;
                    if let Some((i, ca)) = chosen {
                        self.clock.set(ca);
                        self.refresh(ca);
                        self.select(Object::Rock(i as u16), true);
                    }
                }
                _ => self.mode = Mode::Normal,
            },
            Mode::Time { input, error } => match key.code {
                KeyCode::Esc => self.mode = Mode::Normal,
                KeyCode::Enter => match parse_time(input) {
                    Ok(jd) => {
                        self.clock.set(jd);
                        self.mode = Mode::Normal;
                    }
                    Err(_) => *error = " not a date I can read: try 2026-12-25 20:00".into(),
                },
                KeyCode::Backspace => drop(input.pop()),
                KeyCode::Char(c) if typing && input.chars().count() < 40 => input.push(c),
                _ => {}
            },
            Mode::Normal => {
                // A press is a ninety-sixth of the field of view, so that a held key glides and does not jump;
                // with shift it is a twelfth, a stride.
                let fast = if key.modifiers.contains(KeyModifiers::SHIFT) { 8.0 } else { 1.0 };
                let step = self.view.fov / 96.0 * fast;
                let l = &mut self.layers;
                match key.code {
                    KeyCode::Char('q') => return true,
                    KeyCode::Char('?') => self.mode = Mode::Help,
                    KeyCode::Char('/') => {
                        self.mode = Mode::Search { query: String::new(), hits: Vec::new(), cursor: 0 }
                    }
                    KeyCode::Char(':') => self.mode = Mode::Time { input: String::new(), error: String::new() },
                    KeyCode::Left | KeyCode::Char('h') | KeyCode::Char('H') => self.pan(-step, 0.0),
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('L') => self.pan(step, 0.0),
                    KeyCode::Up | KeyCode::Char('k') | KeyCode::Char('K') => self.pan(0.0, step),
                    KeyCode::Down | KeyCode::Char('j') | KeyCode::Char('J') => self.pan(0.0, -step),
                    KeyCode::Char('+') | KeyCode::Char('=') => self.zoom(1.0 / 1.25),
                    KeyCode::Char('-') | KeyCode::Char('_') => self.zoom(1.25),
                    KeyCode::Home => {
                        self.view = Self::opening_view(&self.location);
                        self.track = false;
                    }
                    KeyCode::Char(' ') => self.clock.toggle(),
                    KeyCode::Char('.') => self.clock.shift(1),
                    KeyCode::Char(',') => self.clock.shift(-1),
                    KeyCode::Char(']') => self.clock.set(self.clock.now() + 1.0 / 24.0),
                    KeyCode::Char('[') => self.clock.set(self.clock.now() - 1.0 / 24.0),
                    KeyCode::Char('}') => self.clock.set(self.clock.now() + 1.0),
                    KeyCode::Char('{') => self.clock.set(self.clock.now() - 1.0),
                    KeyCode::Char('n') => self.clock = Clock::new(jd_now(), 1.0),
                    KeyCode::Char('c') => l.figures = !l.figures,
                    KeyCode::Char('v') => l.figure_names = !l.figure_names,
                    KeyCode::Char('s') => l.star_names = !l.star_names,
                    KeyCode::Char('m') => l.messier = !l.messier,
                    KeyCode::Char('g') => l.ground = !l.ground,
                    KeyCode::Char('a') => l.altaz_grid = !l.altaz_grid,
                    KeyCode::Char('e') => l.equatorial_grid = !l.equatorial_grid,
                    KeyCode::Char('x') => l.ecliptic = !l.ecliptic,
                    KeyCode::Char('f') => l.refraction = !l.refraction,
                    // a layer that goes takes its selection with it
                    KeyCode::Char('o') => {
                        l.satellites = !l.satellites;
                        if !l.satellites && matches!(self.selected, Some(Object::Sat(_))) {
                            (self.selected, self.track, self.sat_pass) = (None, false, None);
                        }
                    }
                    KeyCode::Char('O') => (self.set, l.satellites) = (self.set.next(), true),
                    KeyCode::Char('r') => {
                        l.rocks = !l.rocks;
                        if !l.rocks && matches!(self.selected, Some(Object::Rock(_))) {
                            (self.selected, self.track) = (None, false);
                        }
                    }
                    KeyCode::Char('w') => {
                        l.rocks = true;
                        self.mode = Mode::Week { cursor: 0 };
                    }
                    KeyCode::Char('0') => l.deeper = (l.deeper + 0.5).min(6.0),
                    KeyCode::Char('9') => l.deeper = (l.deeper - 0.5).max(-4.0),
                    KeyCode::Char('t') => self.track = self.selected.is_some() && !self.track,
                    KeyCode::Enter => {
                        let a = self.sky_area;
                        if let Some(o) = self.scene().pick(a, a.x + a.width / 2, a.y + a.height / 2) {
                            self.select(o, false);
                        }
                    }
                    KeyCode::Esc => (self.selected, self.track, self.pass, self.sat_pass) = (None, false, None, None),
                    _ => {}
                }
            }
        }
        false
    }

    pub fn on_mouse(&mut self, ev: MouseEvent) {
        let a = self.sky_area;
        let inside = ev.column >= a.x && ev.column < a.right() && ev.row >= a.y && ev.row < a.bottom();
        if !matches!(self.mode, Mode::Normal) {
            return;
        }
        match ev.kind {
            MouseEventKind::ScrollUp => self.zoom(1.0 / 1.15),
            MouseEventKind::ScrollDown => self.zoom(1.15),
            MouseEventKind::Down(MouseButton::Left) if inside => self.press = Some((ev.column, ev.row, false)),
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some((x, y, _)) = self.press {
                    // the sky follows the pointer: a cell is 2 dots wide and 4 tall
                    let dot = Projection::new(&self.view, a.width, a.height).dot_size();
                    self.pan(-(ev.column as f64 - x as f64) * 2.0 * dot, (ev.row as f64 - y as f64) * 4.0 * dot);
                    self.press = Some((ev.column, ev.row, true));
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some((x, y, false)) = self.press.take()
                    && let Some(o) = self.scene().pick(a, x, y)
                {
                    self.select(o, false);
                }
            }
            _ => {}
        }
    }

    /// The computer's offset from UTC in seconds and its zone's name at a JD: None if local time is not
    /// wanted, or the system has not said yet which zone this is (`location::learn_time_zone`).
    fn local(&self, jd: f64) -> Option<(i64, String)> {
        (self.local_time && time_zone_known()).then(|| local_offset(((jd - 2_440_587.5) * 86_400.0).round() as i64))?
    }

    /// The whole screen: a line of status, the sky, two lines about the selection (or the keys).
    pub fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        if area.height < 5 || area.width < 20 {
            buf.set_stringn(area.x, area.y, "nebo needs 20x5", area.width as usize, Style::new());
            return;
        }
        let sky_area = Rect { y: area.y + 1, height: area.height - 3, ..area };
        self.sky_area = sky_area;
        self.scene().draw(sky_area, buf);

        let p = self.palette;
        let bar = Style::new().bg(p.color(BAR));
        let (text, dim, accent) = (bar.fg(p.color(TEXT)), bar.fg(p.color(DIM)), bar.fg(p.color(ACCENT)));
        for y in [area.y, area.bottom() - 2, area.bottom() - 1] {
            buf.set_style(Rect { y, height: 1, ..area }, bar);
            for x in area.x..area.right() {
                buf[(x, y)].set_char(' ');
            }
        }
        // spans left to right; returns where the next one starts
        let put = |buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style| {
            buf.set_stringn(x, y, s, (area.right().saturating_sub(x)) as usize, style).0
        };

        // --- top: the time on the left, the place on the right
        let jd = self.sky.epoch.jd_ut;
        let mut x = put(buf, area.x + 1, area.y, "nebo", accent.add_modifier(Modifier::BOLD));
        x = put(buf, x + 2, area.y, &format!("{} UTC", fmt_utc(jd)), text);
        if let Some((offset, zone)) = self.local(jd) {
            x = put(buf, x + 2, area.y, &format!("{} {zone}", fmt_hm(jd + offset as f64 / 86_400.0)), dim);
        }
        x = put(buf, x + 2, area.y, &self.clock.label(), if self.clock.rate == 1.0 { dim } else { accent });
        let m_lim = limiting_mag(&self.view, sky_area.width, self.layers.deeper);
        let right = format!(
            "{} ({})   {:.0}° wide, to mag {:.1} ",
            self.location.label(),
            self.location.note(),
            self.view.fov.to_degrees(),
            m_lim
        );
        let short = format!("{}   {:.0}° ", self.location.label(), self.view.fov.to_degrees());
        // in cells, not characters: a place name may be in a script whose letters are two cells wide
        let cells = |s: &str| unicode_width::UnicodeWidthStr::width(s).min(u16::MAX as usize) as u16;
        if let Some(s) = [right, short].iter().find(|s| x as u32 + 3 + cells(s) as u32 <= area.right() as u32) {
            put(buf, area.right() - cells(s), area.y, s, dim);
        }

        // --- over the sky, top left: how much traffic, in whole pieces while they fit
        let mut x = sky_area.x + 1;
        for (i, piece) in self.traffic_line().iter().enumerate() {
            let piece = if i == 0 { piece.clone() } else { format!("· {piece}") };
            if x as u32 + cells(&piece) as u32 >= sky_area.right() as u32 {
                break;
            }
            x = buf.set_stringn(x, sky_area.y, &piece, sky_area.width as usize, Style::new().fg(p.color(DIM))).0 + 1;
        }

        // --- bottom: the selection, or the keys
        let (y1, y2) = (area.bottom() - 2, area.bottom() - 1);
        match self.selected {
            None => {
                put(
                    buf,
                    area.x + 1,
                    y1,
                    &format!("{}: {}; --lat/--lon or --city to change", self.location.label(), self.location.note()),
                    dim,
                );
                put(buf, area.x + 1, y2, KEYS, dim);
            }
            Some(o) => {
                let sky = &self.sky;
                let (ra, dec) = to_sph(o.j2000(sky));
                // the altitude you see, refraction included; below the horizon, the geometric one
                let (az, alt) = az_alt(self.scene().apparent(o.enu(sky)));
                let alt = if alt < 0.0 { az_alt(o.enu(sky)).1 } else { alt };
                // what there is to say about it between its names and its position, most wanted first
                let traffic = sky.traffic.as_deref();
                let mut facts: Vec<String> = match o {
                    Object::Sat(id) => match traffic.and_then(|now| Some(now.places[now.sats.index(id)?])) {
                        Some(place) if place.known() => vec![
                            format!("{} km away", thousands(place.range as f64)),
                            if place.sunlit { "in sunlight" } else { "in the Earth's shadow" }.into(),
                            format!("{} km up", thousands(place.height as f64)),
                        ],
                        Some(_) => vec!["its elements do not reach this moment".into()],
                        None => vec!["not among the satellites that are loaded".into()],
                    },
                    Object::Rock(i) => match traffic.and_then(|now| now.rock_places.get(i as usize)?.as_ref()) {
                        Some(place) => vec![format!("{} away", how_far(place.range))],
                        None => vec!["no track for this moment (it comes from JPL, over the network)".into()],
                    },
                    // no "-0.0"
                    _ => {
                        o.mag(sky).map(|m| format!("mag {:.1}", (m * 10.0).round() / 10.0 + 0.0)).into_iter().collect()
                    }
                };
                // a satellite or a rock that the sky does not carry has no position to print; a satellite's
                // right ascension is out of date before it is read
                let placed = o.enu(sky)[2] > -1.0;
                let mut ra_dec = placed && !matches!(o, Object::Sat(_));
                let describe = o.describe(sky);
                let mut what: Vec<&str> = describe.split(", ").collect();
                let (mut below, mut frame) = (if alt < 0.0 { ", below the horizon" } else { "" }, " (J2000)");
                // on a narrow terminal the words go before the numbers: the catalogue designations first,
                // the azimuth and altitude never
                let spans = loop {
                    let spans = [
                        (o.name(sky), accent.add_modifier(Modifier::BOLD)),
                        (what.join(", "), text),
                        (facts.join(", "), text),
                        (if ra_dec { format!("RA {} Dec {}{frame}", hms(ra), dms(dec)) } else { String::new() }, dim),
                        (
                            if placed {
                                format!("az {:.1}° alt {:+.1}°{below}", az.to_degrees(), alt.to_degrees())
                            } else {
                                String::new()
                            },
                            text,
                        ),
                    ];
                    let width: u32 = spans.iter().filter(|s| !s.0.is_empty()).map(|s| cells(&s.0) as u32 + 2).sum();
                    let traffic = matches!(o, Object::Sat(_) | Object::Rock(_));
                    if width <= area.width as u32 {
                        break spans;
                    } else if what.len() > 1 {
                        what.pop();
                    } else if !below.is_empty() {
                        below = "";
                    } else if !frame.is_empty() {
                        frame = "";
                    } else if !what.is_empty() {
                        what.clear();
                    } else if facts.len() > 1 {
                        facts.pop();
                    } else if traffic && ra_dec {
                        ra_dec = false;
                    } else {
                        break spans;
                    }
                };
                let mut x = area.x + 1;
                for (span, style) in spans.iter().filter(|s| !s.0.is_empty()) {
                    x = put(buf, x, y1, span, *style) + 2;
                }

                let clock = |jd: f64| match self.local(jd) {
                    Some((offset, _)) => fmt_hm(jd + offset as f64 / 86_400.0),
                    None => fmt_hm(jd),
                };
                let zone = self.local(jd).map_or("UTC".to_string(), |z| z.1);
                let mut x = area.x + 1;
                // (what it will do next, and whether that can be seen)
                let traffic_line = match o {
                    // one that has no place has no passes either
                    Object::Sat(_) if !placed => Some((String::new(), "")),
                    Object::Sat(_) => Some(match self.sat_pass.and_then(|p| p.2) {
                        Some(p) => {
                            let top = format!(
                                "highest {:.0}° {} at {}",
                                p.max_alt.to_degrees(),
                                compass(p.az[1]),
                                clock(p.peak)
                            );
                            let down = format!("down {} {} {zone}", clock(p.set), compass(p.az[2]));
                            let line = match (p.rise <= jd, p.set.is_finite()) {
                                // a geostationary one, or a high one on a long arc
                                (true, false) => "above 10° here for the next day and more".to_string(),
                                (true, true) => format!("passing: {top}, {down}"),
                                (false, true) => {
                                    format!("next pass: {} {}, {top}, {down}", clock(p.rise), compass(p.az[0]))
                                }
                                (false, false) => {
                                    format!(
                                        "up {} {} {zone}, then above 10° for a day and more",
                                        clock(p.rise),
                                        compass(p.az[0])
                                    )
                                }
                            };
                            (line, if p.visible { "in sunlight, the sky dark" } else { "" })
                        }
                        None => ("no pass above 10° in the next day".to_string(), ""),
                    }),
                    Object::Rock(i) => sky.traffic.as_deref().and_then(|now| now.rocks.get(i as usize)).map(|rock| {
                        // in kilometres it matters that they are counted from the centre of the Earth
                        let from = if rock.dist < 0.1 * LUNAR_DISTANCE_KM { " from the Earth's centre" } else { "" };
                        let line = format!(
                            "closest {} UTC: {}{from}, {:.1} km/s",
                            day_and_time(rock.ca).replace("  ", " "),
                            how_far(rock.dist),
                            rock.speed
                        );
                        (line, "")
                    }),
                    _ => None,
                };
                let seen = traffic_line.as_ref().map_or("", |t| t.1);
                if let Some((line, _)) = traffic_line {
                    if !line.is_empty() {
                        x = put(buf, x, y2, &line, text) + 3;
                    }
                } else if let Some((_, _, pass)) = self.pass {
                    let culminates =
                        format!("transits {} at {:.0}°", clock(pass.transit), pass.transit_alt.to_degrees());
                    let line = match (pass.rise, pass.set) {
                        (Some(r), Some(s)) => format!("rises {}   {culminates}   sets {} {zone}", clock(r), clock(s)),
                        _ if pass.always_up => format!("never sets here   {culminates} {zone}"),
                        _ if pass.transit_alt < 0.0 => format!("never rises here   {culminates} {zone}"),
                        (r, s) => {
                            let part = |name: &str, t: Option<f64>| {
                                t.map_or(String::new(), |t| format!("{name} {}   ", clock(t)))
                            };
                            format!("{}{culminates}   {}{zone}", part("rises", r), part("sets", s))
                        }
                    };
                    x = put(buf, x, y2, &line, text) + 3;
                }
                // the rest goes on in whole pieces while there is room
                let mut more = |piece: &str| {
                    if x as u32 + cells(piece) as u32 <= area.right() as u32 {
                        x = put(buf, x, y2, piece, dim) + 3;
                    }
                };
                if !seen.is_empty() {
                    more(seen);
                }
                if let Object::Body(b) = o {
                    let place = &sky.places[b as usize];
                    if b != Body::Sun {
                        let side = if place.elong > 0.0 { "east" } else { "west" };
                        more(&format!("{:.0}% lit", place.phase * 100.0));
                        more(&format!("{:.0}° {side} of the Sun", place.elong.abs().to_degrees()));
                    }
                    if b == Body::Moon {
                        more(&format!("{:.0} km", place.dist * AU_KM));
                    } else {
                        more(&format!("{:.4} au", place.dist));
                    }
                }
                more(if self.track { "tracking (t)   esc lets go" } else { "t track   esc lets go" });
            }
        }

        // --- overlays
        let boxed = |buf: &mut Buffer, r: Rect| {
            for y in r.y..r.bottom() {
                for x in r.x..r.right() {
                    buf[(x, y)].set_char(' ').set_style(text);
                }
            }
        };
        // a box of up to `rows` rows sitting on the bottom bars, as wide as fits
        let w = 84.min(area.width - 2);
        let above_bars = |rows: usize| {
            let height = (rows as u16).min(sky_area.height);
            Rect { x: area.x + 1, y: sky_area.bottom() - height, width: w, height }
        };
        match &self.mode {
            Mode::Normal => {}
            Mode::Search { query, hits, cursor } => {
                let r = above_bars(hits.len() + 1);
                boxed(buf, r);
                for (i, o) in hits.iter().enumerate().take(r.height as usize - 1) {
                    let up = az_alt(o.enu(&self.sky)).1 > 0.0;
                    let row = format!(
                        " {}  {}{}",
                        o.name(&self.sky),
                        o.describe(&self.sky),
                        if up { "" } else { "  (below the horizon)" }
                    );
                    buf.set_stringn(r.x, r.y + i as u16, row, w as usize, if i == *cursor { accent } else { text });
                }
                let prompt = if query.is_empty() {
                    " / type a name: vega, jupiter, m31, orion, alpha cen ...".to_string()
                } else {
                    format!(" / {query}▏")
                };
                buf.set_stringn(r.x, r.bottom() - 1, prompt, w as usize, if query.is_empty() { dim } else { text });
            }
            Mode::Time { input, error } => {
                let r = above_bars(2);
                boxed(buf, r);
                let hint = if error.is_empty() {
                    " go to (UTC): 2026-12-25 20:00, or 2026-12-25T20:00-07:00, or now"
                } else {
                    error.as_str()
                };
                if r.height == 2 {
                    buf.set_stringn(r.x, r.y, hint, w as usize, if error.is_empty() { dim } else { accent });
                }
                buf.set_stringn(r.x, r.bottom() - 1, format!(" : {input}▏"), w as usize, text);
            }
            Mode::Week { cursor } => {
                let week = self.week();
                let r = above_bars(week.len() + 1);
                boxed(buf, r);
                let first = cursor.saturating_sub(r.height.saturating_sub(2) as usize); // scroll with the cursor
                for (row, (_, rock)) in week.iter().skip(first).take(r.height as usize - 1).enumerate() {
                    let style = if row + first == *cursor { accent } else { text };
                    buf.set_stringn(r.x, r.y + row as u16, format!(" {}", approach(rock)), w as usize, style);
                }
                let foot = if week.is_empty() {
                    " nothing on the list for this week (or the list has not come yet)"
                } else {
                    " passing the Earth this week (UTC)   enter: go to that moment"
                };
                buf.set_stringn(r.x, r.bottom() - 1, foot, w as usize, dim);
            }
            Mode::Help => {
                let h = (HELP.len() as u16 + 2).min(area.height);
                // if it has to cover the bars it covers them whole, rather than leave their ends showing
                let w = if h > sky_area.height { area.width } else { 74.min(area.width - 2) };
                let r =
                    Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
                boxed(buf, r);
                for (i, (keys, what)) in HELP.iter().enumerate().take(h as usize - 2) {
                    let y = r.y + 1 + i as u16;
                    if what.is_empty() {
                        buf.set_stringn(r.x + 2, y, keys, w as usize - 2, accent);
                    } else {
                        buf.set_stringn(r.x + 4, y, keys, 16, text);
                        buf.set_stringn(r.x + 21, y, what, (w as usize).saturating_sub(22), dim);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::location::Source;

    fn app() -> App {
        let location = Location {
            site: Site::from_deg(31.9583, -111.5967, 2096.0),
            name: "Kitt Peak".into(),
            source: Source::Flags,
        };
        let mut app = App::new(location, jd_from_ymd(2026, 12, 2.0) + 5.0 / 24.0, 0.0, Palette::TrueColor);
        app.local_time = false;
        app
    }

    fn key(app: &mut App, code: KeyCode) -> bool {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn frame(app: &mut App, w: u16, h: u16) -> String {
        let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
        app.refresh(app.clock.now());
        app.draw(buf.area, &mut buf);
        crate::export::text(&buf)
    }

    #[test]
    fn the_clock_pauses_steps_and_reverses() {
        let mut c = Clock::new(2_461_000.0, 0.0);
        assert_eq!((c.now(), c.label().as_str()), (2_461_000.0, "paused"));
        c.toggle();
        assert_eq!(c.rate, 1.0);
        for want in [10.0, 60.0, 600.0, 3600.0, 86_400.0, 86_400.0] {
            c.shift(1);
            assert_eq!(c.rate, want);
        }
        assert_eq!(c.label(), "+1 d/s");
        for want in [3600.0, 600.0, 60.0, 10.0, 1.0, -1.0, -10.0] {
            c.shift(-1);
            assert_eq!(c.rate, want);
        }
        assert_eq!(c.label(), "-10 s/s");
        c.toggle();
        c.toggle();
        assert_eq!(c.rate, -10.0);
        c.set_rate(0.0);
        c.set(2_461_001.0);
        assert_eq!(c.now(), 2_461_001.0);
    }

    #[test]
    fn search_selects_and_centres() {
        let mut app = app();
        frame(&mut app, 120, 40);
        key(&mut app, KeyCode::Char('/'));
        for c in "rigel".chars() {
            key(&mut app, KeyCode::Char(c));
        }
        assert!(frame(&mut app, 120, 40).contains("/ rigel▏"));
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.selected, Some(Object::Star(6)));
        let (az, alt) = az_alt(app.scene().apparent(Object::Star(6).enu(&app.sky)));
        assert!((app.view.az - az).abs() < 1e-9 && (app.view.alt - alt).abs() < 1e-9);
        let text = frame(&mut app, 200, 60);
        assert!(
            text.contains("Rigel  star, β Ori, 19 Ori, HR 1713, HIP 24436  mag 0.1  RA 05h14m32s Dec -08°12′ (J2000)"),
            "{text}"
        );
        // by hand: local sidereal time is 2h18m, Rigel is at 5h14.5m, so it transits 2h56m later, 90 - 31.96 -
        // 8.2 = 50 degrees up; its half-day arc at this latitude is 5h39m, plus 2 minutes of refraction
        assert!(text.contains("rises 02:16   transits 07:57 at 50°   sets 13:38 UTC"), "{text}");
        // the centre of the sky area is Rigel: enter there picks it again
        app.selected = None;
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.selected, Some(Object::Star(6)));
        key(&mut app, KeyCode::Esc);
        assert_eq!(app.selected, None);
    }

    #[test]
    fn keys_move_the_view_and_the_time() {
        let mut app = app();
        frame(&mut app, 120, 40);
        let (v0, t0) = (app.view, app.clock.now());
        key(&mut app, KeyCode::Right);
        key(&mut app, KeyCode::Up);
        assert!(app.view.az > v0.az && app.view.alt > v0.alt);
        // a press is a small step, a ninety-sixth of the view, and with shift eight of them
        let step = app.view.alt - v0.alt;
        assert!((step - v0.fov / 96.0).abs() < 1e-12, "{step}");
        app.on_key(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT));
        assert!((app.view.alt - v0.alt - 9.0 * step).abs() < 1e-12);
        // down and left undo up and right, and sideways the step and the stride are the same
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT));
        key(&mut app, KeyCode::Down);
        let across = app.view.az - v0.az;
        assert!((across - step / v0.alt.cos()).abs() < 1e-12 && (app.view.alt - v0.alt).abs() < 1e-12);
        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        key(&mut app, KeyCode::Right);
        key(&mut app, KeyCode::Left);
        assert!((app.view.az - v0.az + 7.0 * across).abs() < 1e-12);
        key(&mut app, KeyCode::Char('+'));
        assert!((app.view.fov - v0.fov / 1.25).abs() < 1e-12);
        key(&mut app, KeyCode::Home);
        assert_eq!(app.view, v0);
        for _ in 0..40 {
            key(&mut app, KeyCode::Up);
            key(&mut app, KeyCode::Char('-'));
        }
        assert!(app.view.alt == FRAC_PI_2 && app.view.fov == FOV_MAX);
        frame(&mut app, 80, 24); // the widest view at the zenith still draws
        key(&mut app, KeyCode::Char(']'));
        key(&mut app, KeyCode::Char('}'));
        assert!((app.clock.now() - t0 - 25.0 / 24.0).abs() < 1e-9);
        key(&mut app, KeyCode::Char(':'));
        for c in "2000-01-01 12:00".chars() {
            key(&mut app, KeyCode::Char(c));
        }
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.clock.now(), J2000);
        key(&mut app, KeyCode::Char(':'));
        key(&mut app, KeyCode::Char('x'));
        key(&mut app, KeyCode::Enter);
        assert!(matches!(&app.mode, Mode::Time { error, .. } if error.contains("not a date I can read")));
        key(&mut app, KeyCode::Esc);
        assert!(!key(&mut app, KeyCode::Char('m')) && app.layers.messier);
        assert!(key(&mut app, KeyCode::Char('q')));
    }

    #[test]
    fn the_mouse_drags_zooms_and_picks() {
        let mut app = app();
        frame(&mut app, 200, 60);
        let mouse = |app: &mut App, kind, column, row| {
            app.on_mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE })
        };
        let v0 = app.view;
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 100, 30);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 110, 33);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 110, 33);
        assert!(app.view.az < v0.az && app.view.alt > v0.alt && app.selected.is_none());
        mouse(&mut app, MouseEventKind::ScrollUp, 100, 30);
        assert!(app.view.fov < v0.fov);
        // find Saturn on the screen and click it
        app.view = v0;
        let text = frame(&mut app, 200, 60);
        let (row, line) = text.lines().enumerate().find(|(_, l)| l.contains("● Saturn")).expect("Saturn is up");
        let col = line.chars().take_while(|c| *c != '●').count();
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), col as u16, row as u16);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), col as u16, row as u16);
        assert_eq!(app.selected, Some(Object::Body(Body::Saturn)));
        assert!(frame(&mut app, 200, 60).contains("Saturn  planet  mag"));
    }

    #[test]
    fn prompts_take_typing_and_nothing_else() {
        let mut app = app();
        frame(&mut app, 80, 24);
        key(&mut app, KeyCode::Char('/'));
        for _ in 0..500 {
            key(&mut app, KeyCode::Char('x')); // somebody pasted a page
        }
        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert!(matches!(&app.mode, Mode::Search { query, .. } if query.len() == 40));
        key(&mut app, KeyCode::Esc);
        key(&mut app, KeyCode::Char(':'));
        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT));
        assert!(matches!(&app.mode, Mode::Time { input, .. } if input.is_empty()));
        // a year with a sign and one with five digits still show a whole clock
        for (typed, shown) in [
            ("-0500-03-01 12:34", " nebo  -0500-03-01 12:34:00 UTC"),
            ("12000-03-01 12:34", " nebo  12000-03-01 12:34:00 UTC"),
        ] {
            key(&mut app, KeyCode::Esc);
            key(&mut app, KeyCode::Char(':'));
            for c in typed.chars() {
                key(&mut app, KeyCode::Char(c));
            }
            key(&mut app, KeyCode::Enter);
            app.selected = Some(Object::Body(Body::Sun)); // which rises at Kitt Peak in any millennium
            let text = frame(&mut app, 120, 30);
            assert!(text.starts_with(shown), "{text}");
            let last = text.lines().last().unwrap();
            assert!(last.contains("rises ") && last.split("rises ").nth(1).unwrap().as_bytes()[2] == b':', "{last}");
        }
    }

    #[test]
    fn everything_fits_a_terminal_of_80_by_24() {
        let mut app = app();
        assert!(KEYS.chars().count() <= 78);
        assert!(frame(&mut app, 80, 24).lines().last().unwrap().ends_with("q quit"));
        app.mode = Mode::Help;
        let help = frame(&mut app, 80, 24);
        for (keys, what) in HELP {
            assert!(help.contains(keys) && help.contains(what), "{keys}: {what}\n{help}");
        }
        // it needs every row here, so it takes every column: no ends of the bars showing beside it
        assert!(help.lines().all(|l| !l.contains("nebo") && !l.contains("Kitt Peak")), "{help}");
        app.mode = Mode::Time { input: String::new(), error: String::new() };
        assert!(frame(&mut app, 80, 24).contains("or now"));
        // a selection always shows where it is: the catalogue designations give way first, whole
        app.mode = Mode::Normal;
        for (name, star) in [("Vega", Object::Star(4)), ("Moon", Object::Body(Body::Moon))] {
            app.selected = Some(star);
            for (w, h) in [(80, 24), (120, 40)] {
                let text = frame(&mut app, w, h);
                let rows: Vec<&str> = text.lines().rev().take(2).collect();
                assert!(rows[1].trim_start().starts_with(name), "{text}");
                let alt = rows[1].split(" alt ").nth(1).unwrap_or_else(|| panic!("no altitude at {w}x{h}:\n{text}"));
                assert!(alt.trim_end().ends_with('°') || alt.trim_end().ends_with("horizon"), "{text}");
                assert!(rows[0].trim_end().ends_with("esc lets go") || !rows[0].contains("esc"), "{text}");
            }
        }
        assert_eq!(frame(&mut app, 19, 5).trim(), "nebo needs 20x5");
    }

    #[test]
    fn the_ground_cannot_be_clicked_through() {
        let mut app = app();
        // look at where the Sun is, well below the horizon at Kitt Peak at 05:00 UTC
        let (az, alt) = az_alt(app.sky.body(Body::Sun));
        assert!(alt < -0.3);
        (app.view.az, app.view.alt) = (az, alt);
        frame(&mut app, 120, 40);
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.selected, None);
        key(&mut app, KeyCode::Char('g')); // the ground off: there it is
        frame(&mut app, 120, 40);
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.selected, Some(Object::Body(Body::Sun)));
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let mut app = app();
        for (w, h) in [(1, 1), (19, 5), (20, 5), (30, 6), (80, 4), (500, 200)] {
            app.mode = Mode::Help;
            frame(&mut app, w, h);
            app.mode = Mode::Search { query: "m".into(), hits: crate::objects::search("m", 8), cursor: 0 };
            frame(&mut app, w, h);
            app.mode = Mode::Time { input: String::new(), error: String::new() };
            frame(&mut app, w, h);
            app.mode = Mode::Normal;
            app.selected = Some(Object::Body(Body::Moon));
            frame(&mut app, w, h);
        }
    }
}
