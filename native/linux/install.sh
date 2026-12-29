#!/bin/sh
# Adds Carbon Native to the desktop's menu for one user, or removes it with --remove.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
base="${XDG_DATA_HOME:-$HOME/.local/share}"
program="$HOME/.local/opt/carbon-native"
command="$HOME/.local/bin/carbon-native"
entry="$base/applications/carbon-native.desktop"
icons="$base/icons/hicolor"

case "${1:-}" in
--remove)
    rm -rf "$program"
    rm -f "$command" "$entry" "$icons"/*/apps/carbon-native.png
    echo "Carbon Native is removed. Your bookmarks and settings are still in $base/carbon-native."
    ;;
"")
    if [ "$here" = "$program" ]; then
        echo "Run this from the folder that you unpacked." >&2
        exit 1
    fi
    if missing=$(ldd "$here/carbon-native" | grep "not found"); then
        echo "Install these libraries first. WebKitGTK 4.1 brings most of them:" >&2
        echo "$missing" >&2
        exit 1
    fi
    mkdir -p "$program" "$HOME/.local/bin" "$base/applications" "$icons"
    # The program may be running, so it is replaced and not written over.
    rm -f "$program/carbon-native"
    cp -R "$here/." "$program/"
    ln -sf "$program/carbon-native" "$command"
    cp -R "$here/share/icons/hicolor/." "$icons/"
    # A desktop may not look for programs in ~/.local/bin.
    sed "s|^Exec=carbon-native|Exec=\"$program/carbon-native\"|" \
        "$here/share/applications/carbon-native.desktop" > "$entry"
    echo "Carbon Native is in your desktop's menu now. This folder is no longer needed."
    ;;
*)
    echo "usage: install.sh [--remove]" >&2
    exit 1
    ;;
esac
