# Where you are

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
