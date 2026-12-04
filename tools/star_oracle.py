#!/usr/bin/env python3
# /// script
# requires-python = ">=3.10"
# dependencies = ["pyerfa>=2.0", "numpy"]
# ///
"""Writes tests/fixtures/stars_erfa.csv: where ERFA (the IAU SOFA routines, IAU 2006/2000A) puts 120 of
nebo's own stars in the sky of three sites at seven instants between 1950 and 2100.

    uv run tools/star_oracle.py

The stars are read from assets/stars.bin, so the fixture checks what nebo does with its catalogue (proper
motion, aberration, precession, nutation, Earth rotation), not the catalogue. No refraction, no polar
motion, UT1 = UTC: the same footing as nebo, which carries no Earth-orientation data.

And tests/fixtures/fast_stars_erfa.csv: the eight awkward stars again, this time with their parallaxes and
radial velocities, which nebo does not carry. A nearby star that is approaching is speeding up across the
sky; nebo moves it in a straight line at the speed of 1991. This fixture measures what that costs.
"""

import math
import pathlib
import random
import struct
import warnings

import erfa

ROOT = pathlib.Path(__file__).resolve().parent.parent
MAS = erfa.DAS2R / 1000

SITES = {  # name: (east longitude, geodetic latitude in degrees, height in metres)
    "greenwich": (0.0, 51.4769, 46.0),
    "kittpeak": (-111.5967, 31.9583, 2096.0),
    "paranal": (-70.4042, -24.6272, 2635.0),
}
INSTANTS = [  # UTC
    (1950, 2, 11, 3, 17),
    (1975, 7, 4, 21, 40),
    (2000, 1, 1, 12, 0),
    (2026, 12, 1, 5, 0),
    (2050, 4, 15, 16, 20),
    (2075, 8, 20, 9, 45),
    (2100, 1, 1, 0, 0),
]
# fast movers and awkward places: Barnard's star, 61 Cyg A, Groombridge 1830, Kapteyn's star, Proxima,
# Lalande 21185, Polaris, sigma Octantis
SPECIAL_HIP = [87937, 104214, 57939, 24186, 70890, 54035, 11767, 104382]
# their parallaxes (mas) and radial velocities (km/s): SIMBAD, queried 2026-12-01
SPACE_MOTION = {
    87937: (546.9759, -110.11),
    104214: (285.9949, -65.82),
    57939: (109.0296, -98.008),
    24186: (254.1986, 245.234),
    70890: (768.0665, -20.578),
    54035: (392.7529, -84.64),
    11767: (7.54, -16.42),
    104382: (11.1005, 11.9),
}

raw = (ROOT / "assets" / "stars.bin").read_bytes()
stars = [struct.unpack_from("<iihh", raw, i) + (int.from_bytes(raw[i + 15 : i + 18], "little"),) for i in range(0, len(raw), 18)]
random.seed(2026)
chosen = list(range(60)) + random.sample(range(60, len(stars)), 52) + [i for i, s in enumerate(stars) if s[4] in SPECIAL_HIP]
assert len(chosen) == 120

rows = ["star,hip,jd_utc,site,az_deg,alt_deg"]
fast = ["star,hip,jd_utc,site,az_deg,alt_deg"]
with warnings.catch_warnings():
    warnings.simplefilter("ignore", erfa.ErfaWarning)  # "dubious year": ERFA knows no leap seconds for 1950 or 2100
    for y, mo, d, h, mi in INSTANTS:
        utc1, utc2 = erfa.dtf2d("UTC", y, mo, d, h, mi, 0.0)
        for site, (lon, lat, height) in SITES.items():
            for i in chosen:
                ra, dec, pmra, pmde, hip = stars[i]
                rc, dc = ra * MAS, dec * MAS
                az, zd, *_ = erfa.atco13(
                    rc, dc, pmra * MAS / math.cos(dc), pmde * MAS, 0.0, 0.0,  # ERFA wants dRA/dt, not its cos(dec) form
                    utc1, utc2, 0.0, erfa.DD2R * lon, erfa.DD2R * lat, height, 0.0, 0.0, 0.0, 0.0, 0.0, 0.55,
                )  # fmt: skip
                rows.append(f"{i},{hip},{utc1 + utc2:.9f},{site},{az / erfa.DD2R:.8f},{90 - zd / erfa.DD2R:.8f}")
                if hip in SPACE_MOTION:
                    plx, rv = SPACE_MOTION[hip]
                    az, zd, *_ = erfa.atco13(
                        rc, dc, pmra * MAS / math.cos(dc), pmde * MAS, plx / 1000, rv,
                        utc1, utc2, 0.0, erfa.DD2R * lon, erfa.DD2R * lat, height, 0.0, 0.0, 0.0, 0.0, 0.0, 0.55,
                    )  # fmt: skip
                    fast.append(f"{i},{hip},{utc1 + utc2:.9f},{site},{az / erfa.DD2R:.8f},{90 - zd / erfa.DD2R:.8f}")

for name, lines in (("stars_erfa.csv", rows), ("fast_stars_erfa.csv", fast)):
    out = ROOT / "tests" / "fixtures" / name
    out.write_text("\n".join(lines) + "\n")
    print(f"{out.relative_to(ROOT)}: {len(lines) - 1} rows, ERFA {erfa.version.erfa_version}")
