#!/bin/sh
# Install breathythm for the current user: binary, app-menu entry, start tray at login.
# Re-run after pulling changes to update. Uninstall: delete the 4 files below.
set -eu
cd "$(dirname "$0")/.."
cargo build --release

bin="$HOME/.local/bin/breathythm"
# Same path the app uses (settings.rs), so the Settings switch sees this file.
autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/breathythm.desktop"
# Start at login: on for a first install only; afterwards the Settings window owns it.
first_install=0
[ -e "$bin" ] || [ -e "$autostart" ] || first_install=1
# New file + rename: an open popup keeps running the old binary instead of crashing on an
# overwrite in place.
install -Dm755 target/release/breathythm "$bin.new"
mv -f "$bin.new" "$bin"
icon="$HOME/.local/share/icons/hicolor/scalable/apps/breathythm.svg"
install -Dm644 assets/lungs.svg "$icon"

entry() { # $1 = path, $2 = Exec args, $3 = extra lines
    mkdir -p "$(dirname "$1")"
    cat > "$1" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Breathythm
Comment=Guided breathing
Icon=$icon
Exec="$bin" $2
Terminal=false
$3
DESKTOP
}
entry "$HOME/.local/share/applications/breathythm.desktop" "--popup" "Categories=Utility;"
[ "$first_install" = 0 ] || entry "$autostart" "" "X-GNOME-Autostart-enabled=true"

# Restart the tray now (one icon only). Trays are processes named breathythm with no arguments
# (installed or `cargo run`); open popups and settings windows (--popup/--settings) survive.
tray_pids() {
    for pid in $(pgrep -x breathythm); do
        [ -n "$(tr '\0' '\n' < "/proc/$pid/cmdline" 2>/dev/null | sed -n 2p)" ] || echo "$pid"
    done
}
for pid in $(tray_pids); do kill "$pid" 2>/dev/null || true; done
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -z "$(tray_pids)" ] && break; sleep 0.2; done
setsid -f "$bin" >/dev/null 2>&1
sleep 1 # the tray exits at once if it cannot register its icon
if [ -n "$(tray_pids)" ]; then tray="running"; else tray="FAILED to start (see AGENTS.md, Gotchas)"; fi
echo "Installed. Tray icon $tray. Start at login: $([ -e "$autostart" ] && echo on || echo off) (change in tray > Settings)."
