#!/bin/sh
# install-linux.sh: installs Lenses of Truth for the current user (no root): the programs in ~/.local/bin,
# the icon and the menu entry. Run it from the unpacked release archive, or from the repository after a build.
set -eu
cd "$(dirname "$0")"
if [ -f lenses-of-truth ]; then src=.; icone=lenses-of-truth.png; bureau=lenses-of-truth.desktop
else src=../target/release; icone=../assets/icone.png; bureau=../assets/lenses-of-truth.desktop; fi
install -Dm755 "$src/lenses-of-truth" "$HOME/.local/bin/lenses-of-truth"
install -Dm755 "$src/lenses-of-truth-console" "$HOME/.local/bin/lenses-of-truth-console"
install -Dm644 "$icone" "$HOME/.local/share/icons/hicolor/256x256/apps/lenses-of-truth.png"
# the menu entry starts the installed program by its full path: the desktop session's PATH may not hold ~/.local/bin
mkdir -p "$HOME/.local/share/applications"
sed "s|^Exec=.*|Exec=\"$HOME/.local/bin/lenses-of-truth\"|" "$bureau" > "$HOME/.local/share/applications/lenses-of-truth.desktop"
echo "Installed: Lenses of Truth is in your applications menu (and ~/.local/bin/lenses-of-truth)."
