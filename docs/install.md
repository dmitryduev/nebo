# Installing, updating, uninstalling

    curl -LsSf https://dmitryduev.github.io/nebo/install.sh | sh

That puts one file, `nebo`, into `$XDG_BIN_HOME` if you have set that, or else into `~/.local/bin`, and a
receipt into `~/.config/nebo`. macOS on Apple silicon and Intel, Linux on x86_64 and arm64, glibc or musl.
No Rust needed, nothing else installed. The short address runs the installer of the latest release; the
installer itself lives with each release, which is the address to use to pin a version or to read it
first:

    curl -LsSf https://github.com/dmitryduev/nebo/releases/download/v0.1.3/nebo-installer.sh | sh

Or with Homebrew:

    brew install dmitryduev/tap/nebo

From source, with Rust 1.92 or later: `cargo install --git https://github.com/dmitryduev/nebo`.

It wants a terminal with 24-bit or 256 colours that can show braille (any modern one), and `curl` for
whatever comes from the network. Developed on macOS, tested on Linux in CI. Windows should work from
source and nobody has tried.

## Updating

    nebo update            # the latest release over this one
    nebo update --check    # only says whether there is one
    brew upgrade nebo      # if it came from Homebrew

`nebo update` replaces only a nebo that the installer put there. It asks GitHub one question (which release
is the latest), downloads that release's installer, and runs it into the same folder, telling it to leave
your PATH and your shell profiles alone. nebo never looks for updates by itself.

## What the installer does to your PATH

If `~/.local/bin` is not on your PATH, the installer puts it there the way uv's installer and others of its
kind do, and in the same files:

- two small scripts that add the folder, `~/.local/bin/env` and `~/.local/bin/env.fish`, left as they are if
  they exist;
- the line `. "$HOME/.local/bin/env"` at the end of `.profile` (made if you have none), of whichever of
  `.bashrc`, `.bash_profile` and `.bash_login` you have, and of `.zshrc`, or of `.zshenv` if that is the one
  you have (`.zshrc` is made if you have neither; zsh's files are looked for in `$ZDOTDIR` if that is set).
  A file that has the line already is not touched;
- for fish, a file `~/.config/fish/conf.d/nebo.env.fish`.

If the folder is on your PATH already, or you run the installer with `NEBO_NO_MODIFY_PATH=1`, it writes the
program and the receipt and nothing else.

## Uninstalling

To uninstall, delete `~/.local/bin/nebo`, `~/.config/nebo` and, if it is there,
`~/.config/fish/conf.d/nebo.env.fish` (with `XDG_BIN_HOME` or `XDG_CONFIG_HOME` set, read those for
`~/.local/bin` and `~/.config` here; the fish file is where it says either way). Leave
`~/.local/bin/env`, `env.fish` and the line `. "$HOME/.local/bin/env"` in your shell start-up files: uv
and every tool installed this way share them, and a start-up file that reads a deleted `env` stops
there. `~/.config/nebo` also holds the place you saved, if you saved one; what nebo fetched is in
`~/.cache/nebo`, which can go too. With Homebrew, `brew uninstall nebo`, and the same two folders.
