# nebo

A sky atlas for your terminal. Type `nebo` and you see the sky over wherever you are, as it is right now:
stars, constellations, the Moon, the planets, and the satellites passing overhead. Drag it around, zoom in,
run the clock forwards or backwards, or ask it where Jupiter went. *Nebo* (небо) is Russian for "sky".

![The sky from Kitt Peak at 02:30 on a December night](docs/sky.svg)

*Kitt Peak on a December night, looking south-east: Jupiter and Mars in Leo above a waning Moon. The real
thing looks the same, and moves.*

## Install

    curl -LsSf https://dmitryduev.github.io/nebo/install.sh | sh

Or with Homebrew:

    brew install dmitryduev/tap/nebo

It runs on macOS and Linux, in any modern terminal. It is one 4 MB file and needs nothing else. To get a
newer version later, run `nebo update` (or `brew upgrade nebo`).

[Install notes](docs/install.md): what the installer touches, pinning a version, building from source,
uninstalling.

## Try it

    nebo                                        # here, now
    nebo --city "Cape Town"                     # somewhere else
    nebo --lat 52.8125 --lon 6.3961 --save      # exactly here, from now on
    nebo --time 2026-06-09T20:50 --at venus     # another evening (UTC), centred on Venus
    nebo info jupiter                           # no atlas, just where it is and when it rises
    nebo info iss                               # when the space station next comes over
    nebo info moon --json                       # for scripts
    nebo --once --svg > sky.svg                 # one frame, as a picture

`nebo --help` has the rest.

## Keys

| | |
|---|---|
| arrows, `h j k l`, or drag | look around (hold shift to go faster) |
| `+` `-`, or the mouse wheel | zoom |
| `/` | search: `vega`, `m31`, `orion`, `jupiter`, `iss` |
| click, or `enter` | select something: the bottom lines say what it is and when it rises and sets |
| `t` | keep the selection in view as the sky turns |
| `space` | pause |
| `,` `.` | run time slower or faster, or backwards |
| `[` `]` and `{` `}` | step an hour or a day, back and forth |
| `:` | go to a date |
| `n` | back to now |
| `c` `v` `s` `m` | constellation lines, their names, star names, Messier objects |
| `a` `e` `x` | the grids and the ecliptic |
| `g` | the ground (turn it off to see below the horizon) |
| `o` `O` | satellites on and off; which ones |
| `r` `w` | passing asteroids on and off; this week's list |
| `9` `0` | fewer or more stars |
| `?`, `q` | every key; quit |

## What you get

**The whole sky.** About 118,000 stars in their real colours, the 88 constellations, the Sun, the Moon with
its phase, the planets, and the 110 Messier objects. All of it is inside the program, so the sky works with
no network at all.

**Satellites and asteroids.** The satellites overhead move as you watch, and nebo tells you which ones are
in sunlight, which is when you can see them. `nebo info iss` lists the next passes of the space station. It
also shows the asteroids passing the Earth this week. [More on these](docs/traffic.md).

![Every active satellite at dusk](docs/satellites.svg)

*Kitt Peak at dusk with every working satellite switched on (`nebo --sats active`): 908 above the horizon.*

**Your location.** nebo guesses your city from your IP address, and the top line of the screen always says
where it thinks you are and how it knows. If the guess is wrong, name a place with `--city` or `--lat` and
`--lon`, and add `--save` to keep it. [More on location](docs/location.md).

**Positions you can trust.** The tests compare nebo with NASA's JPL Horizons service from 1950 to 2100.
Stars and planets land within about 10 arcseconds of where they should be, which is smaller than one dot on
the screen even at the deepest zoom. [The numbers, and the fine print](docs/accuracy.md).

**Speed.** It starts in about 10 milliseconds, draws a frame in well under one, and uses no CPU while
paused. [How that was measured](docs/performance.md).

## Network and privacy

The sky needs no network. For the extras, nebo makes a few requests in the background:

- to [ipwho.is](https://ipwho.is), once a day, to guess your city (not if you gave or saved a place);
- to [CelesTrak](https://celestrak.org), for the satellite orbits;
- to NASA's JPL, for this week's passing asteroids.

None of them is told where you are; they see your IP address, as any server does. `nebo --offline` makes no
requests at all, and setting `NEBO_OFFLINE=true` makes that permanent. nebo never checks for updates unless
you run `nebo update`. [The full account](docs/network.md).

## What it does not do

There is no Milky Way, no comets and no Pluto. nebo does not know how bright a satellite is, only whether
it is in sunlight. If you want the Milky Way, [linecast](https://github.com/ashuttl/linecast) has it and is
good. [How nebo compares with other terminal planetariums](docs/others.md).

## More pictures

![The sword of Orion](docs/orion.svg)

*Zoomed in on Orion, with Messier objects on (`m`). Fainter stars appear as you zoom.*

![The whole sky](docs/whole-sky.svg)

*The whole sky at once, horizon all the way round.*

[The rest of the gallery](docs/gallery.md).

## Credits

Nothing here is mine except the code. The stars come from ESA's Hipparcos catalogue and the Bright Star
Catalogue, the constellation figures from Marc van der Sluys, the cities from GeoNames, and the satellite
orbits from CelesTrak. The planets and the Moon use the VSOP87 and ELP-2000/82 theories. NASA/JPL Horizons,
ERFA and Skyfield are what the tests check against.

[docs/data.md](docs/data.md) lists every source with its terms, and
[docs/third-party.md](docs/third-party.md) carries their notices.

## Development

    cargo test                  # 98 tests, no network needed
    cargo run --release -- --bench

[docs/accuracy.md](docs/accuracy.md) explains the test tables, and [docs/RELEASING.md](docs/RELEASING.md)
how a release is made.

MIT. Written with a great deal of help from Claude, and refereed by JPL.
