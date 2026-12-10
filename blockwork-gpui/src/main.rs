mod editor;
mod frame;
mod settings;
mod widgets;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use blockstitch_gpui::{
    FONT_FAMILY,
    canvas::{CanvasEvent, StitchCanvas},
    controls::{ControlEvent, Kit},
    editor::StitchEditor,
    load_fonts,
    palette::StitchPalette,
};
use blockstitch_view::menus::MenuSetup;
use blockwork_client::{
    daemon::{self, Event, EventSink, Request},
    i18n::translate,
    state::StateDto,
};
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, CursorStyle, Entity, FontWeight, KeyDownEvent,
    ModifiersChangedEvent, Render, SharedString, Subscription, TitlebarOptions, Window,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions,
    div, prelude::*, px, size,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use frame::{HEADER, SHADOW};
use settings::{Block, Effect, Input, Piece, Reply, Section};
use widgets::{Widget, Widgets, button};

const SIDEBAR: f32 = 232.0;
const ACTIVITY: f32 = 144.0;
const BANNER: f32 = 40.0;
const PALETTE: f64 = 318.0;
const NAV: f32 = 190.0;

struct Shell {
    requests: UnboundedSender<Request>,
    next_request: u64,
    state: Option<StateDto>,
    /// The same state as JSON, as the Qt pages read it.
    state_json: Value,
    status: Option<String>,
    dark: bool,
    kit: Rc<Kit>,
    widgets: Widgets,
    settings: settings::Ui,
    /// Replies the settings page waits for, by request key.
    replies: HashMap<String, Reply>,
    /// Bumped on each reveal or copy so an older timer leaves a newer one alone.
    reveal_generation: u64,
    canvas: Option<Entity<StitchCanvas>>,
    editor: Option<Entity<StitchEditor>>,
    pending_palette_reply: Option<(String, u64)>,
    canvas_events: Option<Subscription>,
    record: Value,
    /// What catalog rows' `state:` conditions read.
    condition_state: Rc<RefCell<Value>>,
    /// Macros with a strand running, from the daemon's trace.
    running: Vec<String>,
    macros_open: bool,
    moving: Rc<Cell<bool>>,
    _activation: Subscription,
}

