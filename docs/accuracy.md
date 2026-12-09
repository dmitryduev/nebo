# Accuracy: what was measured, against what

Every position nebo shows comes from code that `cargo test` compares with an independent source. The numbers
below are printed by

    cargo test --test oracle -- --nocapture

and the fixtures are in the repository, so the test needs neither network nor Python. To refetch or
regenerate them: `python3 tools/fetch_horizons.py` (JPL, 47 small requests, one at a time) and
`uv run tools/star_oracle.py` (ERFA).

## The short version

Worst case over three sites from 1950 to 2100, against JPL Horizons (DE441) at twenty instants for the solar
system and against ERFA (IAU 2006/2000A) at seven for the stars:

| | error in the sky | |
|---|---|---|
| stars | 0.4″ | proper motion, aberration, precession, nutation; six nearby fast ones drift further, Barnard's star by 6″ in 2100, and pairs in orbit further still: α Centauri A and B are 17″ out against each other in 2026 |
| Sun, Mercury, Venus, Mars | 0.6″ | |
| Jupiter, Saturn | 0.8″ | |
| Uranus, Neptune | 2.7″ | the limit of the planetary theory (VSOP87) |
| Moon | 4.7″ | 1/400 of its diameter |
| rise, transit, set | within 1.4 s of the minute Horizons names | 370 events |
| satellites | 0.1″ against Skyfield on the same elements; passes to 0.3 s | that is the geometry: the elements themselves are worth a kilometre, several arcminutes |
| passing rocks, Europa Clipper | 0.6″ against Horizons, 1.8″ as run | from tables of 13 to 75 positions each; the worst of 45 instants, and 0.7″ turned up at a fourth site |
| all of the above, as you actually run it | add up to 13.5″ | nebo takes UTC for the Earth's true rotation angle; they differ by up to 0.9 s |

