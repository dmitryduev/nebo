//! The embedded catalogues, as built by `tools/build_data.py` (docs/data.md has sources and credits).

use crate::astro::*;
use std::sync::LazyLock;

const MAS: f64 = ARCSEC / 1000.0;

/// A star at J2000: unit vector, proper motion as a vector in radians per year, V magnitude, B-V colour
/// (NaN where unknown), Hipparcos number (0 for the 99 bright stars, mostly companions in double stars, without an entry of their own in Hipparcos).
#[derive(Clone, Copy, Debug)]
pub struct Star {
    pub pos: V3,
    pub pm: V3,
    pub mag: f32,
    pub bv: f32,
    pub hip: u32,
}

impl Star {
    /// Direction in the J2000 frame at `years` from 2000.0 (linear motion on the sky; no parallax).
    pub fn at(&self, years: f64) -> V3 {
        unit(add(self.pos, scale(self.pm, years)))
    }
}

/// All the stars, brightest first: a limiting magnitude is a prefix.
pub static STARS: LazyLock<Vec<Star>> = LazyLock::new(|| {
    include_bytes!("../assets/stars.bin")
        .chunks_exact(18)
        .map(|r| {
            let i32_at = |i: usize| i32::from_le_bytes(r[i..i + 4].try_into().unwrap()) as f64;
            let i16_at = |i: usize| i16::from_le_bytes(r[i..i + 2].try_into().unwrap()) as f64;
            let (ra, dec) = (i32_at(0) * MAS, i32_at(4) * MAS);
            let (sa, ca) = ra.sin_cos();
            let (sd, cd) = dec.sin_cos();
            let (east, north) = ([-sa, ca, 0.0], [-sd * ca, -sd * sa, cd]);
            Star {
                pos: [cd * ca, cd * sa, sd],
                pm: add(scale(east, i16_at(8) * MAS), scale(north, i16_at(10) * MAS)),
                mag: (i16_at(12) / 1000.0) as f32,
                bv: if r[14] as i8 == -128 { f32::NAN } else { (r[14] as i8) as f32 / 50.0 },
                hip: u32::from_le_bytes([r[15], r[16], r[17], 0]),
            }
        })
        .collect()
});

/// The number of stars brighter than a magnitude.
pub fn brighter_than(mag: f32) -> usize {
    STARS.partition_point(|s| s.mag <= mag)
}

/// The names of a star that has any: index into `STARS`, Bright Star Catalogue number, IAU proper name,
/// Bayer and Flamsteed designations (each possibly empty).
#[derive(Clone, Copy, Debug)]
pub struct StarName {
    pub star: u32,
    pub hr: u32,
    pub proper: &'static str,
    pub bayer: &'static str,
    pub flamsteed: &'static str,
}

impl StarName {
    /// The name to put next to the star.
    pub fn label(&self) -> String {
        [self.proper, self.bayer, self.flamsteed]
            .into_iter()
            .find(|s| !s.is_empty())
            .map_or_else(|| format!("HR {}", self.hr), str::to_string)
    }
}

/// Sorted by star index (that is, by brightness).
pub static STAR_NAMES: LazyLock<Vec<StarName>> = LazyLock::new(|| {
    include_str!("../assets/star_names.tsv")
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            StarName {
                star: f[0].parse().unwrap(),
                hr: f[1].parse().unwrap_or(0),
                proper: f[2],
                bayer: f[3],
                flamsteed: f[4],
            }
        })
        .collect()
});

pub fn star_name(star: u32) -> Option<&'static StarName> {
    STAR_NAMES.binary_search_by_key(&star, |n| n.star).ok().map(|i| &STAR_NAMES[i])
}