fn make_kit(cx: &App, dark: bool) -> Rc<Kit> {
    let mut kit = Kit::new(cx, dark, None, vec![]);
    kit.icons.add(
        frame::EXTRA_ICONS
            .iter()
            .map(|(name, body)| ((*name).to_owned(), (*body).to_owned())),
    );
    Rc::new(kit)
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
        // Main.qml cancels a shortcut capture, and hides shown secrets, when the window loses focus.
        let activation = cx.observe_window_activation(window, |shell, window, cx| {
            if !window.is_window_active() {
                if !shell.state_json["combo_capture"].is_null() {
                    shell.request("cancel_combo_capture", json!({}), cx);
                }
                shell.settings.token = None;
                shell.settings.key = None;
                cx.notify();
            }
        });
        let dark = system_dark(window);
        let kit = make_kit(cx, dark);
        Self {
            requests,
            next_request: 0,
            state: None,
            state_json: Value::Null,
            status: None,
            dark,
            widgets: Widgets::new(kit.clone()),
            kit,
            settings: settings::Ui::default(),
            replies: HashMap::new(),
            reveal_generation: 0,
            canvas: None,
            editor: None,
            pending_palette_reply: None,
            canvas_events: None,
            record: Value::Null,
            condition_state: Rc::default(),
            running: vec![],
            macros_open: true,
            moving: Rc::default(),
            _activation: activation,
        }
    }

    fn locale(&self) -> &str {
        self.state_json["language"].as_str().unwrap_or_default()
    }

    fn tr(&self, context: &str, source: &'static str) -> String {
        translate(self.locale(), context, source).to_owned()
    }

    fn request(&mut self, command: &str, args: Value, cx: &mut Context<Self>) {
        self.send(command, args, None, cx);
    }

    fn send(
        &mut self,
        command: &str,
        args: Value,
        landing: Option<u64>,
        cx: &mut Context<Self>,
    ) -> String {
        self.next_request += 1;
        let key = format!("gpui-{}", self.next_request);
        self.status = None;
        if self
            .requests
            .send(Request::Call {
                command: command.into(),
                args,
                key: key.clone(),
            })
            .is_err()
        {
            self.status = Some("Could not reach the Blockwork daemon: restart Blockwork".into());
            if let (Some(id), Some(canvas)) = (landing, &self.canvas) {
                canvas.update(cx, |canvas, cx| canvas.reply_to_palette_drop(id, false, cx));
            }
        } else if let Some(id) = landing {
            self.pending_palette_reply = Some((key.clone(), id));
        }
        cx.notify();
        key
    }

    fn receive(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Connected => self.status = None,
            Event::State(state) => match state.decode() {
                Ok(state) => self.apply_state(state, window, cx),
                Err(error) => {
                    self.status = Some(format!("Could not read Blockwork state: {error}"))
                }
            },
            Event::Error(error) => self.status = Some(error),
            Event::Focus => window.activate_window(),
            Event::Quit if self.state.is_some() => window.remove_window(),
            Event::Quit => {
                self.state = None;
                self.clear_editor();
                self.record = Value::Null;
            }
            Event::Trace(active) => {
                let active: Vec<Value> = serde_json::from_str(active.json()).unwrap_or_default();
                let mut running: Vec<String> = active
                    .iter()
                    .filter_map(|block| block["macro_id"].as_str().map(str::to_owned))
                    .collect();
                running.dedup();
                self.running = running;
            }
            Event::Reply(reply) => {
                if self
                    .pending_palette_reply
                    .as_ref()
                    .is_some_and(|(key, _)| *key == reply.key)
                {
                    let (_, id) = self.pending_palette_reply.take().unwrap();
                    if let Some(canvas) = &self.canvas {
                        canvas.update(cx, |canvas, cx| {
                            canvas.reply_to_palette_drop(id, reply.error.is_none(), cx)
                        });
                    }
                }
                if let Some(wanted) = self.replies.remove(&reply.key) {
                    self.settings_reply(wanted, reply.data.clone(), reply.error.clone(), cx);
                } else if let Some(error) = reply.error {
                    self.status = Some(error);
                }
            }
            _ => {}
        }
    }

    fn clear_editor(&mut self) {
        self.canvas = None;
        self.editor = None;
        self.canvas_events = None;
        self.pending_palette_reply = None;
    }

    fn apply_state(&mut self, state: StateDto, window: &mut Window, cx: &mut Context<Self>) {
        let dark = match state.color_scheme.as_str() {
            "light" => false,
            "dark" => true,
            _ => system_dark(window),
        };
        if dark != self.dark {
            self.kit = make_kit(cx, dark);
            self.widgets = Widgets::new(self.kit.clone());
        }
        let state_json = serde_json::to_value(&state).unwrap_or_default();
        let record = state_json["current_macro"].clone();
        let conditions = editor::condition_state(&state_json);
        let conditions_changed = *self.condition_state.borrow() != conditions;
        *self.condition_state.borrow_mut() = conditions;
        if state.page == "Settings" && self.state_json["page"] != "Settings" {
            self.settings.background = None;
            self.call("background_input_status", json!({}), Reply::Background, cx);
        }
        if state.combo_capture.is_none() {
            self.settings.capture_preview.clear();
        }
        self.state_json = state_json;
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
            self.clear_editor();
        } else if self.editor.is_none()
            || different_macro
            || dark != self.dark
            || locale_or_options_changed
        {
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
                        self.condition_state.clone(),
                    ));
                    let (width, height) = self.canvas_area(window);
                    let kit = Rc::new(Kit::new(cx, dark, None, vec![]));
                    let config = editor::palette_config(&registry, &record, &state.language);
                    let palette = cx.new(|cx| {
                        let mut palette =
                            StitchPalette::new(kit.clone(), registry.clone(), config, window, cx);
                        palette.set_layout(&state.palette_layout, cx);
                        palette
                    });
                    let canvas = cx.new(|cx| {
                        let mut canvas = StitchCanvas::new(
                            kit.clone(),
                            registry,
                            document,
                            (width, height),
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
                    let editor = cx.new(|cx| StitchEditor::new(kit, palette, canvas.clone(), cx));
                    self.clear_editor();
                    self.canvas_events =
                        Some(cx.subscribe(&editor, |shell, _, event: &CanvasEvent, cx| {
                            if let Some((command, args)) = editor::command(event, &shell.record) {
                                let landing = match event {
                                    CanvasEvent::Palette(_) => shell
                                        .canvas
                                        .as_ref()
                                        .and_then(|c| c.read(cx).pending_palette_drop()),
                                    _ => None,
                                };
                                shell.send(command, args, landing, cx);
                            }
                        }));
                    self.editor = Some(editor);
                    self.canvas = Some(canvas);
                }
                Err(error) => self.status = Some(error.to_string()),
            }
        } else if (self.record != record || conditions_changed)
            && let Some(canvas) = &self.canvas
        {
            match editor::document(&record) {
                Ok(document) => {
                    if let Some(editor) = &self.editor {
                        let palette = editor.read(cx).palette.clone();
                        palette.update(cx, |palette, cx| {
                            palette.config.variables.clone_from(&document.variables);
                            palette
                                .config
                                .block_definitions
                                .clone_from(&document.definitions);
                            cx.notify();
                        });
                    }
                    canvas.update(cx, |canvas, cx| {
                        canvas.set_document(document);
                        cx.notify();
                    });
                }
                Err(error) => self.status = Some(error.to_string()),
            }
        }
        let locked = state.recording_phase.phase != "Idle";
        if let Some(editor) = &self.editor {
            if self
                .state
                .as_ref()
                .is_some_and(|old| old.palette_layout != state.palette_layout)
            {
                let palette = editor.read(cx).palette.clone();
                palette.update(cx, |palette, cx| {
                    palette.set_layout(&state.palette_layout, cx)
                });
            }
            if self
                .state
                .as_ref()
                .is_none_or(|old| old.recording_phase.phase != state.recording_phase.phase)
                || different_macro
                || dark != self.dark
                || locale_or_options_changed
            {
                editor.update(cx, |editor, cx| editor.set_palette_locked(locked, cx));
            }
        }
        if let Some(canvas) = &self.canvas {
            canvas.update(cx, |canvas, _| {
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

    fn settings_page_open(&self) -> bool {
        self.state_json["page"] == "Settings"
    }

    /// The width and height left for the palette and canvas.
    fn canvas_area(&self, window: &Window) -> (f64, f64) {
        let viewport = window.viewport_size();
        let inset = if frame::client(window) && !window.is_maximized() {
            2.0 * SHADOW
        } else {
            0.0
        };
        let sidebar = if self.macros_open { SIDEBAR } else { 0.0 };
        let banners = BANNER
            * (u8::from(self.triggers_paused()) + u8::from(self.debug_shown().is_some())) as f32;
        let width = f64::from(f32::from(viewport.width) - inset - sidebar).max(0.0);
        let height =
            f64::from(f32::from(viewport.height) - inset - HEADER - ACTIVITY - banners).max(0.0);
        (width, height)
    }

    fn triggers_paused(&self) -> bool {
        self.state_json["triggers_paused"] == true
    }

    /// The debug bar's state: (paused, strands waiting) when it shows.
    fn debug_shown(&self) -> Option<(bool, Vec<Value>)> {
        let id = self.record["id"].as_str()?;
        let paused = self.state_json["paused_macros"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|m| m == id));
        let strands: Vec<Value> = self.state_json["paused_strands"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["macro_id"] == id)
            .cloned()
            .collect();
        (paused || !strands.is_empty() || self.running.iter().any(|m| m == id))
            .then_some((paused, strands))
    }

    fn call(&mut self, command: &'static str, args: Value, reply: Reply, cx: &mut Context<Self>) {
        let key = self.send(command, args, None, cx);
        self.replies.insert(key, reply);
    }

    fn settings_reply(
        &mut self,
        wanted: Reply,
        data: Option<Value>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let text = data
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match (wanted, error) {
            (Reply::Background, Some(error)) => {
                self.settings.background = Some(json!({"ready": false, "detail": error}))
            }
            (Reply::Background, None) => self.settings.background = data,
            (Reply::Refresh, Some(error)) => {
                self.settings.background = Some(json!({"ready": false, "detail": error}))
            }
            (Reply::Refresh, None) => {
                self.call("background_input_status", json!({}), Reply::Background, cx)
            }
            (Reply::Gnome, Some(error)) => self.settings.gnome_note = error,
            (Reply::Gnome, None) => {
                self.settings.gnome_note = settings::gnome_note(self.locale(), &text)
            }
            (_, Some(error)) => self.status = Some(error),
            (Reply::RevealToken, None) => {
                self.settings.token = Some(text);
                self.hide_later(Duration::from_secs(30), cx);
            }
            (Reply::RevealKey, None) => {
                self.settings.key = Some(text);
                self.hide_later(Duration::from_secs(30), cx);
            }
            (Reply::CopyToken | Reply::CopyKey | Reply::CopyExample, None) => {
                let (copied, value) = match wanted {
                    Reply::CopyToken => ("token", text),
                    Reply::CopyKey => ("key", text),
                    _ => (
                        "example",
                        settings::webhook_example(
                            &text,
                            self.state_json["webhook"]["port"].as_u64().unwrap_or(8787),
                        ),
                    ),
                };
                cx.write_to_clipboard(ClipboardItem::new_string(value));
                self.settings.copied = Some(copied);
                self.reveal_generation += 1;
                let generation = self.reveal_generation;
                cx.spawn(async move |shell, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(1500))
                        .await;
                    let _ = shell.update(cx, |shell, cx| {
                        if shell.reveal_generation == generation {
                            shell.settings.copied = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// Hides a shown token or key after `after` unless shown again since.
    fn hide_later(&mut self, after: Duration, cx: &mut Context<Self>) {
        self.reveal_generation += 1;
        let generation = self.reveal_generation;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(after).await;
            let _ = shell.update(cx, |shell, cx| {
                if shell.reveal_generation == generation {
                    shell.settings.token = None;
                    shell.settings.key = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn control_event(
        &mut self,
        key: &str,
        event: &ControlEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(command) = key.strip_prefix("header:") {
            if *event == ControlEvent::Clicked {
                self.header_action(command, cx);
            }
            return;
        }
        let input = match event {
            ControlEvent::Clicked => Input::Click,
            ControlEvent::Toggled(on) => Input::Toggle(*on),
            ControlEvent::Selected(i) => Input::Pick(*i),
            ControlEvent::Moved(v) => Input::Slide(*v),
            ControlEvent::Edited(text) => {
                self.settings.fields.insert(key.to_owned(), text.clone());
                cx.notify();
                return;
            }
            ControlEvent::Accepted | ControlEvent::EditingFinished => {
                let Some(text) = self.widgets.text(key, cx) else {
                    return;
                };
                Input::Finished(text)
            }
            _ => return,
        };
        for effect in settings::action(key, input, &self.state_json, &self.settings) {
            match effect {
                Effect::Send(command, args) => self.request(command, args, cx),
                Effect::Call(command, args, reply) => self.call(command, args, reply, cx),
                Effect::Reset => self.widgets.reset(key),
                Effect::ConfirmCanary(on) => self.settings.confirm_canary = on,
                Effect::HideToken => self.settings.token = None,
                Effect::HideKey => self.settings.key = None,
                Effect::ClearBackground => self.settings.background = None,
                Effect::OpenUrl(url) => cx.open_url(&url),
                Effect::ClearField(field) => {
                    self.settings.fields.remove(field);
                    self.widgets.reset(field);
                }
            }
        }
        cx.notify();
    }

    fn header_action(&mut self, action: &str, cx: &mut Context<Self>) {
        match action {
            "library" => {
                self.macros_open = !self.macros_open;
                cx.notify();
            }
            "run" => self.request("run_macro", json!({}), cx),
            "undo" | "redo" | "save_macro" | "open_settings" | "close_settings"
            | "resume_triggers" => self.request(action, json!({}), cx),
            "pause" | "resume" | "step" | "stop" => {
                self.request("debug_action", json!({"action": action}), cx)
            }
            _ => {}
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.state_json["combo_capture"].is_null() || event.is_held {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.request("cancel_combo_capture", json!({}), cx);
        } else if let Some(code) = settings::web_code(key) {
            let modifiers = settings::modifier_bits(&event.keystroke.modifiers);
            self.request(
                "combo_capture_event",
                json!({"code": code, "modifiers": modifiers}),
                cx,
            );
        }
        self.settings.capture_preview.clear();
        cx.stop_propagation();
    }

    fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.state_json["combo_capture"].is_null() {
            self.settings.capture_preview = settings::capture_preview(&event.modifiers);
            cx.notify();
        }
    }

    fn widget(
        &mut self,
        key: &str,
        widget: Widget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.widgets
            .get(key, widget, Self::control_event, window, cx)
    }

    fn header_button(
        &mut self,
        key: &str,
        spec: widgets::ButtonSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.widget(&format!("header:{key}"), Widget::Button(spec), window, cx)
    }

    /// PageHeader.qml: logo, the page's controls, then the window buttons.
    fn page_header(&self, controls: Vec<AnyElement>, window: &Window) -> AnyElement {
        let kit = &self.kit;
        let bar = div()
            .id("title-bar")
            .h(px(HEADER))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .bg(kit.c("field"))
            .rounded_t(frame::corner(window))
            .border_b_1()
            .border_color(kit.c("borderSoft"))
            .child(frame::logo())
            .children(controls)
            .when(frame::client(window), |bar| {
                bar.child(div().w(px(0.0)))
                    .child(frame::window_buttons(kit, window))
            });
        frame::title_bar(bar, self.moving.clone()).into_any_element()
    }

    fn editor_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let kit = self.kit.clone();
        let t = |s| translate(self.locale(), "EditorPage", s).to_owned();
        let name = match self.record["name"].as_str() {
            Some(name) => {
                let folder = self.record["settings"]["folder"]
                    .as_str()
                    .unwrap_or_default();
                if folder.is_empty() {
                    name.to_owned()
                } else {
                    format!("{folder} / {name}")
                }
            }
            None => t("Choose a macro"),
        };
        let viewport = f32::from(window.viewport_size().width);
        let library = div()
            .id("header-library")
            .h(px(34.0))
            .w(px((viewport * 0.2).clamp(110.0, 240.0)))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(7.0))
            .pl(px(10.0))
            .pr(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(kit.c(if self.macros_open { "accent" } else { "border" }))
            .bg(kit.c("panelRaised"))
            .hover(|s| s.bg(kit.c("hover")))
            .cursor(CursorStyle::PointingHand)
            .on_click(cx.listener(|shell, _, _, cx| shell.header_action("library", cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(kit.c(if self.record.is_null() {
                        "textDim"
                    } else {
                        "text"
                    }))
                    .child(name),
            )
            .child(frame::icon(&kit, "chevron-down", 14.0, "textDim"))
            .into_any_element();
        let selected = !self.state_json["macro_selected"].is_null();
        let has_macro = !self.record.is_null();
        let accent = kit.painter().c("accent");
        let run = self.header_button(
            "run",
            button(t("Run"))
                .icon("play")
                .filled(accent)
                .size(Some(76.0), 34.0)
                .enabled(selected),
            window,
            cx,
        );
        let icon_button =
            |icon: &str, on: bool| button("").icon(icon).size(Some(34.0), 34.0).enabled(on);
        let undo = self.header_button(
            "undo",
            icon_button("undo", self.state_json["can_undo"] == true),
            window,
            cx,
        );
        let redo = self.header_button(
            "redo",
            icon_button("redo", self.state_json["can_redo"] == true),
            window,
            cx,
        );
        let save = self.header_button("save_macro", icon_button("save", has_macro), window, cx);
        let settings =
            self.header_button("open_settings", icon_button("settings", true), window, cx);
        self.page_header(
            vec![
                library,
                div().flex_1().into_any_element(),
                run,
                div().flex_1().into_any_element(),
                undo,
                redo,
                save,
                settings,
            ],
            window,
        )
    }

    fn banners(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let kit = self.kit.clone();
        let mut out = vec![];
        let banner = |background: &str, border: &str| {
            div()
                .h(px(BANNER))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.0))
                .pl(px(14.0))
                .pr(px(10.0))
                .bg(kit.c(background))
                .border_1()
                .border_color(kit.c(border))
        };
        if self.triggers_paused() {
            let resume = self.header_button(
                "resume_triggers",
                button(self.tr("EditorPage", "Resume triggers")).size(None, 28.0),
                window,
                cx,
            );
            out.push(
                banner("warningBackground", "warningBorder")
                    .child(frame::icon(&kit, "pause", 16.0, "warning"))
                    .child(div().flex_1().truncate().child(self.tr(
                        "EditorPage",
                        "Emergency stop: triggers are paused until you resume them.",
                    )))
                    .child(resume)
                    .into_any_element(),
            );
        }
        if let Some((paused, strands)) = self.debug_shown() {
            let text = match strands.first() {
                Some(strand) => {
                    let block = strand["block_id"].as_str().unwrap_or_default();
                    let label = find_instruction(&self.record["strands"], block)
                        .and_then(|i| i["type"].as_str())
                        .unwrap_or(block)
                        .to_owned();
                    self.tr("EditorPage", "Paused before \"%1\"")
                        .replace("%1", &label)
                }
                None if paused => self.tr("EditorPage", "Pausing at the next block..."),
                None => self.tr("EditorPage", "Running"),
            };
            let mut buttons = vec![];
            let small = |text: String, icon: &str| button(text).icon(icon).size(None, 28.0);
            if paused {
                buttons.push(self.header_button(
                    "resume",
                    small(self.tr("EditorPage", "Resume"), "play"),
                    window,
                    cx,
                ));
                buttons.push(
                    self.header_button(
                        "step",
                        small(self.tr("EditorPage", "Step"), "step-forward")
                            .enabled(!strands.is_empty()),
                        window,
                        cx,
                    ),
                );
            } else {
                buttons.push(self.header_button(
                    "pause",
                    small(self.tr("EditorPage", "Pause"), "pause"),
                    window,
                    cx,
                ));
            }
            buttons.push(self.header_button(
                "stop",
                small(self.tr("EditorPage", "Stop"), "square").danger(),
                window,
                cx,
            ));
            let (background, border) = if paused {
                ("warningBackground", "warningBorder")
            } else {
                ("successBackground", "successBorder")
            };
            out.push(
                banner(background, border)
                    .gap(px(8.0))
                    .child(frame::icon(
                        &kit,
                        if paused { "pause" } else { "play" },
                        16.0,
                        if paused { "warning" } else { "running" },
                    ))
                    .child(div().flex_1().truncate().child(text))
                    .children(buttons)
                    .into_any_element(),
            );
        }
        out
    }

    fn editor_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let kit = self.kit.clone();
        let header = self.editor_header(window, cx);
        let banners = self.banners(window, cx);
        let mut sidebar = div()
            .id("macro-list")
            .rounded_bl(frame::corner(window))
            .w(px(SIDEBAR))
            .flex_none()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(kit.c("borderSoft"))
            .bg(kit.c("panel"))
            .p_3()
            .flex()
            .flex_col()
            .gap_1();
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
                    list_row(format!("macro-{id}"), caption, selected, &kit).on_click(cx.listener(
                        move |shell, _, _, cx| {
                            shell.request("select_macro_by_id", json!({"id":id}), cx);
                        },
                    )),
                );
            }
        }
        let mut main = div().flex_1().min_w_0().min_h_0().flex().flex_col();
        if let Some(editor) = &self.editor {
            main = main.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(editor.clone()),
            );
            main = main.child(self.activity(frame::corner(window), !self.macros_open));
        } else if self.state.is_some() {
            main = main.child(
                div()
                    .p_5()
                    .text_color(kit.c("textDim"))
                    .child(self.tr("EditorPage", "Choose a macro")),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .children(banners)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(self.macros_open, |d| d.child(sidebar))
                    .child(main),
            )
    }

    fn activity(&self, corner: gpui::Pixels, left_corner: bool) -> gpui::Stateful<gpui::Div> {
        let kit = &self.kit;
        let mut activity = div()
            .id("activity")
            .rounded_br(corner)
            .when(left_corner, |d| d.rounded_bl(corner))
            .h(px(ACTIVITY))
            .flex_none()
            .overflow_y_scroll()
            .border_t_1()
            .border_color(kit.c("borderSoft"))
            .bg(kit.c("panel"))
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
            activity = activity.child(div().text_color(kit.c("textDim")).child("No activity yet"));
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

    fn settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "SettingsPage", s).to_owned();
        let back = self.header_button(
            "close_settings",
            button(t("Back")).icon("arrow-left").size(None, 34.0),
            window,
            cx,
        );
        let header = self.page_header(
            vec![
                back,
                div()
                    .text_size(px(17.0))
                    .font_weight(FontWeight::BOLD)
                    .child(t("Settings"))
                    .into_any_element(),
                div().flex_1().into_any_element(),
            ],
            window,
        );
        let mut nav = div()
            .rounded_bl(frame::corner(window))
            .w(px(NAV))
            .flex_none()
            .h_full()
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .bg(kit.c("panel"))
            .border_r_1()
            .border_color(kit.c("borderSoft"));
        for (tab, name, icon) in settings::TABS {
            let on = self.settings.tab == tab;
            nav = nav.child(
                div()
                    .id(name)
                    .h(px(38.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .pl(px(12.0))
                    .rounded(px(6.0))
                    .cursor(CursorStyle::PointingHand)
                    .when(on, |d| d.bg(kit.c("panelRaised")))
                    .when(!on, |d| d.hover(|s| s.bg(kit.c("field"))))
                    .text_size(px(14.0))
                    .text_color(kit.c(if on { "text" } else { "textDim" }))
                    .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(frame::icon(
                        &kit,
                        icon,
                        16.0,
                        if on { "accent" } else { "textDim" },
                    ))
                    .child(t(name))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.settings.tab = tab;
                        shell.settings.token = None;
                        shell.settings.key = None;
                        cx.notify();
                    })),
            );
        }
        let sections = settings::sections(&self.state_json, &self.settings);
        let title = settings::TABS
            .iter()
            .find(|(tab, ..)| *tab == self.settings.tab)
            .map(|(_, name, _)| t(name))
            .unwrap_or_default();
        let (width, _) = self.canvas_area(window);
        let columns = if width + f64::from(SIDEBAR) - f64::from(NAV) - 56.0 >= 1120.0 {
            2
        } else {
            1
        };
        let mut grid = div().w_full().flex().gap(px(20.0)).items_start();
        let mut column_items: Vec<Vec<AnyElement>> = (0..columns).map(|_| vec![]).collect();
        for (i, section) in sections.into_iter().enumerate() {
            let element = self.section(section, window, cx);
            column_items[i % columns].push(element);
        }
        for items in column_items {
            grid = grid.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .children(items),
            );
        }
        let page = div()
            .id("settings-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .px(px(28.0))
            .py(px(24.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(grid);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h_0().flex().child(nav).child(page))
    }

    fn pieces(
        &mut self,
        pieces: Vec<Piece>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let kit = self.kit.clone();
        pieces
            .into_iter()
            .map(|piece| match piece {
                Piece::Control(key, widget) => self.widget(&key, widget, window, cx),
                Piece::Status(text, tone) => div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(kit.c(tone))
                    .child(div().size(px(8.0)).rounded(px(4.0)).bg(kit.c(tone)))
                    .child(text)
                    .into_any_element(),
                Piece::Text(text, tone) => div()
                    .mr(px(4.0))
                    .text_size(px(12.0))
                    .text_color(kit.c(tone))
                    .child(text)
                    .into_any_element(),
                Piece::Gap(width) => div().w(px(width as f32)).flex_none().into_any_element(),
                Piece::Scale(labels, width) => {
                    let [first, middle, last] =
                        [0, 1, 2].map(|i| labels.get(i).cloned().unwrap_or_default());
                    div()
                        .w(px(width as f32))
                        .flex()
                        .justify_between()
                        .text_size(px(11.0))
                        .text_color(kit.c("textDim"))
                        .child(first)
                        .child(middle)
                        .child(last)
                        .into_any_element()
                }
            })
            .collect()
    }

    /// SettingsSection and its rows.
    fn section(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let mut body = div()
            .w_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .rounded(px(10.0))
            .bg(kit.c("panel"))
            .border_1()
            .border_color(kit.c("borderSoft"));
        if !section.title.is_empty() {
            body = body.child(
                div()
                    .pb(px(8.0))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .child(section.title),
            );
        }
        let mut first = true;
        for block in section.blocks {
            let element = match block {
                Block::Row {
                    title,
                    detail,
                    pieces,
                } => {
                    // A slider stacks its scale under it.
                    let stacked = pieces.len() == 2 && matches!(pieces[1], Piece::Scale(..));
                    let mut pieces = self.pieces(pieces, window, cx);
                    let controls = if stacked {
                        let scale = pieces.pop().unwrap();
                        let slider = pieces.pop().unwrap();
                        vec![
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(slider)
                                .child(scale)
                                .into_any_element(),
                        ]
                    } else {
                        pieces
                    };
                    let row = div()
                        .w_full()
                        .py(px(14.0))
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .when(!first, |d| d.border_t_1().border_color(kit.c("borderSoft")))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(120.0))
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(title),
                                )
                                .when(!detail.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(kit.c("textDim"))
                                            .child(detail),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(8.0))
                                .children(controls),
                        );
                    first = false;
                    row.into_any_element()
                }
                Block::Item {
                    icon,
                    title,
                    detail,
                    detail_tone,
                    mono,
                    pieces,
                } => {
                    let pieces = self.pieces(pieces, window, cx);
                    let text = div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .when(!title.is_empty(), |d| {
                            d.child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                        })
                        .when(!detail.is_empty(), |d| {
                            d.child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(kit.c(detail_tone))
                                    .when(mono, |d| d.font_family("monospace"))
                                    .child(detail),
                            )
                        });
                    div()
                        .w_full()
                        .pl(px(12.0))
                        .pb(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .when_some(icon, |d, (name, tone)| {
                            d.child(frame::icon(&kit, name, 14.0, tone))
                        })
                        .child(text)
                        .children(pieces)
                        .into_any_element()
                }
                Block::Caption(text) => div()
                    .pt(px(18.0))
                    .pb(px(8.0))
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(text)
                    .into_any_element(),
                Block::Pieces(pieces) => {
                    let pieces = self.pieces(pieces, window, cx);
                    div()
                        .w_full()
                        .pt(px(8.0))
                        .pb(px(8.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .children(pieces)
                        .into_any_element()
                }
                Block::Note(text) => div()
                    .pl(px(12.0))
                    .pb(px(8.0))
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(text)
                    .into_any_element(),
                Block::Rule => div()
                    .mt(px(8.0))
                    .h(px(1.0))
                    .w_full()
                    .bg(kit.c("borderSoft"))
                    .into_any_element(),
                Block::Confirm { text, pieces } => {
                    let pieces = self.pieces(pieces, window, cx);
                    div()
                        .mb(px(8.0))
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .rounded(px(6.0))
                        .bg(kit.c("warningBackground"))
                        .border_1()
                        .border_color(kit.c("warningBorder"))
                        .child(text)
                        .child(div().flex().justify_end().gap(px(8.0)).children(pieces))
                        .into_any_element()
                }
            };
            body = body.child(element);
        }
        body.into_any_element()
    }
}

/// Finds an instruction by id anywhere in the strands.
fn find_instruction<'a>(strands: &'a Value, id: &str) -> Option<&'a Value> {
    fn walk<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
        for item in list.as_array()? {
            if item["id"] == id {
                return Some(item);
            }
            for key in ["body", "then_body", "else_body", "catch_body"] {
                if let Some(found) = walk(&item[key], id) {
                    return Some(found);
                }
            }
            for branch in item["branches"].as_array().into_iter().flatten() {
                if let Some(found) = walk(branch, id) {
                    return Some(found);
                }
            }
        }
        None
    }
    strands
        .as_array()?
        .iter()
        .find_map(|strand| walk(&strand["instructions"], id))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.widgets.begin();
        if !self.settings_page_open()
            && let (Some(canvas), Some(editor)) = (&self.canvas, &self.editor)
        {
            let (available, height) = self.canvas_area(window);
            let palette = editor.read(cx).palette.clone();
            let width = palette.read(cx).wanted_width(PALETTE.min(available / 2.0));
            palette.update(cx, |palette, _| {
                palette.state.width = width;
                palette.state.height = height;
            });
            canvas.update(cx, |canvas, _| {
                canvas.set_size(((available - width).max(0.0), height))
            });
        }
        let kit = self.kit.clone();
        let content = if self.state.is_none() {
            let header = self.page_header(vec![div().flex_1().into_any_element()], window);
            div().size_full().flex().flex_col().child(header).child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(16.0))
                    .text_color(kit.c(if self.status.is_some() {
                        "danger"
                    } else {
                        "text"
                    }))
                    .child(
                        self.status
                            .clone()
                            .unwrap_or_else(|| self.tr("Main", "Starting Blockwork...")),
                    ),
            )
        } else if self.settings_page_open() {
            self.settings_page(window, cx)
        } else {
            self.editor_page(window, cx)
        };
        self.widgets.end();
        let corner = frame::corner(window);
        let error = self
            .status
            .clone()
            .filter(|_| self.state.is_some())
            .map(|status| {
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(38.0))
                    .rounded_b(corner)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(kit.c("dangerBackground"))
                    .text_color(kit.c("danger"))
                    .child(status)
            });
        let page = div()
            .id("shell")
            .relative()
            .size_full()
            .text_color(kit.c("text"))
            .text_size(px(13.0))
            .font_family(FONT_FAMILY)
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .child(content)
            .children(error)
            .into_any_element();
        frame::frame(page, &kit, window)
    }
}

fn list_row(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    kit: &Kit,
) -> gpui::Stateful<gpui::Div> {
    let hover = kit.c("panelRaised");
    div()
        .id(id.into())
        .px_3()
        .py_1()
        .rounded(px(6.0))
        .truncate()
        .cursor(CursorStyle::PointingHand)
        .when(selected, |d| d.bg(hover))
        .hover(move |style| style.bg(hover))
        .child(label.into())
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
        // Main.qml: 1220 x 850 content, at least 600 x 640, plus the Linux shadow.
        let shadow = if cfg!(target_os = "linux") {
            2.0 * SHADOW
        } else {
            0.0
        };
        let bounds = Bounds::centered(None, size(px(1220.0 + shadow), px(850.0 + shadow)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(600.0 + shadow), px(640.0 + shadow))),
                app_id: Some("com.blockworked.Blockwork.GPUI".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("Blockwork".into()),
                    ..Default::default()
                }),
                window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
                window_background: if cfg!(target_os = "linux") {
                    WindowBackgroundAppearance::Transparent
                } else {
                    WindowBackgroundAppearance::Opaque
                },
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Shell::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
