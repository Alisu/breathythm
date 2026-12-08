# Breathythm

**Breathe with rhythm.** A small tray app that paces slow, calming breaths, with timings taken
from breathing research.
One click on the tray icon opens a breathing guide in the middle of your screen. Esc closes it.

<p align="center">
  <img src="docs/pentagon.gif" width="200" alt="Pentagon theme: a shape grows from a line to a triangle, a square, then a pentagon as you breathe in">
  <img src="docs/circles.gif" width="200" alt="Circles theme: an inner circle grows to meet the outer circle as you breathe in">
  <img src="docs/face.gif" width="200" alt="Face theme: a sleepy face grows, puffs its cheeks while holding, and blows out">
  <img src="docs/wave.gif" width="200" alt="Wave theme: rolling water rises in a round glass as you breathe in and falls as you breathe out">
</p>
<p align="center"><sub>One 10-second breath in each theme, drawn by the app's own theme code.</sub></p>

## Why it helps

- **The right pace.** About 6 breaths a minute is the most studied pace for calming the body.
  Breathing and heart rhythm line up there, and heart rate variability (a common marker of
  relaxation) goes up.
- **A longer breath out.** Breathing out for longer than you breathe in gave more relaxation and
  stress relief than the reverse ([Van Diest et al. 2014](https://research.vu.nl/en/publications/inhalationexhalation-ratio-modulates-the-effect-of-slow-breathing/)).
- **Five minutes is enough.** Five minutes is the most common session length in these studies,
  and a daily 5-minute practice improved mood and lowered stress ([Balban et al. 2023](https://pmc.ncbi.nlm.nih.gov/articles/PMC9873947/)).
- **It moves like a real breath.** Airflow starts gently, peaks, and eases off. The shape grows
  quickly at first and slows as it reaches the outline, so you never feel rushed at the top.

## Features

- **Two paces.** Both keep the long breath out.

  | Pace     | Breathe in | Hold | Breathe out | One breath | Breaths/min | 5-minute session |
  |----------|-----------:|-----:|------------:|-----------:|------------:|-----------------:|
  | Standard | 3 s        | 1 s  | 6 s         | 10 s       | 6           | 30 breaths       |
  | Slow     | 4 s        | 2 s  | 9 s         | 15 s       | 4           | 20 breaths       |

- **Four themes.** Pentagon, Circles, a sleepy Face and rolling Wave water. Each one shows the phase by color
  (green in, yellow hold, pink-violet out) and by a big **In / Hold / Out** label.
- **Your session, your length.** Count it in minutes or in breaths, and add or remove breaths
  with − / + while you breathe.
- **Settings that save themselves.** Start at login, default theme, pace and session length.
  There is no Save button.
- **Native and light.** Rust with [GPUI](https://www.gpui.rs/), the GPU-rendered UI framework
  behind the Zed editor. No browser engine, nothing running in the background except the tray icon.

## Install

### Linux

You need current stable [Rust](https://rustup.rs/) and the libraries GPUI builds against.
On Debian or Ubuntu:

```sh
sudo apt install pkg-config libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev \
  libwayland-dev libfontconfig-dev libfreetype-dev
```

Then, from a clone of this repository:

```sh
./scripts/install-linux.sh
```

This installs Breathythm for your user only: the app in `~/.local/bin`, an entry in your app
menu, and the tray icon at login. Run it again to update.

**GNOME:** tray icons need the
[AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/).
Ubuntu ships it enabled. KDE Plasma needs nothing extra.

### macOS

Tried by hand on one Mac (Apple silicon, macOS 15): the tray, the popup and the settings
window work. There is no Mac install step yet: run it from the clone. Start at login then
points at the build in `target/release`. Feedback is welcome.

You need current stable [Rust](https://rustup.rs/). Then, from a clone of this repository:

```sh
cargo run --release --features gpui/runtime_shaders
```

`gpui/runtime_shaders` compiles GPUI's Metal shaders when the app starts. Without it the build
calls the `metal` compiler, which comes with the full Xcode app: the Command Line Tools alone
do not have it, and the build fails.

## Use it

<p align="center">
  <img src="docs/tray.png" width="440" alt="The lungs icon in the GNOME top bar, with its menu open: Breathe, Settings, Quit">
</p>
<p align="center">
  <img src="docs/popup.png" width="300" alt="The breathing popup in the Face theme, breathing in, with the pace button, theme button and breath counter">
  <img src="docs/settings.png" width="330" alt="The settings window: start at login, default theme, default pace and default session">
</p>
<p align="center"><sub>On GNOME: the tray menu, the popup and the settings window.</sub></p>

| Where       | What                                                                |
|-------------|---------------------------------------------------------------------|
| Tray icon   | Click to breathe. The menu has Breathe, Settings and Quit.          |
| Popup       | **Esc** closes. Top left switches pace, top right switches theme. |
| Popup       | **− / +** at the bottom change this session's number of breaths.   |
| Settings    | Start at login, default theme, pace, and session by time or breaths. |

Popup buttons change only the current session. Your defaults live in Settings and are saved to
`~/.config/breathythm/settings`.

## The research

| Claim | Source |
|-------|--------|
| About 6 breaths/min (resonance breathing) raises heart rate variability and helps mood | [Steffen et al. 2017](https://pubmed.ncbi.nlm.nih.gov/28890890/) |
| A fixed 6 breaths/min works as well as a personally tuned rate | [Laborde et al. 2021](https://eprints.bournemouth.ac.uk/38163/7/Psychophysiology%20-%202021%20-%20Laborde%20-%20Psychophysiological%20effects%20of%20slow%E2%80%90paced%20breathing%20at%20six%20cycles%20per%20minute%20with%20or.pdf) |
| Breathing out longer than in (ratio 0.42) relaxes more | [Van Diest et al. 2014](https://research.vu.nl/en/publications/inhalationexhalation-ratio-modulates-the-effect-of-slow-breathing/) |
| 5 minutes is the most common single-session length | [You, Laborde et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC8656666/) |
| A daily 5-minute breathing practice improves mood and lowers arousal | [Balban et al. 2023](https://pmc.ncbi.nlm.nih.gov/articles/PMC9873947/) |

The evidence is honest about its limits. A [2024 replication](https://link.springer.com/article/10.1007/s10484-024-09637-2)
found that the in/out ratio did not change heart rate variability, so slowing
down is the part with the strongest support. The Slow pace (4 breaths/min) sits a little below
the range the studies tested.

Breathythm is a relaxation aid, not a medical device.

## Development

```sh
cargo run -- --popup   # open the breathing popup directly
cargo test
cargo clippy --all-targets -- -D warnings
```

On macOS without the full Xcode app, add `--features gpui/runtime_shaders` to each command.

[`AGENTS.md`](AGENTS.md) explains the architecture and the known gotchas.

## License

[GPL-3.0](LICENSE).
