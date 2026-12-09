# What nebo asks the network

Nothing, if you say so: the sky is all in the binary. Left to itself, a plain `nebo` on a new machine makes
these requests in the background and no others:

- **[ipwho.is](https://ipwho.is)** (or [geojs.io](https://www.geojs.io) if that fails), once a day, to guess
  your city from your IP address. Not if you name a place or have saved one.
- **[celestrak.org](https://celestrak.org)**: two lists of satellites (26 kB), and again when they are two
  hours old, for as long as it runs.
- **JPL**: two lists of the week's passing rocks from ssd-api.jpl.nasa.gov, then the track of each from
  ssd.jpl.nasa.gov, a dozen or so, a second apart.

Each is told who is asking, `nebo/0.1.3 (+https://github.com/dmitryduev/nebo)`, and nothing about you; each
sees your IP address, as any server does. `nebo --offline` makes none of these requests, and so does
`NEBO_OFFLINE=true` in your environment, for good. `nebo --hide satellites,rocks` keeps the sky and drops
the traffic. [Where you are](location.md) and [What else is up there](traffic.md) have the
details; `nebo update` is the only other thing that talks to anybody, and only when you type it.

The rules the cache keeps, and the terms of each service, are in [data.md](data.md#what-is-fetched-while-it-runs).
