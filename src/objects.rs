//! Anything you can point at: what it is called, where it is, how to find it by name.

use crate::astro::*;
use crate::catalog::*;
use crate::ephem::{BODIES, Body, Sky, Target};
use crate::rocks::Rock;
use crate::traffic::{Now, RockPlace, plain};
use std::sync::LazyLock;

const NADIR: V3 = [0.0, 0.0, -1.0];

/// "5 to 11" for a size bracket in metres, "0.5 to 1.1 km" kept in metres too: these are small.
pub fn size_range(small: f64, large: f64) -> String {
    let round = |m: f64| if m < 10.0 { format!("{m:.0}") } else { format!("{:.0}", (m / 5.0).round() * 5.0) };
    format!("{} to {}", round(small), round(large))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Object {
    Body(Body),
    /// Index into `STARS`.
    Star(u32),
    /// Index into `MESSIER` (number - 1).
    Messier(u8),
    /// Index into `CONSTELLATIONS`.
    Constellation(u8),
    /// A satellite, by its catalogue number: where it is depends on the element sets the sky carries.
    Sat(u32),
    /// Index into the rocks the sky carries.
    Rock(u16),
}

impl Object {
    /// The satellite's index in the sky's set and its place, if the sky has it.
    fn sat(self, sky: &Sky) -> Option<(&Now, usize)> {
        let (Object::Sat(id), Some(now)) = (self, sky.traffic.as_deref()) else { return None };
        now.sats.index(id).map(|i| (now, i))
    }
    fn rock(self, sky: &Sky) -> Option<(&Rock, Option<&RockPlace>)> {
        let (Object::Rock(i), Some(now)) = (self, sky.traffic.as_deref()) else { return None };
        Some((now.rocks.get(i as usize)?, now.rock_places.get(i as usize)?.as_ref()))
    }

    pub fn name(self, sky: &Sky) -> String {
        match self {
            Object::Sat(id) => {
                self.sat(sky).map_or(format!("satellite {id}"), |(now, i)| now.sats.label(i).to_string())
            }
            Object::Rock(_) => self.rock(sky).map_or("rock".into(), |(r, _)| r.name.clone()),
            Object::Body(b) => b.name().to_string(),
            Object::Star(i) => match star_name(i) {
                Some(n) => n.label(),
                None => format!("HIP {}", STARS[i as usize].hip),
            },
            Object::Messier(i) => format!("M{}", i + 1),
            Object::Constellation(i) => CONSTELLATIONS[i as usize].1.to_string(),
        }
    }

    /// What kind of thing it is, with its other names.
    pub fn describe(self, sky: &Sky) -> String {
        match self {
            Object::Sat(id) => match self.sat(sky) {
                Some((now, i)) => {
                    let sat = &now.sats.sats[i];
                    let full = if sat.name == now.sats.label(i) { String::new() } else { format!("{}, ", sat.name) };
                    format!("satellite, {full}no. {id}, {}", sat.launch)
                }
                None => "satellite".into(),
            },
            Object::Rock(_) => match self.rock(sky) {
                Some((r, _)) if r.craft => "spacecraft".into(),
                Some((r, _)) => match r.size() {
                    Some((small, large)) => format!("asteroid, about {} m across", size_range(small, large)),
                    None => "asteroid".into(),
                },
                None => "asteroid".into(),
            },
            Object::Body(Body::Sun) => "star".into(),
            Object::Body(Body::Moon) => "moon".into(),
            Object::Body(_) => "planet".into(),
            Object::Star(i) => {
                let hip = STARS[i as usize].hip;
                let mut ids: Vec<String> = Vec::new();
                if let Some(n) = star_name(i) {
                    let shown = n.label();
                    ids.extend(
                        [n.bayer, n.flamsteed].iter().filter(|s| !s.is_empty() && **s != shown).map(|s| s.to_string()),
                    );
                    // the 73 IAU-named stars too faint for the Bright Star Catalogue have no HR number
                    if n.hr != 0 && !shown.starts_with("HR ") {
                        ids.push(format!("HR {}", n.hr));
                    }
                    if hip != 0 {
                        ids.push(format!("HIP {hip}"));
                    }
                }
                if ids.is_empty() { "star".into() } else { format!("star, {}", ids.join(", ")) }
            }
            Object::Messier(i) => {
                let m = &MESSIER[i as usize];
                let names: Vec<&str> = [m.name, m.ngc].into_iter().filter(|s| !s.is_empty()).collect();
                if names.is_empty() { m.class.to_string() } else { format!("{}, {}", m.class, names.join(", ")) }
            }
            Object::Constellation(i) => format!("constellation ({})", CONSTELLATIONS[i as usize].0),
        }
    }

    /// Direction in the J2000 frame: for a body its topocentric astrometric place, for a star its place at
    /// the epoch of the sky.
    pub fn j2000(self, sky: &Sky) -> V3 {
        match self {
            Object::Body(b) => sky.places[b as usize].j2000,
            Object::Star(i) => STARS[i as usize].at(sky.years()),
            Object::Messier(i) => MESSIER[i as usize].pos,
            Object::Constellation(i) => FIGURES[i as usize].anchor,
            Object::Sat(_) => sky.unfixed(self.enu(sky)),
            Object::Rock(_) => self.rock(sky).and_then(|(_, p)| p).map_or(sky.unfixed(NADIR), |p| p.j2000),
        }
    }

    /// East-north-up direction, without refraction.
    pub fn enu(self, sky: &Sky) -> V3 {
        match self {
            Object::Body(b) => sky.body(b),
            Object::Star(i) => sky.star(&STARS[i as usize]),
            // one that the sky does not have (the set was changed, the track has not come) is underfoot
            Object::Sat(_) => {
                self.sat(sky).map(|(now, i)| now.places[i].enu).filter(|v| *v != [0.0; 3]).unwrap_or(NADIR)
            }
            Object::Rock(_) => self.rock(sky).and_then(|(_, p)| p).map_or(NADIR, |p| p.enu),
            _ => sky.fixed(self.j2000(sky)),
        }
    }

    pub fn mag(self, sky: &Sky) -> Option<f64> {
        match self {
            Object::Body(b) => Some(sky.places[b as usize].mag),
            Object::Star(i) => Some(STARS[i as usize].mag as f64),
            Object::Messier(i) => Some(MESSIER[i as usize].mag as f64),
            Object::Constellation(_) | Object::Sat(_) | Object::Rock(_) => None,
        }
    }

    /// What `ephem::pass` needs to find its rising and setting.
    pub fn target(self, sky: &Sky) -> Target {
        match self {
            Object::Body(b) => Target::Body(b),
            _ => Target::Fixed(self.j2000(sky)),
        }
    }
}

/// Lower case, no spaces, Greek letter names folded to the letters: "Alpha  CMa", "alp cma" and "α CMa" all
/// become "αcma".
fn fold(s: &str) -> String {
    const GREEK: [(&str, &str, char); 24] = [
        ("alpha", "alp", 'α'),
        ("beta", "bet", 'β'),
        ("gamma", "gam", 'γ'),
        ("delta", "del", 'δ'),
        ("epsilon", "eps", 'ε'),
        ("zeta", "zet", 'ζ'),
        ("eta", "eta", 'η'),
        ("theta", "the", 'θ'),
        ("iota", "iot", 'ι'),
        ("kappa", "kap", 'κ'),
        ("lambda", "lam", 'λ'),
        ("mu", "mu", 'μ'),
        ("nu", "nu", 'ν'),
        ("xi", "xi", 'ξ'),
        ("omicron", "omi", 'ο'),
        ("pi", "pi", 'π'),
        ("rho", "rho", 'ρ'),
        ("sigma", "sig", 'σ'),
        ("tau", "tau", 'τ'),
        ("upsilon", "ups", 'υ'),
        ("phi", "phi", 'φ'),
        ("chi", "chi", 'χ'),
        ("psi", "psi", 'ψ'),
        ("omega", "ome", 'ω'),
    ];
    // the index of a Bayer letter (the 1 of α¹ Cen) as a plain digit
    let lower: String = s
        .to_lowercase()
        .chars()
        .map(|c| "¹²³⁴⁵⁶⁷⁸⁹".chars().position(|d| d == c).map_or(c, |i| (b'1' + i as u8) as char))
        .collect();
    let lower = unaccent(&lower);
    let mut words: Vec<&str> = lower.split_whitespace().collect();
    let is_constellation = |w: &str| CONSTELLATIONS.iter().any(|c| c.0.eq_ignore_ascii_case(w));
    // "the moon" has an article in front, "the ori" has theta Orionis
    if words.len() > 1 && words[0] == "the" && !is_constellation(words[1]) {
        words.remove(0);
    }
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        // a Greek letter counts only when something follows it ("tau cet", not "tau"), and a three-letter
        // abbreviation only before a constellation; it may carry its index ("alpha1 cen")
        let letter = w.trim_end_matches(|c: char| c.is_ascii_digit());
        let next = words.get(i + 1);
        match GREEK
            .iter()
            .find(|g| (g.0 == letter && next.is_some()) || (g.1 == letter && next.is_some_and(|n| is_constellation(n))))
        {
            Some(g) => {
                out.push(g.2);
                out.push_str(&w[letter.len()..]);
            }
            None => out.extend(w.chars().filter(|c| *c != '\'' && *c != '’')),
        }
    }
    out
}

