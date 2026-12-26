#!/usr/bin/env bash
# Puts Tronic Printer USB in your own applications menu, with its icon. Only writes in your home
# folder. With --remove it takes both files out again.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
entry=$data/applications/tronic-printer-usb.desktop
icon=$data/icons/hicolor/256x256/apps/tronic-printer-usb.png

if [ "${1:-}" = "--remove" ]; then
    rm -f "$entry" "$icon"
    echo "Removed from the menu."
    exit 0
fi

# The name of the entry is the name the window gives itself: that is how the desktop finds its icon.
mkdir -p "$(dirname "$entry")" "$(dirname "$icon")"
cp "$here/tronic-printer.png" "$icon"
cat > "$entry" <<END
[Desktop Entry]
Type=Application
Name=Tronic Printer USB
Comment=Print labels on the Tronic 5890 over USB
Comment[pt]=Imprime etiquetas na Tronic 5890 por USB
Exec="$here/tronic-printer"
Icon=tronic-printer-usb
StartupWMClass=tronic-printer-usb
Categories=Utility;
Terminal=false
END
echo "Added to the menu: $entry"
