# How fast

On an Apple M4 Max (macOS 26.7), release build, medians. The sky was measured with the machine fairly quiet
(load average around 7):

| | |
|---|---|
| from `main()` to the first frame drawn | 3.9 ms, 3.3 of them decoding the star catalogue |
| a whole `nebo --once` process, 200×60, cold, the place given | 10 ms |
| a frame at 200×60, opening view (5,808 stars considered) | 0.2 ms |
| a frame at 200×60 with every star (118,054) | 3.7 ms |
| Sun, Moon, seven planets and the frames, per instant | 0.04 ms |
| CPU while paused | nothing measurable: it sleeps until a key |
| CPU in real time (one frame a second) | 0.06% of one core |
| binary | 3.8 MB |

The satellites were measured while another job was rendering on every core (load average around 50), so
these are on the slow side; the frame times moved by a tenth between a quiet machine and that one, the CPU
shares by more:

| | |
|---|---|
| reading the elements of every active satellite (17,054 with the bright ones), on the worker's thread | 15 ms |
| a frame at 200×60 with all of them moving, 982 above the horizon | 2.2 ms |
| the first such frame, or one after a jump in time | 7.4 ms |
| CPU in real time with the bright set (four frames a second while any are up) | 0.8% of one core |
| CPU in real time with every active satellite | 2.8% of one core |

A frame does not move seventeen thousand satellites. It moves the ones near the horizon or above it, and an
eighth of the rest in turn, so that at four frames a second everybody is looked at every two seconds and
nobody can rise unnoticed; a test runs 4,800 frames against a full computation of each to make sure. Only after a jump in time is
everything moved at once, at 0.4 µs a satellite.

`nebo --bench` prints the frame, ephemeris and from-`main()` times and the size on your machine, and says
whether the first frame came within 50 ms and a frame of the opening view within 4; `python3 tools/bench.py`
adds the cold process and the idle numbers. There is no cleverness behind this: the stars are sorted by brightness so that a
limiting magnitude is a prefix, each one costs a dot product to cull, and the screen is only redrawn when
something on it changed.
