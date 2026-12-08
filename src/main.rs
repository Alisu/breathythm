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
    App, Application, Bounds, Context, Decorations, FocusHandle, KeyBinding, MouseButton,
    PathBuilder, Render, Window, WindowBounds, WindowKind, WindowOptions, actions, canvas, div,
    point, prelude::*, px, rgb, rgba, size,
};
use std::time::Instant;

actions!(breathythm, [Close]);

struct Popup {
    start: Instant,
    theme: usize,
    pace: usize,
    cycles: u32,
    focus: FocusHandle,
}

pub(crate) const TITLEBAR_H: f32 = 40.;

/// GNOME (Wayland) draws no title bar for client-side decorations, so draw a GNOME-style one:
/// drag to move, a close button that quits. `None` where the system draws its own (macOS).
pub(crate) fn titlebar(window: &Window, title: &'static str) -> Option<gpui::Div> {
    matches!(window.window_decorations(), Decorations::Client { .. }).then(|| {
        div()
            .h(px(TITLEBAR_H))
            .flex_none()
            .flex()
            .items_center()
            .px_2()
            .bg(rgb(0x1a2029))
            .border_b_1()
            .border_color(rgb(0x2d3748))
            .text_color(rgb(0xe2e8f0))
            .text_sm()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(div().w(px(28.)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(title),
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
    })
}

impl Render for Popup {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.start.elapsed().as_secs_f32();
        let pace = breath::PACES[self.pace];
        let current = (t / pace.cycle()) as u32; // completed cycles
        let done = current >= self.cycles;
        if !done {
            window.request_animation_frame();
        }
        let (_, theme, ink) = breath::THEMES[self.theme];
        let frame = pace.frame(t, self.cycles);
        let word = match frame.phase {
            _ if done => "Done",
            breath::Phase::In => "In",
            breath::Phase::Hold => "Hold",
            breath::Phase::Out => "Out",
        };
        let shapes = theme(&frame);
        let secs = (self.cycles as f32 * pace.cycle()) as u32;
        let status = if done {
            format!("{} cycles", self.cycles)
        } else {
            format!(
                "{} / {} · {}:{:02}",
                current + 1,
                self.cycles,
                secs / 60,
                secs % 60
            )
        };
        // Pace left, phase word centered, progress right: the two sides share the
        // leftover width equally, so the word stays centered whatever its length.
        let side = || {
            div()
                .flex_1()
                .flex()
                .text_sm()
                .whitespace_nowrap()
                .overflow_hidden()
        };

        div()
            .track_focus(&self.focus)
            .on_action(|_: &Close, _, cx| cx.quit())
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x101418))
            .children(titlebar(window, "Breathythm"))
            .child(
                // Clips the themes' oversized backgrounds (Face) so they stop at the title bar.
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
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
                    // Display only: one line under the canvas, so it never overlaps a shape.
                    .child(
                        div()
                            .w_full()
                            .h(px(52.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_4()
                            .text_color(rgb(ink))
                            .child(side().child(format!("{} {}s", pace.name, pace.cycle())))
                            .child(
                                div()
                                    .text_3xl()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(word),
                            )
                            .child(side().justify_end().child(status)),
                    ),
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

/// Both platforms get a title bar with a close button: Linux asks for client-side
/// decorations and draws it (`titlebar()`), macOS uses the native one.
/// Linux: a PopUp. macOS: a PopUp is a non-activating panel (above every app, on every
/// Space, no keyboard until clicked, so Esc does nothing at first); a normal window takes
/// the keyboard when it opens.
fn popup_options(bounds: Bounds<gpui::Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Breathythm".into()),
            ..Default::default()
        }),
        window_decorations: Some(gpui::WindowDecorations::Client),
        is_minimizable: false,
        kind: if cfg!(target_os = "macos") {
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
        // 420 canvas + 52 label row + title bar (canvas gets it where the system draws one).
        let bounds = Bounds::centered(None, size(px(420.), px(472. + TITLEBAR_H)), cx);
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
        // A title bar with a close button everywhere: drawn on Linux, native on macOS.
        assert!(o.titlebar.is_some_and(|t| !t.appears_transparent));
        if cfg!(target_os = "macos") {
            // A PopUp is a non-activating panel there: above every app, on every Space,
            // no keyboard until clicked. A normal window takes Esc at once.
            assert_eq!(o.kind, WindowKind::Normal);
        } else {
            assert_eq!(o.kind, WindowKind::PopUp);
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
