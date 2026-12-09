# Releasing nebo

A release is a tag `vX.Y.Z` on a commit of `main` that CI has passed; CI builds and publishes the rest,
but for one step by hand when the release is up: `gh workflow run sync -R dmitryduev/homebrew-tap`, which
copies the new formula into the tap. How that works, how to rehearse it, and what never to do to it is
written down once for all the tools that are released this way:
<https://github.com/dmitryduev/homebrew-tap#releasing>. Five files here are the same, byte for byte, as
in the others, and that page says how one of them is changed: `dist-workspace.toml`,
`.github/workflows/release.yml`, `src/update.rs`, `tests/update.rs` and `tests/release.rs`.

What is nebo's own:

- **Before the tag.** A section for the version in [CHANGELOG.md](../CHANGELOG.md): dist puts it at the
  top of the release page, which is where `nebo update` sends people to see what changed. `cargo test`
  (it also brings `Cargo.lock` up to the new version). The version is also written out in prose, which
  nothing checks: the address of the pinned installer in [install.md](install.md), and
  `nebo/X.Y.Z (+...)` in [network.md](network.md), [traffic.md](traffic.md) and [data.md](data.md). If the
  release changes what [performance.md](performance.md) and the README measure, measure again: the timings
  (`cargo run --release -- --bench`, `python3 tools/bench.py`), the test count, the pictures
  (`tools/render.sh`). The error tables in [accuracy.md](accuracy.md) are printed by the tests
  themselves.
- **What is shipped** is built with the `dist` profile of `Cargo.toml`, which is the release profile:
  the binary the timings in [performance.md](performance.md) are of.
- **The short address.** <https://dmitryduev.github.io/nebo/install.sh> is [install.sh](install.sh) in
  this folder, served by GitHub Pages from `main`; it fetches the installer of the latest release and
  runs it. It does not change from one release to the next, and no release deploys anything. Everything
  else in this folder is served too.
- **`nebo update`** is the shared `src/update.rs` behind two things of nebo's own in `src/main.rs`: it
  refuses when nebo is told to stay offline, and it sees to it that an installer which stops reading ends
  in words, since nebo otherwise asks to die quietly of a closed pipe.