That last line is the largest error in the sky nebo works out for itself, α Centauri aside, and the honest
one to quote: about 9″ in practice, 17″ for the Moon at the limit. The models are the lean classical ones (40 lines of precession and nutation
instead of 1,365 terms), and the test suite measures what that costs rather than assuming it, and fails at
one and a half times the numbers above. Refraction is a standard atmosphere, which the real
one is not, especially at the horizon. No Pluto, no comets, no Milky Way. The rest of this page is every table behind
these numbers, and [what was not checked](#not-verified-or-not-there).

## Sun, Moon, planets: against JPL Horizons

Horizons (ephemeris DE441) was asked for the apparent azimuth and elevation, without refraction, of nine
bodies from three sites (Greenwich; Kitt Peak, 2,096 m; Paranal, 2,635 m, for the southern sky) at twenty
instants from 1950 to 2100: 540 comparisons. Worst case of each column:

| body | alt/az, given UT1 | alt/az, as you run it | J2000 RA/Dec | magnitude | lit fraction | distance |
|---|---|---|---|---|---|---|
| Sun | 0.5″ | 8.6″ | 0.1″ | 0.00 | - | 3e-7 |
| Moon | 4.7″ | 7.8″ | 4.6″ | 0.17 | 0.008 | 1e-4 |
| Mercury | 0.5″ | 8.5″ | 0.2″ | 0.14 | 0.000 | 6e-7 |
| Venus | 0.5″ | 8.9″ | 0.1″ | 0.25 | 0.000 | 1e-6 |
| Mars | 0.6″ | 9.1″ | 0.2″ | 0.10 | 0.000 | 1e-6 |
| Jupiter | 0.8″ | 9.2″ | 0.5″ | 0.02 | 0.000 | 8e-7 |
| Saturn | 0.8″ | 9.5″ | 0.4″ | 0.15 | 0.000 | 7e-7 |
| Uranus | 2.0″ | 9.1″ | 1.9″ | 0.08 | 0.000 | 3e-6 |
| Neptune | 2.7″ | 8.9″ | 2.4″ | 0.13 | 0.000 | 2e-6 |

Reading the columns:

- **alt/az, given UT1** is what the ephemerides and the frame rotations are worth. Horizons knows the
  measured difference between UTC and the Earth's actual rotation angle (UT1); for this column the test hands
  nebo that difference, which it reads off Horizons' sidereal-time column, and the TT - UT that Horizons
  used. Reading it off the sidereal time also takes nebo's own sidereal-time error out of this column; that
  one is measured separately (0.38″, below) and is in the star table in full.
- **alt/az, as you run it** is what you get. nebo carries no Earth-orientation table, so it takes UTC for UT1.
  They differ by up to 0.9 s by treaty, 0.60 s in these tables, and the sky turns 15″ per second. This, not
  the ephemeris, is the largest error in the program (α Centauri aside, below), and the only cure is a file that goes stale. Replayed
  with the difference at the full 0.9 s either way, the worst of the 540 is the Moon at 17.4″, which is
  one braille dot at the deepest zoom. The 0.9 s itself is a promise only until about 2035,
  when the rule is due to be relaxed.
- **J2000 RA/Dec** is the astrometric place the info line shows, topocentric (the Moon from Kitt Peak is not
  where it is from Greenwich, by up to a degree).
- The test fails at about one and a half times these numbers: 1.2″ for the Sun to Saturn, 4″ for Uranus
  and Neptune and 7″ for the Moon in the first and third columns; 10″ in the second, and 18″ at the 0.9 s
  limit; 0.3 mag; 0.01 in lit fraction; 2e-4 in the Moon's distance, 5e-6 in Uranus' and Neptune's, 2e-6 in the others'. Three
  deliberate slips (the site's height taken ten times too large, aberration left in the Moon's J2000 place,
  the obliquity off by 4″) each failed it when tried.

Where the errors come from: the planetary theory is VSOP87, cut to its 4,351 largest terms (the cut costs
0.4″ at most; the rest, for Uranus and Neptune, is VSOP87 itself, which was fitted to a 1980s ephemeris).
The Moon is the 120-term series of Meeus, good to 10″ by its author's account and to 5″ here. Light-time and
annual aberration are applied; the bending of light by the Sun (under 2″ unless you are looking at the Sun) is
not.

Magnitudes use the classic Astronomical Almanac formulas, with Saturn's rings; Horizons uses newer ones. A
quarter of a magnitude is the difference of opinion.

## Stars: against ERFA

ERFA is the open edition of the IAU's SOFA library: precession IAU 2006, nutation IAU 2000A, 1,365 terms.
nebo uses the IAU 1976 precession and the 13 largest of the 106 nutation terms of 1980, because that is 40
lines. `tools/star_oracle.py` runs 120 of nebo's own stars (the 60 brightest, 52 drawn at random, and 8
chosen to hurt: Barnard's star, 61 Cygni, Groombridge 1830, Kapteyn's star, Proxima, Lalande 21185,
Polaris, σ Octantis) through ERFA's full chain for three sites and seven instants:

| instant | worst alt/az error of 360 |
|---|---|
| 1950-02-11 | 0.35″ |
| 1975-07-04 | 0.33″ |
| 2000-01-01 | 0.31″ |
| 2026-12-01 | 0.33″ |
| 2050-04-15 | 0.33″ |
| 2075-08-20 | 0.37″ |
| 2100-01-01 | 0.37″ |

The test fails at 0.6″, and it calls the function that draws the star on the screen and fills its info
line. This checks proper motion, aberration, precession, nutation, sidereal time and the decoding of the
catalogue; it does not check the catalogue (Hipparcos is good to a milliarcsecond in 1991 and, with
its proper motions, to a few tens by 2100). Separately, nebo's apparent sidereal time agrees with Horizons'
to 0.38″ where Horizons' UT is UT1 (before 1962).

### The stars that will not hold still

