mod editor;

use std::{rc::Rc, sync::Arc};

use blockstitch_gpui::{FONT_FAMILY, canvas::StitchCanvas, color, controls::Kit, load_fonts};
use blockstitch_view::{menus::MenuSetup, paint::theme};
use blockwork_client::{
    daemon::{self, Event, EventSink, Request},
    state::StateDto,
};
use gpui::{
    App, Bounds, Context, CursorStyle, Entity, FontWeight, Render, SharedString, Subscription,
    TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowOptions, div, prelude::*, px,
    size,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

const SIDEBAR: f32 = 232.0;
const HEADER: f32 = 50.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Editor,
    Settings,
}

struct Shell {
    page: Page,
    requests: UnboundedSender<Request>,
    next_request: u64,
    state: Option<StateDto>,
    status: Option<String>,
    dark: bool,
    canvas: Option<Entity<StitchCanvas>>,
    canvas_events: Option<Subscription>,
    record: Value,
}

impl Shell {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (requests, receiver) = tokio::sync::mpsc::unbounded_channel();
        let (events, events_rx) = std::sync::mpsc::channel();
        let (wake, wake_rx) = async_channel::bounded(1);
        daemon::spawn(
            receiver,
            EventSink::new(
                events,
                Arc::new(move || {
                    let _ = wake.try_send(());
                }),
            ),
        );
        cx.spawn_in(window, async move |shell, cx| {
            while wake_rx.recv().await.is_ok() {
                if shell
                    .update_in(cx, |shell, window, cx| {
                        for event in events_rx.try_iter() {
                            shell.receive(event, window, cx);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            page: Page::Editor,
            requests,
            next_request: 0,
            state: None,
            status: Some("Connecting to Blockwork…".into()),
            dark: system_dark(window),
            canvas: None,
            canvas_events: None,
            record: Value::Null,
        }
    }

    fn request(&mut self, command: &str, args: Value, cx: &mut Context<Self>) {
        self.next_request += 1;
        self.status = None;
        if self
            .requests
            .send(Request::Call {
                command: command.into(),
                args,
                key: format!("gpui-{}", self.next_request),
            })
            .is_err()
        {
            self.status = Some("Could not reach the Blockwork daemon".into());
        }
        cx.notify();
    }

    fn receive(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Connected => self.status = None,
            Event::State(state) => match state.decode() {
                Ok(state) => self.apply_state(state, window, cx),
                Err(error) => {
                    self.status = Some(format!("Could not read Blockwork state. {error}"))
                }
            },
            Event::Error(error) => self.status = Some(error),
            Event::Focus => window.activate_window(),
            Event::Quit if self.state.is_some() => window.remove_window(),
            Event::Quit => {
                self.state = None;
                self.canvas = None;
                self.canvas_events = None;
                self.record = Value::Null;
            }
            Event::Reply(reply) => {
                if let Some(error) = reply.error {
                    self.status = Some(error);
                }
            }
            _ => {}
        }
    }

    fn apply_state(&mut self, state: StateDto, window: &Window, cx: &mut Context<Self>) {
        let dark = match state.color_scheme.as_str() {
            "light" => false,
            "dark" => true,
            _ => system_dark(window),
        };
        let record = match serde_json::to_value(&state.current_macro) {
            Ok(record) => record,
            Err(error) => {
                self.status = Some(error.to_string());
                return;
            }
        };
        let locale_or_options_changed = self.state.as_ref().is_some_and(|old| {
            old.language != state.language
                || old.secret_names != state.secret_names
                || !old
                    .globals
                    .iter()
                    .map(|entry| &entry.name)
                    .eq(state.globals.iter().map(|entry| &entry.name))
        });
        let different_macro = self.record["id"] != record["id"];
        if record.is_null() {
            self.canvas = None;
            self.canvas_events = None;
        } else if self.canvas.is_none() || dark != self.dark || locale_or_options_changed {
            match editor::document(&record) {
                Ok(document) => {
                    let globals = state
                        .globals
                        .iter()
                        .map(|entry| entry.name.clone())
                        .collect::<Vec<_>>();
                    let registry = Rc::new(editor::registry(
                        &state.language,
                        &globals,
                        &state.secret_names,
                    ));
                    let viewport = window.viewport_size();
                    let width = f64::from(viewport.width) - f64::from(SIDEBAR);
                    let height = f64::from(viewport.height) - f64::from(HEADER);
                    let canvas = cx.new(|cx| {
                        let mut canvas = StitchCanvas::new(
                            Rc::new(Kit::new(cx, dark, None, vec![])),
                            registry,
                            document,
                            (width.max(0.0), height.max(0.0)),
                            (width / 2.0, height / 2.0),
                            cx,
                        );
                        canvas.set_duration_scale(state.animation_speed);
                        canvas.set_menu_setup(MenuSetup {
                            offer_clear: false,
                            ..Default::default()
                        });
                        canvas
                    });
                    self.canvas_events = Some(cx.subscribe(&canvas, |shell, _, event, cx| {
                        if let Some((command, args)) = editor::command(event) {
                            shell.request(command, args, cx);
                        }
                    }));
                    self.canvas = Some(canvas);
                }
                Err(error) => self.status = Some(error.to_string()),
            }
        } else if self.record != record
            && let Some(canvas) = &self.canvas
        {
            match editor::document(&record) {
                Ok(document) => canvas.update(cx, |canvas, cx| {
                    if different_macro {
                        canvas.switch_document(document, cx);
                    } else {
                        canvas.set_document(document);
                        cx.notify();
                    }
                }),
                Err(error) => self.status = Some(error.to_string()),
            }
        }
        if let Some(canvas) = &self.canvas {
            canvas.update(cx, |canvas, _| {
                let locked = state.recording_phase.phase != "Idle";
                canvas.set_block_settings_locked(locked);
                if self
                    .state
                    .as_ref()
                    .is_none_or(|old| old.animation_speed != state.animation_speed)
                {
                    canvas.set_duration_scale(state.animation_speed);
                }
            });
        }
        self.record = record;
        self.dark = dark;
        self.state = Some(state);
    }

    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    fn setting(&self) -> &str {
        self.state
            .as_ref()
            .map_or("", |state| state.color_scheme.as_str())
    }

    fn editor_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut sidebar = div()
            .id("macro-list")
            .w(px(SIDEBAR))
            .flex_none()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(token("border", self.dark))
            .bg(token("panel", self.dark))
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .px_2()
                    .py_1()
                    .child("Macros"),
            );
        if let Some(state) = &self.state {
            for entry in &state.library {
                let id = entry.id.clone();
                let selected = self.record["id"] == id;
                let caption = if entry.folder.is_empty() {
                    entry.name.clone()
                } else {
                    format!("{} / {}", entry.folder, entry.name)
                };
                sidebar = sidebar.child(
                    button(format!("macro-{id}"), caption, selected, self.dark).on_click(
                        cx.listener(move |shell, _, _, cx| {
                            shell.request("select_macro_by_id", json!({"id":id}), cx);
                        }),
                    ),
                );
            }
        }
        let mut main = div().flex_1().min_w_0().min_h_0().flex().flex_col();
        if let Some(canvas) = &self.canvas {
            main = main.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(canvas.clone()),
            );
            main = main.child(self.activity());
        } else if self.state.is_some() {
            main = main.child(div().p_5().child("Select a macro to open its editor."));
        }
        div().flex_1().min_h_0().flex().child(sidebar).child(main)
    }

