# nebo

A sky atlas for the terminal. Type `nebo` and you are looking at the sky over wherever you are, as it is right
now: stars, constellations, the Moon, the planets. Then drag it around, zoom in, run the clock forwards or
backwards, and ask it where Jupiter went. *Nebo* (небо) is Russian for "sky".

![The sky from Kitt Peak at 02:30 on a December night](docs/sky.svg)

*Kitt Peak, 2026-12-02 09:30 UTC, looking south-east: Jupiter and Mars in Leo above a waning Moon, Orion past
the meridian, Canopus scraping the horizon. This is `nebo --once --svg`; the real thing looks the same and
moves.*

What you get:

- **The sky, not a sketch of it.** 118,054 stars (all of the Hipparcos catalogue, and 99 bright ones it
  merged or missed), coloured by temperature, with their proper motions; 88 constellations; the Sun, the Moon
  with its phase, seven planets; the 110 Messier objects. One 4 MB binary, no data files, no network needed
  to draw the sky.
- **Checked.** `cargo test` compares the Sun, the Moon, the planets and 120 stars with JPL Horizons and with
  the IAU's own routines, at three observatories from 1950 to 2100. The models are good to 0.4″ for stars, 1″
  for the naked-eye planets, 3″ for Uranus and Neptune, 5″ for the Moon. What you actually see was within 10″
  in every case tested, and can reach 17″ for the Moon: nebo takes UTC for the Earth's rotation angle, and
  the two may disagree by up to 0.9 s. At the deepest zoom on a 200-column terminal one braille dot is 18″ of
  sky: the errors are smaller than the dots, with two exceptions that the fine print owns up to: the pair of
  α Centauri, and the satellites, whose elements are worth arcminutes.
  [The table, and the fine print](docs/accuracy.md).