/// Lower-case Latin letters without their accents: "boötes" as "bootes", "zürich" as "zurich".
pub fn unaccent(s: &str) -> String {
    const PLAIN: [(&str, char); 14] = [
        ("àáâãäåā", 'a'),
        ("çčć", 'c'),
        ("ď", 'd'),
        ("èéêëēěę", 'e'),
        ("ìíîïī", 'i'),
        ("ł", 'l'),
        ("ñňń", 'n'),
        ("òóôõöōø", 'o'),
        ("ř", 'r'),
        ("šśş", 's'),
        ("ť", 't'),
        ("ùúûüū", 'u'),
        ("ýÿ", 'y'),
        ("žźż", 'z'),
    ];
    s.chars()
        .map(|c| if c.is_ascii() { c } else { PLAIN.iter().find(|(from, _)| from.contains(c)).map_or(c, |p| p.1) })
        .collect()
}

/// A folded name without the index of its Bayer letter: "α1cen" as "αcen", so that "alpha cen" finds it.
fn unindexed(folded: &str) -> String {
    let mut out = String::new();
    let mut after_greek = false;
    for c in folded.chars() {
        if !(after_greek && c.is_ascii_digit()) {
            out.push(c);
        }
        after_greek = ('α'..='ω').contains(&c);
    }
    out
}

