# AGENTS.md

Guidance for coding agents working in this repository.

Breathythm: a tray icon that opens a guided-breathing popup (Rust, GPUI). Targets Linux and macOS.

## Commands

```sh
cargo run --release -- --popup   # popup only (fastest way to check the animation)
cargo run --release              # tray icon; click opens the popup
cargo test                       # all tests: rhythm/geometry (breath.rs), settings parsing, tray icon
cargo test pentagon              # one test, by name substring
cargo fmt && cargo clippy --all-targets -- -D warnings   # what CI enforces
./scripts/install-linux.sh        # Linux: install to ~/.local/bin, autostart tray, app-menu entry; restarts tray
```

CI (`.github/workflows/ci.yml`): Linux runs fmt check, clippy with `-D warnings` and tests. macOS runs clippy and `cargo test` with `--features gpui/runtime_shaders`, so the runner needs no Metal toolchain; this is the only place the macOS code gets compiled.

## Architecture

One binary, one process per role (`src/main.rs`):
- `breathythm` (no args) is the tray "backend". Linux uses `ksni` (StatusNotifierItem over D-Bus, `blocking` + `async-io` features, no tokio). macOS uses `tray-icon`, with a windowless GPUI `Application` only hosting the run loop. Both trays draw `assets/lungs.svg`, rasterized at runtime by `lungs_rgba()` with resvg (already a gpui dependency). The install script also uses it for the app-menu icon. A click calls `open_popup()`, which spawns `current_exe --popup` unless that child is still running.
- `breathythm --popup` is the GPUI window, display only: title bar, canvas, then one bottom line (pace left, big phase word centered, cycle / total time right). Esc (`Close` action) or the title bar ✕ calls `cx.quit()`, ending the process. `popup_options()` picks the window: a `PopUp` on Linux, a normal window on macOS (there a gpui `PopUp` is a non-activating panel above every app and on every Space, without the keyboard until clicked).
- Both windows ask for client-side decorations. GNOME Wayland draws no title bar, so `titlebar()` in `main.rs` draws a GNOME-style one (drag to move, ✕ quits) when `window_decorations()` is `Client`; macOS keeps its native one.
- `breathythm --settings` is the settings window, another GPUI process. `single_instance()` takes a per-role lock file (`$XDG_RUNTIME_DIR/breathythm-<role>.lock`, roles tray/popup/settings), so there is never a second tray icon and the app menu and tray cannot open two popups. The tray's `spawn_once` also reaps finished children.
- Why separate processes: GPUI on Linux stops its event loop when the last window closes, so the popup cannot be hidden and reopened in one process.

