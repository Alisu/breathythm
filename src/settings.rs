//! User defaults, saved to `$XDG_CONFIG_HOME/breathythm/settings` (else `~/.config/...`, macOS
//! too), plus the start-at-login switch and the settings window (`breathythm --settings`).

use crate::{Close, breath, button};
use gpui::{
    App, Context, Decorations, ElementId, FocusHandle, MouseButton, Render, ScrollHandle, Window,
    canvas, deferred, div, prelude::*, px, rgb, size,
};
use std::io;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: usize,
    pub pace: usize,
    /// Session length counted by time (`minutes`) or by `cycles`.
    pub by_time: bool,
    pub minutes: u32,
    pub cycles: u32,
}

impl Default for Settings {
    fn default() -> Self {
        // Recommended 5-minute session (see breath.rs).
        Settings {
            theme: 0,
            pace: 0,
            by_time: true,
            minutes: (breath::SESSION_SECS / 60.0) as u32,
            cycles: breath::PACES[0].cycles_for(breath::SESSION_SECS),
        }
    }
}

const MAX_MINUTES: u32 = 60;
const MAX_CYCLES: u32 = 360;

fn config_base() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

fn settings_file() -> Option<PathBuf> {
    Some(config_base()?.join("breathythm").join("settings"))
}

impl Settings {
    /// Cycles in one session at `pace`.
    pub fn session_cycles(&self, pace: usize) -> u32 {
        if self.by_time {
            breath::PACES[pace].cycles_for(self.minutes as f32 * 60.0)
        } else {
            self.cycles
        }
    }

    /// `key=value` lines; unknown keys and bad values fall back to defaults.
    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            let n = v.parse::<u32>().ok().filter(|&n| n >= 1);
            match k.trim() {
                "theme" => {
                    s.theme = breath::THEMES
                        .iter()
                        .position(|t| t.0 == v)
                        .unwrap_or(s.theme)
                }
                "pace" => {
                    s.pace = breath::PACES
                        .iter()
                        .position(|p| p.name == v)
                        .unwrap_or(s.pace)
                }
                "session_by" => s.by_time = v != "cycles",
                "minutes" => s.minutes = n.map_or(s.minutes, |n| n.min(MAX_MINUTES)),
                "cycles" => s.cycles = n.map_or(s.cycles, |n| n.min(MAX_CYCLES)),
                _ => {}
            }
        }
        s
    }

    fn to_text(&self) -> String {
        format!(
            "theme={}\npace={}\nsession_by={}\nminutes={}\ncycles={}\n",
            breath::THEMES[self.theme].0,
            breath::PACES[self.pace].name,
            if self.by_time { "time" } else { "cycles" },
            self.minutes,
            self.cycles,
        )
    }

    pub fn load() -> Self {
        settings_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    fn save(&self) -> io::Result<()> {
        let f = settings_file().ok_or_else(|| io::Error::other("no HOME"))?;
        std::fs::create_dir_all(f.parent().unwrap())?;
        std::fs::write(f, self.to_text())
    }
}

#[cfg(target_os = "linux")]
fn autostart_file() -> Option<PathBuf> {
    Some(config_base()?.join("autostart").join("breathythm.desktop"))
}

#[cfg(target_os = "linux")]
fn autostart_text(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Breathythm\nComment=Guided breathing\n\
         Icon=breathythm\nExec=\"{exe}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

#[cfg(target_os = "macos")]
fn autostart_file() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join("Library/LaunchAgents/com.breathythm.tray.plist"))
}

#[cfg(target_os = "macos")]
fn autostart_text(exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>com.breathythm.tray</string>
  <key>ProgramArguments</key><array><string>{}</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>
"#,
        exe.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    )
}

/// Start at login is on when the login item file exists, unless another tool disabled it
/// in place (GNOME Tweaks and others set these keys instead of deleting the file).
pub fn autostart_enabled() -> bool {
    autostart_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .is_some_and(|t| autostart_on(&t))
}

fn autostart_on(text: &str) -> bool {
    !text.lines().map(str::trim).any(|l| {
        l.eq_ignore_ascii_case("Hidden=true")
            || l.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
    })
}

fn set_autostart(on: bool) -> io::Result<()> {
    let f = autostart_file().ok_or_else(|| io::Error::other("no HOME"))?;
    if !on {
        return match std::fs::remove_file(&f) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        };
    }
    // The tray spawns this window from its own path, so this is the installed binary.
    let exe = std::env::current_exe()?;
    std::fs::create_dir_all(f.parent().unwrap())?;
    std::fs::write(f, autostart_text(&exe.display().to_string()))
}

