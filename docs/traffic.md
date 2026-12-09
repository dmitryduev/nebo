# Satellites, passing rocks, spacecraft

![Europa Clipper crossing the sky of La Palma](traffic.svg)

*La Palma, 3 December 2026, 20:12 UTC: Europa Clipper two minutes before its closest approach to the Earth,
6,000 km away and low in the south, with an hour of its track against the stars: up from the horizon past
Grus and Achernar and away through Eridanus. This one is drawn from the frozen data of the test suite, so
`tools/render.sh` makes it again anywhere.*

![Every active satellite at dusk](satellites.svg)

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
  and with each who is asking (`nebo/0.1.3 (+https://github.com/dmitryduev/nebo)`: the program, its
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
