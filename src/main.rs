//! One binary, one process per role:
//! - `breathythm`: tray icon (the "backend"). A click spawns the popup.
//! - `breathythm --popup`: GPUI breathing window. Esc quits it.
//! - `breathythm --settings`: GPUI settings window (see settings.rs). Esc quits it.
//!
//! Windows run as their own processes because GPUI on Linux quits its event
//! loop when the last window closes, so a window cannot outlive itself anyway.

mod breath;
mod settings;

use gpui::{
    App, Application, Bounds, Context, FocusHandle, KeyBinding, PathBuilder, Render, Window,
    WindowBounds, WindowKind, WindowOptions, actions, canvas, div, point, prelude::*, px, rgb,
    rgba, size,
};
use std::time::{Duration, Instant};

actions!(breathythm, [Close]);

struct Popup {
    start: Instant,
    theme: usize,
    pace: usize,
    cycles: u32,
    focus: FocusHandle,
}

/// Session start to use when the cycle count changes. A finished session is rewound so the
/// next cycle starts `now`, not at some point in the past (it would end at once).
fn resume_start(start: Instant, cycles: u32, cycle_secs: f32, now: Instant) -> Instant {
    let session = Duration::from_secs_f32(cycles as f32 * cycle_secs);
    if now.saturating_duration_since(start) < session {
        return start; // still running: keep the clock
    }
    now.checked_sub(session).unwrap_or(start)
}

fn button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(0x2d3748))
        .text_color(rgb(0xe2e8f0))
        .text_sm()
        .cursor_pointer()
        .child(label.into())
}

impl Render for Popup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.start.elapsed().as_secs_f32();
        let pace = breath::PACES[self.pace];
        let current = (t / pace.cycle()) as u32; // completed cycles
        let done = current >= self.cycles;
        if !done {
            window.request_animation_frame();
        }
        let (name, theme, ink) = breath::THEMES[self.theme];
        let word = match pace.phase(t) {
            _ if done => "Done",
            breath::Phase::In => "In",
            breath::Phase::Hold => "Hold",
            breath::Phase::Out => "Out",
        };
        let shapes = if done {
            theme(0.0, breath::Phase::Out, t)
        } else {
            theme(pace.level(t), pace.phase(t), t)
        };
        let secs = (self.cycles as f32 * pace.cycle()) as u32;
        let status = if done {
            format!("Done · {} cycles", self.cycles)
        } else {
            format!(
                "{} / {} · {}:{:02}",
                current + 1,
                self.cycles,
                secs / 60,
                secs % 60
            )
        };
        let step = |delta: i32| {
            cx.listener(move |this: &mut Self, _, _, cx| {
                // Per session only; defaults live in the settings window.
                let cycle = breath::PACES[this.pace].cycle();
                this.start = resume_start(this.start, this.cycles, cycle, Instant::now());
                this.cycles = this.cycles.saturating_add_signed(delta).max(1);
                cx.notify();
            })
        };

        div()
            .track_focus(&self.focus)
            .on_action(|_: &Close, _, cx| cx.quit())
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x101418))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let c = bounds.center();
                        let r = bounds.size.width.min(bounds.size.height) * 0.4;
                        let to_px = |&(x, y): &breath::Pt| point(c.x + r * x, c.y + r * y);
                        let path = |s: &breath::Shape, mut b: PathBuilder| {
                            b.move_to(to_px(&s.pts[0]));
                            s.pts[1..].iter().for_each(|p| b.line_to(to_px(p)));
                            if s.closed {
                                b.close();
                            }
                            b.build().ok()
                        };
                        for s in &shapes {
                            if let Some(c) = s.fill
                                && let Some(p) = path(s, PathBuilder::fill())
                            {
                                window.paint_path(p, rgba(c));
                            }
                            if let Some((w, c)) = s.stroke
                                && let Some(p) = path(s, PathBuilder::stroke(r * w))
                            {
                                window.paint_path(p, rgba(c));
                            }
                        }
                    },
                )
                .w_full()
                .flex_1(),
            )
            // Phase label in its own row under the canvas, so it never overlaps a shape.
            .child(
                div()
                    .w_full()
                    .h(px(52.))
                    .flex()
                    .justify_center()
                    .text_3xl()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(ink))
                    .child(word),
            )
            .child(
                button("settings", format!("⚙ {name}"))
                    .absolute()
                    .top_3()
                    .right_3()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.theme = (this.theme + 1) % breath::THEMES.len();
                        cx.notify();
                    })),
            )
            .child(
                button("pace", format!("{} {}s", pace.name, pace.cycle()))
                    .absolute()
                    .top_3()
                    .left_3()
                    .on_click(cx.listener(|this, _, _, cx| {
                        // Keep the session length, restart on the new pace.
                        let secs = this.cycles as f32 * breath::PACES[this.pace].cycle();
                        this.pace = (this.pace + 1) % breath::PACES.len();
                        this.cycles = breath::PACES[this.pace].cycles_for(secs);
                        this.start = Instant::now();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .absolute()
                    .bottom_3()
                    .left_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .text_color(rgb(ink)) // same contrast rule as the phase word
                    .child(button("fewer", "−").on_click(step(-1)))
                    .child(status)
                    .child(button("more", "+").on_click(step(1))),
            )
    }
}

/// One window per role, even when launched outside the tray (app menu, terminal).
/// `Ok(file)`: hold `file` for the process lifetime. `Err(())`: another one runs.
/// If the lock file itself fails, run anyway rather than refuse to start.
fn single_instance(role: &str) -> Result<Option<std::fs::File>, ()> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, Into::into);
    let Ok(file) = std::fs::File::create(dir.join(format!("breathythm-{role}.lock"))) else {
        return Ok(None);
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Err(()),
        Err(_) => Ok(None),
    }
}

