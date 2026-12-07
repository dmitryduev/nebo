# Data: where every number comes from

nebo embeds everything it draws; `assets/` is 2.7 MB, of which the stars are 2.1. Nothing in `assets/` is
hand-edited: `tools/build_data.py` fetches each source once into `data/raw/` (gitignored), checks its SHA-256
against the one recorded in the script, and writes the compact files. Two sources cannot be pinned that way:
GeoNames regenerates its city list daily, and the Messier positions are a query to SIMBAD; for those the
committed asset is the record. To rebuild:

    python3 tools/build_data.py

It needs Python 3.9 or later and `curl`, nothing else, and takes about a minute, most of it the 9 MB of
Hipparcos. CDS in Strasbourg is tried first and its Harvard mirror second.

| asset | what | source | terms |
|---|---|---|---|
| `stars.bin` | 118,054 stars: J2000 position, proper motion, V, B-V, HIP number; 18 bytes each, brightest first | Hipparcos, the New Reduction (van Leeuwen 2007; CDS I/311), from the data of ESA's Hipparcos mission, for 117,955 stars; the Bright Star Catalogue, 5th ed. (Hoffleit & Warren 1991; CDS V/50) for the V and B-V of the 8,997 it shares with Hipparcos and for 99 it does not | no licence stated by either ([see below](#the-terms-read-closely)); cited as their authors ask |
| `star_names.tsv` | 411 proper names; Bayer and Flamsteed designations and HR numbers of 9,096 stars | IAU Catalog of Star Names (Working Group on Star Names, list of 2022-04-04, as kept by E. Mamajek); the designations are the BSC's | Creative Commons Attribution, as the list's header says of what the IAU produces: free to use with the source named |
| `constellation_lines.tsv` | 90 polylines for the 88 constellations | Marc van der Sluys, *ConstellationLines* (commit `158ea7c` of 2026-10-07), [hemel.waarnemen.com](https://hemel.waarnemen.com), [doi:10.5281/zenodo.10397192](https://doi.org/10.5281/zenodo.10397192) | CC BY 4.0, © 2005-2026 Marc van der Sluys |
| `messier.tsv` | the 110 Messier objects | positions: SIMBAD (CDS, Strasbourg); class, magnitude, size, NGC number: [d3-celestial](https://github.com/ofrohn/d3-celestial) `data/messier.json`, itself after SEDS; common names: typed in by hand | SIMBAD: ODbL, of which this is 220 numbers ([see below](#the-terms-read-closely)); d3-celestial: BSD-3-Clause, © 2015 Olaf Frohn |
| `vsop87a.bin` | planetary theory VSOP87A, cut from 39,198 terms to 4,351 | Bretagnon & Francou (1988; CDS VI/81) | no licence stated; cited |
| `cities.tsv` | 12,467 cities: every one of 50,000 people or more, and every capital, each with its region (state, province) | [GeoNames](https://www.geonames.org) `cities15000`, as of 2026-12-01; the names of the regions from its `admin1CodesASCII`, as of 2026-12-07 | CC BY 4.0 |
| `zones.tsv` | the reference city of each of 418 time zones | IANA tz database 2026f, `zone.tab` | public domain |
| (in `src/moon.rs`) | 120 periodic terms of the Moon's motion | Meeus, *Astronomical Algorithms* (2nd ed. 1998), ch. 47, after ELP-2000/82 (Chapront-Touzé & Chapront 1983); values taken from the transcription in [soniakeys/meeus](https://github.com/soniakeys/meeus) | MIT, © 2018 Sonia Keys |
| (in `src/catalog.rs`) | names and abbreviations of the 88 constellations | IAU; they are facts | - |

## What is fetched while it runs

Not embedded, because it would be stale before it was compiled: kept in `~/.cache/nebo/traffic` (or under
`$XDG_CACHE_HOME`), each file with a maximum age, fetched with `curl` in the background and never with
`--offline` or `NEBO_OFFLINE=true`. What is sent is in the last column, and with it who is asking:
`User-Agent: nebo/0.1.1 (+https://github.com/dmitryduev/nebo)`, the program, its version and where to find
its author. That is all that is sent. The lookup of your place from your IP address
([README](../README.md#where-you-are)) says the same of itself.

| what | source | kept for | asked with |
|---|---|---|---|
| orbital elements of satellites | [CelesTrak](https://celestrak.org) (T.S. Kelso), general perturbations data as CSV, by group: `stations`, `visual`, and `starlink` or `active` if asked for | 2 hours, which is how often CelesTrak makes new sets (it refuses a second request sooner) | the name of the group |
| the week's close approaches | NASA/JPL CNEOS, [SBDB Close-Approach Data API](https://ssd-api.jpl.nasa.gov/doc/cad.html) | 6 hours | two dates, "within 10 lunar distances", "with full names" |
| the track of each | NASA/JPL [Horizons](https://ssd.jpl.nasa.gov/horizons/) (Giorgini et al.), geocentric state vectors | a day; a year once it is three days gone | its designation and a list of instants |

CelesTrak redistributes the elements that the US Space Force publishes through Space-Track. Its
[usage policy](https://celestrak.org/usage-policy.php) (as updated on 16 November 2026) is the authority,
and this is a summary, not a substitute: download a list once per update, and the lists are updated every
two hours; ask for CSV, and compressed; use the one host name; and a program that gets anything but the
data should stop asking and tell a human. It enforces the first of these on the big lists (`active`,
`starlink`) with HTTP 403. It does not seem to say anything about passing the data on. JPL's
[fair-use policy](https://ssd-api.jpl.nasa.gov/doc/index.php) asks for one request at a time, for caching,
for backing off when the service is in trouble, and for a User-Agent with the program's name, its version
and a contact, which is the line above. None of the three services is told where you are; each sees the IP
address the request comes from, as any server does.

What nebo does after an error from CelesTrak: it says on the screen that the set did not come, which is
its way of telling a human; it leaves CelesTrak alone for a quarter of an hour (no answer, or a server
error) or leaves that list alone for two hours (a refusal); and then it asks again. It does not wait for
somebody to look first, which is how the letter of the policy can be read.

The rules the cache keeps, each with a test:

- A file is asked for again only when it is older than its time above. While nebo runs it wants new
  satellites when theirs are two hours old (and then at most every quarter of an hour until they come),
  and the rocks again every six hours and whenever the date on the screen has moved half a day; most of
  that is answered from the cache, and nobody is asked.
- A request that got no answer is not repeated for a quarter of an hour. One that the server refused or
  sent elsewhere (it is the HTTP status that is read: 403 from CelesTrak for whoever asks twice in two
  hours) is not repeated until the file would have been stale anyway.
- After a failure the rest are left alone too: the other lists of a set of satellites come from the cache;
  and when JPL gives no answer, a server error or "too many requests", to a list or to a track, nothing
  more is asked of JPL just then, and nothing while the note of that failure stands: the other list of
  close approaches comes from the cache, and no track is asked for. The lists and Horizons are two host
  names; nebo takes them for one JPL.
- Every request says who is asking, and asks for a compressed answer.
- `nebo info` for a satellite asks CelesTrak and not JPL; for anything else that is not a star or a planet
  it asks both.
- A download replaces its predecessor only if it is what it should be: a table with a satellite in it, a
  list with JPL's signature, a table of vectors that parses. A page of apology is thrown away.
- Offline, and where the cache folder cannot be written (the attempt could not be remembered), nothing is
  asked for at all.
- No satellites are asked for when the date on the screen is more than two weeks from today, no rocks while
  the clock runs faster than ten minutes a second or for a year JPL's list does not cover (1900 to 2200).
- Files that have lain in its cache folder for a month are removed from it.

The propagator is the [`sgp4`](https://github.com/neuromorphicsystems/sgp4) crate (MIT, © International
Centre for Neuromorphic Systems), after Vallado, Crawford, Hujsak & Kelso (2006).

The test fixtures in `tests/fixtures/` are not embedded in the binary:

| fixture | what | source |
|---|---|---|
| `horizons/*.txt` | 47 observer tables: nine bodies, three sites, 1950-2100; risings and settings; refraction | Giorgini, J.D. and the JPL Solar System Dynamics Group, NASA/JPL Horizons On-Line Ephemeris System, <https://ssd.jpl.nasa.gov/horizons/>, retrieved 2026-12-01 by `tools/fetch_horizons.py` |
| `traffic/gp.csv` | 195 element sets of 1 December 2026: the stations, the brightest, twenty new Starlinks, two GPS, two geostationary | CelesTrak, frozen by `tools/sat_oracle.py --refresh` |
| `traffic/sats_sky.csv`, `sats_passes.csv` | where Skyfield puts those satellites from three sites, sunlit or not; three days of passes of the ISS, Tiangong and Hubble | computed by `tools/sat_oracle.py` with [Skyfield](https://rhodesmill.org/skyfield/) 1.55 (MIT, Brandon Rhodes) and python-sgp4 2.27; the Sun from a JPL ephemeris (DE440s, passed with `--bsp`; without it the tool takes DE421) |
| `traffic/cad-*.json`, `track-*.txt` | the close approaches of 24 November to 8 December 2026 and the tracks of Europa Clipper, 2026 WJ4 and 2026 WK1, as nebo cached them that night (the lists from before it asked for full names: the same rows, without that column) | NASA/JPL CNEOS and Horizons, retrieved 2026-12-01 by `tools/rock_oracle.py` |
| `traffic/obs_*.txt` | nine observer tables: those three from Greenwich, Kitt Peak and La Palma | NASA/JPL Horizons, retrieved 2026-12-01 by `tools/rock_oracle.py` |
| `stars_erfa.csv` | apparent places of 120 stars, three sites, seven instants | computed by `tools/star_oracle.py` with [ERFA](https://github.com/liberfa/erfa) 2.0.1 (Essential Routines for Fundamental Astronomy, derived from the IAU's SOFA library; BSD-3-Clause) through pyerfa |

## What was done to the stars

- **Positions** are Hipparcos' at epoch 1991.25, moved to 2000.0 with their own proper motions.
- **Bright stars are matched by position**, not by a cross-index: each BSC star takes the unclaimed Hipparcos
  entry within 30 arcsec that is nearest in brightness (and within 1.5 mag). 8,997 of 9,096 match. The 99 that
  do not are mostly the fainter members of double stars that Hipparcos measured as one; they keep their BSC
  position and proper motion.
- **Seventeen bright "stars" are variables or novae listed at maximum** (the BSC has T Coronae Borealis at
  magnitude 2.0, which it last was in 1946, and Mira at 3.0). Those are matched within 5 arcsec and drawn at
  the mean brightness Hipparcos saw.
- **V for the 108,958 stars that only Hipparcos has** is estimated from its own Hp magnitude and B-V with a
  cubic fitted on the matched bright stars: residual 0.013 mag median, 0.09 mag at the 95th percentile. Good
  enough to decide how bright a dot is; do not do photometry with it.

## The terms, read closely

Three of these are judgement calls: mine, and not legal advice.

- **Hipparcos, the New Reduction** has no licence statement at CDS or on ESA's pages. The 1997 catalogue it
  re-reduces is ESA's and is CC BY-NC (below), and the new one is made from the same mission's data; nebo
  reads the absence of a licence on the 2007 catalogue as the usual terms of a published astronomical
  catalogue, which is to cite it. Credit: ESA, and F. van Leeuwen.
- **The Bright Star Catalogue**'s ReadMe at CDS has no licence either, but it does say of this preliminary
  version of the fifth edition that it "has been made available only for dissemination on the Astronomical
  Data Center CD ROM". I read that as a note of 1991 on how the file was published, before there was a web
  to put it on, and not as a restriction on use: the same file has been served openly by the ADC and by CDS
  ever since, and no final version followed.
- **SIMBAD** is under the Open Database License, which is share-alike for a database derived from a
  substantial part of it. nebo takes 110 positions (220 numbers) out of a database of millions of objects, and
  they are facts that every other list of the Messier objects also carries, to slightly different digits.
  I take that to be an insubstantial extract, which the ODbL leaves alone, and credit SIMBAD as it asks.
  That is a different case from HYG or OpenNGC below, where nebo would be shipping the whole work. If you
  would rather not rely on the distinction, the positions in d3-celestial's `messier.json` (BSD-3-Clause)
  are a small change in `tools/build_data.py`, and up to 23′ away from SIMBAD's.

## Why not ...

- **... the original Hipparcos catalogue (ESA 1997, CDS I/239)?** ESA distributes it under CC BY-NC 3.0 IGO.
  "Non-commercial" and MIT do not go together, so nebo uses the 2007 re-reduction, which carries no licence
  statement, and takes V magnitudes from the BSC instead. The price is the Hp-to-V estimate above.
- **... Stellarium's constellation figures?** GPL. Van der Sluys' set is CC BY and indexes the BSC directly.
- **... HYG or OpenNGC?** CC BY-SA, and nebo would embed all of either: share-alike data wholesale in an MIT
  binary is a conversation I would rather not have.
- **... a bundled planetary ephemeris (DE441)?** The smallest useful slice is tens of megabytes; the truncated
  VSOP87 is 105 kB and within 3 arcsec of it for 1950-2100 ([accuracy.md](accuracy.md)).
