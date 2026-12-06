# breathythm
Breath with rhythm to reduce stress

## Run

```sh
cargo run --release            # tray icon; click it to open the popup
cargo run --release -- --popup # popup only
```

Install on Linux (tray icon at every login, plus an app-menu entry): `./scripts/install-linux.sh`

Esc closes the popup. The ⚙ button cycles breathing themes.
Tray menu > Settings: start at login, default theme, pace and session length (by time or by cycles).

Paces: Standard 10 s (inhale 3, hold 1, exhale 6) and Slow 15 s (4, 2, 9).
Sessions default to 5 minutes: 30 standard or 20 slow cycles.
See `src/breath.rs` for the sources.

Linux on GNOME needs the AppIndicator extension to show tray icons. On KDE it works without extra setup.