`src/breath.rs` holds all rhythm and geometry, with no UI:
- `Pace` (`PACES`: Standard 10 s = 3 in / 1 hold / 6 out; Slow 15 s = 4 in / 2 hold / 9 out, i.e. 1.5x standard rounded to whole seconds with the spare second in the hold). `level(t)` gives fill in [0, 1] with cosine easing. `phase(t)` gives In/Hold/Out.
- `SESSION_SECS = 300`: the recommended session stays 5 minutes whatever the pace (`cycles_for`: 30 standard, 20 slow). The research sources for these numbers are in the module doc comment. Keep them accurate if timings change.
- `THEMES`: `(name, fn(&Frame) -> Vec<Shape>, label color)`. `Pace::frame(t, cycles)` gives level, phase, `t` (seconds since start; only Wave uses it), `tint` and the Face `expression` weights. The session opens pure In and closes pure Out (no blend before the first inhale or after the last exhale), then rests empty in Out once done. `Frame.tint` is the phase color from `Pace::tint`: pure for the middle 80% of each phase; from the last 10% of one phase to the first 10% of the next it travels the hue wheel the short way in OKLCH (green, yellow, coral, pink-violet, blue, cyan), so it never jumps. RGB mixing went through gray; HSL flashed lime and red. Face expressions morph faster, over the first `FADE` = 0.5 s of each phase (`weights()`), growing/fading each part by its weight; the face has a faint outline because the background passes orange. The label color is for the big In/Hold/Out word in its own row under the canvas: light gray on dark themes, satin black on Face. The Face background square is oversized so it also covers that row. Shapes are plain data in unit space [-1, 1] with y pointing down: points, closed flag, fill and stroke as 0xRRGGBBAA, stroke width in units. `main.rs` scales them into the canvas and paints them in order. Pentagon and Circles go through `outline()`, which tints the inner shape by phase (green/yellow/pink-violet). Face is a sleepy face on a growing warm circle, with background and ring in the phase color: inhale = happy ∩ eyes and a thin smile, hold = nearly flat ∩ eyes, cheeks swelling past the outline and a `)-(` mouth, exhale = sleepy U eyes and an "o" mouth. Expressions morph in place: each eye is one curve with fixed corners whose middle bends, the mouth is one filled oval that bends and resizes, and the creases grow along their own arcs. Wave is water in a round glass (rim = Circles' outer line), tinted by phase: its mean area goes from 8% to 85% of the disc with level (`water_line()` bisects the flat line), so crests stay inside at full; two sines rolling with `t` move the surface, the hold included, over a lighter back wave, with a faint line at the full mark. gpui does not expose lyon line caps, so `line()` adds end dots for round caps.
- Airflow (d level/dt) is |sin(x)| with x steady per phase. Every theme maps level to inner *area*, so the inner line moves fast at first and slows near the outer one. Circles theme: radius = √level.
- Pentagon theme: `pentagon_grow(u)`, u in [0, 3], follows a fixed product spec; keep these stages. 0..1: apex rises from the bottom side to an equilateral triangle. 1..2: apex splits into a square. 2..3: a middle point appears on the square's top, and the 3 top points move to the pentagon's top corners. `pentagon(level)` bisects u so the inner area is proportional to `level`. This relies on area being monotonic in u, which a test asserts.

`src/settings.rs` holds the user defaults and the settings window (`breathythm --settings`, opened from the tray menu):
- Defaults (theme, pace, session counted by time in minutes or by cycles) are stored as `key=value` lines in `$XDG_CONFIG_HOME/breathythm/settings` (fallback `~/.config/...`, macOS too). Each click saves at once; there is no Save button. Bad or missing values fall back to defaults.
- The popup reads the defaults when it opens and has no controls of its own: change things in the settings window.
- Start at login has no stored flag: it is on when the login item file exists (Linux `~/.config/autostart/breathythm.desktop`, macOS `~/Library/LaunchAgents/com.breathythm.tray.plist`). The install script turns it on only for a first install.
- Title bar from `titlebar()` (see above). A Close button sits bottom-right. Changes show an auto-hiding "Settings saved" toast at the bottom-left (light green with a dark green label; light red on error), at the bottom like libadwaita toasts.
- The window hugs its content. An absolute, full-size `canvas` inside the content measures the sections and calls `window.resize` to title bar + content + bottom bar, capped at screen height minus 80 px. Beyond that the body scrolls, with a drawn read-only scrollbar thumb.
- gpui 0.2.2 has no dropdown or text input. The "By time / By cycles" dropdown is a toggled `deferred()` list, and values use −/+ steppers.

## Gotchas

- The repo uses SHA-256 object IDs. CI needs `actions/checkout@v7` or newer; older versions fail with `couldn't find remote ref <64-hex>`.

- `vendor/xattr` (MIT/Apache-2.0, upstream crate with a one-line change) is patched in via `[patch.crates-io]`. gpui 0.2.2 pulls `xattr 0.2.3`, which does not build with libc >= 0.2.190 on Linux (`ENOATTR` removed; equals `ENODATA`). Drop the patch when gpui updates. Pinning libc instead fails because tokio/mio require a newer one.
- GNOME has no tray of its own. Icons (Steam's included) go through the AppIndicator extension. Its watcher can get stuck (`Invalid element in string array` / `Property retrieval failed`), and then no icon shows. The tray does not exit: it uses `assume_sni_available(true)` and registers once the watcher (re)appears. GNOME also turns the extension off while the screen is locked. Fix a stuck watcher with: `gnome-extensions disable appindicatorsupport@rgcjonas.gmail.com && gnome-extensions enable appindicatorsupport@rgcjonas.gmail.com`.
- On Wayland the compositor decides where the window goes, so `Bounds::centered` is only a hint.
- macOS was tried by hand once (macOS 15.7, Apple silicon): tray, popup, settings, the Start at login switch. CI is still the only automated macOS check, and Linux (GNOME Wayland) the main tested platform. There is no macOS install step: Start at login writes the path of the binary it runs from (`target/release` from a clone).
- macOS Dock: gpui sets every app to the Regular activation policy (a generic exec icon in the Dock). `run_tray` switches the tray to Accessory. Do not do it for the popup or settings: macOS then opens their window behind all others, without the keyboard.
- macOS without the full Xcode app has no `metal` compiler: build and test with `--features gpui/runtime_shaders`, as CI does.