fn run_settings() {
    let Ok(_lock) = single_instance("settings") else {
        return;
    };
    Application::new().run(|cx: &mut App| {
        cx.bind_keys([KeyBinding::new("escape", Close, None)]);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(460.), px(480.)),
                cx,
            ))),
            // macOS: native title bar. Linux: client-side, drawn in settings.rs.
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Breathythm settings".into()),
                ..Default::default()
            }),
            window_decorations: Some(gpui::WindowDecorations::Client),
            is_resizable: false,
            is_minimizable: false,
            app_id: Some("breathythm".into()),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            cx.new(|cx| settings::SettingsWindow::new(window, cx))
        })
        .expect("open settings window");
        cx.activate(true);
    });
}

/// Linux: a bare PopUp. macOS: a PopUp is a non-activating panel (above every app, on every
/// Space, no keyboard until clicked, so Esc does nothing at first); a normal window with the
/// native title bar takes the keyboard when it opens and has a close button.
fn popup_options(bounds: Bounds<gpui::Pixels>) -> WindowOptions {
    let mac = cfg!(target_os = "macos");
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: mac.then(|| gpui::TitlebarOptions {
            title: Some("Breathythm".into()),
            ..Default::default()
        }),
        kind: if mac {
            WindowKind::Normal
        } else {
            WindowKind::PopUp
        },
        is_resizable: false,
        app_id: Some("breathythm".into()),
        ..Default::default()
    }
}

fn run_popup() {
    let Ok(_lock) = single_instance("popup") else {
        return;
    };
    Application::new().run(|cx: &mut App| {
        cx.bind_keys([KeyBinding::new("escape", Close, None)]);
        let bounds = Bounds::centered(None, size(px(420.), px(472.)), cx); // 420 canvas + 52 label row
        cx.open_window(popup_options(bounds), |window, cx| {
            cx.new(|cx| {
                let focus = cx.focus_handle();
                window.focus(&focus);
                let s = settings::Settings::load();
                Popup {
                    start: Instant::now(),
                    theme: s.theme,
                    pace: s.pace,
                    cycles: s.session_cycles(s.pace),
                    focus,
                }
            })
        })
        .expect("open popup window");
        cx.activate(true);
    });
}

/// Tray icon: assets/lungs.svg rasterized to straight (non-premultiplied) RGBA.
fn lungs_rgba(size: u32) -> Vec<u8> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(
        include_str!("../assets/lungs.svg"),
        &usvg::Options::default(),
    )
    .expect("valid lungs.svg");
    let mut pixmap = tiny_skia::Pixmap::new(size, size).unwrap();
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

type Slot = std::sync::Mutex<Option<std::process::Child>>;

/// Spawn `breathythm <arg>` unless the one from `slot` is still open.
fn spawn_once(slot: &Slot, arg: &str) {
    let mut child = slot.lock().unwrap();
    if let Some(c) = child.as_mut()
        && matches!(c.try_wait(), Ok(None))
    {
        return;
    }
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(arg).spawn()) {
        Ok(c) => *child = Some(c),
        Err(e) => eprintln!("breathythm: cannot start {arg}: {e}"),
    }
}

fn open_popup() {
    static POPUP: Slot = Slot::new(None);
    spawn_once(&POPUP, "--popup");
}

fn open_settings() {
    static SETTINGS: Slot = Slot::new(None);
    spawn_once(&SETTINGS, "--settings");
}

