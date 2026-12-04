#!/usr/bin/env python3
"""Fetches the JPL Horizons observer tables that tests/oracle.rs checks nebo against.

    python3 tools/fetch_horizons.py        # fetches what is missing into tests/fixtures/horizons/

Standard library and curl; one request at a time with a pause, as Horizons asks; a file that exists is never
fetched again (delete it to refresh). The tables are committed, so `cargo test` needs no network.

Positions: nine bodies from three sites at twenty instants between 1950 and 2100, airless apparent
azimuth and elevation (plus what else nebo shows: astrometric RA/Dec, sidereal time, magnitude, illuminated
fraction, angular diameter, distance, elongation, and the TT-UT that Horizons used).
Rise/transit/set: Sun, Moon and Jupiter from the same places moved down to sea level (Horizons adds the dip
of the horizon for a raised observer; nebo's horizon is the sea-level one), two weeks, to the minute.
Refraction: the Sun from Greenwich through one day, refracted, to check the refraction model on its own.
"""

import pathlib
import re
import subprocess
import sys
import time
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "tests" / "fixtures" / "horizons"
API = "https://ssd.jpl.nasa.gov/api/horizons.api"
# who is asking, as JPL's fair-use policy wants of a program: name, version and where to find its author,
# the same string nebo itself sends (USER_AGENT in src/store.rs), from the same two lines of Cargo.toml
USER_AGENT = "nebo/{} (+{})".format(*re.search(r'^version = "(.+?)"[\s\S]*?^repository = "(.+?)"', (ROOT / "Cargo.toml").read_text(), re.M).groups())

BODIES = {
    "sun": "10",
    "moon": "301",
    "mercury": "199",
    "venus": "299",
    "mars": "499",
    "jupiter": "599",
    "saturn": "699",
    "uranus": "799",
    "neptune": "899",
}
# name: (east longitude in degrees, geodetic latitude in degrees, height in km)
SITES = {
    "greenwich": (0.0, 51.4769, 0.046),
    "kittpeak": (-111.5967, 31.9583, 2.096),
    "paranal": (-70.4042, -24.6272, 2.635),
}
YEARS = [1950, 1957, 1965, 1972, 1980, 1988, 1995, 2000, 2005, 2010, 2015, 2020, 2024, 2026, 2028, 2035, 2050, 2065, 2080, 2100]


def jd_jan1(year):
    a = (year - 1) // 100
    return int(365.25 * (year - 1 + 4716)) + int(30.6001 * 14) + 1 + 2 - a + a // 4 - 1524.5


# one instant per year, at a day of year and a time of day that wander, so that every body is caught high,
# low and below the horizon, and the Moon at all phases
EPOCHS = [round(jd_jan1(y) + (i * 97.31) % 365 + (i * 0.377) % 1, 4) for i, y in enumerate(YEARS)]


def get(name, out=OUT, **params):
    path = out / f"{name}.txt"
    if path.exists():
        return
    query = {
        "format": "text",
        "OBJ_DATA": "NO",
        "MAKE_EPHEM": "YES",
        "EPHEM_TYPE": "OBSERVER",
        "CENTER": "coord@399",
        "COORD_TYPE": "GEODETIC",
        "ANG_FORMAT": "DEG",
        "CSV_FORMAT": "YES",
        "EXTRA_PREC": "YES",
        "CAL_FORMAT": "JD",
        "TIME_TYPE": "UT",
        **params,
    }
    url = API + "?" + urllib.parse.urlencode({k: f"'{v}'" if k != "format" else v for k, v in query.items()})
    print(f"fetching {name}")
    text = subprocess.run(["curl", "-fsS", "-A", USER_AGENT, "--max-time", "120", url], check=True, capture_output=True, text=True).stdout
    if "$$SOE" not in text:
        sys.exit(f"{name}: Horizons returned no table:\n{text[:2000]}")
    path.write_text(text)
    time.sleep(2)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for site, (lon, lat, km) in SITES.items():
        coord = f"{lon},{lat},{km}"
        for body, code in BODIES.items():
            get(
                f"{body}_{site}",
                COMMAND=code,
                SITE_COORD=coord,
                TLIST=" ".join(f"{jd:.4f}" for jd in EPOCHS),
                TLIST_TYPE="JD",
                QUANTITIES="1,2,4,7,9,10,13,20,23,30",
                APPARENT="AIRLESS",
            )
        for body in ("sun", "moon", "jupiter"):
            for label, start, stop in (("1990", "1990-06-10", "1990-06-17"), ("2026", "2026-12-01", "2026-12-08")):
                get(
                    f"rts_{body}_{site}_{label}",
                    COMMAND=BODIES[body],
                    SITE_COORD=f"{lon},{lat},0",
                    START_TIME=start,
                    STOP_TIME=stop,
                    STEP_SIZE="1 m",
                    QUANTITIES="4",
                    R_T_S_ONLY="TVH",
                    APPARENT="REFRACTED",
                )
    lon, lat, km = SITES["greenwich"]
    for mode in ("AIRLESS", "REFRACTED"):
        get(
            f"refraction_sun_greenwich_{mode.lower()}",
            COMMAND="10",
            SITE_COORD=f"{lon},{lat},{km}",
            START_TIME="2026-06-21 03:00",
            STOP_TIME="2026-06-21 21:00",
            STEP_SIZE="10 m",
            QUANTITIES="4",
            APPARENT=mode,
        )
