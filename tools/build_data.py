#!/usr/bin/env python3
"""Builds the compact assets that nebo embeds (assets/) from the published catalogues.

    python3 tools/build_data.py            # fetch what is missing into data/raw/ (gitignored), rebuild assets/
    python3 tools/build_data.py vsop       # one stage only: vsop, stars, messier, places

Standard library and curl. Every source is fetched once, serially, and checked against the SHA-256 recorded
here; docs/data.md says where each file comes from, under which terms, and whom to cite.
The GeoNames city list is the exception to the checksum rule: its publisher regenerates it daily, so the
committed assets/cities.tsv is the record of the day it was built.
"""

import gzip
import hashlib
import math
import pathlib
import re
import struct
import subprocess
import sys
import time
import urllib.parse
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
RAW = ROOT / "data" / "raw"
OUT = ROOT / "assets"

# CDS first, its Harvard mirror second: the same bytes, and Strasbourg has the occasional night off.
CDS = ["https://cdsarc.cds.unistra.fr/ftp/cats/", "https://vizier.cfa.harvard.edu/ftp/cats/"]

GITHUB = "https://raw.githubusercontent.com/"

SOURCES = {
    # name in data/raw: (urls, sha256; None for a file its publisher regenerates daily)
    **{
        f"VSOP87A.{b}": ([m + f"VI/81/VSOP87A.{b}" for m in CDS], h)
        for b, h in {
            "mer": "01f6f82af31f347fc50affaa920d653e441fc74f2b4738166528adc4c78fa870",
            "ven": "ecaeceff071db6692820d962ffabfdb7de438db44145bfe0cbcda70f8dbed2a8",
            "ear": "69d0b4c7525f094a03099e64558321eb64f2402a478472ee537239bcc59b7cb6",
            "mar": "2c1e9b5cd68276138c2f99506d348e626abe0a5c600b4e50bb588d568b0d13fe",
            "jup": "212bcea552e759fa0a9d732680c05120de2c15d36049b2f6d115ceb25b03d405",
            "sat": "2e72d18684246e2ecd143e35736b45b101cdd06bbcaf2f2502e348c233abff29",
            "ura": "6fb9626c770eb9972a86050e151cc866e703f503261c79ba0691160e727bf0b9",
            "nep": "4ad09bd799336d8f76dcf6f98be57c45d7289db134556c204f098d6bbf888f3a",
        }.items()
    },
    "bsc5.dat.gz": ([m + "V/50/catalog.gz" for m in CDS], "3dc44b1e90be8fbe5bcc7656032560f51275f985c7e3f783c9028e1838ec7bed"),
    "hip2.dat.gz": ([m + "I/311/hip2.dat.gz" for m in CDS], "8e624f843d4254a9b7c2e8dda8e3158dbe825bf98f6bf3dbbae7f0d0b73d6858"),
    "ConstellationLines.dat": (
        [GITHUB + "MarcvdSluys/ConstellationLines/158ea7c588dd78a295dc977326e72ad29004d8eb/ConstellationLines.dat"],
        "8115433215be8cff8f5edec763d808ce21bad9704bcd5202be19b205d09cb4f1",
    ),
    "IAU-CSN.txt": (
        ["https://www.pas.rochester.edu/~emamajek/WGSN/IAU-CSN.txt"],
        "84fac0c90f1b19abc491c2793469e0caa7b003ad1bc93a790ca41147010d0eb0",
    ),
    "messier.json": (
        [GITHUB + "ofrohn/d3-celestial/7e720a3de062059d4c5400a379146a601d9010e0/data/messier.json"],
        "b576a9ef2ff1e3e81af49779c76ceecdf1e2f88b7bd7d21736fa9d590c9cb2b4",
    ),
    "zone.tab": (["https://data.iana.org/time-zones/tzdb/zone.tab"], "e2e8e31c4e10f44576c79345e76060591dbb3eef6ce14e006afc8a373caa9593"),
    "cities15000.zip": (["https://download.geonames.org/export/dump/cities15000.zip"], None),
    "admin1CodesASCII.txt": (["https://download.geonames.org/export/dump/admin1CodesASCII.txt"], None),
}


