//! `blockwork-gpui --prompt`: one macro dialog in its own window, started by
//! the daemon in place of the Qt `blockwork --prompt` (PromptWindow.qml).
//! The request arrives as JSON on stdin, later lines are a live form's
//! patches, and each answer leaves as a JSON line on stdout.

use std::io::{BufRead, Write};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use blockstitch_gpui::controls::{ControlEvent, Kit};
use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_gpui::load_fonts;
use blockstitch_view::controls::{Control, Field};
use gpui::{
    AccessibleAction, AnyElement, App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable,
    KeyDownEvent, Render, Role, Subscription, TitlebarOptions, Window, WindowAppearance,
    WindowBounds, WindowDecorations, WindowOptions, div, prelude::*, px, size,
};
use serde_json::Value;

use crate::form_layout::Metrics;
use crate::form_view::{self, FormLine, FormView, KitMetrics};
use crate::page_controls::Controls;
use crate::prompt_box;
use crate::prompt_form::{Form, Request, finish_line, is_final};

/// Whether this launch is a prompt (`--prompt` first).
pub fn requested() -> bool {
    std::env::args().nth(1).as_deref() == Some("--prompt")
}

/// The daemon: its PID, and whether it was our direct parent at launch.
#[derive(Clone, Copy)]
struct Parent {
    #[cfg(unix)]
    pid: u32,
    #[cfg(unix)]
    direct: bool,
}

impl Parent {
    fn new() -> Self {
        #[cfg(unix)]
        {
            let ppid = std::os::unix::process::parent_id();
            let pid = std::env::var("BLOCKWORK_PROMPT_PARENT_PID")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(ppid);
            Parent {
                pid,
                direct: pid == ppid,
            }
        }
        #[cfg(not(unix))]
        Parent {}
    }

    /// A daemon exit must not leave an orphaned question on the desktop.
    fn alive(&self) -> bool {
        #[cfg(unix)]
        {
            if self.direct {
                return std::os::unix::process::parent_id() == self.pid;
            }
            #[cfg(target_os = "linux")]
            return std::path::Path::new(&format!("/proc/{}", self.pid)).exists();
        }
        #[allow(unreachable_code)]
        true
    }
}