    fn activity(&self) -> gpui::Stateful<gpui::Div> {
        let mut activity = div()
            .id("activity")
            .h(px(144.0))
            .flex_none()
            .overflow_y_scroll()
            .border_t_1()
            .border_color(token("border", self.dark))
            .bg(token("panel", self.dark))
            .px_4()
            .py_2()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Activity"));
        let mut entries = self
            .state
            .iter()
            .flat_map(|state| state.run_log.iter().rev())
            .filter(|entry| self.record["id"] == entry.macro_id || entry.macro_id.is_empty())
            .peekable();
        if entries.peek().is_none() {
            activity = activity.child(
                div()
                    .text_color(token("textDim", self.dark))
                    .child("No activity yet"),
            );
        }
        for entry in entries {
            activity = activity.child(
                div()
                    .py_1()
                    .child(format!("{} · {}", entry.source, entry.message)),
            );
        }
        activity
    }

    fn settings_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut choices = div().flex().gap_2();
        for (label, value) in [("System", ""), ("Light", "light"), ("Dark", "dark")] {
            let selected = self.setting() == value;
            let choice = button(label, label, selected, self.dark);
            choices = choices.child(if self.state.is_some() {
                choice.on_click(cx.listener(move |shell, _, _, cx| {
                    shell.request("set_color_scheme", json!({"scheme":value}), cx);
                }))
            } else {
                choice
            });
        }
        div()
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Appearance"),
            )
            .child("Color scheme")
            .child(choices)
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(canvas) = &self.canvas {
            let viewport = window.viewport_size();
            let status = if self.status.is_some() { 34.0 } else { 0.0 };
            let width = (f64::from(viewport.width) - f64::from(SIDEBAR)).max(0.0);
            let height = (f64::from(viewport.height) - f64::from(HEADER) - 144.0 - status).max(0.0);
            canvas.update(cx, |canvas, _| canvas.set_size((width, height)));
        }
        let mut header = div()
            .h(px(HEADER))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .border_b_1()
            .border_color(token("border", self.dark))
            .bg(token("panel", self.dark))
            .child(
                div()
                    .pr_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Blockwork"),
            )
            .child(
                button("editor", "Editor", self.page == Page::Editor, self.dark)
                    .on_click(cx.listener(|shell, _, _, cx| shell.navigate(Page::Editor, cx))),
            )
            .child(
                button(
                    "settings",
                    "Settings",
                    self.page == Page::Settings,
                    self.dark,
                )
                .on_click(cx.listener(|shell, _, _, cx| shell.navigate(Page::Settings, cx))),
            )
            .child(div().flex_1());
        if self.page == Page::Editor
            && let Some(name) = self.record["name"].as_str()
        {
            let name = name.to_owned();
            header = header
                .child(div().truncate().child(name.clone()))
                .child(button("run", "Run", false, self.dark).on_click(
                    cx.listener(|shell, _, _, cx| shell.request("run_macro", json!({}), cx)),
                ))
                .child(
                    button("stop", "Stop", false, self.dark).on_click(cx.listener(
                        move |shell, _, _, cx| {
                            shell.request("stop_macro_named", json!({"name":name}), cx)
                        },
                    )),
                );
        }
        let content = match self.page {
            Page::Editor => self.editor_page(cx),
            Page::Settings => self.settings_page(cx),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(token("window", self.dark))
            .text_color(token("text", self.dark))
            .text_size(px(13.0))
            .font_family(FONT_FAMILY)
            .child(header)
            .when_some(self.status.clone(), |view, status| {
                view.child(
                    div()
                        .h(px(34.0))
                        .flex_none()
                        .px_3()
                        .py_2()
                        .truncate()
                        .child(status),
                )
            })
            .child(content)
    }
}

fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    dark: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .px_3()
        .py_1()
        .rounded(px(6.0))
        .truncate()
        .cursor(CursorStyle::PointingHand)
        .bg(token(if selected { "panelRaised" } else { "panel" }, dark))
        .hover(move |style| style.bg(token("panelRaised", dark)))
        .child(label.into())
}

fn token(name: &str, dark: bool) -> gpui::Hsla {
    color(theme(name, dark), 1.0)
}

fn system_dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        load_fonts(cx).expect("could not load Blockwork fonts");
        let bounds = Bounds::centered(None, size(px(1120.0), px(720.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(640.0), px(420.0))),
                app_id: Some("com.blockworked.Blockwork.GPUI".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("Blockwork GPUI".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Shell::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
