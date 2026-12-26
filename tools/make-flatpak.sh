#!/bin/bash
# Repacks the newest .deb as a Flatpak: publish/linux/neck-flipper_<version>_x86_64.flatpak
# Run tools/make-deb.sh first. Needs only flatpak and dpkg.
set -euo pipefail
cd "$(dirname "$0")/.."
id=io.github.theamanullahdev.NeckFlipper
runtime=25.08
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
work=$(mktemp -d); trap 'rm -rf -- "$work"' EXIT
dpkg-deb -x "publish/linux/neck-flipper_${version}_amd64.deb" "$work/deb"

app="$work/app"
# What `flatpak build-init` would write; that command wants the whole SDK installed first.
mkdir -p "$app/files" "$app/var"
cat > "$app/metadata" <<END
[Application]
name=$id
runtime=org.freedesktop.Platform/x86_64/$runtime
sdk=org.freedesktop.Sdk/x86_64/$runtime
END
install -Dm755 "$work/deb/usr/games/neck-flipper" "$app/files/bin/neck-flipper"
install -Dm644 "$work/deb/usr/share/doc/neck-flipper/copyright" "$app/files/share/licenses/$id/copyright"
for n in 32 48 64 128 256 512; do
    install -Dm644 "publish/icon/neck-flipper-$n.png" "$app/files/share/icons/hicolor/${n}x$n/apps/$id.png"
done
mkdir -p "$app/files/share/applications"
sed -e "s|^Exec=.*|Exec=neck-flipper|" -e "s|^Icon=.*|Icon=$id|" \
    "$work/deb/usr/share/applications/neck-flipper.desktop" > "$app/files/share/applications/$id.desktop"

flatpak build-finish "$app" --command=neck-flipper --share=ipc --socket=x11 --socket=wayland \
    --socket=pulseaudio --device=dri
flatpak build-export --disable-sandbox "$work/repo" "$app"
out="publish/linux/neck-flipper_${version}_x86_64.flatpak"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo "$work/repo" "$out" "$id"
ls -l "$out"