nebo moves each star in a straight line across the sky at its Hipparcos proper motion. It carries no
parallaxes and no radial velocities, and a nearby star that is coming towards us is speeding up across the
sky. A second ERFA table gives the eight awkward stars their parallaxes and radial velocities (from SIMBAD)
and measures what the straight line costs:

| star | worst, 1950-2100 | in 2026 |
|---|---|---|
| Barnard's star | 6.2″ (in 2100) | 0.6″ |
| Kapteyn's star | 5.4″ (in 2100) | 0.2″ |
| Lalande 21185 | 1.7″ | 0.6″ |
| Proxima Centauri | 1.5″ | 0.7″ |
| 61 Cygni A | 1.1″ | 0.4″ |
| Groombridge 1830 | 0.8″ | 0.3″ |
| Polaris, σ Octantis | 0.4″ | 0.3″ |

Those six are the worst of the single stars: the effect needs a star that is both close and fast.

### The pairs that will not either

Two stars in orbit about each other are worse, because Hipparcos measured each one's motion over three years
of an orbit that takes decades, and nebo keeps it on that line. α Centauri is the case that matters: the
third-brightest star in the sky is two, 80 years to the orbit. The test compares where nebo puts B from A
with the published orbit (Akeson et al. 2021), a comparison that needs no third reference:

| year | nebo: B from A | the orbit | apart |
|---|---|---|---|
| 1950 | 32.2″ at 205° | 10.4″ at 21° | 42.6″ |
| 1975 | 24.2″ at 210° | 20.9″ at 207° | 3.4″ |
| 1991.25, when Hipparcos looked | 19.1″ at 215° | 19.1″ at 216° | 0.1″ |
| 2000 | 16.5″ at 219° | 14.0″ at 223° | 2.6″ |
| 2026 | 9.5″ at 246° | 9.8″ at 15° | 17.4″ |
| 2050 | 8.1″ at 297° | 18.5″ at 205° | 20.5″ |
| 2075 | 13.2″ at 335° | 17.0″ at 218° | 25.8″ |
| 2100 | 20.5″ at 349° | 5.7″ at 349° | 14.8″ |

So in 2026 nebo has B on the wrong side of A, 17″ from where it is. The two stars share that error; how
depends on the motion of their centre of mass, which is not tested here. Today that is about one braille dot
at the deepest zoom, so the picture is right and the last digits of the info line are not. Sirius and Procyon each
circle a faint companion, in orbits a couple of arcseconds across; what that does to their straight lines,
and every other pair in the catalogue, is unchecked. For single stars the straight line is good to a small
fraction of an arcsecond, and the numbers in the first table stand.

## Rising, transit, setting: against JPL Horizons

Horizons' rise/transit/set tables for the Sun, the Moon and Jupiter, from the same three places at sea level,
for a week of June 1990 and a week of December 2026: 370 events. Horizons tabulates to the minute and flags
the first minute after the event; all 370 of nebo's times fall inside the flagged minute, or within 1.4 s of
it (the test fails at 2 s).

The horizon is the mathematical one at sea level with 34′ of refraction, and for the Sun and the Moon it is
the upper limb that counts. No hills, and no dip: from a 2,000 m summit with a sea horizon the Sun rises eight
minutes before nebo says. Horizons adds the dip, which is why the test stands at sea level.

## Refraction: against JPL Horizons

The Sun through the longest day of 2026 at Greenwich, refracted and not: nebo's lift agrees with Horizons' to
0.002′ (the test fails at 0.05′), because both use Sæmundsson's formula for a standard atmosphere (1010 hPa, 10 °C), including what to do
below -1°. That is agreement about a model. The real atmosphere at the horizon does what it likes, by several
arcminutes; `f` turns refraction off.

## Satellites: against Skyfield

    cargo test --test traffic -- --nocapture