def fetch(name):
    """Path of a source file in data/raw/, downloading it on first use and checking its SHA-256 always."""
    urls, want = SOURCES[name]
    path = RAW / name
    if not path.exists():
        RAW.mkdir(parents=True, exist_ok=True)
        for url in urls:
            print(f"fetching {url}")
            if subprocess.run(["curl", "-fsSL", "--max-time", "600", "-o", str(path), url]).returncode == 0:
                time.sleep(1)  # one file at a time, with a breath in between
                break
            path.unlink(missing_ok=True)
        else:
            sys.exit(f"could not fetch {name}")
    got = hashlib.sha256(path.read_bytes()).hexdigest()
    if want is not None and got != want:
        sys.exit(f"{name}: SHA-256 is {got}, expected {want or '(none recorded yet)'}")
    return path


# ------------------------------------------------------------------------------------------- VSOP87

# Bretagnon & Francou (1988), version A: heliocentric rectangular coordinates, ecliptic and equinox J2000.
# A term A*cos(B + C*t)*t^k is kept when A*0.2^k (its size 200 years from J2000) reaches the body's threshold
# in au. `vsop_check` measures what the cut costs, as seen from the Earth.
VSOP_BODIES = {
    "mer": 5e-8,
    "ven": 5e-8,
    "ear": 3e-8,
    "mar": 5e-8,
    "jup": 5e-7,
    "sat": 5e-7,
    "ura": 2e-6,
    "nep": 3e-6,
}


def vsop_load(body):
    series = []  # (coordinate 0..2, power of t, [(A, B, C)])
    for line in fetch(f"VSOP87A.{body}").read_text().splitlines():
        if "VSOP87 VERSION" in line:
            m = re.search(r"VARIABLE (\d) \(XYZ\)\s+\*T\*\*(\d)\s+(\d+) TERMS", line)
            series.append((int(m.group(1)) - 1, int(m.group(2)), []))
        else:
            series[-1][2].append((float(line[79:97]), float(line[97:111]), float(line[111:131])))
    return series


def vsop_cut(series, threshold):
    return [(c, k, [t for t in terms if t[0] * 0.2**k >= threshold]) for c, k, terms in series]


def vsop_eval(series, t):
    p = [0.0, 0.0, 0.0]
    for coord, k, terms in series:
        p[coord] += sum(a * math.cos(b + c * t) for a, b, c in terms) * t**k
    return p


def vsop_check(full, cut):
    """Worst angular error of the truncated series over 1800-2200, seen from the Earth (the Sun for the Earth)."""
    worst = dict.fromkeys(full, 0.0)
    for i in range(161):
        t = -0.2 + 0.4 * i / 160
        f = {b: vsop_eval(s, t) for b, s in full.items()}
        c = {b: vsop_eval(s, t) for b, s in cut.items()}
        for b in full:
            ref = [0.0] * 3 if b == "ear" else f["ear"]
            d = math.dist([c[b][j] - (0.0 if b == "ear" else c["ear"][j]) for j in range(3)], [f[b][j] - ref[j] for j in range(3)])
            worst[b] = max(worst[b], d / math.dist(f[b], ref) * 206264.8)
    return worst


def build_vsop():
    full = {b: vsop_load(b) for b in VSOP_BODIES}
    cut = {b: vsop_cut(full[b], thr) for b, thr in VSOP_BODIES.items()}
    out = bytearray()
    n_series = 0
    for i, b in enumerate(VSOP_BODIES):
        for coord, k, terms in cut[b]:
            if terms:
                n_series += 1
                out += struct.pack("<BBBxI", i, coord, k, len(terms))
                for term in terms:
                    out += struct.pack("<3d", *term)
    (OUT / "vsop87a.bin").write_bytes(struct.pack("<I", n_series) + out)
    worst = vsop_check(full, cut)
    for b in VSOP_BODIES:
        kept, total = (sum(len(t) for _, _, t in s[b]) for s in (cut, full))
        print(f'  {b}: {kept:5d} of {total:5d} terms, truncation error at most {worst[b]:.2f}" over 1800-2200')
    print(f"vsop87a.bin: {len(out) + 4} bytes")


# -------------------------------------------------------------------------------------------- stars