/// The 88 constellations: IAU abbreviation and name.
pub const CONSTELLATIONS: [(&str, &str); 88] = [
    ("And", "Andromeda"),
    ("Ant", "Antlia"),
    ("Aps", "Apus"),
    ("Aqr", "Aquarius"),
    ("Aql", "Aquila"),
    ("Ara", "Ara"),
    ("Ari", "Aries"),
    ("Aur", "Auriga"),
    ("Boo", "Boötes"),
    ("Cae", "Caelum"),
    ("Cam", "Camelopardalis"),
    ("Cnc", "Cancer"),
    ("CVn", "Canes Venatici"),
    ("CMa", "Canis Major"),
    ("CMi", "Canis Minor"),
    ("Cap", "Capricornus"),
    ("Car", "Carina"),
    ("Cas", "Cassiopeia"),
    ("Cen", "Centaurus"),
    ("Cep", "Cepheus"),
    ("Cet", "Cetus"),
    ("Cha", "Chamaeleon"),
    ("Cir", "Circinus"),
    ("Col", "Columba"),
    ("Com", "Coma Berenices"),
    ("CrA", "Corona Australis"),
    ("CrB", "Corona Borealis"),
    ("Crv", "Corvus"),
    ("Crt", "Crater"),
    ("Cru", "Crux"),
    ("Cyg", "Cygnus"),
    ("Del", "Delphinus"),
    ("Dor", "Dorado"),
    ("Dra", "Draco"),
    ("Equ", "Equuleus"),
    ("Eri", "Eridanus"),
    ("For", "Fornax"),
    ("Gem", "Gemini"),
    ("Gru", "Grus"),
    ("Her", "Hercules"),
    ("Hor", "Horologium"),
    ("Hya", "Hydra"),
    ("Hyi", "Hydrus"),
    ("Ind", "Indus"),
    ("Lac", "Lacerta"),
    ("Leo", "Leo"),
    ("LMi", "Leo Minor"),
    ("Lep", "Lepus"),
    ("Lib", "Libra"),
    ("Lup", "Lupus"),
    ("Lyn", "Lynx"),
    ("Lyr", "Lyra"),
    ("Men", "Mensa"),
    ("Mic", "Microscopium"),
    ("Mon", "Monoceros"),
    ("Mus", "Musca"),
    ("Nor", "Norma"),
    ("Oct", "Octans"),
    ("Oph", "Ophiuchus"),
    ("Ori", "Orion"),
    ("Pav", "Pavo"),
    ("Peg", "Pegasus"),
    ("Per", "Perseus"),
    ("Phe", "Phoenix"),
    ("Pic", "Pictor"),
    ("Psc", "Pisces"),
    ("PsA", "Piscis Austrinus"),
    ("Pup", "Puppis"),
    ("Pyx", "Pyxis"),
    ("Ret", "Reticulum"),
    ("Sge", "Sagitta"),
    ("Sgr", "Sagittarius"),
    ("Sco", "Scorpius"),
    ("Scl", "Sculptor"),
    ("Sct", "Scutum"),
    ("Ser", "Serpens"),
    ("Sex", "Sextans"),
    ("Tau", "Taurus"),
    ("Tel", "Telescopium"),
    ("Tri", "Triangulum"),
    ("TrA", "Triangulum Australe"),
    ("Tuc", "Tucana"),
    ("UMa", "Ursa Major"),
    ("UMi", "Ursa Minor"),
    ("Vel", "Vela"),
    ("Vir", "Virgo"),
    ("Vol", "Volans"),
    ("Vul", "Vulpecula"),
];

/// A constellation's stick figure: polylines of star indices, and where to write its name (the mean
/// direction of its longest polyline, J2000).
#[derive(Clone, Debug)]
pub struct Figure {
    pub lines: Vec<Vec<u32>>,
    pub anchor: V3,
}

/// One per constellation, in the order of `CONSTELLATIONS`.
pub static FIGURES: LazyLock<Vec<Figure>> = LazyLock::new(|| {
    let mut figures = vec![Figure { lines: Vec::new(), anchor: [0.0; 3] }; 88];
    for l in include_str!("../assets/constellation_lines.tsv").lines() {
        let (abbr, stars) = l.split_once('\t').unwrap();
        let i = CONSTELLATIONS.iter().position(|(a, _)| *a == abbr).unwrap();
        figures[i].lines.push(stars.split(' ').map(|s| s.parse().unwrap()).collect());
    }
    for f in &mut figures {
        let longest = f.lines.iter().max_by_key(|l| l.len()).unwrap();
        f.anchor = unit(longest.iter().fold([0.0; 3], |acc, s| add(acc, STARS[*s as usize].pos)));
    }
    figures
});

/// A Messier object.
#[derive(Clone, Copy, Debug)]
pub struct Messier {
    pub number: u8,
    pub pos: V3,
    pub class: &'static str,
    pub mag: f32,
    /// Largest extent in arcminutes.
    pub size: f32,
    /// Common name ("Andromeda Galaxy") and NGC/IC designation; either may be empty.
    pub name: &'static str,
    pub ngc: &'static str,
}