pub struct SettingsWindow {
    s: Settings,
    autostart: bool,
    menu_open: bool,
    /// (message, is_error) shown left of Close, cleared after a few seconds.
    toast: Option<(String, bool)>,
    toast_id: u64,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

const TITLEBAR_H: f32 = 40.;
const BOTTOM_BAR_H: f32 = 56.;

impl SettingsWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        SettingsWindow {
            s: Settings::load(),
            autostart: autostart_enabled(),
            menu_open: false,
            toast: None,
            toast_id: 0,
            scroll: ScrollHandle::new(),
            focus,
        }
    }

    /// Click handler: apply `f`, save at once (no Save button), re-render.
    fn edit(
        &self,
        cx: &Context<Self>,
        f: impl Fn(&mut Settings) + 'static,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this: &mut Self, _, _, cx| {
            f(&mut this.s);
            this.menu_open = false;
            let res = this.s.save().map_err(|e| format!("Could not save: {e}"));
            this.show_toast(res, cx);
        })
    }

    /// Toast like libadwaita's (bottom of the window, auto-hides). Newer toasts replace older.
    fn show_toast(&mut self, res: Result<(), String>, cx: &mut Context<Self>) {
        self.toast = Some(match res {
            Ok(()) => ("Settings saved".into(), false),
            Err(e) => (e, true),
        });
        self.toast_id += 1;
        let id = self.toast_id;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            this.update(cx, |this, cx| {
                if this.toast_id == id {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

fn choice(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    on: bool,
) -> gpui::Stateful<gpui::Div> {
    button(id, label).when(on, |b| b.bg(rgb(0x4fd1c5)).text_color(rgb(0x101418)))
}

fn section(title: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_xs().text_color(rgb(0x94a3b8)).child(title))
}

fn row() -> gpui::Div {
    div().flex().items_center().gap_2()
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.s;
        // GNOME (Wayland) draws no title bar for us: draw a GNOME-style one, close button only.
        let csd = matches!(window.window_decorations(), Decorations::Client { .. });
        let chrome = BOTTOM_BAR_H + if csd { TITLEBAR_H } else { 0. };
        let titlebar = csd.then(|| {
            div()
                .h(px(TITLEBAR_H))
                .flex_none()
                .flex()
                .items_center()
                .px_2()
                .bg(rgb(0x1a2029))
                .border_b_1()
                .border_color(rgb(0x2d3748))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                .child(div().w(px(28.)))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .justify_center()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child("Breathythm settings"),
                )
                .child(
                    div()
                        .id("titlebar-close")
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(0x2d3748))
                        .hover(|d| d.bg(rgb(0x475569)))
                        .cursor_pointer()
                        .child("✕")
                        // Keep the press from starting a window drag.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(|_, _, cx| cx.quit()),
                )
        });
        let [std_pace, slow_pace] = [&breath::PACES[0], &breath::PACES[1]];
        let (value, hint) = if s.by_time {
            let secs = s.minutes as f32 * 60.0;
            (
                format!("{} min", s.minutes),
                format!(
                    "= {} {} / {} {} cycles",
                    std_pace.cycles_for(secs),
                    std_pace.name,
                    slow_pace.cycles_for(secs),
                    slow_pace.name
                ),
            )
        } else {
            let t = |p: &breath::Pace| {
                let secs = (s.cycles as f32 * p.cycle()) as u32;
                format!("{}:{:02} {}", secs / 60, secs % 60, p.name)
            };
            (
                format!("{} cycles", s.cycles),
                format!("= {} / {}", t(std_pace), t(slow_pace)),
            )
        };
        let step = |delta: i32| {
            self.edit(cx, move |s| {
                if s.by_time {
                    s.minutes = s.minutes.saturating_add_signed(delta).clamp(1, MAX_MINUTES);
                } else {
                    s.cycles = s.cycles.saturating_add_signed(delta).clamp(1, MAX_CYCLES);
                }
            })
        };

        let by_label = |t: bool| if t { "By time" } else { "By cycles" };
        let dropdown = div()
            .relative()
            .child(
                button("session-by", format!("{} ▾", by_label(s.by_time))).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.menu_open = !this.menu_open;
                        cx.notify();
                    },
                )),
            )
            .when(self.menu_open, |d| {
                // deferred: paint above everything after it.
                d.child(deferred(
                    div()
                        .absolute()
                        .top(px(32.))
                        .left_0()
                        .w(px(130.))
                        .p_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .rounded_md()
                        .bg(rgb(0x1e2530))
                        .border_1()
                        .border_color(rgb(0x475569))
                        .children([true, false].map(|t| {
                            choice(("by", t as usize), by_label(t), s.by_time == t)
                                .on_click(self.edit(cx, move |s| s.by_time = t))
                        })),
                ))
            });

        // Read-only scrollbar thumb, only when the content is taller than the window.
        let (view, max) = (
            self.scroll.bounds().size.height,
            self.scroll.max_offset().height,
        );
        let thumb = (max > px(0.)).then(|| {
            let h = view * (view / (view + max));
            let y = (view - h) * (-self.scroll.offset().y / max);
            div()
                .absolute()
                .right(px(3.))
                .top(y)
                .w(px(6.))
                .h(h)
                .rounded_full()
                .bg(rgb(0x475569))
        });

        div()
            .track_focus(&self.focus)
            .on_action(|_: &Close, _, cx| cx.quit())
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x101418))
            .text_color(rgb(0xe2e8f0))
            .text_sm()
            .children(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .relative()
                    .child(
                        div()
                            .id("body")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(
                                div()
                                    .relative()
                                    .p_5()
                                    // Room for the open dropdown list, so the scroll area does not clip it.
                                    .when(self.menu_open, |d| d.pb(px(84.)))
                                    .flex()
                                    .flex_col()
                                    .gap_5()
                                    // Hug: window height = chrome + content, capped by the screen (then it scrolls).
                                    .child(
                                        canvas(
                                            move |b, window, cx| {
                                                let screen = window
                                                    .display(cx)
                                                    .map_or(px(900.), |d| d.bounds().size.height);
                                                let want = (b.size.height + px(chrome))
                                                    .min(screen - px(80.));
                                                let have = window.viewport_size();
                                                if (have.height - want).abs() > px(1.) {
                                                    window.resize(size(have.width, want));
                                                }
                                            },
                                            |_, _, _, _| {},
                                        )
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .size_full(),
                                    )
                                    .child(section("START AT LOGIN").child(row().children(
                                        [true, false].map(|on| {
                                            choice(
                                                ("autostart", on as usize),
                                                if on { "On" } else { "Off" },
                                                self.autostart == on,
                                            )
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    let res = set_autostart(on).map_err(|e| {
                                                        format!("Start at login: {e}")
                                                    });
                                                    this.autostart = autostart_enabled();
                                                    this.show_toast(res, cx);
                                                }),
                                            )
                                        }),
                                    )))
                                    .child(section("DEFAULT THEME").child(row().children(
                                        breath::THEMES.iter().enumerate().map(|(i, t)| {
                                            choice(("theme", i), t.0, s.theme == i)
                                                .on_click(self.edit(cx, move |s| s.theme = i))
                                        }),
                                    )))
                                    .child(section("DEFAULT PACE").child(row().children(
                                        breath::PACES.iter().enumerate().map(|(i, p)| {
                                            choice(
                                                ("pace", i),
                                                format!("{} {}s", p.name, p.cycle()),
                                                s.pace == i,
                                            )
                                            .on_click(self.edit(cx, move |s| s.pace = i))
                                        }),
                                    )))
                                    .child(
                                        section("DEFAULT SESSION")
                                            .child(
                                                row()
                                                    .child(dropdown)
                                                    .child(button("less", "−").on_click(step(-1)))
                                                    .child(
                                                        div()
                                                            .min_w(px(72.))
                                                            .flex()
                                                            .justify_center()
                                                            .child(value),
                                                    )
                                                    .child(button("more", "+").on_click(step(1))),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0x94a3b8))
                                                    .child(hint),
                                            ),
                                    ),
                            ),
                    )
                    .children(thumb),
            )
            .child(
                div()
                    .h(px(BOTTOM_BAR_H))
                    .flex_none()
                    .px_5()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_3()
                    .children(self.toast.as_ref().map(|(msg, err)| {
                        div()
                            .mr_auto() // toast left, Close stays right
                            .px_3()
                            .py_1()
                            .rounded_full()
                            // Light background, dark label: green for saved, red for errors.
                            .bg(rgb(if *err { 0xfee2e2 } else { 0xdcfce7 }))
                            .text_color(rgb(if *err { 0x991b1b } else { 0x166534 }))
                            .child(msg.clone())
                    }))
                    .child(button("close", "Close").on_click(|_, _, cx| cx.quit())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_fallbacks() {
        let s = Settings {
            theme: 2,
            pace: 1,
            by_time: false,
            minutes: 7,
            cycles: 12,
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        assert_eq!(Settings::parse(""), Settings::default());
        let bad = Settings::parse("theme=Nope\npace=\nminutes=0\ncycles=abc\njunk");
        assert_eq!(bad, Settings::default());
        assert_eq!(Settings::parse("minutes=999").minutes, MAX_MINUTES);
        // 5 min default: 30 standard / 20 slow; by cycles ignores pace.
        let d = Settings::default();
        assert_eq!((d.session_cycles(0), d.session_cycles(1)), (30, 20));
        assert_eq!(s.session_cycles(0), 12);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn plist_escapes_exe_path() {
        let text = autostart_text("/Users/Tom & Jerry/<bin>");
        assert!(text.contains("<string>/Users/Tom &amp; Jerry/&lt;bin&gt;</string>"));
    }

    #[cfg(target_os = "linux")] // the .desktop keys; macOS uses a plist
    #[test]
    fn autostart_disabled_in_place_reads_as_off() {
        let ours = autostart_text("/usr/bin/breathythm");
        assert!(autostart_on(&ours));
        assert!(!autostart_on(
            &ours.replace("enabled=true", "enabled=false")
        ));
        assert!(!autostart_on(&format!("{ours}Hidden=true\n")));
    }
}
