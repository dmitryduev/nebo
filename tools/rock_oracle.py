#!/usr/bin/env python3
"""The referee for the rocks: JPL Horizons observer tables for three passers-by from three sites, and the
frozen copies of what nebo itself fetched for them.

    cargo build --release && python3 tools/rock_oracle.py

Standard library and curl. Writes into tests/fixtures/traffic/:
  cad-*.json, track-*.txt   the week's close-approach list and the geocentric tracks, exactly as nebo keeps
                            them in its cache: the tool runs `nebo info` on an empty cache folder and copies
                            what appears (so the fixture is what the program asks JPL for, not a guess at it).
                            The committed lists are from 30 November 2026, before nebo asked for full names:
                            the same rows without the `fullname` column
  obs_<object>_<site>.txt   where Horizons itself puts each object in the sky of the site: airless apparent
                            azimuth and elevation, astrometric RA/Dec, range, sidereal time, at fifteen
                            instants from two days before the closest approach to two days after

The three: Europa Clipper's Earth flyby of 3 December 2026 (9,607 km from the Earth's centre), 2026 WJ4
(0.29 lunar distances on 30 November) and 2026 WK1 (5.3 lunar distances on 3 December). A file that exists is
never fetched again; one request at a time, two seconds apart.
"""

import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from fetch_horizons import get  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "tests" / "fixtures" / "traffic"
EXE = pathlib.Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target") / "release" / "nebo"

# name: (what to ask nebo for, Horizons' name for it, the closest approach as JD UTC)
ROCKS = {
    "clipper": ("europa clipper", "-159", 2461378.34319),
    "2026wj4": ("2026 WJ4", "DES=2026 WJ4;", 2461374.59861),
    "2026wk1": ("2026 WK1", "DES=2026 WK1;", 2461378.02986),
}
# name: (east longitude in degrees, geodetic latitude in degrees, height in km); La Palma is where Clipper
# crosses a dark sky
SITES = {
    "greenwich": (0.0, 51.4769, 0.046),
    "kittpeak": (-111.5967, 31.9583, 2.096),
    "lapalma": (-17.8816, 28.7606, 2.396),
}
MINUTES = [-2880, -1440, -360, -60, -20, -5, -1, 0, 1, 5, 20, 60, 360, 1440, 2880]


def iso(jd):
    """YYYY-MM-DDTHH:MM of a Julian date in December 2026 or the end of November: enough for these three."""
    days = jd - 2461375.5  # 0h of 1 December 2026
    day, minutes = divmod(round(days * 1440), 1440)
    date = f"2026-12-{day + 1:02d}" if day >= 0 else f"2026-11-{31 + day:02d}"
    return f"{date}T{minutes // 60:02d}:{minutes % 60:02d}"


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    if not list(OUT.glob("track-*.txt")):
        if not EXE.exists():
            sys.exit("build first: cargo build --release")
        with tempfile.TemporaryDirectory() as cache:
            env = {**os.environ, "XDG_CACHE_HOME": cache, "XDG_CONFIG_HOME": cache}
            for ask, _, ca in ROCKS.values():
                cmd = [str(EXE), "info", ask, "--time", iso(ca), "--lat", "51.4769", "--lon", "0", "--hide", "satellites"]
                subprocess.run(cmd, check=True, env=env, stdout=subprocess.DEVNULL)
            for f in sorted(pathlib.Path(cache, "nebo", "traffic").iterdir()):
                if f.suffix in (".json", ".txt"):
                    shutil.copy(f, OUT / f.name)
                    print("kept", f.name)
    for name, (_, command, ca) in ROCKS.items():
        for site, (lon, lat, km) in SITES.items():
            get(
                f"obs_{name}_{site}",
                out=OUT,
                COMMAND=command,
                SITE_COORD=f"{lon},{lat},{km}",
                TLIST=" ".join(f"{ca + m / 1440:.6f}" for m in MINUTES),
                TLIST_TYPE="JD",
                QUANTITIES="1,2,4,7,20,30",
                APPARENT="AIRLESS",
            )