/// Prints a reply line before GPUI shuts down the window.
fn emit(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Reads the request and runs the dialog until it answers.
pub fn run() {
    let parent = Parent::new();
    let mut text = String::new();
    let _ = std::io::stdin().read_line(&mut text);
    let request = Request::parse(&text);
    let (tx, updates) = mpsc::channel::<Value>();
    if request.live {
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if let Ok(update) = serde_json::from_str(&line)
                    && tx.send(update).is_err()
                {
                    break;
                }
            }
        });
    }
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("could not load Blockwork fonts");
        let dark = match blockwork_client::saved_color_scheme().as_str() {
            "dark" => true,
            "light" => false,
            _ => matches!(
                cx.window_appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        let mut kit = Kit::new(cx, dark, None, vec![]);
        kit.icons.add(crate::frame::blockwork_icons());
        kit.duration_scale
            .set(request.animation_speed.unwrap_or(1.0));
        let kit = Rc::new(kit);
        let kind = request.kind().to_owned();
        let (w, h) = window_size(&request, &kit);
        let title = title(&request);
        let boxed = matches!(kind.as_str(), "tooltip" | "menu");
        let candidates = if boxed {
            let place = if request.default.is_empty() {
                "Mouse"
            } else {
                request.default.as_str()
            };
            prompt_box::options(
                cx,
                &title,
                place,
                (request.x, request.y),
                w,
                h,
                kind == "tooltip",
            )
        } else {
            vec![WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(w as f32), px(h as f32)),
                    cx,
                ))),
                window_min_size: Some(size(px(320.0), px(80.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.clone().into()),
                    ..Default::default()
                }),
                window_decorations: Some(WindowDecorations::Server),
                app_id: Some("com.blockworked.Blockwork.GPUI".into()),
                ..Default::default()
            }]
        };
        let shared = Rc::new(std::cell::RefCell::new(Some(updates)));
        cx.spawn(async move |cx| {
            for options in candidates {
                let (kit, request, shared) = (kit.clone(), request.clone(), shared.clone());
                let opened = cx.update(|cx| {
                    cx.open_window(options, move |window, cx| {
                        let updates = shared
                            .borrow_mut()
                            .take()
                            .unwrap_or_else(|| mpsc::channel().1);
                        cx.new(|cx| PromptView::new(request, kit, updates, parent, window, cx))
                    })
                });
                // Options a platform refuses fall through to the next.
                if opened.await.is_ok() {
                    break;
                }
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// Qt's hinted advances fit a line about a pixel wider than GPUI measures it.
const QT_SLACK: f64 = 1.0;

/// `text` broken into lines where Qt breaks it: GPUI's own wrapping adds up
/// unkerned advances and breaks early.
fn qt_lines(kit: &Kit, text: &str, size: f64, width: f64) -> String {
    let breaks = blockstitch_view::measure::TextMeasure::wrap(
        &kit.measure,
        text,
        size,
        400,
        width + QT_SLACK,
    );
    break_lines(text, breaks)
}

/// `text` with a newline at each line start in `breaks`, spaces before it dropped.
fn break_lines(text: &str, breaks: Vec<usize>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut start = 0;
    for end in breaks.into_iter().chain([chars.len()]) {
        let line: String = chars[start..end].iter().collect();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(line.trim_end_matches(' '));
        start = end;
    }
    out
}

fn tr(request: &Request, source: &str) -> String {
    crate::pages::tr(&request.language, "PromptWindow", source)
}

fn title(request: &Request) -> String {
    if request.kind() == "permission" {
        tr(request, "Blockwork permission")
    } else if request.title.is_empty() {
        "Blockwork".into()
    } else {
        request.title.clone()
    }
}

/// Permission questions are worded here so they follow the UI language.
fn message(request: &Request) -> String {
    if request.kind() != "permission" || request.ability.is_empty() {
        return request.message.clone();
    }
    let phrase = match request.ability.as_str() {
        "commands" => "\"%1\" wants to run commands and open or close apps.",
        "network" => "\"%1\" wants to go online.",
        "browser" => "\"%1\" wants to control your web browser.",
        "files_write" => "\"%1\" wants to write to files.",
        "secrets" => "\"%1\" wants to read your saved secrets.",
        "screen" => "\"%1\" wants to read the screen.",
        _ => return request.message.clone(),
    };
    tr(request, phrase).replace("%1", &request.subject)
}

const PERMISSION_NOTE: &str = "Macros you import ask before running commands, going online, writing files, reading secrets or reading the screen. Change what this macro may do in its Macro settings.";

/// [label, answer, primary] per kind, left to right.
fn buttons(request: &Request) -> Vec<(String, &'static str, bool)> {
    let t = |s| tr(request, s);
    match request.kind() {
        "text" | "choice" | "file" | "folder" => {
            vec![(t("Cancel"), "cancel", false), (t("OK"), "ok", true)]
        }
        "confirm" => vec![(t("No"), "no", false), (t("Yes"), "yes", true)],
        "permission" => vec![
            (t("Deny"), "deny", false),
            (t("Allow this time"), "once", false),
            (t("Always allow"), "always", true),
        ],
        _ => vec![(t("OK"), "ok", true)],
    }
}

fn picks_path(request: &Request) -> bool {
    matches!(request.kind(), "file" | "folder")
}

/// The tooltip's text width and height, as `tipText` sizes itself.
fn tooltip_text(request: &Request, kit: &Kit) -> (f64, f64) {
    let m = KitMetrics(kit);
    let message = message(request);
    let natural = message
        .split('\n')
        .map(|l| m.text(l, 13.0, 400).0)
        .fold(0.0, f64::max);
    let w = natural.min(456.0);
    (w, m.wrapped(&message, 13.0, 400, w.max(1.0)))
}

/// The plain dialog's content: what shows, in order, with heights.
fn content_heights(request: &Request, kit: &Kit) -> Vec<(&'static str, f64)> {
    let m = KitMetrics(kit);
    let kind = request.kind();
    let mut out = vec![(
        "message",
        // LucideIcon's implicit 18 px, not its 22 px width, sizes the row.
        m.wrapped(&message(request), 14.0, 400, 370.0 + QT_SLACK)
            .max(crate::form_layout::ICON),
    )];
    if kind == "permission" {
        out.push((
            "note",
            m.wrapped(&tr(request, PERMISSION_NOTE), 12.0, 400, 400.0 + QT_SLACK),
        ));
    }
    if kind == "text" {
        out.push(("text", m.field().1));
    }
    if picks_path(request) {
        out.push((
            "path",
            m.field().1.max(m.button(&tr(request, "Browse..."), "").1),
        ));
    }
    if kind == "choice" {
        out.push(("choices", (request.options.len() as f64 * 34.0).min(240.0)));
    }
    out.push(("buttons", m.button("OK", "").1));
    out
}

/// The window's size for the request, before it opens.
fn window_size(request: &Request, kit: &Kit) -> (f64, f64) {
    match request.kind() {
        "tooltip" => {
            let (w, h) = tooltip_text(request, kit);
            ((w + 24.0).min(480.0), h + 16.0)
        }
        "menu" => (
            260.0,
            (request.options.len() as f64 * 30.0 + 8.0).min(400.0),
        ),
        "window" => {
            crate::form_layout::form_window_size(&Form::new(request.clone()), &KitMetrics(kit))
        }
        _ => {
            let parts = content_heights(request, kit);
            let h: f64 = parts.iter().map(|p| p.1).sum::<f64>() + 14.0 * (parts.len() - 1) as f64;
            (440.0, (h + 40.0).min(560.0))
        }
    }
}

/// One step of `BLOCKWORK_PROMPT_SCRIPT`, a test hook that fills the
/// dialog without input: `{"wait": ms}`, `{"set": part, "value": v}`,
/// `{"click": part}`, `{"text": s}`, `{"choose": i}`, `{"accept": true}`
/// or `{"answer": a, "text": s}`. Parts go by ID, variable name or label.
fn script() -> Vec<Value> {
    std::env::var("BLOCKWORK_PROMPT_SCRIPT")
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub struct PromptView {
    request: Request,
    kit: Rc<Kit>,
    form: Option<Entity<FormView>>,
    controls: Controls,
    focus: FocusHandle,
    current: usize,
    hovered: Option<usize>,
    answered: bool,
    was_active: bool,
    field_focused: bool,
    shown_title: String,
    shown_size: Option<(f64, f64)>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for PromptView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PromptView {
    fn new(
        request: Request,
        kit: Rc<Kit>,
        updates: mpsc::Receiver<Value>,
        parent: Parent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let kind = request.kind().to_owned();
        let shown_title = title(&request);
        let mut subscriptions = vec![];
        let form = (kind == "window").then(|| {
            let view = cx.new(|_| FormView::new(Form::new(request.clone()), kit.clone()));
            subscriptions.push(cx.subscribe(&view, |this, _, line: &FormLine, cx| {
                if this.answered {
                    return;
                }
                emit(&line.0);
                if is_final(&line.0) {
                    this.answered = true;
                    cx.quit();
                }
            }));
            view
        });
        if kind == "tooltip" {
            crate::overlay_window::ignore_pointer(window);
        }
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.was_active = true;
            } else if this.request.kind() == "menu" && this.was_active {
                this.answer("cancel", "", cx);
            }
        }));
        let handle = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = handle.update(cx, |this, cx| this.close(cx));
            true
        });
        let focus = cx.focus_handle();
        if kind != "tooltip" {
            window.focus(&focus, cx);
        }
        // Layer-shell boxes take the keyboard on their own; activating one is an error.
        if !matches!(kind.as_str(), "tooltip" | "menu") {
            window.activate_window();
        }
        let tooltip_ms = request.duration_ms.unwrap_or(3000.0).max(0.0);
        let live = request.live && kind == "window";
        let mut steps = script().into_iter();
        cx.spawn_in(window, async move |this, cx| {
            let started = Instant::now();
            let mut last_check = Instant::now();
            let mut next_step = Instant::now() + Duration::from_millis(300);
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let alive = this.update_in(cx, |this, window, cx| {
                    if this.answered {
                        return;
                    }
                    if live {
                        let patches: Vec<Value> = updates.try_iter().take(16).collect();
                        if !patches.is_empty()
                            && let Some(form) = &this.form
                        {
                            let (title, size) = form.update(cx, |f, cx| {
                                f.apply(&patches, cx);
                                (f.form.window_title(), f.form.size)
                            });
                            if title != this.shown_title {
                                window.set_window_title(&title);
                                this.shown_title = title;
                            }
                            if let Some((w, h)) = size.filter(|s| Some(*s) != this.shown_size) {
                                this.shown_size = Some((w, h));
                                window.resize(gpui::size(px(w as f32), px(h as f32)));
                            }
                        }
                    }
                    if kind == "tooltip" && started.elapsed().as_secs_f64() * 1000.0 >= tooltip_ms {
                        this.answer("ok", "", cx);
                    }
                    if last_check.elapsed() >= Duration::from_millis(250) {
                        last_check = Instant::now();
                        if !parent.alive() {
                            this.answer("cancel", "", cx);
                        }
                    }
                    if Instant::now() >= next_step
                        && let Some(step) = steps.next()
                    {
                        let wait = step["wait"].as_u64().unwrap_or(0);
                        next_step = Instant::now() + Duration::from_millis(wait.max(50));
                        this.step(&step, window, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let view = Self {
            current: 0,
            hovered: None,
            controls: Controls::new(kit.clone()),
            request,
            kit,
            form,
            focus,
            answered: false,
            was_active: false,
            field_focused: false,
            shown_title,
            shown_size: None,
            _subscriptions: subscriptions,
        };
        if picks_path(&view.request) {
            // Straight to the system's picker; this window stays for typing a path.
            cx.defer_in(window, |this, _, cx| this.browse(cx));
        }
        view
    }

    fn step(&mut self, step: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let s = |k: &str| step[k].as_str().map(str::to_owned);
        if let Some(form) = self.form.clone() {
            if let Some(what) = s("set") {
                form.update(cx, |f, cx| {
                    if let Some(node) = f.find(&what) {
                        f.set(&node, step["value"].clone(), cx);
                    }
                });
            } else if let Some(what) = s("click") {
                form.update(cx, |f, cx| {
                    if let Some(node) = f.find(&what) {
                        f.click(&node, cx);
                    }
                });
            }
        }
        if let Some(text) = s("text").filter(|_| step.get("answer").is_none()) {
            self.controls.set_text("field", &text, cx);
        }
        if let Some(i) = step["choose"].as_u64() {
            self.current = i as usize;
        }
        if step["accept"].as_bool() == Some(true) {
            self.accept(window, cx);
        }
        if let Some(answer) = s("answer") {
            self.answer(&answer, &s("text").unwrap_or_default(), cx);
        }
        cx.notify();
    }

    /// `answer(button, text)`, once.
    fn answer(&mut self, button: &str, text: &str, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        if let Some(form) = self.form.clone() {
            form.update(cx, |f, cx| f.answer(button, text, cx));
            return;
        }
        self.answered = true;
        emit(&finish_line(button, text));
        cx.quit();
    }

    /// Closing the window: a message or tooltip is "ok", anything else "cancel".
    fn close(&mut self, cx: &mut Context<Self>) {
        let button = if matches!(self.request.kind(), "message" | "tooltip") {
            "ok"
        } else {
            "cancel"
        };
        self.answer(button, "", cx);
    }

    fn accept(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let kind = self.request.kind().to_owned();
        match kind.as_str() {
            "window" => {}
            "choice" | "menu" => {
                if let Some(option) = self.request.options.get(self.current).cloned() {
                    self.answer("ok", &option, cx);
                }
            }
            "text" => {
                let text = self.controls.text("field", cx).unwrap_or_default();
                self.answer("ok", &text, cx);
            }
            "file" | "folder" => {
                let text = self.controls.text("path", cx).unwrap_or_default();
                if !text.trim().is_empty() {
                    self.answer("ok", text.trim(), cx);
                }
            }
            _ => {
                let last = buttons(&self.request).last().map(|b| b.1).unwrap_or("ok");
                self.answer(last, "", cx);
            }
        }
    }

    fn browse(&mut self, cx: &mut Context<Self>) {
        let folder = self.request.kind() == "folder";
        let prompt = if self.request.message.is_empty() {
            tr(
                &self.request,
                if folder {
                    "Choose a folder"
                } else {
                    "Choose a file"
                },
            )
        } else {
            message(&self.request)
        };
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let path = path.to_string_lossy().into_owned();
                let _ = this.update(cx, |this, cx| this.answer("ok", &path, cx));
            }
        })
        .detach();
    }

    fn on_control(
        this: &mut Self,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (key, event) {
            ("field" | "path", ControlEvent::Accepted) => this.accept(window, cx),
            ("browse", ControlEvent::Clicked) => this.browse(cx),
            (k, ControlEvent::Clicked) if k.starts_with("button:") => {
                let answer = &k["button:".len()..];
                if answer == "ok" {
                    this.accept(window, cx);
                } else {
                    let answer = answer.to_owned();
                    this.answer(&answer, "", cx);
                }
            }
            _ => {}
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let kind = self.request.kind().to_owned();
        let count = self.request.options.len();
        let modifiers = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "tab" if !modifiers.control && !modifiers.alt && !modifiers.platform => {
                if modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                cx.stop_propagation();
            }
            "escape" => self.close(cx),
            "enter" if kind != "window" => self.accept(window, cx),
            "up" if matches!(kind.as_str(), "choice" | "menu") => {
                self.current = self.current.saturating_sub(1);
                cx.notify();
            }
            "down" if matches!(kind.as_str(), "choice" | "menu") && self.current + 1 < count => {
                self.current += 1;
                cx.notify();
            }
            _ => {}
        }
    }

    fn rows(
        &mut self,
        menu: bool,
        w: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let row_h = if menu { 30.0 } else { 34.0 };
        let mut list = div()
            .id(if menu { "menu" } else { "choices" })
            .role(if menu { Role::Menu } else { Role::ListBox })
            .w(px(w as f32))
            .size_full()
            .list_scroll_y(window, cx)
            .flex()
            .flex_col();
        for (i, option) in self.request.options.clone().into_iter().enumerate() {
            let current = self.current == i;
            let hovered = self.hovered == Some(i);
            let bg = if current {
                Some("selection")
            } else if hovered {
                Some(if menu { "panel" } else { "panelRaised" })
            } else {
                None
            };
            let picked = option.clone();
            let activate = option.clone();
            let view = cx.entity().downgrade();
            list = list.child(
                div()
                    .id(("option", i))
                    .role(if menu {
                        Role::MenuItem
                    } else {
                        Role::ListBoxOption
                    })
                    .aria_label(option.clone())
                    .when(!menu, |row| row.aria_selected(current))
                    .when(current, |row| row.aria_active_descendant())
                    .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                        let _ = view.update(cx, |this, cx| this.answer("ok", &activate, cx));
                    })
                    .flex_none()
                    .h(px(row_h as f32))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .rounded(px(if menu { 4.0 } else { 6.0 }))
                    .when_some(bg, |d, bg| d.bg(kit.c(bg)))
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if *over {
                            this.hovered = Some(i);
                            if menu {
                                this.current = i;
                            }
                        } else if this.hovered == Some(i) {
                            this.hovered = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                        if menu || e.click_count() >= 2 {
                            this.answer("ok", &picked, cx);
                        } else {
                            this.current = i;
                            cx.notify();
                        }
                    }))
                    .child(
                        form_view::text(&kit, option, 13.0, 400, "text")
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    ),
            );
        }
        list.into_any_element()
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let kit = self.kit.clone();
        let request = self.request.clone();
        let kind = request.kind().to_owned();
        let m = KitMetrics(&kit);
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .p(px(20.0))
            .size_full()
            .bg(kit.c("panel"));
        for (part, h) in content_heights(&request, &kit) {
            let el: AnyElement = match part {
                "message" => {
                    let (icon, tone) = match kind.as_str() {
                        "permission" => ("lock", "warning"),
                        "message" => ("message-square", "accent"),
                        _ => ("info", "accent"),
                    };
                    div()
                        .flex()
                        .gap(px(12.0))
                        .child(crate::frame::icon(&kit, icon, 18.0, tone))
                        .child(
                            form_view::text(
                                &kit,
                                qt_lines(&kit, &message(&request), 14.0, 370.0),
                                14.0,
                                400,
                                "text",
                            )
                            .whitespace_nowrap()
                            .flex_1(),
                        )
                        .into_any_element()
                }
                "note" => {
                    let note = tr(&request, PERMISSION_NOTE);
                    form_view::text(
                        &kit,
                        qt_lines(&kit, &note, 12.0, 400.0),
                        12.0,
                        400,
                        "textDim",
                    )
                    .whitespace_nowrap()
                    .into_any_element()
                }
                "text" => self.controls.get(
                    "field",
                    Control::Field(Field {
                        text: request.default.clone(),
                        enabled: true,
                        ..Default::default()
                    }),
                    (Some(400.0), None),
                    Self::on_control,
                    window,
                    cx,
                ),
                "path" => {
                    let browse = tr(&request, "Browse...");
                    let (bw, _) = m.button(&browse, "");
                    let placeholder = tr(
                        &request,
                        if kind == "folder" {
                            "Folder path"
                        } else {
                            "File path"
                        },
                    );
                    let field = self.controls.get(
                        "path",
                        Control::Field(Field {
                            placeholder_text: placeholder,
                            enabled: true,
                            ..Default::default()
                        }),
                        (Some(400.0 - 8.0 - bw), None),
                        Self::on_control,
                        window,
                        cx,
                    );
                    let button = self.controls.get(
                        "browse",
                        Control::Button(form_view::button(&browse, "")),
                        (None, None),
                        Self::on_control,
                        window,
                        cx,
                    );
                    div()
                        .flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(field)
                        .child(button)
                        .into_any_element()
                }
                "choices" => self.rows(false, 400.0, window, cx),
                _ => {
                    let mut row = div().flex().justify_end().gap(px(8.0));
                    for (label, answer, primary) in buttons(&request) {
                        let mut spec = form_view::button(&label, "");
                        spec.primary = primary;
                        row = row.child(self.controls.get(
                            &format!("button:{answer}"),
                            Control::Button(spec),
                            (None, None),
                            Self::on_control,
                            window,
                            cx,
                        ));
                    }
                    row.into_any_element()
                }
            };
            col = col.child(div().flex_none().h(px(h as f32)).child(el));
        }
        col.into_any_element()
    }
}

