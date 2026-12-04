#!/usr/bin/env python3
# /// script
# requires-python = ">=3.10"
# dependencies = ["skyfield>=1.49", "numpy"]
# ///
"""The referee for the satellites: Skyfield (Brandon Rhodes; SGP4 by David Vallado through python-sgp4) on
the same element sets as nebo.

    uv run tools/sat_oracle.py              # recompute the tables from tests/fixtures/traffic/gp.csv
    uv run tools/sat_oracle.py --refresh    # first freeze a new gp.csv from CelesTrak (five small groups)

Writes, in tests/fixtures/traffic/:
  gp.csv          the frozen element sets: the stations, CelesTrak's "visual" list of the brightest, twenty
                  Starlinks of the last month's launches (six-digit catalogue numbers), and two each of GPS
                  and geostationary satellites for the deep-space branch of SGP4
  sats_sky.csv    where Skyfield puts each of them from three sites: azimuth, elevation, range, sunlit or not
  sats_passes.csv the passes above 10 degrees of the ISS, Tiangong and Hubble over three days

Skyfield is told that UT1 = UTC for the main columns (nebo carries no Earth-orientation data, so that is the
footing on which the two can agree to the arcsecond); the last two columns of sats_sky.csv are its azimuth
and elevation with the UT1 it would normally use, which is what the missing table costs.

The Sun for the shadow test comes from a JPL ephemeris: --bsp PATH to one you have, else Skyfield downloads
de421.bsp (17 MB) into data/raw/. The element sets are fetched with curl, once, two seconds apart; CelesTrak
refuses a second request for the same group within two hours.
"""

import argparse
import csv
import io
import pathlib
import re
import subprocess
import sys
import time

import numpy as np
from sgp4 import omm
from sgp4.api import Satrec
from skyfield.api import EarthSatellite, Loader, wgs84

ROOT = pathlib.Path(__file__).resolve().parent.parent
RAW = ROOT / "data" / "raw" / "traffic"
OUT = ROOT / "tests" / "fixtures" / "traffic"
CELESTRAK = "https://celestrak.org/NORAD/elements/gp.php?GROUP={}&FORMAT=csv"
# who is asking: the same string nebo itself sends (USER_AGENT in src/store.rs)
USER_AGENT = "nebo/{} (+{})".format(*re.search(r'^version = "(.+?)"[\s\S]*?^repository = "(.+?)"', (ROOT / "Cargo.toml").read_text(), re.M).groups())

SITES = {  # name: (east longitude, geodetic latitude in degrees, height in metres)
    "greenwich": (0.0, 51.4769, 46.0),
    "kittpeak": (-111.5967, 31.9583, 2096.0),
    "paranal": (-70.4042, -24.6272, 2635.0),
}
T0 = (2026, 12, 1)  # the tables count seconds of UTC from 0h of this day
NAMED = [25544, 48274, 20580]  # ISS, Tiangong, Hubble


def group(name):
    """A CelesTrak group as CSV text, fetched once into data/raw/traffic/."""
    path = RAW / f"{name}.csv"
    if not path.exists():
        RAW.mkdir(parents=True, exist_ok=True)
        print(f"fetching {name}")
        cmd = ["curl", "-fsS", "--compressed", "-A", USER_AGENT, "--max-time", "60", CELESTRAK.format(name)]
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode != 0 or not r.stdout.startswith("OBJECT_NAME"):
            sys.exit(f"CelesTrak did not give {name}: {r.stderr.strip() or r.stdout[:200]}")
        path.write_text(r.stdout)
        time.sleep(2)
    return path.read_text()