/// Every name of everything, folded once: (folded, folded without Bayer index, order within a rank, object).
static INDEX: LazyLock<Vec<(String, String, u32, Object)>> = LazyLock::new(|| {
    let mut index = Vec::new();
    let mut add = |names: &[&str], order: u32, object: Object| {
        for name in names.iter().filter(|n| !n.is_empty()) {
            let folded = fold(name);
            index.push((folded.clone(), unindexed(&folded), order, object));
        }
    };
    for b in BODIES {
        add(&[b.name()], b as u32, Object::Body(b));
    }
    for (i, (abbr, name)) in CONSTELLATIONS.iter().enumerate() {
        add(&[name, abbr], 20 + i as u32, Object::Constellation(i as u8));
    }
    for (i, m) in MESSIER.iter().enumerate() {
        add(&[&format!("M{}", m.number), m.name, m.ngc], 50 + i as u32, Object::Messier(i as u8));
    }
    for n in STAR_NAMES.iter() {
        let hr = if n.hr != 0 { format!("HR {}", n.hr) } else { String::new() };
        add(&[n.proper, n.bayer, n.flamsteed, &hr], 200 + n.star, Object::Star(n.star));
    }
    index
});

/// The objects whose name matches a query, best first: an exact name, then a name that starts with the
/// query, then one that contains it; brighter first within each. Understands proper names ("vega"), Bayer
/// and Flamsteed designations ("alpha lyr", "α Lyr", "3 lyr"), "HR 7001", "HIP 91262", "M31", Messier common
/// names and NGC numbers, constellations by name or abbreviation, and the nine bodies.
pub fn search(query: &str, limit: usize) -> Vec<Object> {
    best(ranked(query), limit)
}

/// Whether a query names one of the fixed things outright (its whole name, or the beginning of it), rather
/// than merely occurring somewhere in one: "jupiter" and "betel" do, "iss" (in Meissa) does not.
pub fn names_a_fixed_thing(query: &str) -> bool {
    ranked(query).iter().any(|hit| hit.0 < 2)
}

/// `search`, and the satellites and rocks of a sky as well: "iss", "starlink 1234", a catalogue number,
/// "2026 WK1", "clipper".
pub fn search_all(query: &str, limit: usize, sky: &Sky) -> Vec<Object> {
    let mut hits = ranked(query);
    if let Some(now) = sky.traffic.as_deref() {
        let q = plain(query);
        for (i, rock) in now.rocks.iter().enumerate() {
            let name = plain(&rock.name);
            let rank = match () {
                _ if q.is_empty() => continue,
                _ if name == q => 0,
                _ if name.starts_with(&q) => 1,
                _ if q.len() >= 3 && name.contains(&q) => 2,
                _ => continue,
            };
            hits.push((rank, 500_000 + i as u32, Object::Rock(i as u16)));
        }
        let sats = now.sats.search(query).into_iter();
        hits.extend(sats.map(|(rank, i)| (rank, 1_000_000 + i as u32, Object::Sat(now.sats.sats[i].id))));
    }
    best(hits, limit)
}