[Skyfield](https://rhodesmill.org/skyfield/) (Brandon Rhodes) runs David Vallado's SGP4 through
`python-sgp4`; nebo runs the `sgp4` crate. `tools/sat_oracle.py` gives both the same 195 frozen element sets
(the stations, CelesTrak's list of the brightest, twenty Starlinks launched in the last month, two GPS and
two geostationary satellites for the deep-space branch of SGP4) and asks Skyfield where each is from
Greenwich, Kitt Peak and Paranal: three instants when it is more than 20° up and two taken blindly, 2,793
rows in all, with Skyfield told that UT1 is UTC, which is nebo's footing.

| | worst of 2,793 |
|---|---|
| direction, low orbits | 0.12″ |
| direction, GPS and geostationary | 0.00″ |
| distance | 2 m (it is kept in single precision: 8 m beyond 65,000 km) |
| in sunlight or in the Earth's shadow | all 2,793 agree (909 of them in shadow) |
| direction as you run it | 23″ |

And the passes of the ISS, Tiangong and Hubble above 10° over three days, against Skyfield's own search: 300
risings, culminations and settings, the worst 0.34 s apart (the culminations 0.10 s, their heights 0.001°).
The test fails at about twice these numbers.

What that is and is not:

- **It is the geometry.** The same elements through two implementations of the same theory, then two ways
  from the TEME frame to an observer's horizon, agree to a tenth of an arcsecond. The tenth is the 40
  microseconds to which a Julian date in double precision knows the time.
- **It is not the satellite.** SGP4 is a simple theory fitted to tracking data
  ([Vallado et al. 2006](https://celestrak.org/publications/AIAA/2006-6753/)): by the usual account its
  elements are good to about a kilometre on the day they are made and lose a kilometre or a few with every
  day after. A kilometre at 500 km is seven arcminutes. A satellite that manoeuvres, as the ISS and every
  Starlink do, leaves its elements behind altogether until the next set. None of that is measured here: there
  is no truth to measure it against.
- **As you run it**, the 23″ is a tenth of a second of the Earth's turn. Skyfield's built-in table has UT1
  0.085 s ahead of UTC that day, nebo takes the two for equal, and so the site is up to 40 m from where
  Skyfield puts it: a lot of sky for something 400 km overhead. Horizons, which has the measured value, has
  UT1 0.089 s *behind* UTC that week: the same size the other way, so the figure stands whichever of them
  is right. It is the worst of this table, not a bound: for a satellite 300 km straight up from the equator
  the same tenth of a second is 27″, and UT1 may be 0.9 s from UTC, ten times that. All of it is lost in
  the kilometre.
- **Geometric positions**: no light time (5″ for the nearest), no aberration, the convention of every pass
  prediction. The shadow is the simplest one (the Sun's centre hidden behind a spherical Earth of equatorial
  radius), with no penumbra: a satellite fades over a few seconds where nebo flips it.
- **No magnitudes.** How bright a satellite looks depends on which way its panels face, which is not in the
  elements. nebo says whether it is lit and whether your sky is dark, and leaves it there.
- A satellite's elements are not used more than two weeks from their epoch: it is then neither drawn nor
  given passes, and `nebo info` says so instead of a position.
- Heights are above the ellipsoid, measured along the radius (within a few hundred metres of the true
  vertical height).
- A pass is a stretch above 10°. One that is under way is reported from where the search began; a satellite
  that does not come down within the search (a geostationary one) is reported as up throughout.

## Rocks and a spacecraft: against JPL Horizons

For each passer-by nebo asks Horizons once for a table of geocentric positions and velocities: close
together around the closest approach, where the path bends, and 20% further apart with each step away from
it, out to three and a half days either side. Between the rows it interpolates (a cubic through positions
and velocities); the observer, the light time and the aberration are its own. `tools/rock_oracle.py` then
asks Horizons the question nebo never sends it, where the thing is *from Greenwich, Kitt Peak and La Palma*,
at fifteen instants from two days before the closest approach to two days after:

| | rows in its table | alt/az, given UT1 | alt/az, as you run it | J2000 RA/Dec | distance |
|---|---|---|---|---|---|
| Europa Clipper, 9,607 km from the Earth's centre on 3 December 2026 | 75 | 0.6″ | 1.8″ | 0.5″ | 2e-6 |
| 2026 WJ4, 0.29 lunar distances on 30 November | 39 | 0.5″ | 1.5″ | 0.1″ | 7e-7 |
| 2026 WK1, 5.3 lunar distances on 3 December | 13 | 0.3″ | 1.7″ | 0.0″ | 2e-8 |

The test fails at one and a half times the worst of each column. They are the worst of 45 instants each,
not bounds: somebody else's check of Clipper from Paranal, which is not one of the three sites, found 0.7″
in RA/Dec at one instant near the closest approach. The first time the test ran it found 20″: the
table is relative to the Earth, the Earth moves while the light is under way, and nebo had allowed for that
twice.

- **This checks nebo, not the orbit.** A rock found last week has an orbit that is still being fitted; the
  close-approach list gives its distance with a bracket, and Horizons' next solution may move it. nebo keeps
  a track for a day before asking again, and a track of something that has gone by for good.
- **Spacecraft**: Horizons has Clipper's reconstructed and planned trajectory; the 9,607 km and the time are
  read off it. The list of flybys in nebo has this one entry, typed in.
- **Names**: an unnumbered asteroid is asked of Horizons by its designation, a numbered one by its number
  (checked by hand for 99942 Apophis; the fixtures have no numbered one). A comet on the list would get no
  track: Horizons wants to be told which of its apparitions is meant, and nebo does not say.
- **Not there**: brightness, whether it is in the Earth's shadow, an uncertainty cloud. Outside the week of
  its table a rock is not drawn.

## Time

- TT - UT: 32.184 s plus the leap seconds from 1972 on, the count of 2017 (69.184 s) held for the future,
  which is also what Horizons does; the polynomials of Espenak & Meeus from -500 to 1972, and the tidal
  parabola before that. Against the TT - UT that Horizons used at the twenty instants: 0.43 s at worst (in
  1957; the test fails at 0.6 s).
- Nobody knows the Earth's rotation of 2100. If TT - UT turns out a minute larger than assumed, the Moon will
  be 33″ from where nebo puts it and everything else closer than that.
- A time without an offset is UTC. The local time on the screen is the computer's, not the observing site's.
- The calendar is the Gregorian one all the way back, with a year 0. Before October 1582 the rest of the
  world was on the Julian calendar: nebo's 1000-01-06 is the day the chronicles call 1 January 1000.

## Not verified, or not there

- **Outside 1950-2100** nothing has been compared. The formulas keep working for a few centuries each way
  and degrade gracefully after that; the truncation of VSOP87 was chosen for 1800-2200.
- **Messier magnitudes and sizes** are the usual catalogue values (d3-celestial, after SEDS), checked by
  nobody here. Positions are SIMBAD's; they differ from the older lists by 0.5′ at the median and by 23′ for
  M44, which is a degree and a half across and has no obvious middle.
- **V magnitudes of the 108,958 stars that only Hipparcos has** are estimated from Hp and B-V (0.013 mag
  median residual on the stars where both are known).
- **The Moon's glyph** shows new, crescent, half or full, lit on the side where the Sun is in your view
  (tested at four latitudes). It does not show the tilt of the terminator.
- **At the poles themselves** nothing transits, and nebo's rising and setting are built around the transit:
  on the day the Sun comes up at 90° north, it will say "never rises" until it says "never sets".
- **Not in nebo at all**: Pluto, asteroids other than the week's passers-by, comets, the Milky Way, eclipses as such (the Moon will
  sit on the Sun at the right moment, to 5″, and say nothing about it), polar motion, the deflection of light,
  your local hills.