- **Fast.** 4 ms from `main()` to the first frame, 10 ms for a whole cold process, 0.2 ms per frame after that
  (4 ms if you insist on all 118,054 stars at once, 2 ms with all seventeen thousand satellites moving).
  Paused, it uses nothing measurable: it sleeps until you press a key. Your terminal emulator is now the slow
  part. [Measured how](#how-fast).
- **It knows where you are**, roughly, and tells you how it knows. Or you tell it.
- **Live traffic.** The satellites overhead, moving, with a count of how many are up and how many of those
  are in sunlight; the rocks passing the Earth this week; a spacecraft on a flyby when there is one.
  [What else is up there](#what-else-is-up-there).

## Install

    curl -LsSf https://dmitryduev.github.io/nebo/install.sh | sh

That puts one file, `nebo`, into `$XDG_BIN_HOME` if you have set that, or else into `~/.local/bin`, and a
receipt into `~/.config/nebo`. macOS on Apple silicon and Intel, Linux on x86_64 and arm64, glibc or musl.
No Rust needed, nothing else installed. The short address runs the installer of the latest release; the
installer itself lives with each release, which is the address to use to pin a version or to read it
first:

    curl -LsSf https://github.com/dmitryduev/nebo/releases/download/v0.1.1/nebo-installer.sh | sh

Or with Homebrew:

    brew install dmitryduev/tap/nebo

Later on:

    nebo update            # the latest release over this one
    nebo update --check    # only says whether there is one
    brew upgrade nebo      # if it came from Homebrew

`nebo update` replaces only a nebo that the installer put there. It asks GitHub one question (which release
is the latest), downloads that release's installer, and runs it into the same folder, telling it to leave
your PATH and your shell profiles alone. nebo never looks for updates by itself.

If `~/.local/bin` is not on your PATH, the installer puts it there the way uv's installer and others of its
kind do, and in the same files:

- two small scripts that add the folder, `~/.local/bin/env` and `~/.local/bin/env.fish`, left as they are if
  they exist;
- the line `. "$HOME/.local/bin/env"` at the end of `.profile` (made if you have none), of whichever of
  `.bashrc`, `.bash_profile` and `.bash_login` you have, and of `.zshrc`, or of `.zshenv` if that is the one
  you have (`.zshrc` is made if you have neither; zsh's files are looked for in `$ZDOTDIR` if that is set).
  A file that has the line already is not touched;
- for fish, a file `~/.config/fish/conf.d/nebo.env.fish`.

If the folder is on your PATH already, or you run the installer with `NEBO_NO_MODIFY_PATH=1`, it writes the
program and the receipt and nothing else.

To uninstall, delete `~/.local/bin/nebo`, `~/.config/nebo` and, if it is there,
`~/.config/fish/conf.d/nebo.env.fish` (with `XDG_BIN_HOME` or `XDG_CONFIG_HOME` set, read those for
`~/.local/bin` and `~/.config` here; the fish file is where it says either way). Leave
`~/.local/bin/env`, `env.fish` and the line `. "$HOME/.local/bin/env"` in your shell start-up files: uv
and every tool installed this way share them, and a start-up file that reads a deleted `env` stops
there. `~/.config/nebo` also holds the place you saved, if you saved one; what nebo fetched is in
`~/.cache/nebo`, which can go too. With Homebrew, `brew uninstall nebo`, and the same two folders.

From source, with Rust 1.92 or later: `cargo install --git https://github.com/dmitryduev/nebo`.

It wants a terminal with 24-bit or 256 colours that can show braille (any modern one), and `curl` for
whatever comes from the network. Developed on macOS, tested on Linux in CI. Windows should work from
source and nobody has tried.

## What it asks the network

Nothing, if you say so: the sky is all in the binary. Left to itself, a plain `nebo` on a new machine makes
these requests in the background and no others:

- **[ipwho.is](https://ipwho.is)** (or [geojs.io](https://www.geojs.io) if that fails), once a day, to guess
  your city from your IP address. Not if you name a place or have saved one.
- **[celestrak.org](https://celestrak.org)**: two lists of satellites (26 kB), and again when they are two
  hours old, for as long as it runs.
- **JPL**: two lists of the week's passing rocks from ssd-api.jpl.nasa.gov, then the track of each from
  ssd.jpl.nasa.gov, a dozen or so, a second apart.

Each is told who is asking, `nebo/0.1.1 (+https://github.com/dmitryduev/nebo)`, and nothing about you; each
sees your IP address, as any server does. `nebo --offline` makes none of these requests, and so does
`NEBO_OFFLINE=true` in your environment, for good. `nebo --hide satellites,rocks` keeps the sky and drops
the traffic. [Where you are](#where-you-are) and [What else is up there](#what-else-is-up-there) have the
details; `nebo update` is the only other thing that talks to anybody, and only when you type it.

## Run

    nebo                                        # here, now
    nebo --city "Cape Town"                     # somewhere else
    nebo --lat 52.8125 --lon 6.3961 --save      # exactly here (the Dwingeloo telescope), from now on
    nebo --time 2026-06-09T20:50 --at venus     # some other evening (UTC, or add +01:00), centred on Venus
    nebo info jupiter                           # no atlas, just where it is and when it rises
    nebo info moon --json | jq .illuminated     # for scripts
    nebo info iss                               # where the station is, and when it next comes over
    nebo --sats starlink                        # the sky with every Starlink in it, eleven thousand or so
    nebo --once --svg > sky.svg                 # one frame, as a picture

`nebo --help` has the rest.

## Keys

| | |
|---|---|
| arrows, `h j k l`, or drag | look around; with shift, or `H J K L`, eight times as far a press |
| `+` `-`, or the wheel | zoom, from 240° (the whole sky and then some) to 2° |
| `/` | search: `vega`, `alpha cen`, `m31`, `orion`, `jupiter`, `HIP 87937` |
| click, or `enter` | select; the bottom lines say what it is, where, and when it rises, transits and sets |
| `t` | track the selection as the sky turns |
| `space` | pause |
| `,` `.` | slower, faster: 10 s, a minute, ten minutes, an hour, a day per second; and the same backwards |
| `[` `]` and `{` `}` | an hour, a day, back and forth |
| `:` | go to a date |
| `n` | now |
| `c` `v` `s` `m` | constellation figures, their names, star names, Messier objects |
| `a` `e` `x` | alt-az grid, equatorial grid, ecliptic |
| `g` `f` | the ground (off: see what is below the horizon), refraction |
| `o` `O` | satellites on and off; which ones: the bright, those and every Starlink, every active one |
| `r` `w` | passing rocks on and off; the week's list (enter goes to the moment one is closest) |
| `9` `0` | fewer, more stars |
| `esc`, `home` | let go of the selection; back to the opening view |
| `?`, `q` | the full list; quit |

## Where you are

In this order: what you say (`--lat`, `--lon`, or `--city`, one of 12,467); what you saved (`--save`); your IP
address; your time zone. The top line of the screen names the place and says which of these it came from,
because a planetarium that is confidently 800 km off is worse than none.

- **A city** is the largest one of that name, and its name is not always its own: 388 of the 12,467 share
  theirs with another city of the same country. Add the country, the region, or both, as a code or in
  full: `--city Pasadena` is Pasadena, Texas, and says so ("Pasadena, TX, US"); `--city "Pasadena, CA"` or
  `"Pasadena, California"` is the other one; `"London, Ontario"` is not on the Thames. Eighteen cities share
  the region too with a larger namesake, and only `--lat` and `--lon` reach those.
- **The IP address** costs one HTTPS request to [ipwho.is](https://ipwho.is) (or [geojs.io](https://www.geojs.io)
  if that fails), made through `curl` in the background so that the first frame does not wait for it. The
  answer is city-level and is kept for a day in `~/.cache/nebo/ip-location`. The service sees your IP address, as
  any server you talk to does, and nebo's name and version; nothing else. `--offline` never asks. `nebo info` and `nebo --once` have no
  second frame in which to change their mind, so the first time they wait for the answer, 3.5 s at most; a
  lookup that fails is not tried again for five minutes.
- **The time zone** needs nothing: it is the reference city of your system's zone, so in `America/Denver` you
  get Denver, even in El Paso. The screen says so.
- **Your operating system's location service** would be the right answer and is not available: macOS refuses
  it to a command-line program that is not a signed app bundle. I tried three ways; it says no without asking.

## What else is up there

![Europa Clipper crossing the sky of La Palma](docs/traffic.svg)

*La Palma, 3 December 2026, 20:12 UTC: Europa Clipper two minutes before its closest approach to the Earth,
6,000 km away and low in the south, with an hour of its track against the stars: up from the horizon past
Grus and Achernar and away through Eridanus. This one is drawn from the frozen data of the test suite, so
`tools/render.sh` makes it again anywhere.*

![Every active satellite at dusk](docs/satellites.svg)

*Kitt Peak at dusk on 6 December 2026, with every active satellite (`--sats active`): 908 above the horizon,
779 of them in sunlight. A fat dot is a low one in sunlight under a darkening sky, which is when you can see
it; the tail is its last ten seconds. Two in three are Starlinks. The row of single dots across the top that
does not move is the geostationary belt: in sunlight as well, and 36,000 km up.*

Satellites move, so nebo keeps their orbital elements fresh by itself. With the network it fetches
[CelesTrak](https://celestrak.org)'s element sets in the background (the first frame never waits), keeps
them in `~/.cache/nebo/traffic`, and asks again when they are two hours old, which is how often CelesTrak
makes new ones. (`$XDG_CACHE_HOME`, if you have set it, moves the folder.) The line at the top of the sky
counts what is up and says when their orbits were measured. That is the epoch of the elements, not the
moment nebo fetched them: a set fetched this minute was measured half a day ago (13 to 15 hours, on
7 December 2026), because that is how old the elements are when CelesTrak hands them out.

- **Three sets** (`O`, or `--sats`): `bright`, the space stations and CelesTrak's list of the 150 or so
  brightest (the default: 26 kB); `starlink`, those and every Starlink (11,177 of them on 3 December 2026,
  1.7 MB); `active`, every working satellite there is (16,927 on 1 December; 2.5 MB). A train of Starlinks
  appears when its elements do. Catalogue numbers have gone to six digits (the active set jumps from 69,998
  to 100,000, and all but two of those above were launched in 2026), and the old two-line element sets
  have five digits for the number: 1,119 of the active satellites, the latest 606 Starlinks among them,
  exist only in the newer format, which is the one nebo reads.
- **In sunlight or in the Earth's shadow**: one dot in the shadow, two in sunlight, a fat one when it is in
  sunlight and your sky is dark (the Sun 6° down or more). That last kind is the one you can see, if it is
  bright enough (nebo does not know how bright a satellite is), and the top line says "look up" when there
  are any. A satellite more than 6,000 km away is one dot whatever the light: the navigation satellites and
  the geostationary belt are in sunlight nearly all the time, and at their distance hundreds to thousands
  of times fainter than the same thing in a low orbit.
- **The ISS, Tiangong and Hubble** carry their names. `/` finds any satellite by name or catalogue number
  (`/iss`, `/starlink-1008`, `/25544`). A selected one shows its distance, its height, and its next pass
  over you; `nebo info iss` lists three days of passes and marks the visible ones.
- **Rocks**: the asteroids passing within ten lunar distances this week, from JPL's
  [close-approach list](https://cneos.jpl.nasa.gov/ca/), each on its own track from JPL
  [Horizons](https://ssd.jpl.nasa.gov/horizons/). `w` lists them: when, how far in lunar distances, and how
  big if anybody knows. They are faint, and nebo does not work out how faint: by the usual formula a rock
  of absolute magnitude 27, ten to twenty-five metres across, comes out near magnitude 18 at five lunar
  distances, which is a large telescope. Spacecraft flybys come from a list inside nebo that has one entry.
- **Offline** (`--offline`, or `NEBO_OFFLINE=true`) nothing is asked for: nebo draws what the cache has and says how old it is.
  Elements more than two weeks from the date on the screen are not drawn at all; by then they say where the
  orbit is, not where the satellite is.
- **What is sent**: the name of a list to CelesTrak, a pair of dates to JPL, the name of a rock to Horizons,
  and with each who is asking (`nebo/0.1.1 (+https://github.com/dmitryduev/nebo)`: the program, its
  version and where to find me), which JPL asks of anything automated.
  Never where you are: everything that depends on your place is worked out on your machine, and a test
  reads every request to make sure. The servers do see the IP address a request comes from, as any server
  you talk to does. `nebo info` asks JPL nothing when the name turns out to be a satellite's.

What it does not do: brightness (there is no honest magnitude for a satellite without knowing its attitude;
nebo says only whether it is lit), re-entries, conjunctions, or anything else you would stake hardware on. By
the usual account the elements are good to a kilometre or so on the day they are made and lose a few more
each day; nothing here measures that. The list of
rocks is a list of what is passing, with its distance, and nothing more: for anything official about an
asteroid, [CNEOS](https://cneos.jpl.nasa.gov) is the place.

## More pictures

![The sword of Orion](docs/orion.svg)

*Zoomed to 28°, Messier objects on (`m`). The limiting magnitude follows the zoom: 6 at the opening view, 8
here, and by the time you are 5° across, 96% of Hipparcos is on.*

![Venus and Jupiter at dusk](docs/conjunction.svg)

*Greenwich, dusk on 9 June 2026: Venus passes Jupiter, with Mercury below and the ecliptic (`x`) through all
three. The background follows the Sun; the stars stay on, because this is an atlas.*

![The whole sky](docs/whole-sky.svg)

*Straight up and 195° wide, in a tall window: the whole sky at once, horizon all the way round. East is on the
left, as it is when you lie on your back.*

![The southern sky from Paranal](docs/south.svg)

*The other half, from Paranal: the Southern Cross, the Pointers, Canopus. The selected star belongs to the
nearest system to ours and never rises at Kitt Peak, which nebo will also tell you.*

![The Pleiades](docs/pleiades.svg)

*The Pleiades, six degrees across, to magnitude 10.3. Six of the seven sisters are bright enough for a label
at this zoom; so are both parents.*

`tools/render.sh` makes all of these.

## How accurate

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
one is not, especially at the horizon. No Pluto, no comets, no Milky Way.
[Everything measured, and everything not](docs/accuracy.md).

## How fast

On an Apple M4 Max (macOS 26.7), release build, medians. The sky was measured with the machine fairly quiet
(load average around 7):

| | |
|---|---|
| from `main()` to the first frame drawn | 3.9 ms, 3.3 of them decoding the star catalogue |
| a whole `nebo --once` process, 200×60, cold, the place given | 10 ms |
| a frame at 200×60, opening view (5,808 stars considered) | 0.2 ms |
| a frame at 200×60 with every star (118,054) | 3.7 ms |
| Sun, Moon, seven planets and the frames, per instant | 0.04 ms |
| CPU while paused | nothing measurable: it sleeps until a key |
| CPU in real time (one frame a second) | 0.06% of one core |
| binary | 3.8 MB |

The satellites were measured while another job was rendering on every core (load average around 50), so
these are on the slow side; the frame times moved by a tenth between a quiet machine and that one, the CPU
shares by more:

| | |
|---|---|
| reading the elements of every active satellite (17,054 with the bright ones), on the worker's thread | 15 ms |
| a frame at 200×60 with all of them moving, 982 above the horizon | 2.2 ms |
| the first such frame, or one after a jump in time | 7.4 ms |
| CPU in real time with the bright set (four frames a second while any are up) | 0.8% of one core |
| CPU in real time with every active satellite | 2.8% of one core |

A frame does not move seventeen thousand satellites. It moves the ones near the horizon or above it, and an
eighth of the rest in turn, so that at four frames a second everybody is looked at every two seconds and
nobody can rise unnoticed; a test runs 4,800 frames against a full computation of each to make sure. Only after a jump in time is
everything moved at once, at 0.4 µs a satellite.

`nebo --bench` prints the frame, ephemeris and from-`main()` times and the size on your machine, and says
whether the first frame came within 50 ms and a frame of the opening view within 4; `python3 tools/bench.py`
adds the cold process and the idle numbers. There is no cleverness behind this: the stars are sorted by brightness so that a
limiting magnitude is a prefix, each one costs a dot product to cull, and the screen is only redrawn when
something on it changed.

## Others

Terminal planetariums exist, and I looked before writing another (December 2026).
[astroterm](https://github.com/da-luce/astroterm) (C) is the well-known one: a handsome all-sky disc that you
watch rather than steer. [linecast](https://github.com/ashuttl/linecast)'s `sky` (Python) is the one to beat on
features: free look, braille, deep stars on zoom, search, the Milky Way, which nebo does not have. There are
several smaller ones in Rust and Go, some of them tested against JPL too. What I did not find in one place is
the set I care about: an error table against JPL over a century and a half, proper motion, nutation,
aberration and refraction applied rather than skipped, and rise, transit and set for whatever you point at.
nebo is that, in one binary that starts before you have let go of the enter key. If you want the Milky Way,
use linecast; it is good.

## Data and credits

Nothing here is mine except the code.

- Stars: *Hipparcos, the New Reduction* (ESA; van Leeuwen 2007) and the *Bright Star Catalogue*, 5th ed.
  (Hoffleit & Warren 1991), through the CDS, Strasbourg. Names: IAU Working Group on Star Names.
- Constellation figures: Marc van der Sluys, [hemel.waarnemen.com](https://hemel.waarnemen.com), CC BY 4.0.
- Planets: VSOP87 (Bretagnon & Francou 1988). Moon: ELP-2000/82 (Chapront-Touzé & Chapront 1983) as abridged by
  Meeus, *Astronomical Algorithms*.
- Messier objects: SIMBAD (CDS) for the positions, [d3-celestial](https://github.com/ofrohn/d3-celestial)
  (BSD-3-Clause, Olaf Frohn) for the rest.
- Cities: [GeoNames](https://www.geonames.org), CC BY 4.0. Time zones: the IANA tz database.
- Satellites, fetched as you go: orbital elements from [CelesTrak](https://celestrak.org) (T.S. Kelso),
  propagated with the [`sgp4`](https://github.com/neuromorphicsystems/sgp4) crate. Passing rocks: NASA/JPL
  CNEOS for the list, NASA/JPL Horizons for the tracks.
- The referees: NASA/JPL Horizons, ERFA, and [Skyfield](https://rhodesmill.org/skyfield/) for the satellites.

[docs/data.md](docs/data.md) has every source with its terms, what was done to it, and why some better-known
ones are missing; [docs/third-party.md](docs/third-party.md) carries their notices. `python3
tools/build_data.py` rebuilds the embedded data from the originals.

## Building and testing

    cargo test                              # 98 tests; the oracle tables are in the repository
    cargo test --test oracle -- --nocapture # prints the error tables
    cargo test --test traffic -- --nocapture # and those of the satellites and rocks
    cargo run --release -- --bench

[docs/RELEASING.md](docs/RELEASING.md) is how a release is made: a tag, and CI does the rest.

MIT. Written with a great deal of help from Claude, and refereed by JPL.