/// Every match of a query among the fixed things: (rank, order within the rank, object).
fn ranked(query: &str) -> Vec<(u8, u32, Object)> {
    let q = fold(query);
    if q.is_empty() {
        return Vec::new();
    }
    let long = q.chars().count() >= 3;
    let mut hits: Vec<(u8, u32, Object)> = INDEX
        .iter()
        .filter_map(|(name, plain, order, object)| {
            let rank = if *name == q || *plain == q {
                0
            } else if name.starts_with(&q) {
                1
            } else if long && name.contains(&q) {
                2
            } else {
                return None;
            };
            Some((rank, *order, *object))
        })
        .collect();
    if let Some(hip) = q.strip_prefix("hip").and_then(|n| n.parse::<u32>().ok()).filter(|hip| *hip != 0)
        && let Some(i) = STARS.iter().position(|s| s.hip == hip)
    {
        hits.push((0, 0, Object::Star(i as u32)));
    }
    hits
}

/// The best `limit` of the matches, best first.
fn best(mut hits: Vec<(u8, u32, Object)>, limit: usize) -> Vec<Object> {
    hits.sort_by_key(|h| (h.0, h.1));
    // an object with several matching names appears once, at its best rank
    let mut seen: Vec<Object> = Vec::new();
    hits.retain(|h| {
        !seen.contains(&h.2) && seen.len() < limit && {
            seen.push(h.2);
            true
        }
    });
    hits.into_iter().map(|h| h.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sky() -> Sky {
        Sky::new(J2000, Site::from_deg(51.4769, 0.0, 46.0))
    }

    fn first(q: &str) -> String {
        search(q, 5).first().map_or("nothing".into(), |o| o.name(&sky()))
    }

    #[test]
    fn search_finds_things_the_way_people_type_them() {
        assert_eq!(first("vega"), "Vega");
        assert_eq!(first("alpha lyr"), "Vega");
        assert_eq!(first("α Lyr"), "Vega");
        assert_eq!(first("alp lyr"), "Vega");
        assert_eq!(first("3 lyr"), "Vega");
        assert_eq!(first("hr 7001"), "Vega");
        assert_eq!(first("HIP 91262"), "Vega");
        assert_eq!(first("m31"), "M31");
        assert_eq!(first("M 31"), "M31");
        assert_eq!(first("andromeda galaxy"), "M31");
        assert_eq!(first("andromeda"), "Andromeda"); // the constellation: an exact name beats a prefix
        assert_eq!(first("ngc 224"), "M31");
        assert_eq!(first("jup"), "Jupiter");
        assert_eq!(first("moon"), "Moon");
        assert_eq!(first("ori"), "Orion");
        assert_eq!(first("orion"), "Orion");
        assert_eq!(first("orion neb"), "M42");
        assert_eq!(first("betel"), "Betelgeuse");
        assert_eq!(first("sirius"), "Sirius");
        assert_eq!(first("barnard"), "Barnard's Star");
        assert_eq!(first("barnards star"), "Barnard's Star");
        assert_eq!(first("m1"), "M1"); // not M10, M100, ...
        assert_eq!(first("tau cet"), "τ Cet");
        assert_eq!(first("the moon"), "Moon");
        assert_eq!(first("The Pleiades"), "M45");
        assert_eq!(first("the1 ori"), "θ¹ Ori"); // not an article: the Trapezium
        assert_eq!(first("theta1 ori"), "θ¹ Ori");
        assert_eq!(first("bootes"), "Boötes");
        assert_eq!(first("Boötes"), "Boötes");
        assert_eq!(first("eta car"), "η Car");
        assert_eq!(first("eta"), "Taygeta"); // alone it is no Greek letter, just three letters of a name
        assert_eq!(first("alpha cen"), "Rigil Kentaurus"); // α¹ Cen in the catalogue
        assert_eq!(first("alpha2 cen"), "Toliman");
        assert_eq!(first("α² Cen"), "Toliman");
        assert_eq!(first("pi3 ori"), "Tabit");
        assert_eq!(first("tau"), "Taurus");
        assert_eq!(first("zzz"), "nothing");
        assert_eq!(first("  "), "nothing");
        assert_eq!(search("m1", 20).len(), 20); // M1, M10-M19, M100-M110 and some stars: the limit holds
    }

    #[test]
    fn objects_describe_themselves() {
        assert_eq!(Object::Star(0).describe(&sky()), "star, α CMa, 9 CMa, HR 2491, HIP 32349");
        assert_eq!(Object::Messier(30).describe(&sky()), "galaxy, Andromeda Galaxy, NGC 224");
        assert_eq!(Object::Body(Body::Mars).describe(&sky()), "planet");
        let barnard = search("HIP 87937", 1)[0];
        assert_eq!(
            (barnard.name(&sky()).as_str(), barnard.describe(&sky()).as_str()),
            ("Barnard's Star", "star, HIP 87937")
        );
        assert!(search("hr 0", 5).is_empty() && search("hip 0", 5).is_empty());
        let faint = (STARS.len() - 1) as u32;
        assert!(Object::Star(faint).name(&sky()).starts_with("HIP "));
        assert_eq!(Object::Star(faint).describe(&sky()), "star");
    }
}