impl Render for PromptView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.kit.clone();
        let kind = self.request.kind().to_owned();
        self.controls.begin();
        let body: AnyElement = match kind.as_str() {
            "window" => self.form.clone().unwrap().into_any_element(),
            "tooltip" | "menu" => {
                let inner: AnyElement = if kind == "tooltip" {
                    let (w, _) = tooltip_text(&self.request, &kit);
                    // Absolute children sit inside the 1 px border; Qt's x: 12, y: 8 count it.
                    div()
                        .absolute()
                        .left(px(11.0))
                        .top(px(7.0))
                        .w(px(w as f32 + 1.0))
                        .child(form_view::text(
                            &kit,
                            message(&self.request),
                            13.0,
                            400,
                            "text",
                        ))
                        .into_any_element()
                } else {
                    div()
                        .absolute()
                        .inset(px(3.0))
                        .child(self.rows(true, 252.0, window, cx))
                        .into_any_element()
                };
                div()
                    .size_full()
                    .bg(kit.c("panel"))
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(kit.c("border"))
                            .bg(kit.c("panelRaised"))
                            .child(inner),
                    )
                    .into_any_element()
            }
            _ => self.content(window, cx),
        };
        self.controls.end();
        if kind == "text" && !self.field_focused {
            self.field_focused = true;
            self.controls.focus("field", window, cx);
        }
        div()
            .id("prompt")
            .role(Role::Group)
            .track_focus(&self.focus)
            .key_context("BlockworkPrompt")
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .bg(kit.c("panel"))
            .font_family(blockstitch_gpui::FONT_FAMILY)
            .child(body)
    }
}