def refresh():
    rows, seen = [], set()

    def take(name, keep=lambda r: True, limit=None):
        n = 0
        for r in csv.DictReader(io.StringIO(group(name))):
            if r["NORAD_CAT_ID"] not in seen and keep(r) and (limit is None or n < limit):
                seen.add(r["NORAD_CAT_ID"])
                rows.append(r)
                n += 1

    take("stations")
    take("visual")
    take("last-30-days", lambda r: r["OBJECT_NAME"].startswith("STARLINK"), 20)
    take("gps-ops", limit=2)
    take("goes", lambda r: 0.99 < float(r["MEAN_MOTION"]) < 1.01, 2)
    OUT.mkdir(parents=True, exist_ok=True)
    with open(OUT / "gp.csv", "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator="\n")
        w.writeheader()
        w.writerows(rows)
    print(f"gp.csv: {len(rows)} element sets")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--refresh", action="store_true")
    ap.add_argument("--bsp")
    args = ap.parse_args()
    if args.refresh or not (OUT / "gp.csv").exists():
        refresh()

    load = Loader(str(ROOT / "data" / "raw"))
    ts = load.timescale(builtin=True)
    flat = load.timescale(builtin=True)
    flat.delta_t_function = lambda tt: np.zeros_like(np.asarray(tt, dtype=float)) + 69.184  # TT - UT1 = TT - UTC
    eph = load(args.bsp) if args.bsp else load("de421.bsp")

    sats = []
    for fields in omm.parse_csv(io.StringIO((OUT / "gp.csv").read_text())):
        rec = Satrec()
        omm.initialize(rec, fields)
        sats.append((int(fields["NORAD_CAT_ID"]), EarthSatellite.from_satrec(rec, flat), EarthSatellite.from_satrec(rec, ts)))
    places = {name: wgs84.latlon(lat, lon, elevation_m=h) for name, (lon, lat, h) in SITES.items()}

    # one day at 30 s: for every satellite and site, three instants well above the horizon if there are any
    # (the short ranges, where an error shows most) and two taken blindly
    seconds = np.arange(0, 86_400, 30)
    day = flat.utc(*T0, 0, 0, seconds)
    assert abs(float(day.dut1[0])) < 1e-9, "the UT1 = UTC timescale did not take"
    n = 0
    with open(OUT / "sats_sky.csv", "w") as f:
        f.write("id,seconds,site,az_deg,el_deg,range_km,sunlit,az_ut1_deg,el_ut1_deg\n")
        for k, (sat_id, sat, sat_ut1) in enumerate(sats):
            for name, place in places.items():
                el = (sat - place).at(day).altaz()[0].degrees
                high = np.flatnonzero(el > 20)
                pick = set(high[np.linspace(0, len(high) - 1, 3).astype(int)]) if len(high) else set()
                pick |= {(977 * (k + 1)) % len(seconds), (2113 * (k + 3)) % len(seconds)}
                for i in sorted(pick):
                    s = int(seconds[i])
                    t, t1 = flat.utc(*T0, 0, 0, s), ts.utc(*T0, 0, 0, s)
                    alt, az, dist = (sat - place).at(t).altaz()
                    alt1, az1, _ = (sat_ut1 - place).at(t1).altaz()
                    lit = int(bool(sat.at(t).is_sunlit(eph)))
                    f.write(f"{sat_id},{s},{name},{az.degrees:.6f},{alt.degrees:.6f},{dist.km:.4f},{lit},{az1.degrees:.6f},{alt1.degrees:.6f}\n")
                    n += 1
    print(f"sats_sky.csv: {n} rows; Skyfield's UT1-UTC on that day: {float(ts.utc(*T0).dut1):+.4f} s")

    n = 0
    t0, t1 = flat.utc(*T0), flat.utc(T0[0], T0[1], T0[2] + 3)
    with open(OUT / "sats_passes.csv", "w") as f:
        f.write("id,site,event,seconds,el_deg\n")
        for sat_id, sat, _ in sats:
            if sat_id not in NAMED:
                continue
            for name, place in places.items():
                times, events = sat.find_events(place, t0, t1, altitude_degrees=10.0)
                for t, e in zip(times, events):
                    el = (sat - place).at(t).altaz()[0].degrees
                    s = (t.whole - t0.whole) * 86_400 + (t.tai_fraction - t0.tai_fraction) * 86_400
                    f.write(f"{sat_id},{name},{'rise culminate set'.split()[e]},{s:.2f},{el:.4f}\n")
                    n += 1
    print(f"sats_passes.csv: {n} events")


if __name__ == "__main__":
    main()
