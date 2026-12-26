#!/bin/bash
# Builds the installer: publish/linux/neck-flipper_<version>_amd64.deb
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# Paths from this computer do not belong in a published program.
RUSTFLAGS="--remap-path-prefix=$HOME/.cargo/registry/src=deps --remap-path-prefix=$HOME=." \
    cargo build --release --target-dir target/deb
bin=target/deb/release/neck-flipper
if strings "$bin" | grep -q -e "$HOME" -e "$PWD"; then echo "The program contains a path from this computer." >&2; exit 1; fi

root=$(mktemp -d); trap 'rm -rf -- "$root"' EXIT
chmod 755 "$root"
doc="$root/usr/share/doc/neck-flipper"
install -Dm755 "$bin" "$root/usr/games/neck-flipper"
for n in 32 48 64 128 256 512; do
    install -Dm644 "publish/icon/neck-flipper-$n.png" "$root/usr/share/icons/hicolor/${n}x$n/apps/neck-flipper.png"
done
mkdir -p "$root/usr/share/applications" "$doc" "$root/DEBIAN"
cat > "$root/usr/share/applications/neck-flipper.desktop" <<END
[Desktop Entry]
Type=Application
Name=Neck Flipper
GenericName=Hill driving game
Comment=Drive the hills, flip for coins and don't run out of fuel
Exec=/usr/games/neck-flipper
Icon=neck-flipper
Terminal=false
Categories=Game;ArcadeGame;
Keywords=car;hill;racing;driving;stunt;flip;
StartupWMClass=neck-flipper
END
{
    echo "Neck Flipper"
    echo "Copyright 2026 Cryvex Games. All rights reserved."
    echo
    echo "The lettering is drawn with the Ubuntu Font Family, Copyright Canonical Ltd,"
    echo "under the Ubuntu Font Licence 1.0."
    echo
    echo "The game includes parts of these open source libraries:"
    for crate in miniquad miniz_oxide adler2; do
        dir=$(ls -d "$HOME"/.cargo/registry/src/*/"$crate"-"$(grep -A1 "^name = \"$crate\"" Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')")
        printf '\n---- %s ----\n\n' "$crate"
        cat "$(ls "$dir"/LICENSE-MIT* "$dir"/LICENSE 2>/dev/null | head -1)"
    done
} > "$doc/copyright"
printf 'neck-flipper (%s) stable; urgency=medium\n\n  * Release %s.\n\n -- Cryvex Games  %s\n' "$version" "$version" "$(date -R)" | gzip -9n > "$doc/changelog.gz"
chmod 644 "$root/usr/share/applications/neck-flipper.desktop" "$doc"/*
cat > "$root/DEBIAN/control" <<END
Package: neck-flipper
Version: $version
Section: games
Priority: optional
Architecture: amd64
Maintainer: Cryvex Games
Installed-Size: $(du -sk --apparent-size "$root/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libx11-6, libxi6, libxkbcommon0, libgl1, libasound2t64 | libasound2
Recommends: libegl1, libwayland-client0, libwayland-egl1
Description: side-view hill driving game
 Drive over hills, bridges and water before the fuel runs out. Collect coins
 and diamonds, flip in the air for bonuses and try not to land on your head.
 .
 There are 17 vehicles to buy, upgrade and paint, 16 worlds with their own
 gravity and ground, and new challenges every day.
END
(cd "$root" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
find "$root" -type d -exec chmod 755 {} +
mkdir -p publish/linux
out="publish/linux/neck-flipper_${version}_amd64.deb"
dpkg-deb --root-owner-group -Zxz -z9 --build "$root" "$out"
ls -l "$out"