MAS = math.pi / 648_000_000
GREEK = dict(
    zip(
        "Alp Bet Gam Del Eps Zet Eta The Iot Kap Lam Mu Nu Xi Omi Pi Rho Sig Tau Ups Phi Chi Psi Ome".split(),
        "αβγδεζηθικλμνξοπρστυφχψω",
    )
)
SUPERSCRIPT = str.maketrans("123456789", "¹²³⁴⁵⁶⁷⁸⁹")


def sep_arcsec(a, b):
    """Angular separation of two (ra, dec) pairs in radians, in arcseconds."""
    d = math.sin((b[1] - a[1]) / 2) ** 2 + math.cos(a[1]) * math.cos(b[1]) * math.sin((b[0] - a[0]) / 2) ** 2
    return 2 * math.asin(min(1.0, math.sqrt(d))) / MAS / 1000


def load_bsc():
    """Hoffleit & Warren (1991), CDS V/50: the 9,096 entries with a position (14 are novae and the like)."""
    stars = []
    for line in gzip.open(fetch("bsc5.dat.gz"), "rt", encoding="latin-1"):
        if not line[75:77].strip():
            continue
        ra = (int(line[75:77]) + int(line[77:79]) / 60 + float(line[79:83]) / 3600) * 15
        dec = (int(line[84:86]) + int(line[86:88]) / 60 + int(line[88:90]) / 3600) * (-1 if line[83] == "-" else 1)
        flamsteed, bayer, index, con = line[4:7].strip(), line[7:10].strip(), line[10].strip(), line[11:14].strip()
        stars.append(
            dict(
                hr=int(line[0:4]),
                hd=int(line[25:31]) if line[25:31].strip() else 0,
                pos=(math.radians(ra), math.radians(dec)),
                v=float(line[102:107]),
                bv=float(line[109:114]) if line[109:114].strip() else None,
                pm=(float(line[148:154] or 0) * 1000, float(line[154:160] or 0) * 1000),  # mas/yr, RA includes cos(dec)
                bayer=f"{GREEK.get(bayer, bayer)}{index.translate(SUPERSCRIPT)} {con}" if bayer else "",
                flamsteed=f"{flamsteed} {con}" if flamsteed else "",
            )
        )
    return stars


def load_hip2():
    """van Leeuwen (2007), CDS I/311: positions at epoch 1991.25, moved here to 2000.0 with their proper motions."""
    stars = []
    for line in gzip.open(fetch("hip2.dat.gz"), "rt"):
        ra, dec, pmra, pmde = float(line[15:28]), float(line[29:42]), float(line[51:59]), float(line[60:68])
        hp, bv = float(line[129:136]), float(line[152:158])
        dec2000 = dec + pmde * MAS * 8.75
        ra2000 = (ra + pmra * MAS * 8.75 / math.cos(dec)) % (2 * math.pi)
        # a colour index of exactly 0.000 with no error is the catalogue's "unknown"
        stars.append(dict(hip=int(line[0:6]), pos=(ra2000, dec2000), pm=(pmra, pmde), hp=hp, bv=bv if float(line[159:164]) > 0 else None))
    return stars


def fit_cubic(xs, ys):
    """Least-squares cubic through (x, y): the coefficients, lowest power first."""
    n = 4
    a = [[sum(x ** (i + j) for x in xs) for j in range(n)] + [sum(y * x**i for x, y in zip(xs, ys))] for i in range(n)]
    for i in range(n):
        piv = max(range(i, n), key=lambda r: abs(a[r][i]))
        a[i], a[piv] = a[piv], a[i]
        for r in range(n):
            if r != i:
                f = a[r][i] / a[i][i]
                a[r] = [u - f * v for u, v in zip(a[r], a[i])]
    return [a[i][n] / a[i][i] for i in range(n)]