pub static MESSIER: LazyLock<Vec<Messier>> = LazyLock::new(|| {
    include_str!("../assets/messier.tsv")
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let deg = |s: &str| s.parse::<f64>().unwrap().to_radians();
            Messier {
                number: f[0][1..].parse().unwrap(),
                pos: from_sph(deg(f[1]), deg(f[2])),
                class: f[3],
                mag: f[4].parse().unwrap(),
                size: f[5].parse().unwrap_or(0.0),
                name: f[6],
                ngc: f[7],
            }
        })
        .collect()
});

/// A city: its country's two-letter code, its region (the state, province or the like: the code GeoNames
/// gives it, "TX", and its name, "Texas"; either can be empty), latitude and east longitude in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct City {
    pub name: &'static str,
    pub cc: &'static str,
    pub region: (&'static str, &'static str),
    pub lat: f64,
    pub lon: f64,
}

/// Every city, most populous first.
pub fn cities() -> impl Iterator<Item = City> {
    include_str!("../assets/cities.tsv").lines().map(|l| {
        let mut f = l.split('\t');
        let mut next = || f.next().unwrap();
        City {
            name: next(),
            cc: next(),
            region: (next(), next()),
            lat: next().parse().unwrap(),
            lon: next().parse().unwrap(),
        }
    })
}

/// (latitude, east longitude in degrees) of the reference city of an IANA time zone.
pub fn zone(name: &str) -> Option<(f64, f64)> {
    include_str!("../assets/zones.tsv").lines().find_map(|l| {
        let mut f = l.split('\t');
        (f.next()? == name).then(|| (f.next().unwrap().parse().unwrap(), f.next().unwrap().parse().unwrap()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogues_load_and_agree_with_each_other() {
        assert_eq!(STARS.len(), 118_054);
        assert!(STARS.windows(2).all(|w| w[0].mag <= w[1].mag));
        assert!(STARS.iter().all(|s| (norm(s.pos) - 1.0).abs() < 1e-12 && dot(s.pos, s.pm).abs() < 1e-12));
        // Sirius leads: HR 2491, HIP 32349, -1.46, at 06h45m08.9s -16d42'58"
        let sirius = star_name(0).unwrap();
        assert_eq!((sirius.proper, sirius.bayer, sirius.hr, STARS[0].hip), ("Sirius", "α CMa", 2491, 32349));
        let (ra, dec) = to_sph(STARS[0].pos);
        assert!((ra.to_degrees() - 101.2872).abs() < 1e-3 && (dec.to_degrees() + 16.7161).abs() < 1e-3);
        assert!((STARS[0].mag + 1.46).abs() < 1e-3 && STARS[0].bv.abs() < 0.03);
        // Barnard's star moves 10.4 arcsec a year, mostly north
        let barnard = STARS.iter().find(|s| s.hip == 87937).unwrap();
        assert!((norm(barnard.pm) / ARCSEC - 10.36).abs() < 0.05 && barnard.pm[2] > 0.0);
        assert_eq!(brighter_than(6.5), 8_923);

        assert_eq!(STAR_NAMES.len(), 9_169);
        assert_eq!(STAR_NAMES.iter().filter(|n| !n.proper.is_empty()).count(), 411);
        assert!(STAR_NAMES.windows(2).all(|w| w[0].star < w[1].star));
        assert_eq!(star_name(4).unwrap().label(), "Vega");

        assert!(FIGURES.iter().all(|f| !f.lines.is_empty()));
        assert_eq!(FIGURES.iter().map(|f| f.lines.len()).sum::<usize>(), 90);
        // Orion's name sits within Orion
        let ori = CONSTELLATIONS.iter().position(|c| c.0 == "Ori").unwrap();
        assert!(sep(FIGURES[ori].anchor, from_sph(83.8f64.to_radians(), 0.0)).to_degrees() < 8.0);

        assert_eq!(MESSIER.len(), 110);
        let m31 = MESSIER[30];
        assert_eq!((m31.number, m31.name, m31.class), (31, "Andromeda Galaxy", "galaxy"));
        assert!(sep(m31.pos, from_sph(10.6847f64.to_radians(), 41.2687f64.to_radians())).to_degrees() < 0.05);

        assert_eq!(cities().count(), 12_467);
        assert!(cities().any(|c| c.name == "Greenwich" || c.name == "London"));
        let (lat, lon) = zone("Europe/Amsterdam").unwrap();
        assert!((lat - 52.37).abs() < 0.01 && (lon - 4.9).abs() < 0.01);
        assert!(zone("Mars/Olympus_Mons").is_none());
    }
}
