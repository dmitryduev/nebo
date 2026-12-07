#!/bin/sh
# Regenerates the README pictures: 200x60 frames as SVG, from three observatories, none of them mine.
#
#     tools/render.sh       # from anywhere; builds the release binary first
#
# Everything is given on the command line and --offline, so the pictures do not depend on where they are made;
# the traffic layer is off except in its own picture, which gets it from the test fixtures, so they do not
# depend on which satellites this machine has fetched either.
set -e
cd "$(dirname "$0")/.."
cargo build --release --quiet
TRAFFIC="--hide satellites,rocks"
shot() {
    name=$1
    shift
    # through cargo, so that it finds the binary wherever CARGO_TARGET_DIR puts it; a later --size wins
    # shellcheck disable=SC2086
    cargo run --release --quiet -- --offline --utc --once --svg --size 200x60 $TRAFFIC "$@" >"docs/$name.svg"
}
kitt_peak() {
    name=$1
    shift
    shot "$name" --lat 31.9583 --lon -111.5967 --elev 2096 --name "Kitt Peak" "$@"
}
# 02:30 on a December night: Orion past the meridian, Jupiter and Mars in Leo over a half Moon
kitt_peak sky --time 2026-12-02T09:30 --at jupiter --look 150,44 --fov 150
# the sword of Orion, 28 degrees across, Messier objects on
kitt_peak orion --time 2026-12-02T06:00 --at m42 --fov 28 --show messier
# straight up, in a tall window so that the horizon fits all the way round: the whole sky
kitt_peak whole-sky --time 2026-12-02T06:00 --look 180,89.9 --fov 195 --size 160x80
# six degrees across: the Pleiades down to magnitude 10
kitt_peak pleiades --time 2026-12-02T06:00 --at pleiades --fov 6 --hide names
# the other half: the Southern Cross and the Pointers from Paranal
shot south --lat -24.6272 --lon -70.4042 --elev 2635 --name Paranal --time 2026-05-10T03:00 --at "alpha cen" --look 180,40 --fov 100
# dusk at Greenwich on 9 June 2026: Venus passes Jupiter, Mercury below, the ecliptic through all three
shot conjunction --lat 51.4769 --lon 0 --elev 46 --name Greenwich --time 2026-06-09T20:50 --at venus --look 285,22 --fov 90 --show ecliptic
# the traffic: the frozen element sets and tracks of the test fixtures, laid out as nebo's cache. Europa Clipper
# two minutes before its closest approach, from La Palma, where it crosses a dark sky
XDG_CACHE_HOME=$(mktemp -d)
export XDG_CACHE_HOME
mkdir -p "$XDG_CACHE_HOME/nebo/traffic"
cp tests/fixtures/traffic/cad-*.json tests/fixtures/traffic/track-*.txt "$XDG_CACHE_HOME/nebo/traffic/"
cp tests/fixtures/traffic/gp.csv "$XDG_CACHE_HOME/nebo/traffic/gp-stations.csv"
cp tests/fixtures/traffic/gp.csv "$XDG_CACHE_HOME/nebo/traffic/gp-visual.csv"
TRAFFIC=""
shot traffic --lat 28.7606 --lon -17.8816 --elev 2396 --name "La Palma" --time 2026-12-03T20:12 --at "europa clipper" --look 200,38 --fov 150
rm -r "$XDG_CACHE_HOME"
# docs/satellites.svg is not made here: it needs the active set of the day it shows (2.5 MB, not in the
# repository). It was made on 2026-12-06, from the set fetched that evening, with
#   nebo --offline --sats active --hide rocks --once --svg --size 200x60 --utc --lat 31.9583 \
#        --lon -111.5967 --elev 2096 --name "Kitt Peak" --time 2026-12-07T01:10
ls -l docs/*.svg | awk '{print $5, $9}'