def build_stars():
    bsc, hip = load_bsc(), load_hip2()
    # match each bright star to the Hipparcos entry within 30 arcsec that is closest in brightness
    by_dec = sorted(range(len(hip)), key=lambda i: hip[i]["pos"][1])
    decs = [hip[i]["pos"][1] for i in by_dec]
    import bisect

    taken = {}
    for b in sorted(bsc, key=lambda b: b["v"]):
        lo = bisect.bisect_left(decs, b["pos"][1] - 30000 * MAS)
        hi = bisect.bisect_right(decs, b["pos"][1] + 30000 * MAS)
        near = [i for i in by_dec[lo:hi] if i not in taken and sep_arcsec(hip[i]["pos"], b["pos"]) < 30]
        if near:
            best = min(near, key=lambda i: abs(hip[i]["hp"] - b["v"]) + sep_arcsec(hip[i]["pos"], b["pos"]) / 30)
            if abs(hip[best]["hp"] - b["v"]) < 1.5:
                taken[best] = b
            else:
                # a long-period variable or a nova, listed in the BSC at its maximum (T CrB at 2.0): the same
                # star if within 5 arcsec, and then Hipparcos' mean brightness is the honest one to draw
                best = min(near, key=lambda i: sep_arcsec(hip[i]["pos"], b["pos"]))
                if sep_arcsec(hip[best]["pos"], b["pos"]) < 5:
                    taken[best] = dict(b, variable=True)
    # Hp to Johnson V for the stars that only Hipparcos has: a cubic in B-V, fitted on the matched ones
    pairs = [
        (h["bv"], h["hp"] - b["v"])
        for h, b in ((hip[i], b) for i, b in taken.items())
        if h["bv"] is not None and -0.3 < h["bv"] < 1.8 and not b.get("variable")
    ]
    cubic = fit_cubic(*zip(*pairs))
    hp_minus_v = lambda bv: sum(c * min(max(bv, -0.3), 1.8) ** k for k, c in enumerate(cubic))
    resid = sorted(abs(d - hp_minus_v(bv)) for bv, d in pairs)

    merged = []
    matched_hr = set()
    for i, h in enumerate(hip):
        b = taken.get(i)
        if b:
            matched_hr.add(b["hr"])
            bv = b["bv"] if b["bv"] is not None else h["bv"]
            v = h["hp"] - hp_minus_v(bv if bv is not None else 0.6) if b.get("variable") else b["v"]
            merged.append(dict(b, hip=h["hip"], pos=h["pos"], pm=h["pm"], bv=bv, v=v))
        else:
            v = h["hp"] - hp_minus_v(h["bv"] if h["bv"] is not None else 0.6)
            merged.append(dict(hr=0, hip=h["hip"], pos=h["pos"], pm=h["pm"], v=v, bv=h["bv"], bayer="", flamsteed=""))
    merged += [dict(b, hip=0) for b in bsc if b["hr"] not in matched_hr]
    merged.sort(key=lambda s: (s["v"], s["hip"], s["hr"]))

    out = bytearray()
    for s in merged:
        pm = [max(-32767, min(32767, round(x))) for x in s["pm"]]
        bv = -128 if s["bv"] is None else max(-127, min(127, round(s["bv"] * 50)))
        out += struct.pack("<iihhhb", round(s["pos"][0] / MAS), round(s["pos"][1] / MAS), pm[0], pm[1], round(s["v"] * 1000), bv)
        out += s["hip"].to_bytes(3, "little")
    (OUT / "stars.bin").write_bytes(out)

    # proper names: the IAU Working Group on Star Names list, joined on HR, then HIP, then HD
    index_of = {}
    for i, s in enumerate(merged):
        for key in (("hr", s["hr"]), ("hip", s["hip"]), ("hd", s.get("hd", 0))):
            if key[1]:
                index_of.setdefault(key, i)
    proper, unplaced = {}, []
    for line in fetch("IAU-CSN.txt").read_text(encoding="utf-8").splitlines():
        if not line.strip() or line[0] in "#$":
            continue
        name, desig, hip_id, hd = line[18:36].strip(), line[36:49].strip(), line[90:97].strip(), line[97:104].strip()
        keys = [("hr", int(desig[3:]))] if desig.startswith("HR ") else []
        keys += [("hip", int(hip_id))] if hip_id.isdigit() else []
        keys += [("hd", int(hd))] if hd.isdigit() else []
        i = next((index_of[k] for k in keys if k in index_of), None)
        if i is None:
            unplaced.append(name)
        else:
            proper.setdefault(i, name)
    rows = [
        f"{i}\t{s['hr'] or ''}\t{proper.get(i, '')}\t{s['bayer']}\t{s['flamsteed']}"
        for i, s in enumerate(merged)
        if s["hr"] or i in proper
    ]
    (OUT / "star_names.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")

    # constellation figures: Marc van der Sluys' polylines of HR numbers, as indices into stars.bin
    lines, missing = [], set()
    for line in fetch("ConstellationLines.dat").read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            f = line.split()
            hrs = [int(x) for x in f[2 : 2 + int(f[1])]]
            missing |= {hr for hr in hrs if ("hr", hr) not in index_of}
            lines.append(f[0] + "\t" + " ".join(str(index_of[("hr", hr)]) for hr in hrs if ("hr", hr) in index_of))
    (OUT / "constellation_lines.tsv").write_text("\n".join(lines) + "\n")

    n_bsc_only = sum(1 for s in merged if not s["hip"])
    print(f"stars.bin: {len(merged)} stars, {len(out)} bytes ({len(taken)} of {len(bsc)} bright stars matched to Hipparcos, {n_bsc_only} only in the BSC)")
    print(f'  Hp - V = cubic{[round(c, 4) for c in cubic]} in B-V; residual median {resid[len(resid) // 2]:.3f}, 95% {resid[int(len(resid) * 0.95)]:.3f} mag')
    print(f"star_names.tsv: {len(rows)} rows, {len(proper)} IAU names placed, {len(unplaced)} not in the catalogue: {', '.join(unplaced)}")
    print(f"constellation_lines.tsv: {len(lines)} polylines, HR numbers not found: {sorted(missing) or 'none'}")


