# Neck Flipper: start here

A side-view hill driving game for Linux, written in Rust. Version 1.0.0, planned release 29 December 2026.

## Get it running

Install Rust 1.85 or newer from https://rustup.rs, then:

    git clone https://github.com/theamanullahdev/nf-src.git
    cd nf-src
    cargo run --release

The first build takes the longest. The build needs a C linker: `sudo apt install build-essential`.

Your progress is kept in `~/.local/share/neck-flipper/save.txt`, outside this folder.

## Where things are

| Path | What it is |
|---|---|
| `DESIGN.md` | Game rules, every vehicle, landscape and price, controls, and what each source file does |
| `UI-DESIGN.md` | Rules that every screen follows |
| `src/` | The game |
| `art/sprites.txt` | All the art, as vector drawings |
| `art/logo.*`, `art/icon.*` | Logo and an earlier icon, not used in the game |
| `assets/` | Packed art, made from `art/sprites.txt` |
| `tools/` | The art packer and the two installer scripts |
| `publish/` | Icons, screenshots, Steam files, studio logo, thumbnail |
| `site/` | The web page, https://theamanullahdev.github.io/nf-src/ |
| `.github/workflows/` | What GitHub does by itself: releases and the web page |

The trailer video is too big for the repository. Download it from the
[v1.0.0 release](https://github.com/theamanullahdev/nf-src/releases/tag/v1.0.0).

## Common jobs

Run the tests, which drive every vehicle on every landscape:

    cargo test --release

Pack the art again after changing `art/sprites.txt` (needs the Ubuntu font, included in Ubuntu and Mint):

    cargo run --manifest-path tools/atlas/Cargo.toml

Release an update: raise `version` in `Cargo.toml`, build once so `Cargo.lock` follows, commit and push.
GitHub then runs the tests, builds the `.deb` and the Flatpak and puts both on the
[releases page](https://github.com/theamanullahdev/nf-src/releases). A push that leaves the version alone
releases nothing. The commit messages since the last release become its list of changes.

Build the installers on your own computer, into `publish/linux/`:

    tools/make-deb.sh
    tools/make-flatpak.sh

Change the web page: edit `site/` (vehicle and world names and numbers are in `site/site.js`) and push. It is live a minute or two later. Its download buttons
always lead to the newest release.

Send your changes:

    git pull
    git add -A
    git commit -m "What you changed"
    git push

## Good to know

- Prices, vehicles and landscapes are all in `src/content.rs`.
- `publish/steam/neck-flipper-steam-linux.zip` is not rebuilt by a script. After changing the game, make it
  again from the new program and the licence file inside the old ZIP.
- Steam allows only artwork and the title on store pictures: no dates or slogans.
- The game is for Linux PC only. There is no mobile version.
- The scripts that rendered the trailer and Steam pictures were temporary and are not here, only the results.
- No licence has been chosen, so all rights are reserved by default.
