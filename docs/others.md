# Other terminal planetariums

Terminal planetariums exist, and I looked before writing another (December 2026).
[astroterm](https://github.com/da-luce/astroterm) (C) is the well-known one: a handsome all-sky disc that you
watch rather than steer. [linecast](https://github.com/ashuttl/linecast)'s `sky` (Python) is the one to beat on
features: free look, braille, deep stars on zoom, search, the Milky Way, which nebo does not have. There are
several smaller ones in Rust and Go, some of them tested against JPL too. What I did not find in one place is
the set I care about: an error table against JPL over a century and a half, proper motion, nutation,
aberration and refraction applied rather than skipped, and rise, transit and set for whatever you point at.
nebo is that, in one binary that starts before you have let go of the enter key. If you want the Milky Way,
use linecast; it is good.