# ------------------------------------------------------------------------------------------ Messier

MESSIER_CLASS = {
    "gc": "globular cluster",
    "oc": "open cluster",
    "s": "galaxy",
    "e": "galaxy",
    "i": "galaxy",
    "sfr": "nebula",
    "rn": "nebula",
    "pn": "planetary nebula",
    "snr": "supernova remnant",
    "pos": "asterism",
}


# Common names, by hand: the ones people actually say.
MESSIER_NAMES = {
    1: "Crab Nebula", 6: "Butterfly Cluster", 7: "Ptolemy Cluster", 8: "Lagoon Nebula", 11: "Wild Duck Cluster",
    13: "Hercules Cluster", 16: "Eagle Nebula", 17: "Omega Nebula", 20: "Trifid Nebula", 24: "Sagittarius Star Cloud",
    27: "Dumbbell Nebula", 31: "Andromeda Galaxy", 33: "Triangulum Galaxy", 40: "Winnecke 4", 42: "Orion Nebula",
    43: "De Mairan's Nebula", 44: "Beehive Cluster", 45: "Pleiades", 51: "Whirlpool Galaxy", 57: "Ring Nebula",
    63: "Sunflower Galaxy", 64: "Black Eye Galaxy", 74: "Phantom Galaxy", 76: "Little Dumbbell Nebula", 77: "Cetus A",
    81: "Bode's Galaxy", 82: "Cigar Galaxy", 83: "Southern Pinwheel Galaxy", 87: "Virgo A", 94: "Cat's Eye Galaxy",
    97: "Owl Nebula", 101: "Pinwheel Galaxy", 102: "Spindle Galaxy", 104: "Sombrero Galaxy",
}  # fmt: skip

SIMBAD_TAP = ["https://simbad.cds.unistra.fr/simbad/sim-tap/sync", "https://simbad.idia.ac.za/simbad/sim-tap/sync"]
SIMBAD_QUERY = (
    "SELECT i.id AS m_id, b.ra, b.dec FROM ident AS i JOIN basic AS b ON b.oid = i.oidref "
    "WHERE i.id LIKE 'M %' ORDER BY m_id"
)