#[cfg(target_os = "linux")]
fn run_tray() {
    use ksni::blocking::TrayMethods;

    struct Tray;
    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "breathythm".into()
        }
        fn title(&self) -> String {
            "Breathythm".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            let size = 64;
            let mut data = lungs_rgba(size);
            // RGBA -> ARGB32, network byte order.
            let (pixels, _) = data.as_chunks_mut::<4>();
            pixels.iter_mut().for_each(|px| px.rotate_right(1));
            vec![ksni::Icon {
                width: size as i32,
                height: size as i32,
                data,
            }]
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            open_popup();
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            vec![
                StandardItem {
                    label: "Breathe".into(),
                    activate: Box::new(|_| open_popup()),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: "Settings".into(),
                    activate: Box::new(|_| open_settings()),
                    ..Default::default()
                }
                .into(),
                ksni::MenuItem::Separator,
                StandardItem {
                    label: "Quit".into(),
                    activate: Box::new(|_| std::process::exit(0)),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    // GNOME shows tray icons through the AppIndicator extension. At login, or while the screen
    // is locked, it may not be active yet: wait for it (ksni registers when it appears)
    // instead of exiting with no icon.
    let _handle = Tray
        .assume_sni_available(true)
        .spawn()
        .expect("tray: StatusNotifier registration failed");
    loop {
        std::thread::park();
    }
}

#[cfg(target_os = "macos")]
fn run_tray() {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    // GPUI only hosts the macOS run loop here; this process opens no window.
    Application::new().run(|_cx: &mut App| {
        // gpui makes every app a Dock app ("Regular"); the tray lives in the menu bar, so switch
        // it to "Accessory": no Dock icon, no app menu. Only here: the popup and settings stay
        // Regular, because macOS does not bring an Accessory app's new window to the front.
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
            NSApplication::sharedApplication(mtm)
                .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        }
        TrayIconEvent::set_event_handler(Some(|e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                open_popup();
            }
        }));
        // Left click breathes; right click opens the menu.
        let menu = Menu::with_items(&[
            &MenuItem::with_id("breathe", "Breathe", true, None),
            &MenuItem::with_id("settings", "Settings", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("quit", "Quit", true, None),
        ])
        .expect("tray menu");
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(|e: MenuEvent| {
            match e.id.as_ref() {
                "breathe" => open_popup(),
                "settings" => open_settings(),
                "quit" => std::process::exit(0),
                _ => {}
            }
        })));
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon(Icon::from_rgba(lungs_rgba(44), 44, 44).expect("tray icon"))
            .with_tooltip("Breathythm")
            .build()
            .expect("create tray icon");
        std::mem::forget(tray); // lives for the whole process
    });
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--popup") => run_popup(),
        Some("--settings") => run_settings(),
        _ => {
            let Ok(_lock) = single_instance("tray") else {
                return;
            };
            run_tray();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plus_after_done_resumes_now() {
        let start = Instant::now();
        // 3 cycles of 10 s, finished long ago (100 s): next cycle must begin now.
        let now = start + Duration::from_secs(100);
        let resumed = resume_start(start, 3, 10.0, now);
        assert_eq!(now - resumed, Duration::from_secs(30));
        // Still running (25 s of 30 s): the clock is untouched.
        let mid = start + Duration::from_secs(25);
        assert_eq!(resume_start(start, 3, 10.0, mid), start);
    }

    #[test]
    fn single_instance_per_role() {
        let role = format!("test-{}", std::process::id());
        let first = single_instance(&role);
        assert!(matches!(first, Ok(Some(_))), "first instance gets the lock");
        assert!(
            single_instance(&role).is_err(),
            "second instance is refused"
        );
        drop(first);
        assert!(
            matches!(single_instance(&role), Ok(Some(_))),
            "lock frees on exit"
        );
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, Into::into);
        let _ = std::fs::remove_file(dir.join(format!("breathythm-{role}.lock")));
    }

    #[test]
    fn popup_window_per_platform() {
        let o = popup_options(Bounds::default());
        if cfg!(target_os = "macos") {
            // A PopUp is a non-activating panel there: above every app, on every Space,
            // no keyboard until clicked. A normal window has a close button and takes Esc.
            assert_eq!(o.kind, WindowKind::Normal);
            assert!(o.titlebar.is_some_and(|t| !t.appears_transparent));
        } else {
            assert_eq!(o.kind, WindowKind::PopUp);
            assert!(o.titlebar.is_none());
        }
    }

    #[test]
    fn lungs_icon_renders() {
        let px = super::lungs_rgba(22);
        assert_eq!(px.len(), 22 * 22 * 4);
        assert!(
            px.chunks(4).filter(|p| p[3] > 0).count() > 100,
            "icon is mostly empty"
        );
    }
}