impl Render for FormView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((width, height)) = self.preview_size {
            return self.render_preview(width, height, window, cx);
        }
        let s = window.viewport_size();
        self.render_form(
            f64::from(f32::from(s.width)),
            f64::from(f32::from(s.height)),
            window,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(v: Value) -> Request {
        Request::parse(&v.to_string())
    }

    #[test]
    fn lines_break_where_measured() {
        assert_eq!(break_lines("may do in its", vec![7]), "may do\nin its");
        assert_eq!(break_lines("one\ntwo three", vec![4, 8]), "one\ntwo\nthree");
        assert_eq!(break_lines("plain", vec![]), "plain");
    }

    #[test]
    fn permission_questions_name_the_macro() {
        let r = request(json!({"kind": "permission", "title": "", "message": "raw",
            "subject": "Clicker", "ability": "network"}));
        assert_eq!(message(&r), "\"Clicker\" wants to go online.");
        assert_eq!(title(&r), "Blockwork permission");
        let r =
            request(json!({"kind": "permission", "title": "", "message": "raw", "ability": "x"}));
        assert_eq!(message(&r), "raw");
    }

    #[test]
    fn each_kind_has_qts_buttons() {
        let answers = |kind: &str| {
            buttons(&request(json!({"kind": kind, "title": "", "message": ""})))
                .iter()
                .map(|b| b.1)
                .collect::<Vec<_>>()
        };
        assert_eq!(answers("confirm"), ["no", "yes"]);
        assert_eq!(answers("text"), ["cancel", "ok"]);
        assert_eq!(answers("permission"), ["deny", "once", "always"]);
        assert_eq!(answers("message"), ["ok"]);
        assert_eq!(answers(""), ["ok"]);
        assert_eq!(title(&request(json!({"kind": "text"}))), "Blockwork");
    }
}