def simbad_messier():
    """{Messier number: (ra, dec) in degrees, ICRS} from SIMBAD: a live query, cached in data/raw/."""
    import csv

    path = RAW / "simbad_messier.csv"
    if not path.exists():
        for url in SIMBAD_TAP:
            print(f"querying {url}")
            form = ["--data-urlencode", "REQUEST=doQuery", "--data-urlencode", "LANG=ADQL", "--data-urlencode", "FORMAT=csv"]
            r = subprocess.run(["curl", "-fsS", "--max-time", "120", *form, "--data-urlencode", "QUERY=" + SIMBAD_QUERY, url], capture_output=True, text=True)
            if r.returncode == 0 and r.stdout.startswith("m_id"):
                path.write_text(r.stdout)
                break
        else:
            sys.exit("could not query SIMBAD")
    out = {int(r["m_id"].split()[-1]): (float(r["ra"]), float(r["dec"])) for r in csv.DictReader(path.open())}
    assert sorted(out) == list(range(1, 111)), "SIMBAD did not return M 1 .. M 110"
    return out


def build_messier():
    """The 110 Messier objects: positions from SIMBAD; class, magnitude and size from d3-celestial
    (BSD-3-Clause, after SEDS); common names by hand."""
    import json

    where = simbad_messier()
    rows, moved = [], []
    for f in json.loads(fetch("messier.json").read_text())["features"]:
        p, (lon, lat) = f["properties"], f["geometry"]["coordinates"]
        n = int(p["name"][1:])
        ra, dec = where[n]
        moved.append((sep_arcsec((math.radians(lon % 360), math.radians(lat)), (math.radians(ra), math.radians(dec))) / 60, n))
        rows.append((n, ra, dec, MESSIER_CLASS[p["type"]], p["mag"], p["dim"].split("x")[0], MESSIER_NAMES.get(n, ""), p["desig"]))
    rows.sort()
    assert [r[0] for r in rows] == list(range(1, 111))
    (OUT / "messier.tsv").write_text("".join("M%d\t%.4f\t%.4f\t%s\t%s\t%s\t%s\t%s\n" % r for r in rows))
    moved.sort(reverse=True)
    print(f"messier.tsv: {len(rows)} objects")
    print("  SIMBAD against d3-celestial: median %.1f arcmin; furthest: %s" % (moved[55][0], ", ".join(f"M{n} {d:.0f}'" for d, n in moved[:5])))


# ------------------------------------------------------------------------------------------- places


def build_places():
    """Cities (GeoNames, CC BY 4.0: 50,000 people or more, and every capital), each with its region (the
    state, province or the like: GeoNames' first-order division, its code and its name), which is what tells
    one Pasadena from the other; and the reference city of each time zone (IANA tz database, public domain)."""
    regions = dict(line.split("\t")[:2] for line in fetch("admin1CodesASCII.txt").read_text(encoding="utf-8").splitlines())
    cities = []
    with zipfile.ZipFile(fetch("cities15000.zip")) as z:
        for line in z.read("cities15000.txt").decode("utf-8").splitlines():
            f = line.split("\t")
            if int(f[14]) >= 50_000 or f[7] == "PPLC":
                # the name with its accents
                cities.append((-int(f[14]), f[1], f[8], float(f[4]), float(f[5]), f[10], regions.get(f"{f[8]}.{f[10]}", "")))
    cities.sort(key=lambda c: c[:5])
    (OUT / "cities.tsv").write_text(
        "".join(f"{name}\t{cc}\t{code}\t{region}\t{lat:.2f}\t{lon:.2f}\n" for _, name, cc, lat, lon, code, region in cities)
    )
    zones = []
    for line in fetch("zone.tab").read_text().splitlines():
        if line and not line.startswith("#"):
            _, coord, zone = line.split("\t")[:3]
            m = re.fullmatch(r"([+-])(\d\d)(\d\d)(\d\d)?([+-])(\d\d\d)(\d\d)(\d\d)?", coord)
            lat = (int(m[2]) + int(m[3]) / 60 + int(m[4] or 0) / 3600) * (-1 if m[1] == "-" else 1)
            lon = (int(m[6]) + int(m[7]) / 60 + int(m[8] or 0) / 3600) * (-1 if m[5] == "-" else 1)
            zones.append(f"{zone}\t{lat:.2f}\t{lon:.2f}\n")
    (OUT / "zones.tsv").write_text("".join(sorted(zones)))
    print(f"cities.tsv: {len(cities)} cities; zones.tsv: {len(zones)} time zones")


STAGES = {"vsop": build_vsop, "stars": build_stars, "messier": build_messier, "places": build_places}

if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    for stage in sys.argv[1:] or STAGES:
        STAGES[stage]()
