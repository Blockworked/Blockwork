#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod a11y;
mod activity;
mod app_selector;
mod block_dialogs;
mod block_library;
mod community;
mod crash_log;
mod data_dialogs;
mod device_pickers;
mod dialog_controls;
mod dialogs;
mod display;
mod editor;
mod element_picker;
mod files;
mod form_layout;
mod form_view;
mod frame;
mod header;
mod inspector;
mod keys;
mod launch_options;
mod library;
mod macro_settings;
mod onboarding;
mod overlay_window;
mod overlays;
mod page_controls;
mod page_motion;
mod pages;
mod prompt;
mod prompt_box;
mod prompt_form;
mod recording_overlay;
mod schedule;
mod screen_overlay;
mod screen_picker;
mod settings;
mod slot_picks;
mod time_picker;
mod trainer;
mod trainer_dialogs;
mod trainer_page;
mod widgets;
mod window_designer;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use blockstitch_core::diagnostics::CanvasMarks;
use blockstitch_gpui::{
    FONT_FAMILY,
    canvas::{CanvasEvent, StitchCanvas, StrandMark},
    controls::{ControlEvent, EditAction, Kit, StitchControl},
    editor::StitchEditor,
    list::{ListEvent, ListHeader, ListRow, StitchList},
    load_fonts,
    palette::StitchPalette,
    popups::{DialogEvent, MenuEvent, StitchDialog, StitchMenu},
    progress,
};
use blockstitch_view::{
    controls::Control,
    measure::NORMAL,
    menus::MenuSetup,
    popups::{MENU_WIDTH, MenuItem},
};
use blockwork_client::{
    daemon::{self, Event, EventSink, Request},
    i18n::translate,
    run_log::Level,
    state::{AppEntryDto, StateDto},
};
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, CursorStyle, Entity, Focusable, FontWeight,
    KeyDownEvent, ModifiersChangedEvent, MouseButton, MouseDownEvent, Pixels, Point, Render,
    ScrollHandle, SharedString, Subscription, TitlebarOptions, WeakEntity, Window,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions,
    anchored, canvas, deferred, div, point, prelude::*, px, size,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use frame::{HEADER, SHADOW};
use settings::{Block, Effect, Input, Piece, Reply, Section};
use widgets::{Widget, Widgets, button};

const BANNER: f32 = 40.0;
/// EditorPage.qml's `sidebarWidth`.
const PALETTE: f64 = 348.0;
const NAV: f32 = 190.0;

/// A daemon reply the shell waits for outside the settings page.
enum Pending {
    /// The file name to suggest for exporting this macro.
    Export(String),
    Diagnostics,
    KwinInstall,
    BundleIds,
    BundleExported,
    RunnableExported,
    Block(block_dialogs::Wait),
}

/// An open StitchMenu and the action each row runs.
struct OpenMenu {
    view: Entity<StitchMenu>,
    actions: Vec<String>,
    _events: Subscription,
}

/// An open StitchDialog around shell-drawn content.
struct OpenDialog {
    kind: dialogs::Kind,
    view: Entity<StitchDialog>,
    /// Busy and each footer button's enabled, as last applied.
    chrome: Option<(bool, Vec<bool>)>,
    _events: Subscription,
}

/// Draws the open dialog's content from the shell.
struct DialogBody {
    shell: WeakEntity<Shell>,
}

impl Render for DialogBody {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.shell
            .update(cx, |shell, cx| shell.dialog_body(window, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

struct Shell {
    requests: UnboundedSender<Request>,
    next_request: u64,
    state: Option<StateDto>,
    page_motion: page_motion::Motion,
    /// The same state as JSON, as the Qt pages read it.
    state_json: Value,
    status: Option<String>,
    dark: bool,
    kit: Rc<Kit>,
    widgets: Widgets,
    settings: settings::Ui,
    /// Replies the settings page waits for, by request key.
    replies: HashMap<String, Reply>,
    /// Copy feedback must never cancel a pending auto-hide.
    copy_generation: u64,
    reveal_generation: u64,
    canvas: Option<Entity<StitchCanvas>>,
    editor: Option<Entity<StitchEditor>>,
    pending_palette_reply: Option<(String, u64)>,
    canvas_events: Option<Subscription>,
    palette_size_observer: Option<Subscription>,
    record: Value,
    /// Installed apps, for app pick labels; asked for once a block names one.
    apps: Option<Vec<AppEntryDto>>,
    /// `BLOCKWORK_GPUI_OPEN`: a menu action to run once a macro opens, for captures.
    startup_action: Option<String>,
    /// ActivityPanel's `completedTrace`: `{documentId, failures}` of a finished
    /// manual run. Previews load one from `BLOCKWORK_GPUI_TRACE`.
    completed_trace: Value,
    /// What catalog rows' `state:` conditions read.
    condition_state: Rc<RefCell<Value>>,
    palette_variables: Vec<String>,
    /// The open macro's recording target strand, for the block menu.
    recording_target: Rc<RefCell<String>>,
    /// The field the open text menu edits.
    text_field: Option<WeakEntity<StitchControl>>,
    /// Macros with a strand running, from the daemon's trace.
    running: Vec<String>,
    /// The runner's canvas marks by macro id, from the daemon's trace.
    marks: Value,
    sidebar: page_motion::Sidebar,
    library: Option<library::Ui>,
    collapsed_folders: HashSet<String>,
    /// The library button's "Macro library" tooltip.
    library_tip: blockstitch_gpui::tooltip::Tip,
    /// The G7 library and tools pages.
    pages: pages::Pages,
    menu: Option<OpenMenu>,
    dialog: Option<OpenDialog>,
    /// When a menu or the library last closed.
    popup_closed: Option<Instant>,
    /// Replies the editor page and its dialogs wait for, by key.
    pending: HashMap<String, Pending>,
    /// The language dialog's search text.
    dialog_query: String,
    /// Log rows shown last render, to follow new ones.
    activity_count: usize,
    activity_summary: activity::Summary,
    dialog_widgets: Widgets,
    activity: activity::Ui,
    activity_scroll: ScrollHandle,
    block: block_dialogs::Ui,
    /// Where anchored buttons were last painted, by key.
    anchors: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    moving: Rc<Cell<bool>>,
    /// The detector trainer page, while it shows.
    trainer: Option<trainer_page::Page>,
    /// The recording overlay and the screen pickers.
    overlays: overlays::Overlays,
    _editor_observer: Option<Subscription>,
    _activation: Subscription,
    _appearance: Subscription,
}

fn make_kit(cx: &App, dark: bool) -> Rc<Kit> {
    let mut kit = Kit::new(cx, dark, None, vec![]);
    kit.icons.add(frame::blockwork_icons());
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
        // The activity strip's clock: "Running - 0:05", "30s ago".
        cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = shell.update(cx, |shell, cx| {
                    if shell.activity_summary.latest.is_some()
                        && !shell.activity.trace
                        && !shell.record.is_null()
                        && !shell.settings_page_open()
                    {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let appearance = cx.observe_window_appearance(window, Self::appearance_changed);
        let dark = dark_appearance(&blockwork_client::saved_color_scheme(), window);
        let kit = make_kit(cx, dark);
        Self {
            requests,
            next_request: 0,
            state: None,
            page_motion: Default::default(),
            state_json: Value::Null,
            status: None,
            dark,
            widgets: Widgets::new(kit.clone()),
            kit: kit.clone(),
            settings: settings::Ui::default(),
            replies: HashMap::new(),
            copy_generation: 0,
            reveal_generation: 0,
            canvas: None,
            editor: None,
            pending_palette_reply: None,
            canvas_events: None,
            palette_size_observer: None,
            record: Value::Null,
            apps: None,
            startup_action: std::env::var("BLOCKWORK_GPUI_OPEN").ok(),
            completed_trace: std::env::var_os("BLOCKWORK_GPUI_TRACE")
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .map(|v| {
                    if v["trace"].is_object() {
                        v["trace"].clone()
                    } else {
                        v
                    }
                })
                .unwrap_or_default(),
            condition_state: Rc::default(),
            palette_variables: Vec::new(),
            running: vec![],
            marks: Value::Null,
            sidebar: Default::default(),
            library: None,
            collapsed_folders: HashSet::new(),
            pages: pages::Pages::default(),
            menu: None,
            dialog: None,
            popup_closed: None,
            pending: HashMap::new(),
            dialog_query: String::new(),
            activity_count: 0,
            activity_summary: Default::default(),
            dialog_widgets: Widgets::new(kit.clone()),
            activity: activity::Ui::default(),
            activity_scroll: ScrollHandle::new(),
            block: Default::default(),
            anchors: Rc::default(),
            moving: Rc::default(),
            recording_target: Rc::default(),
            library_tip: Default::default(),
            text_field: None,
            trainer: None,
            overlays: Default::default(),
            _editor_observer: None,
            _activation: activation,
            _appearance: appearance,
        }
    }

    fn locale(&self) -> &str {
        self.state_json["language"].as_str().unwrap_or_default()
    }

    fn tr(&self, context: &str, source: &'static str) -> String {
        translate(self.locale(), context, source).to_owned()
    }

    fn labels(&self) -> display::Labels<'_> {
        let clock = self.state_json["clock_format"].as_str().unwrap_or_default();
        display::Labels {
            locale: self.locale(),
            clock_12h: clock == "12h" || (clock != "24h" && display::system_12h()),
            apps: self.apps.as_deref().unwrap_or_default(),
        }
    }

    /// The document the canvas shows: pick slots read as their labels.
    fn shown_document(
        &mut self,
        record: &Value,
    ) -> serde_json::Result<blockstitch_gpui::canvas::Document> {
        let (document, wants_apps) = editor::shown_document(record, &self.labels())?;
        if self.apps.is_none() && wants_apps {
            self.apps = Some(vec![]);
            let _ = self.requests.send(Request::FetchApps);
        }
        Ok(document)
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
            Event::Apps(apps) => {
                self.apps = Some(apps.decode().unwrap_or_default());
                if let Some(canvas) = &self.canvas
                    && let Ok((document, true)) =
                        editor::shown_document(&self.record, &self.labels())
                {
                    canvas.update(cx, |canvas, cx| {
                        canvas.set_commented(editor::commented(&document));
                        canvas.set_document(document);
                        cx.notify();
                    });
                }
            }
            Event::Focus => window.activate_window(),
            Event::Quit if self.state.is_some() => window.remove_window(),
            Event::Quit => {
                self.state = None;
                self.clear_editor();
                self.record = Value::Null;
            }
            Event::Trace(trace) => {
                let trace: Value = serde_json::from_str(trace.json()).unwrap_or_default();
                // `{active, marks}`; an older daemon sends the bare list.
                let (active, marks) = match trace {
                    Value::Array(active) => (active, Value::Null),
                    mut trace => (
                        trace["active"].as_array().cloned().unwrap_or_default(),
                        trace["marks"].take(),
                    ),
                };
                let mut running: Vec<String> = vec![];
                for id in active.iter().filter_map(|b| b["macro_id"].as_str()) {
                    if !running.iter().any(|r| r == id) {
                        running.push(id.to_owned());
                    }
                }
                self.running = running;
                let changed = self.record["id"]
                    .as_str()
                    .is_some_and(|id| self.marks[id] != marks[id]);
                self.marks = marks;
                if changed {
                    self.apply_run_marks(cx);
                }
            }
            Event::Reply(reply) => {
                if self.page_reply(&reply, cx)
                    || self.trainer_reply(&reply.key, reply.data.clone(), reply.error.clone(), cx)
                    || self.overlay_reply(&reply, cx)
                {
                    return;
                }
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
                if let Some(pending) = self.pending.remove(&reply.key) {
                    let (data, error) = (reply.data.clone(), reply.error.clone());
                    if let Pending::Block(wait) = pending {
                        self.block_reply(wait, data, error, window, cx);
                    } else if !self.files_reply(&pending, data, error, Some(window), cx) {
                        self.pending_reply(pending, reply.data, reply.error, cx);
                    }
                } else if let Some(wanted) = self.replies.remove(&reply.key) {
                    self.settings_reply(wanted, reply.data.clone(), reply.error.clone(), cx);
                } else if let Some(error) = reply.error {
                    self.status = Some(error);
                }
            }
            _ => {}
        }
    }

    fn clear_editor(&mut self) {
        self.sidebar.categories_changed();
        self._editor_observer = None;
        self.canvas = None;
        self.editor = None;
        self.canvas_events = None;
        self.palette_size_observer = None;
        self.pending_palette_reply = None;
    }

    fn appearance_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = &self.state {
            if dark_appearance(&state.color_scheme, window) != self.dark {
                self.apply_state(state.clone(), window, cx);
                cx.notify();
            }
        } else {
            let dark = dark_appearance(&blockwork_client::saved_color_scheme(), window);
            if dark != self.dark {
                self.rebuild_shell_kit(dark, cx);
                self.dark = dark;
                cx.notify();
            }
        }
    }

    fn rebuild_shell_kit(&mut self, dark: bool, cx: &App) {
        self.kit = make_kit(cx, dark);
        self.widgets = Widgets::new(self.kit.clone());
        self.dialog_widgets = Widgets::new(self.kit.clone());
        self.menu = None;
        self.dialog = None;
    }

    fn apply_state(&mut self, state: StateDto, window: &mut Window, cx: &mut Context<Self>) {
        let dark = dark_appearance(&state.color_scheme, window);
        if dark != self.dark {
            self.rebuild_shell_kit(dark, cx);
        }
        let state_json = serde_json::to_value(&state).unwrap_or_default();
        let record = state_json["current_macro"].clone();
        let palette_changed = editor::palette_changed(&self.state_json, &state_json);
        if palette_changed {
            self.palette_variables = editor::user_variables(&record);
        }
        let conditions = editor::condition_state(&state_json, &self.palette_variables);
        let conditions_changed = *self.condition_state.borrow() != conditions;
        *self.condition_state.borrow_mut() = conditions;
        if state.page == "Settings" && self.state_json["page"] != "Settings" {
            self.settings.background = None;
            self.call("background_input_status", json!({}), Reply::Background, cx);
        }
        if state.combo_capture.is_none() {
            self.settings.capture_preview.clear();
        }
        let clock_changed = self.state_json["clock_format"] != state_json["clock_format"];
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
        *self.recording_target.borrow_mut() = record["recording_target_strand_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let different_macro = self.record["id"] != record["id"];
        let mut rebuilt = false;
        if record.is_null() {
            self.clear_editor();
        } else if self.editor.is_none()
            || different_macro
            || dark != self.dark
            || locale_or_options_changed
        {
            match self.shown_document(&record) {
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
                    let kit = make_kit(cx, dark);
                    let config = editor::palette_config(
                        &registry,
                        &record,
                        &self.state_json,
                        &self.labels(),
                        &self.palette_variables,
                    );
                    let palette = cx.new(|cx| {
                        let mut palette =
                            StitchPalette::new(kit.clone(), registry.clone(), config, window, cx);
                        palette.set_tooltip_provider(Some(editor::tooltip_provider(
                            state.language.clone(),
                        )));
                        palette.set_layout(&state.palette_layout, cx);
                        palette
                    });
                    self.watch_palette(&palette, cx);
                    let canvas = cx.new(|cx| {
                        let commented = editor::commented(&document);
                        let mut canvas = StitchCanvas::new(
                            kit.clone(),
                            registry,
                            document,
                            (width, height),
                            (width / 2.0, height / 2.0),
                            cx,
                        );
                        canvas.set_duration_scale(state.animation_speed);
                        canvas.set_commented(commented);
                        canvas.set_menu_setup(MenuSetup {
                            offer_clear: false,
                            ..Default::default()
                        });
                        let (locale, target) =
                            (state.language.clone(), self.recording_target.clone());
                        canvas.set_tooltip_provider(Some(editor::tooltip_provider(
                            state.language.clone(),
                        )));
                        canvas.set_block_menu_provider(Some(Box::new(
                            move |instruction, strand, path| {
                                editor::block_menu(
                                    &locale,
                                    instruction,
                                    strand,
                                    path,
                                    &target.borrow(),
                                )
                            },
                        )));
                        canvas
                    });
                    let editor =
                        cx.new(|cx| StitchEditor::new(kit, palette.clone(), canvas.clone(), cx));
                    self.clear_editor();
                    // Flyout width follows the kit's open and drag state.
                    self.palette_size_observer =
                        Some(cx.observe(&palette, |shell, palette, cx| {
                            let palette = palette.read(cx);
                            if !shell.sidebar.collapsed
                                && palette.state.width != shell.sidebar.width(palette)
                            {
                                cx.notify();
                            }
                        }));
                    self.canvas_events =
                        Some(cx.subscribe(&editor, |shell, _, event: &CanvasEvent, cx| {
                            shell.canvas_page_event(event, cx);
                            shell.canvas_overlay_event(event, cx);
                            if let Some((command, args)) =
                                editor::command(event, &shell.record, &shell.labels())
                            {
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
                    // The palette's drag ghost paints from the shell.
                    self._editor_observer = Some(cx.observe(&editor, |_, _, cx| cx.notify()));
                    self.editor = Some(editor);
                    self.canvas = Some(canvas);
                    self.watch_block_dialogs(window, cx);
                    rebuilt = true;
                }
                Err(error) => self.status = Some(error.to_string()),
            }
        } else if (conditions_changed
            || clock_changed
            || editor::document_changed(&self.record, &record))
            && let Some(canvas) = self.canvas.clone()
        {
            match self.shown_document(&record) {
                Ok(document) => {
                    canvas.update(cx, |canvas, cx| {
                        canvas.set_commented(editor::commented(&document));
                        canvas.set_document(document);
                        cx.notify();
                    });
                }
                Err(error) => self.status = Some(error.to_string()),
            }
        }
        if !rebuilt
            && palette_changed
            && let Some(editor) = &self.editor
        {
            let palette = editor.read(cx).palette.clone();
            let registry = editor.read(cx).canvas.read(cx).registry();
            let config = editor::palette_config(
                &registry,
                &record,
                &self.state_json,
                &self.labels(),
                &self.palette_variables,
            );
            palette.update(cx, |palette, cx| {
                if palette.config.app_categories != config.app_categories {
                    self.sidebar.categories_changed();
                    if palette.state.category == "browser"
                        && !config.app_categories.iter().any(|c| c.id == "browser")
                    {
                        let category = if palette.state.layout == "accordion" {
                            "input"
                        } else {
                            "all"
                        };
                        palette.set_category(category, cx);
                    }
                }
                palette.config = config;
                cx.notify();
            });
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
        let breakpoints_changed = self
            .state
            .as_ref()
            .is_none_or(|old| old.breakpoints != state.breakpoints);
        self.activity_summary =
            activity::summary(&state.run_log, record["id"].as_str().unwrap_or_default());
        self.record = record;
        self.dark = dark;
        self.state = Some(state);
        if rebuilt {
            self.apply_run_marks(cx);
        }
        if rebuilt || breakpoints_changed {
            self.apply_breakpoints(cx);
        }
        self.apply_strand_mark(cx);
        self.sync_import_review(window, cx);
        if rebuilt && let Some(action) = self.startup_action.take() {
            self.startup(&action, window, cx);
        }
    }

    fn settings_page_open(&self) -> bool {
        self.state_json["page"] == "Settings"
    }

    /// The page's width and height inside the frame.
    fn content_size(&self, window: &Window) -> (f64, f64) {
        let viewport = window.viewport_size();
        let inset = if frame::client(window) && !window.is_maximized() {
            2.0 * SHADOW
        } else {
            0.0
        };
        (
            f64::from(f32::from(viewport.width) - inset).max(0.0),
            f64::from(f32::from(viewport.height) - inset).max(0.0),
        )
    }

    /// The canvas fills the page under the header, bars and activity strip;
    /// the palette overlays its left edge, as in EditorPage.qml.
    fn canvas_area(&self, window: &Window) -> (f64, f64) {
        let (width, height) = self.content_size(window);
        let activity = if self.activity.expanded {
            activity::PANEL
        } else {
            activity::STRIP
        };
        let below = HEADER + self.bars_height() + activity;
        (width, (height - f64::from(below)).max(0.0))
    }

    fn bars_height(&self) -> f32 {
        let mut height = 0.0;
        if self.triggers_paused() {
            height += BANNER;
        }
        if let Some((_, strands)) = self.debug_shown() {
            height += debug_height(!strands.is_empty());
        }
        height
    }

    fn triggers_paused(&self) -> bool {
        self.state_json["triggers_paused"] == true
    }

    // Each setter repaints the canvas, so trace ticks should leave breakpoints alone.
    fn apply_run_marks(&self, cx: &mut Context<Self>) {
        if let Some(canvas) = &self.canvas {
            let marks: CanvasMarks = self.record["id"]
                .as_str()
                .and_then(|id| serde::Deserialize::deserialize(&self.marks[id]).ok())
                .unwrap_or_default();
            canvas.update(cx, |canvas, cx| canvas.set_run_marks(&marks, cx));
        }
    }

    fn apply_breakpoints(&self, cx: &mut Context<Self>) {
        let breakpoints = self.state_json["breakpoints"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect();
        if let Some(canvas) = &self.canvas {
            canvas.update(cx, |canvas, cx| canvas.set_breakpoints(breakpoints, cx));
        }
    }

    /// Badges the recording target strand (`markedStrandId`).
    fn apply_strand_mark(&mut self, cx: &mut Context<Self>) {
        let target = self.recording_target.borrow().clone();
        let mark = (!target.is_empty()).then(|| StrandMark {
            strand: target,
            text: self.tr("BlockCatalog", "Recording target"),
            color: None,
        });
        if let Some(canvas) = &self.canvas {
            canvas.update(cx, |canvas, cx| canvas.set_marked_strand(mark, cx));
        }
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
        let running = self.marks[id]["runningIds"]
            .as_array()
            .is_some_and(|ids| !ids.is_empty())
            || self.running.iter().any(|m| m == id);
        (paused || !strands.is_empty() || running).then_some((paused, strands))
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
                self.copy_generation += 1;
                let generation = self.copy_generation;
                cx.spawn(async move |shell, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(1500))
                        .await;
                    let _ = shell.update(cx, |shell, cx| {
                        if shell.copy_generation == generation {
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let ControlEvent::ContextMenu(x, y) = *event {
            if let Some(field) = self.widgets.control(key) {
                self.text_menu(field, point(px(x as f32), px(y as f32)), window, cx);
            }
            return;
        }
        if key == "dismiss-error" {
            if *event == ControlEvent::Clicked {
                self.status = None;
                cx.notify();
            }
            return;
        }
        if let Some(command) = key.strip_prefix("header:") {
            if *event == ControlEvent::Clicked {
                self.header_action(command, window, cx);
            }
            return;
        }
        if key == "library:query" {
            match event {
                ControlEvent::Edited(text) => {
                    if let Some(library) = &mut self.library {
                        library.search(text);
                    }
                }
                ControlEvent::Accepted => {
                    let rows = self.library_rows();
                    if let Some(id) = self.library.as_ref().and_then(|ui| ui.target(&rows)) {
                        self.open_macro(id, cx);
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        if let Some(action) = key.strip_prefix("library:") {
            if *event == ControlEvent::Clicked {
                self.library_action(action, window, cx);
            }
            return;
        }
        if let Some(action) = key.strip_prefix("activity:") {
            if *event == ControlEvent::Clicked {
                match action {
                    "this" | "all" => {
                        self.activity.all_macros = action == "all";
                        self.activity.trace = false;
                    }
                    "trace" => self.activity.trace = true,
                    "clear" => self.request("clear_run_log", json!({}), cx),
                    _ => {
                        // A trace row: `trace:<failure>:<caller>`.
                        let id = action
                            .strip_prefix("trace:")
                            .and_then(|at| at.split_once(':'))
                            .and_then(|(group, i)| {
                                let rows = activity::trace_rows(&self.completed_trace);
                                rows.get(group.parse::<usize>().ok()?)?
                                    .get(i.parse::<usize>().ok()?)
                                    .cloned()
                            });
                        if let Some(id) = id {
                            self.reveal(&id, cx);
                        }
                    }
                }
                cx.notify();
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
                Effect::Dialog(kind) => self.open_dialog(kind, window, cx),
            }
        }
        cx.notify();
    }

    /// Whether a popup closed a moment ago: the press that closed it also
    /// clicks the button under it, which must not open it again.
    fn just_closed(&self) -> bool {
        self.popup_closed
            .is_some_and(|at| at.elapsed() < Duration::from_millis(300))
    }

    fn header_action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            "sidebar" => {
                let scale = self
                    .state
                    .as_ref()
                    .map_or(1.0, |state| state.animation_speed);
                self.sidebar.toggle(scale, Instant::now());
                if self.sidebar.collapsed
                    && let Some(editor) = &self.editor
                {
                    let palette = editor.read(cx).palette.clone();
                    palette.update(cx, |palette, cx| palette.cancel_drag(cx));
                }
            }
            "library" => {
                if self.library.take().is_none() && !self.just_closed() {
                    self.library = Some(library::Ui::default());
                }
            }
            "macro_menu" | "edit_menu" if !self.just_closed() => {
                // EditorPage's implicitWidth: 200 for the macro menu, 170 for Edit.
                let (rows, width) = if action == "macro_menu" {
                    (header::macro_menu(self.locale(), &self.state_json), 200.0)
                } else {
                    (header::edit_menu(self.locale(), &self.state_json), 170.0)
                };
                let at = self.below(action);
                self.open_menu(
                    at,
                    rows.into_iter()
                        .map(|r| (r.action.to_owned(), r.item))
                        .collect(),
                    width,
                    window,
                    cx,
                );
            }
            "record" => {
                let command = if header::recording_busy(&self.state_json) {
                    "stop_recording"
                } else {
                    "start_recording"
                };
                self.request(command, json!({}), cx);
            }
            "recording_settings" => self.open_dialog(dialogs::Kind::RecordingSettings, window, cx),
            "run" => self.request("run_macro", json!({}), cx),
            "undo" | "redo" | "save_macro" | "open_settings" | "close_settings"
            | "resume_triggers" => self.request(action, json!({}), cx),
            "pause" | "resume" | "step" | "stop" => {
                self.request("debug_action", json!({"action": action}), cx)
            }
            _ => {}
        }
        cx.notify();
    }

    /// A menu's spot under the button painted as `key`.
    fn below(&self, key: &str) -> Point<Pixels> {
        self.anchors
            .borrow()
            .get(key)
            .map(|b| point(b.origin.x, b.origin.y + b.size.height + px(4.0)))
            .unwrap_or_default()
    }

    fn open_menu(
        &mut self,
        at: Point<Pixels>,
        rows: Vec<(String, MenuItem)>,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (actions, items): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        let kit = self.kit.clone();
        let view = cx.new(|cx| {
            let mut menu = StitchMenu::new(kit, items, at, window, cx);
            menu.width = width;
            menu
        });
        let events = cx.subscribe_in(&view, window, |shell, _, event: &MenuEvent, window, cx| {
            let action = match event {
                MenuEvent::Triggered(i) => shell
                    .menu
                    .as_ref()
                    .and_then(|menu| menu.actions.get(*i).cloned()),
                MenuEvent::Closed => None,
            };
            shell.menu = None;
            shell.popup_closed = Some(Instant::now());
            if let Some(action) = action {
                shell.menu_action(&action, window, cx);
            }
            cx.notify();
        });
        self.menu = Some(OpenMenu {
            view,
            actions,
            _events: events,
        });
    }

    /// Scrolls the canvas to block `id` and outlines it (`revealInstruction`).
    fn reveal(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(canvas) = &self.canvas {
            canvas.update(cx, |canvas, cx| {
                canvas.reveal_instruction(id, cx);
            });
        }
    }

    /// TextEditingMenu for a field's right click.
    fn text_menu(
        &mut self,
        field: Entity<StitchControl>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let control = field.read(cx);
        let Some((can_undo, can_redo, selected)) = control.edit_state() else {
            return;
        };
        let editable = !matches!(&control.control, Control::Field(f) if f.read_only);
        let can_copy = control.can_copy();
        let any_text = control.text().is_some_and(|t| !t.is_empty());
        let can_paste = cx.read_from_clipboard().is_some();
        let t = |s| translate(self.locale(), "TextEditingMenu", s).to_owned();
        let item = |icon: &str, text: String, enabled: bool| MenuItem {
            text,
            icon_name: icon.into(),
            enabled,
            ..Default::default()
        };
        let rows = vec![
            (
                "text:undo".into(),
                item("undo", t("Undo"), editable && can_undo),
            ),
            (
                "text:redo".into(),
                item("redo", t("Redo"), editable && can_redo),
            ),
            (String::new(), MenuItem::separator()),
            (
                "text:cut".into(),
                item("scissors", t("Cut"), editable && can_copy),
            ),
            ("text:copy".into(), item("copy", t("Copy"), can_copy)),
            (
                "text:paste".into(),
                item("clipboard-paste", t("Paste"), editable && can_paste),
            ),
            (
                "text:delete".into(),
                item("trash", t("Delete"), editable && selected),
            ),
            (String::new(), MenuItem::separator()),
            (
                "text:select_all".into(),
                item("text-select", t("Select All"), any_text),
            ),
        ];
        self.text_field = Some(field.downgrade());
        self.open_menu(at, rows, MENU_WIDTH, window, cx);
    }

    fn menu_action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = action.strip_prefix("text:") {
            let edit = match edit {
                "undo" => EditAction::Undo,
                "redo" => EditAction::Redo,
                "cut" => EditAction::Cut,
                "copy" => EditAction::Copy,
                "paste" => EditAction::Paste,
                "delete" => EditAction::Delete,
                _ => EditAction::SelectAll,
            };
            if let Some(field) = self.text_field.take().and_then(|f| f.upgrade()) {
                window.focus(&field.read(cx).focus_handle(cx), cx);
                field.update(cx, |f, cx| f.edit(edit, cx));
            }
            return;
        }
        let current = self.record["id"].as_str().unwrap_or_default().to_owned();
        if let Some(action) = action.strip_prefix("trainer:") {
            return self.trainer_menu(action, window, cx);
        }
        let (action, id) = action.split_once(':').unwrap_or((action, &current));
        if let Some(command) = header::menu_command(action) {
            return self.request(command, json!({}), cx);
        }
        let id = id.to_owned();
        let name = self.library_name(&id);
        match action {
            "new_macro" => self.open_dialog(dialogs::Kind::NewMacro, window, cx),
            "template" => self.open_dialog(dialogs::Kind::Template, window, cx),
            "macro_settings" => {
                self.open_dialog(dialogs::Kind::MacroSettings { tab: 0 }, window, cx)
            }
            "bundle" => self.open_bundle(vec![id], name, window, cx),
            "bundle_folder" => {
                let ids = files::folder_ids(&self.state_json, &id);
                self.open_bundle(ids, id, window, cx)
            }
            "duplicate_macro" => {
                self.library = None;
                self.request("duplicate_macro", json!({"id": id}), cx)
            }
            "export_macro" => {
                self.library = None;
                self.export_macro(id, cx)
            }
            "export_runnable" => self.export_runnable(id, cx),
            "open" => self.open_macro(&id, cx),
            "folder" => {
                let folder = self
                    .state
                    .iter()
                    .flat_map(|s| &s.library)
                    .find(|e| e.id == id)
                    .map(|e| e.folder.clone())
                    .unwrap_or_default();
                self.open_dialog(dialogs::Kind::MoveToFolder { id, name, folder }, window, cx)
            }
            "delete" => {
                self.library = None;
                self.open_dialog(
                    dialogs::Kind::DeleteMacro { id: Some(id), name },
                    window,
                    cx,
                )
            }
            "remove_macro" => self.open_dialog(
                dialogs::Kind::DeleteMacro {
                    id: None,
                    name: String::new(),
                },
                window,
                cx,
            ),
            "inspector" => self.open_inspector(cx),
            "designer" => self.designer_action(&id, cx),
            "library" => self.library_menu_action(&id, cx),
            "signals" | "globals" => self.block_menu_action(action, window, cx),
            _ => {}
        }
    }

    /// Opens what `BLOCKWORK_GPUI_OPEN` names: `library`, `community`, `trace`,
    /// `import:<path>`, `macro_settings:<tab>`, `language`, `onboarding`, `trainer[:<project>]`,
    /// `trainer_dialog:<name>` or a macro menu action.
    fn startup(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        match action.split_once(':') {
            _ if action == "library" => self.library = Some(library::Ui::default()),
            _ if self.page_startup(action, window, cx) => {}
            _ if self.overlay_startup(action, cx) => {}
            _ if action == "onboarding" => {
                self.request("set_onboarding_done", json!({"done": false}), cx)
            }
            Some(("trainer_dialog", _)) => self.menu_action("trainer", window, cx),
            Some(("trainer", path)) => {
                self.menu_action("trainer", window, cx);
                self.request("detector_open_project", json!({"path": path}), cx);
            }
            _ if action == "trace" => {
                self.activity.expanded = true;
                self.activity.trace = true;
            }
            Some(("import", path)) => self.request("import_macro", json!({"path": path}), cx),
            _ if action == "language" => {
                let selected = self.state_json["language"].as_str().unwrap_or_default();
                let kind = dialogs::Kind::Language {
                    selected: selected.to_owned(),
                };
                self.open_dialog(kind, window, cx)
            }
            _ if block_dialogs::opens(action) => self.startup_block(action, window, cx),
            Some(("macro_settings", tab)) => {
                let tab = tab.parse().unwrap_or(0);
                self.open_dialog(dialogs::Kind::MacroSettings { tab }, window, cx)
            }
            _ => self.menu_action(action, window, cx),
        }
    }

    fn library_name(&self, id: &str) -> String {
        self.state
            .iter()
            .flat_map(|s| &s.library)
            .find(|e| e.id == id)
            .map(|e| e.name.clone())
            .unwrap_or_default()
    }

    fn open_macro(&mut self, id: &str, cx: &mut Context<Self>) {
        self.library = None;
        self.request("select_macro_by_id", json!({"id": id}), cx);
    }

    /// MacroFiles.exportMacro: the daemon names the file, the user places it.
    fn export_macro(&mut self, id: String, cx: &mut Context<Self>) {
        let key = self.send("export_macro_file_name", json!({"macroId": id}), None, cx);
        self.pending.insert(key, Pending::Export(id));
    }

    fn pending_reply(
        &mut self,
        pending: Pending,
        data: Option<Value>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let kind = self.dialog.as_mut().map(|d| &mut d.kind);
        match (pending, kind) {
            (Pending::Export(_), _) if error.is_some() => self.status = error,
            (Pending::Export(id), _) => {
                let name = data.as_ref().and_then(Value::as_str).unwrap_or_default();
                self.export_named(id, name, cx);
            }
            (Pending::Diagnostics, Some(dialogs::Kind::Diagnostics { report, error: e })) => {
                match error {
                    Some(error) => *e = error,
                    None => {
                        *report = Some(
                            serde_json::to_string_pretty(&data.unwrap_or_default())
                                .unwrap_or_default(),
                        )
                    }
                }
            }
            (
                Pending::KwinInstall,
                Some(dialogs::Kind::KwinPlugin {
                    busy,
                    outcome,
                    failed,
                    ..
                }),
            ) => {
                *busy = false;
                *failed = error.is_some();
                *outcome = error.unwrap_or_else(|| {
                    data.as_ref()
                        .and_then(|d| d["message"].as_str())
                        .unwrap_or_default()
                        .to_owned()
                });
                if !*failed {
                    self.call("background_input_status", json!({}), Reply::Background, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn export_named(&mut self, id: String, name: &str, cx: &mut Context<Self>) {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let documents = home.join("Documents");
        let folder = if documents.is_dir() { documents } else { home };
        let name = if name.is_empty() { "macro.macro" } else { name };
        let picked = cx.prompt_for_new_path(&folder, Some(name));
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(path))) = picked.await {
                let _ = shell.update(cx, |shell, cx| {
                    let path = path.to_string_lossy().into_owned();
                    shell.request("export_macro", json!({"macroId": id, "path": path}), cx);
                });
            }
        })
        .detach();
    }

    fn library_rows(&self) -> Vec<library::Row> {
        let (Some(state), Some(ui)) = (&self.state, &self.library) else {
            return vec![];
        };
        library::rows(&state.library, &ui.query, &self.collapsed_folders)
    }

    fn library_query_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.modified() || !matches!(key.key.as_str(), "up" | "down") {
            return;
        }
        let rows = self.library_rows();
        if let Some(ui) = &mut self.library {
            ui.step(&rows, key.key == "down");
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn library_action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            "new" => {
                self.library = None;
                self.open_dialog(dialogs::Kind::NewMacro, window, cx)
            }
            "template" => {
                self.library = None;
                self.open_dialog(dialogs::Kind::Template, window, cx)
            }
            "import" => {
                self.library = None;
                self.import_macro(cx)
            }
            "community" => self.open_community(window, cx),
            _ => {
                if let Some(folder) = action.strip_prefix("folder_more:") {
                    let folder = folder.to_owned();
                    self.folder_menu(folder, window.mouse_position(), window, cx);
                }
                if let Some(id) = action.strip_prefix("more:") {
                    let id = id.to_owned();
                    self.row_menu(id, window.mouse_position(), window, cx);
                }
            }
        }
        cx.notify();
    }

    /// LibraryPanel's per-macro menu.
    fn row_menu(
        &mut self,
        id: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = |s| translate(self.locale(), "LibraryPanel", s).to_owned();
        let item = |icon: &str, text: String, danger: bool| MenuItem {
            text,
            icon_name: icon.into(),
            danger,
            enabled: true,
            ..Default::default()
        };
        let rows = vec![
            (format!("open:{id}"), item("folder-open", t("Open"), false)),
            (
                format!("duplicate_macro:{id}"),
                item("copy", t("Duplicate"), false),
            ),
            (
                format!("folder:{id}"),
                item("folder", t("Move to folder..."), false),
            ),
            (
                format!("export_macro:{id}"),
                item("upload", t("Export..."), false),
            ),
            (
                format!("bundle:{id}"),
                item("package", t("Export as bundle..."), false),
            ),
            (format!("delete:{id}"), item("trash", t("Delete"), true)),
        ];
        self.open_menu(at, rows, 190.0, window, cx);
    }

    /// LibraryPanel's folder menu.
    fn folder_menu(
        &mut self,
        folder: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = translate(self.locale(), "LibraryPanel", "Export folder as bundle...");
        let item = MenuItem {
            text: text.to_owned(),
            icon_name: "package".into(),
            enabled: true,
            ..Default::default()
        };
        self.open_menu(
            at,
            vec![(format!("bundle_folder:{folder}"), item)],
            220.0,
            window,
            cx,
        );
    }

    fn open_dialog(&mut self, kind: dialogs::Kind, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        let size = (
            f64::from(f32::from(viewport.width)),
            f64::from(f32::from(viewport.height)),
        );
        let spec = dialogs::spec(&kind, self.locale(), &self.state_json, size);
        self.dialog_widgets = Widgets::new(self.kit.clone());
        self.dialog_query.clear();
        self.settings.language_list = None;
        if matches!(kind, dialogs::Kind::Diagnostics { .. }) {
            let key = self.send("input_diagnostics", json!({}), None, cx);
            self.pending.insert(key, Pending::Diagnostics);
        }
        let shell = cx.entity().downgrade();
        let body = cx.new(|_| DialogBody { shell });
        let kit = self.kit.clone();
        let (dim_margin, dim_radius) = frame::dim_inset(window);
        let view = cx.new(|cx| {
            let mut dialog = StitchDialog::new(kit, spec, body.into(), window, cx);
            dialog.dim_margin = dim_margin;
            dialog.dim_radius = dim_radius;
            for i in dialogs::danger_buttons(&kind) {
                dialog.set_button_danger(i, true, cx);
            }
            dialog
        });
        let events = cx.subscribe_in(
            &view,
            window,
            |shell, _, event: &DialogEvent, window, cx| match event {
                // Escape, a press outside and the close button wait while busy.
                DialogEvent::Rejected
                    if shell
                        .dialog
                        .as_ref()
                        .is_some_and(|d| dialogs::busy(&d.kind)) => {}
                DialogEvent::Rejected => {
                    let dismissed = shell
                        .dialog
                        .as_ref()
                        .and_then(|d| dialogs::dismissed(&d.kind, None));
                    if let Some((command, args)) = dismissed {
                        shell.request(command, args, cx);
                    }
                    shell.close_dialog(cx)
                }
                DialogEvent::Button(i) => {
                    let text = shell
                        .dialog_widgets
                        .text("dialog:field", cx)
                        .unwrap_or_default();
                    shell.finish_dialog(*i, &text, window, cx)
                }
            },
        );
        let focus = dialogs::focus_field(&kind);
        self.dialog = Some(OpenDialog {
            kind,
            view: view.clone(),
            chrome: None,
            _events: events,
        });
        self.sync_dialog(window, cx);
        if let Some((key, select)) = focus {
            // Build the fields now so the first one can take the keyboard.
            let _ = self.dialog_body(window, cx);
            if let Some(field) = self.dialog_widgets.control(key) {
                if select {
                    field.update(cx, |f, cx| f.edit(EditAction::SelectAll, cx));
                }
                let handle = field.read(cx).focus_handle(cx);
                view.update(cx, |d, _| d.focus_on_open(handle));
            }
        }
        cx.notify();
    }

    /// Applies the open dialog's busy state and footer buttons when they change.
    fn sync_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.dialog else {
            return;
        };
        let text = self
            .dialog_widgets
            .text("dialog:field", cx)
            .unwrap_or_default();
        let busy = dialogs::busy(&open.kind);
        let count = open.view.read(cx).spec.buttons.len();
        let enabled: Vec<bool> = (0..count)
            .map(|i| dialogs::button_enabled(&open.kind, i, &text))
            .collect();
        let chrome = Some((busy, enabled.clone()));
        if open.chrome == chrome {
            return;
        }
        let old_busy = open.chrome.as_ref().map(|c| c.0);
        let view = open.view.clone();
        view.update(cx, |d, cx| {
            for (i, on) in enabled.iter().enumerate() {
                d.set_button_enabled(i, *on, cx);
            }
            if old_busy != Some(busy) {
                d.set_show_close(!busy, window, cx);
            }
        });
        if let Some(open) = &mut self.dialog {
            open.chrome = chrome;
        }
    }

    fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.notify();
    }

    fn finish_dialog(&mut self, index: usize, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.dialog else {
            return;
        };
        let kind = open.kind.clone();
        if let dialogs::Kind::Block(_) = kind {
            return self.finish_block_dialog(index, cx);
        }
        if let dialogs::Kind::Bundle { name, selected, .. } = &kind
            && index == 0
        {
            if selected.is_empty() {
                return;
            }
            self.save_bundle(selected.clone(), name.clone(), cx);
        }
        if let dialogs::Kind::Secret { editing } = &kind
            && index == 0
        {
            let name = if editing.is_empty() {
                self.dialog_widgets
                    .text("dialog:secret_name", cx)
                    .unwrap_or_default()
            } else {
                editing.clone()
            };
            if let Some((command, args)) = dialogs::secret(&name, text) {
                self.request(command, args, cx);
            }
        }
        if let Some((command, args)) =
            dialogs::accept(&kind, index, text).or_else(|| dialogs::dismissed(&kind, Some(index)))
        {
            self.request(command, args, cx);
        }
        if dialogs::closes(&kind, index, text) {
            self.close_dialog(cx);
        }
    }

    fn dialog_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let ControlEvent::ContextMenu(x, y) = *event {
            if let Some(field) = self.dialog_widgets.control(key) {
                self.text_menu(field, point(px(x as f32), px(y as f32)), window, cx);
            }
            return;
        }
        if let Some(control) = key.strip_prefix("files:") {
            return self.files_control(control, event, cx);
        }
        if let Some(control) = key.strip_prefix("ms:") {
            return self.macro_settings_control(control, event, cx);
        }
        let on =
            |command: &'static str, field: &str, value: bool| (command, json!({ field: value }));
        let send = match (key, event) {
            ("dialog:field", ControlEvent::Edited(text)) => {
                self.dialog_query = text.clone();
                cx.notify();
                return;
            }
            ("dialog:copy", ControlEvent::Clicked) => {
                if let Some(dialogs::Kind::Diagnostics {
                    report: Some(report),
                    ..
                }) = self.dialog.as_ref().map(|d| &d.kind)
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(report.clone()));
                }
                return;
            }
            ("dialog:refresh", ControlEvent::Clicked) => {
                if let Some(dialogs::Kind::Diagnostics { report, error }) =
                    self.dialog.as_mut().map(|d| &mut d.kind)
                {
                    *report = None;
                    error.clear();
                }
                let key = self.send("input_diagnostics", json!({}), None, cx);
                self.pending.insert(key, Pending::Diagnostics);
                return;
            }
            ("dialog:install", ControlEvent::Clicked) => {
                let mut build_here = false;
                if let Some(dialogs::Kind::KwinPlugin {
                    busy,
                    outcome,
                    failed,
                    build,
                    ..
                }) = self.dialog.as_mut().map(|d| &mut d.kind)
                {
                    *busy = true;
                    outcome.clear();
                    *failed = false;
                    build_here = *build;
                }
                let key = self.send(
                    "kwin_plugin_install",
                    json!({"build": build_here}),
                    None,
                    cx,
                );
                self.pending.insert(key, Pending::KwinInstall);
                return;
            }
            ("dialog:field", ControlEvent::Accepted) => {
                let text = self
                    .dialog_widgets
                    .text("dialog:field", cx)
                    .unwrap_or_default();
                return self.finish_dialog(0, &text, window, cx);
            }
            (_, ControlEvent::Clicked) if key.starts_with("dialog:folder:") => {
                let folder = key["dialog:folder:".len()..].to_owned();
                return self.finish_dialog(0, &folder, window, cx);
            }
            ("dialog:mouse_movement", ControlEvent::Toggled(v)) => {
                on("toggle_record_mouse_movement", "enabled", *v)
            }
            ("dialog:mouse_relative", ControlEvent::Toggled(v)) => {
                on("toggle_record_mouse_relative", "relative", *v)
            }
            ("dialog:touch", ControlEvent::Toggled(v)) => on("set_record_touch", "enabled", *v),
            ("dialog:controller", ControlEvent::Toggled(v)) => {
                on("set_record_controller", "enabled", *v)
            }
            ("dialog:review", ControlEvent::Toggled(v)) => {
                on("set_review_recordings", "enabled", *v)
            }
            ("dialog:countdown", ControlEvent::Moved(v)) => {
                let seconds = v.round() as u64;
                if self.state_json["recording_countdown_secs"].as_u64() == Some(seconds) {
                    return;
                }
                ("set_recording_countdown", json!({"seconds": seconds}))
            }
            _ => return,
        };
        self.request(send.0, send.1, cx);
    }

    fn dialog_widget(
        &mut self,
        key: &str,
        widget: Widget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.dialog_widgets
            .get(key, widget, Self::dialog_control, window, cx)
    }

    /// The open dialog's content, laid out in StitchDialog's content box.
    fn dialog_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(open) = &self.dialog else {
            return div().into_any_element();
        };
        let kind = open.kind.clone();
        let width = f64::from(open.view.read(cx).spec.width) - 44.0;
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |context: &str, s: &'static str| translate(&locale, context, s).to_owned();
        let dim = |text: String| {
            div()
                .w_full()
                .text_size(px(12.0))
                .line_height(px(block_dialogs::line(&kit, 12.0, 400) as f32))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        self.dialog_widgets.begin();
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(kit.c("text"));
        let body = match kind {
            dialogs::Kind::NewMacro => {
                let field = self.dialog_widget(
                    "dialog:field",
                    Widget::Field {
                        text: String::new(),
                        placeholder: t("NewMacroDialog", "Macro title"),
                        width,
                    },
                    window,
                    cx,
                );
                body.gap(px(12.0))
                    .child(div().child(t("NewMacroDialog", "Title")))
                    .child(field)
            }
            dialogs::Kind::DeleteMacro { id, name } => body.child(match id {
                Some(_) => {
                    t("EditorPage", "This removes \"%1\" from Blockwork.").replace("%1", &name)
                }
                None => t(
                    "EditorPage",
                    "This removes the selected macro from Blockwork.",
                ),
            }),
            dialogs::Kind::MoveToFolder { name, folder, .. } => {
                let field = self.dialog_widget(
                    "dialog:field",
                    Widget::Field {
                        text: folder,
                        placeholder: t("LibraryPanel", "Work"),
                        width,
                    },
                    window,
                    cx,
                );
                let mut chips = div().w_full().flex().flex_wrap().gap(px(6.0));
                for folder in dialogs::folders(&self.state_json) {
                    let chip = self.dialog_widget(
                        &format!("dialog:folder:{folder}"),
                        Widget::Button(button(folder).icon("folder").size(None, 28.0)),
                        window,
                        cx,
                    );
                    chips = chips.child(chip);
                }
                body.gap(px(10.0))
                    .child(dim(t(
                        "LibraryPanel",
                        "Type a new folder name or pick one. Leave it empty to take \"%1\" out of its folder.",
                    )
                    .replace("%1", &name)))
                    .child(field)
                    .child(chips)
            }
            dialogs::Kind::Secret { editing } => {
                let t = |s| translate(&locale, "SettingsPage", s).to_owned();
                let name = self.dialog_widget(
                    "dialog:secret_name",
                    Widget::Masked {
                        text: editing.clone(),
                        placeholder: t("api token"),
                        width,
                        password: false,
                        read_only: !editing.is_empty(),
                    },
                    window,
                    cx,
                );
                let value = self.dialog_widget(
                    "dialog:field",
                    Widget::Masked {
                        text: String::new(),
                        placeholder: t("Paste it here"),
                        width,
                        password: true,
                        read_only: false,
                    },
                    window,
                    cx,
                );
                body.gap(px(8.0))
                    .child(div().child(t("Name")))
                    .child(name)
                    .child(div().child(t("Value")))
                    .child(value)
            }
            dialogs::Kind::Template => {
                let wide = width > 520.0;
                let mut grid = div().w_full().flex().flex_wrap().gap(px(10.0));
                let card_width = if wide { (width - 10.0) / 2.0 } else { width };
                for (i, template) in self.state.iter().flat_map(|s| &s.templates).enumerate() {
                    let id = template.id.clone();
                    grid = grid.child(
                        div()
                            .id(("template", i))
                            .w(px(card_width as f32))
                            .min_h(px(92.0))
                            .p(px(12.0))
                            .flex()
                            .gap(px(12.0))
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(kit.c("borderSoft"))
                            .bg(kit.c("field"))
                            .hover(|s| s.bg(kit.c("hover")).border_color(kit.c("accent")))
                            .cursor(CursorStyle::PointingHand)
                            .child(frame::icon(&kit, &template.icon, 22.0, "accent"))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(template.name.clone()),
                                    )
                                    .child(dim(template.description.clone())),
                            )
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.request(
                                    "new_macro_from_template",
                                    json!({"template": id}),
                                    cx,
                                );
                                shell.close_dialog(cx);
                            })),
                    );
                }
                body.child(
                    // min_h_0 lets the flex item shrink below its cards and scroll.
                    div()
                        .id("templates")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(grid),
                )
            }
            dialogs::Kind::ImportReview { .. }
            | dialogs::Kind::Bundle { .. }
            | dialogs::Kind::Message { .. } => self.files_body(body, kind, width, window, cx),
            dialogs::Kind::MacroSettings { tab } => {
                self.macro_settings_body(body, tab, width, window, cx)
            }
            dialogs::Kind::Block(d) => body.child(self.block_dialog_body(d, width, window, cx)),
            dialogs::Kind::Language { .. }
            | dialogs::Kind::Diagnostics { .. }
            | dialogs::Kind::KwinPlugin { .. } => {
                self.settings_dialog_body(kind, width, window, cx)
            }
            dialogs::Kind::RecordingSettings => {
                let state = self.state_json.clone();
                let switch = |name: &'static str, checked: bool, enabled: bool| Widget::Switch {
                    name: t("RecordingSettingsDialog", name),
                    checked,
                    enabled,
                };
                let mut column = body.gap(px(14.0));
                column = column.child(self.dialog_widget(
                    "dialog:mouse_movement",
                    switch(
                        "Record mouse movement",
                        state["record_mouse_movement"] == true,
                        true,
                    ),
                    window,
                    cx,
                ));
                column = column.child(self.dialog_widget(
                    "dialog:mouse_relative",
                    switch(
                        "Use relative mouse movement",
                        state["record_mouse_relative"] == true,
                        true,
                    ),
                    window,
                    cx,
                ));
                column = column.child(dim(if state["absolute_mouse_position_available"] == true {
                    t(
                        "RecordingSettingsDialog",
                        "Absolute positioning is available on this system.",
                    )
                } else {
                    t(
                        "RecordingSettingsDialog",
                        "Absolute positioning is unavailable; relative movement will be used.",
                    )
                }));
                if state["touch_recording_supported"] == true {
                    column = column.child(self.dialog_widget(
                        "dialog:touch",
                        switch(
                            "Record touchscreen gestures",
                            state["record_touch"] == true,
                            true,
                        ),
                        window,
                        cx,
                    ));
                }
                let controller = state["controller_input_enabled"] == true;
                column = column.child(self.dialog_widget(
                    "dialog:controller",
                    switch(
                        "Record controller input",
                        state["record_controller"] == true,
                        controller,
                    ),
                    window,
                    cx,
                ));
                if !controller {
                    column = column.child(dim(t(
                        "RecordingSettingsDialog",
                        "Turn on controller input in Settings to record a controller.",
                    )));
                }
                column = column.child(self.dialog_widget(
                    "dialog:review",
                    switch(
                        "Review recordings before adding them",
                        state["review_recordings"] != false,
                        true,
                    ),
                    window,
                    cx,
                ));
                let seconds = state["recording_countdown_secs"]
                    .as_u64()
                    .unwrap_or(3)
                    .min(10);
                let slider = self.dialog_widget(
                    "dialog:countdown",
                    Widget::Slider {
                        value: seconds as f64,
                        from: 0.0,
                        to: 10.0,
                        step: 1.0,
                        ticks: true,
                        width: 280.0,
                    },
                    window,
                    cx,
                );
                let shown = if seconds == 0 {
                    t("RecordingSettingsDialog", "Off")
                } else {
                    activity::plural(
                        &locale,
                        "RecordingSettingsDialog",
                        "%n second(s)",
                        seconds as usize,
                    )
                };
                column
                    .child(div().h(px(1.0)).w_full().bg(kit.c("borderSoft")))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .child(t("RecordingSettingsDialog", "Countdown")),
                            )
                            .child(dim(t(
                                "RecordingSettingsDialog",
                                "How long Record waits before it starts, so you can switch to the app you want to record.",
                            )))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(slider)
                                    .child(shown),
                            ),
                    )
            }
        };
        self.dialog_widgets.end();
        body.into_any_element()
    }

    /// The language list picks a row as it moves; Enter or a double click accepts.
    fn language_event(
        &mut self,
        _: &Entity<StitchList>,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = dialogs::languages(self.locale(), &self.dialog_query);
        match *event {
            ListEvent::CurrentChanged(i) => {
                if let (Some(dialogs::Kind::Language { selected }), Some(row)) =
                    (self.dialog.as_mut().map(|d| &mut d.kind), rows.get(i))
                {
                    *selected = row.id.clone();
                    cx.notify();
                }
            }
            ListEvent::Activated(_) => self.finish_dialog(0, "", window, cx),
        }
    }

    /// The settings page's dialogs: language, input diagnostics, KWin plugin.
    fn settings_dialog_body(
        &mut self,
        kind: dialogs::Kind,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(kit.c("text"));
        let dim = |text: String| {
            div()
                .w_full()
                .text_size(px(12.0))
                .line_height(px(block_dialogs::line(&kit, 12.0, 400) as f32))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        match kind {
            dialogs::Kind::Language { selected } => {
                let t = |s| translate(&locale, "SettingsPage", s).to_owned();
                let search = self.dialog_widget(
                    "dialog:field",
                    Widget::Field {
                        text: String::new(),
                        placeholder: t("Search languages"),
                        width,
                    },
                    window,
                    cx,
                );
                let wide = width - 2.0 >= 360.0;
                let langs = dialogs::languages(&locale, &self.dialog_query);
                let rows: Vec<ListRow> = langs
                    .iter()
                    .map(|l| ListRow {
                        detail: if l.percent < 0.0 {
                            String::new()
                        } else {
                            format!("{:.1}%", l.percent)
                        },
                        ..ListRow::new(l.text.clone())
                    })
                    .collect();
                let at = langs.iter().position(|l| l.id == selected);
                let percents: Vec<f64> = langs.iter().map(|l| l.percent).collect();
                let meter_kit = kit.clone();
                let row_end: blockstitch_gpui::list::RowEnd = Rc::new(move |i, _, _| {
                    let p = percents.get(i).copied().unwrap_or(-1.0);
                    if p >= 0.0 && wide {
                        progress::bar(&meter_kit, p / 100.0, 68.0, progress::Look::METER)
                            .into_any_element()
                    } else {
                        gpui::Empty.into_any_element()
                    }
                });
                let list = match &self.settings.language_list {
                    Some((list, _)) => list.clone(),
                    // The list takes the keyboard on open, at the chosen row.
                    None => {
                        let list = cx.new(|cx| {
                            let mut l = StitchList::new(kit.clone(), vec![], (0.0, 0.0), cx);
                            l.fill = true;
                            l.bold_current = true;
                            l.detail_width = Some(54.0);
                            l.header = Some(ListHeader {
                                text: t("Language"),
                                detail: t("Completeness"),
                            });
                            l
                        });
                        let events = cx.subscribe_in(&list, window, Self::language_event);
                        list.update(cx, |l, cx| {
                            l.set_rows(rows.clone(), cx);
                            l.focus(window, cx);
                        });
                        self.settings.language_list = Some((list.clone(), events));
                        list
                    }
                };
                list.update(cx, |l, cx| {
                    if l.rows() != rows.as_slice() {
                        l.set_rows(rows, cx);
                    }
                    l.row_end = Some(row_end);
                    l.set_current(at, cx);
                });
                body.gap(px(12.0))
                    .child(dim(t("Untranslated text appears in English.")))
                    .child(search)
                    .child(list)
            }
            dialogs::Kind::Diagnostics { report, error } => {
                let t = |s| translate(&locale, "InputDiagnosticsDialog", s).to_owned();
                let has_report = report.is_some();
                let copy = self.dialog_widget(
                    "dialog:copy",
                    Widget::Button(button(t("Copy")).icon("copy").enabled(has_report)),
                    window,
                    cx,
                );
                let refresh = self.dialog_widget(
                    "dialog:refresh",
                    Widget::Button(button(t("Check again")).icon("refresh-cw")),
                    window,
                    cx,
                );
                body.gap(px(10.0))
                    .child(dim(t("Which input devices, permissions and services Blockwork can use right now. It doesn't include your macros or anything you typed.")))
                    .when(!error.is_empty(), |d| {
                        d.child(div().text_color(kit.c("danger")).child(error))
                    })
                    .child(
                        div()
                            .id("diagnostics-report")
                            .h(px(300.0))
                            .flex_none()
                            .p(px(6.0))
                            .overflow_scroll()
                            .rounded(px(6.0))
                            .bg(kit.c("field"))
                            .border_1()
                            .border_color(kit.c("borderSoft"))
                            .font_family(blockstitch_gpui::label::mono_family())
                            .text_size(px(11.0))
                            .whitespace_nowrap()
                            .children(
                                report
                                    .unwrap_or_else(|| t("Checking…"))
                                    .lines()
                                    .map(|line| div().child(line.to_owned()))
                                    .collect::<Vec<_>>(),
                            ),
                    )
                    .child(div().flex().gap(px(8.0)).child(copy).child(refresh))
            }
            dialogs::Kind::KwinPlugin {
                plugin,
                build,
                busy,
                outcome,
                failed,
            } => {
                let t = |s| translate(&locale, "KwinPluginDialog", s).to_owned();
                let state = plugin["state"].as_str().unwrap_or_default();
                let field = |k: &str| plugin[k].as_str().unwrap_or_default().to_owned();
                let lead = match state {
                    "outdated" => t("The plugin was built for KWin %1, and Plasma now runs KWin %2. Update it to keep using background input.")
                        .replace("%1", &field("installed_for"))
                        .replace("%2", &field("kwin")),
                    "stale" => {
                        let mut running = field("running_plugin");
                        if running.is_empty() {
                            running = field("installed_plugin");
                        }
                        t("This version of Blockwork comes with a newer KWin plugin (%1, you have %2). Update it to keep background input working.")
                            .replace("%1", &field("plugin"))
                            .replace("%2", &running)
                    }
                    _ if build => t("If background input still isn't running after you logged out and back in, the downloaded plugin may not suit your distro's Qt. Blockwork can build it on this computer instead."),
                    _ => t("The In window block's background input runs inside KWin, Plasma's window manager, through a small plugin."),
                };
                let mut column = body
                    .gap(px(10.0))
                    .child(lead)
                    .child(dim(t("Blockwork downloads the build made for your KWin (%1) from its GitHub releases, or builds it on this computer when there isn't one. It's installed for your user only, so no password is needed, and Remove in Settings > Access takes it out again.").replace("%1", &field("kwin"))));
                if busy {
                    // A sweeping bar under the text, so a long build reads as working.
                    let (kit_bar, scale) = (
                        kit.clone(),
                        self.state_json["animation_speed"].as_f64().unwrap_or(1.0),
                    );
                    let bar = self
                        .settings
                        .kwin_progress
                        .get_or_insert_with(|| {
                            cx.new(|_| {
                                blockstitch_gpui::progress::StitchProgress::new(
                                    kit_bar, None, width,
                                )
                            })
                        })
                        .clone();
                    bar.update(cx, |bar, _| {
                        bar.size = (width, 6.0);
                        bar.duration_scale = scale;
                    });
                    column = column
                        .child(dim(t(
                            "Installing... building it here can take a minute or two.",
                        )))
                        .child(bar);
                } else {
                    self.settings.kwin_progress = None;
                }
                if !outcome.is_empty() {
                    let mut text = outcome.clone();
                    if let Some(first) = text.get(..1) {
                        text = first.to_uppercase() + &text[1..];
                    }
                    if !failed {
                        text.push('.');
                    }
                    column = column.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(kit.c(if failed { "danger" } else { "running" }))
                            .child(text),
                    );
                }
                if !busy && (outcome.is_empty() || failed) {
                    let label = if failed {
                        t("Try again")
                    } else if matches!(state, "missing" | "") {
                        t("Install")
                    } else {
                        t("Update")
                    };
                    let install = self.dialog_widget(
                        "dialog:install",
                        Widget::Button(button(label).icon("download").primary(true)),
                        window,
                        cx,
                    );
                    column = column.child(div().flex().child(install));
                }
                column
            }
            _ => body,
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.state_json["combo_capture"].is_null() || event.is_held {
            // The debugger's F8 and F10, while its bar shows.
            if let Some((paused, strands)) = self.debug_shown().filter(|_| !event.is_held) {
                match key {
                    "f8" => {
                        let action = if paused { "resume" } else { "pause" };
                        self.request("debug_action", json!({"action": action}), cx);
                    }
                    "f10" if !strands.is_empty() => {
                        self.request("debug_action", json!({"action": "step"}), cx)
                    }
                    _ => {}
                }
            }
            if key == "escape"
                && let Some(ui) = self.library.take()
            {
                if let Some(handle) = ui.previous_focus {
                    window.focus(&handle, cx);
                }
                cx.notify();
                cx.stop_propagation();
            }
            return;
        }
        if key == "escape" {
            self.request("cancel_combo_capture", json!({}), cx);
        } else if let Some(code) = settings::web_code(key) {
            let modifiers = keys::combo_modifiers(&event.keystroke.modifiers, &window.modifiers());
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
        let phase = header::phase(&self.state_json);
        let full = format!("header:{key}");
        if let Some(name) = a11y::header_name(key, self.sidebar.collapsed, phase) {
            let name = self.tr("EditorPage", name);
            // Run has its label beside the icon until the toolbar narrows.
            if key != "run" || header::tier(self.content_size(window).0) >= 2 {
                self.widgets.tip(&full, name.clone());
            }
            self.widgets.name(&full, name);
        }
        if let Some(tip) = header::tooltip(key) {
            let tip = self.tr("EditorPage", tip);
            self.widgets.tip(&full, tip);
        }
        self.widget(&format!("header:{key}"), Widget::Button(spec), window, cx)
    }

    /// Wraps `child` so menus can open under where it was painted.
    fn anchor(&self, key: &'static str, child: impl IntoElement) -> AnyElement {
        let anchors = self.anchors.clone();
        div()
            .relative()
            .flex_none()
            .child(child)
            .child(
                canvas(
                    move |bounds, _, _| {
                        anchors.borrow_mut().insert(key, bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }

    /// PageHeader.qml: logo, the page's controls, then the window buttons.
    fn page_header(&self, controls: Vec<AnyElement>, logo: bool, window: &Window) -> AnyElement {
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
            .border_1()
            .border_color(kit.c("borderSoft"))
            .when(logo, |bar| bar.child(frame::logo(window)))
            .children(controls)
            .when(frame::client(window), |bar| {
                bar.child(div().w(px(0.0)))
                    .child(frame::window_buttons(kit, window))
            });
        frame::title_bar(bar, self.moving.clone()).into_any_element()
    }

    fn editor_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s| translate(&locale, "EditorPage", s).to_owned();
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
        let (width, _) = self.content_size(window);
        let tier = header::tier(width);
        let has_macro = !self.record.is_null();
        let selected = !self.state_json["macro_selected"].is_null();
        let icon_button =
            |icon: &str, on: bool| button("").icon(icon).size(Some(34.0), 34.0).enabled(on);
        let sidebar =
            self.header_button("sidebar", icon_button("panel-left", has_macro), window, cx);
        let library = div()
            .id("header-library")
            .role(gpui::Role::Button)
            .aria_label(t("Macro library"))
            .h(px(34.0))
            .w(px(header::library_width(width) as f32))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(7.0))
            .pl(px(10.0))
            .pr(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(kit.c(if self.library.is_some() {
                "accent"
            } else {
                "border"
            }))
            .bg(kit.c("panelRaised"))
            .hover(|s| s.bg(kit.c("hover")))
            .cursor(CursorStyle::PointingHand)
            .on_click(cx.listener(|shell, _, window, cx| {
                shell.library_tip.clear(cx);
                shell.header_action("library", window, cx)
            }))
            .on_hover(cx.listener(|shell, hovered: &bool, _, cx| {
                let at = shell.anchors.borrow().get("library").copied();
                let target = at.filter(|_| *hovered && shell.library.is_none()).map(|b| {
                    let top = point(b.origin.x + b.size.width / 2.0, b.origin.y);
                    let text = shell.tr("EditorPage", "Macro library");
                    (text, top, blockstitch_gpui::tooltip::TOOLTIP_DELAY)
                });
                shell
                    .library_tip
                    .hover(target, |s: &mut Shell| &mut s.library_tip, cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(kit.c(if has_macro { "text" } else { "textDim" }))
                    .child(name),
            )
            .child(frame::icon(&kit, "chevron-down", 14.0, "textDim"));
        let library = self.anchor("library", library);
        let library_tip = self.library_tip.element(&kit);
        let macro_menu =
            self.header_button("macro_menu", icon_button("ellipsis", true), window, cx);
        let macro_menu = self.anchor("macro_menu", macro_menu);
        let accent = kit.painter().c("accent");
        let run = self.header_button(
            "run",
            button(if tier < 2 { t("Run") } else { String::new() })
                .icon("play")
                .filled(accent)
                .size(Some(if tier < 2 { 76.0 } else { 34.0 }), 34.0)
                .enabled(selected),
            window,
            cx,
        );
        let countdown = header::phase(&self.state_json) == "Countdown";
        let record_width = if tier < 1 {
            let measure = kit.painter().measure;
            let widest = [t("Record"), t("Stop"), t("Cancel (%1)").replace("%1", "88")]
                .iter()
                .map(|label| measure.advance(label, 13.0, NORMAL))
                .fold(0.0, f64::max);
            header::record_width(widest)
        } else {
            34.0
        };
        let mut record = button(if tier < 1 {
            header::recording_label(&locale, &self.state_json)
        } else {
            String::new()
        })
        .icon(header::recording_icon(&self.state_json))
        .size(Some(record_width), 34.0)
        .enabled(selected);
        record.icon_filled = !countdown;
        record.icon_color = Some(kit.painter().c(if countdown { "text" } else { "danger" }));
        let record = self.header_button("record", record, window, cx);
        let recording_settings = self.header_button(
            "recording_settings",
            button("").icon("chevron-down").size(Some(26.0), 34.0),
            window,
            cx,
        );
        let mut controls = vec![
            sidebar,
            library,
            macro_menu,
            div().flex_1().into_any_element(),
            run,
            div()
                .flex()
                .flex_none()
                .child(record)
                .child(div().ml(px(-1.0)).child(recording_settings))
                .into_any_element(),
            div().flex_1().into_any_element(),
        ];
        if tier < 3 {
            controls.push(self.header_button(
                "undo",
                icon_button("undo", self.state_json["can_undo"] == true),
                window,
                cx,
            ));
            controls.push(self.header_button(
                "redo",
                icon_button("redo", self.state_json["can_redo"] == true),
                window,
                cx,
            ));
            controls.push(self.header_button(
                "save_macro",
                icon_button("save", has_macro),
                window,
                cx,
            ));
        } else {
            let edit = self.header_button("edit_menu", icon_button("ellipsis", true), window, cx);
            controls.push(self.anchor("edit_menu", edit));
        }
        controls.push(self.header_button(
            "open_settings",
            icon_button("settings", true),
            window,
            cx,
        ));
        let header = self.page_header(controls, tier < 3, window);
        let popup = self
            .library
            .is_some()
            .then(|| self.library_panel(window, cx));
        div()
            .flex_none()
            .child(header)
            .children(popup)
            .children(library_tip)
            .into_any_element()
    }

    /// LibraryPanel.qml, open under the library button.
    fn library_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s| translate(&locale, "LibraryPanel", s).to_owned();
        let at = self.below("library");
        let height = (f32::from(window.viewport_size().height) - 80.0).min(560.0);
        let ui = self.library.as_mut().expect("open library");
        let opening = self.widgets.control("library:query").is_none();
        if opening {
            ui.previous_focus = window.focused(cx);
        }
        let text = ui.query.clone();
        let selected = ui.selected.clone();
        let scroll = ui.scroll.clone();
        let query = self.widget(
            "library:query",
            Widget::Field {
                text,
                placeholder: t("Search macros"),
                width: 360.0,
            },
            window,
            cx,
        );
        if opening && let Some(field) = self.widgets.control("library:query") {
            let handle = field.read(cx).focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&handle, cx));
        }
        let rows = self.library_rows();
        let current = self.record["id"].as_str().unwrap_or_default().to_owned();
        let mut list = div()
            .id("library-list")
            .track_scroll(&scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col();
        if rows.is_empty() {
            let empty = self.state.as_ref().is_none_or(|s| s.library.is_empty());
            list = list.items_center().justify_center().child(
                div().text_color(kit.c("textDim")).child(t(if empty {
                    "No macros yet"
                } else {
                    "No macros match"
                })),
            );
        }
        for (i, row) in rows.into_iter().enumerate() {
            let group: SharedString = format!("library-row-{i}").into();
            let element = match row {
                library::Row::Folder { name, count, open } => {
                    let more = self.widget(
                        &format!("library:folder_more:{name}"),
                        Widget::Button(button("").icon("ellipsis").flat().size(Some(28.0), 28.0)),
                        window,
                        cx,
                    );
                    let menu_folder = name.clone();
                    div()
                        .id(("library-row", i))
                        .group(group.clone())
                        .h(px(32.0))
                        .flex_none()
                        .px(px(6.0))
                        .cursor(CursorStyle::PointingHand)
                        .child(
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .pl(px(10.0))
                                .pr(px(6.0))
                                .rounded(px(6.0))
                                .hover(|s| s.bg(kit.c("panelRaised")))
                                .child(frame::icon(
                                    &kit,
                                    if open {
                                        "chevron-down"
                                    } else {
                                        "chevron-right"
                                    },
                                    14.0,
                                    "textDim",
                                ))
                                .child(frame::icon(&kit, "folder", 15.0, "warning"))
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(kit.c("textDim"))
                                        .child(count.to_string()),
                                )
                                .child(
                                    div()
                                        .invisible()
                                        .group_hover(group, |s| s.visible())
                                        .child(more),
                                ),
                        )
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            if let Some(ui) = &mut shell.library {
                                ui.selected = None;
                            }
                            if !shell.collapsed_folders.remove(&name) {
                                shell.collapsed_folders.insert(name.clone());
                            }
                            cx.notify();
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                                shell.folder_menu(menu_folder.clone(), event.position, window, cx);
                            }),
                        )
                        .into_any_element()
                }
                library::Row::Macro {
                    id,
                    name,
                    nested,
                    restricted,
                    always_listening,
                } => {
                    let is_current = id == current;
                    let highlighted = selected.as_ref().unwrap_or(&current) == &id;
                    let running = self.running.iter().any(|r| *r == id);
                    let more = self.widget(
                        &format!("library:more:{id}"),
                        Widget::Button(button("").icon("ellipsis").flat().size(Some(28.0), 28.0)),
                        window,
                        cx,
                    );
                    let (open_id, menu_id) = (id.clone(), id.clone());
                    div()
                        .id(("library-row", i))
                        .group(group.clone())
                        .h(px(38.0))
                        .flex_none()
                        .px(px(6.0))
                        .cursor(CursorStyle::PointingHand)
                        .child(
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .pl(px(if nested { 28.0 } else { 10.0 }))
                                .pr(px(6.0))
                                .rounded(px(6.0))
                                .when(highlighted, |d| d.bg(kit.c("selection")))
                                .when(!highlighted, |d| d.hover(|s| s.bg(kit.c("panelRaised"))))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .when(is_current, |d| d.font_weight(FontWeight::SEMIBOLD))
                                        .child(if name.is_empty() { t("Untitled") } else { name }),
                                )
                                .when(running, |d| {
                                    d.child(
                                        div().size(px(8.0)).rounded(px(4.0)).bg(kit.c("running")),
                                    )
                                })
                                .when(restricted, |d| {
                                    d.child(frame::icon(&kit, "lock", 14.0, "textDim"))
                                })
                                .when(always_listening, |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(kit.c("accent"))
                                            .child(t("Always listening")),
                                    )
                                })
                                .child(
                                    div()
                                        .invisible()
                                        .group_hover(group, |s| s.visible())
                                        .child(more),
                                ),
                        )
                        .on_click(
                            cx.listener(move |shell, _, _, cx| shell.open_macro(&open_id, cx)),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                                shell.row_menu(menu_id.clone(), event.position, window, cx);
                            }),
                        )
                        .into_any_element()
                }
            };
            list = list.child(element);
        }
        let new = self.widget(
            "library:new",
            Widget::Button(button(t("New")).icon("plus").size(None, 32.0)),
            window,
            cx,
        );
        let template = self.widget(
            "library:template",
            Widget::Button(button(t("Template")).icon("sparkles").size(None, 32.0)),
            window,
            cx,
        );
        let browse = self.tr("LibraryPanel", "Browse Community macros");
        self.widgets.tip("library:community", browse);
        let community = self.widget(
            "library:community",
            Widget::Button(button("").icon("globe").size(Some(32.0), 32.0)),
            window,
            cx,
        );
        let import = self.widget(
            "library:import",
            Widget::Button(button(t("Import...")).icon("download").size(None, 32.0)),
            window,
            cx,
        );
        deferred(
            anchored().position(at).snap_to_window().child(
                div()
                    .id("library")
                    .occlude()
                    .w(px(380.0))
                    .h(px(height))
                    .flex()
                    .flex_col()
                    .rounded(px(10.0))
                    .bg(kit.c("panel"))
                    .border_1()
                    .border_color(kit.c("border"))
                    .text_size(px(13.0))
                    .text_color(kit.c("text"))
                    .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                        // A press in a menu the panel opened keeps it open.
                        if shell.menu.is_none() && shell.dialog.is_none() {
                            shell.library = None;
                            shell.popup_closed = Some(Instant::now());
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .p(px(10.0))
                            .pb(px(6.0))
                            .on_key_down(cx.listener(Self::library_query_key))
                            .child(query),
                    )
                    .child(list)
                    .child(
                        div()
                            .h(px(1.0))
                            .w_full()
                            .flex_none()
                            .bg(kit.c("borderSoft")),
                    )
                    .child(
                        div()
                            .p(px(10.0))
                            .flex()
                            .flex_none()
                            .gap(px(6.0))
                            .child(new)
                            .child(template)
                            .child(div().flex_1())
                            .child(community)
                            .child(import),
                    ),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }

    fn banners(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let kit = self.kit.clone();
        let mut out = vec![];
        let banner = |background: &str, border: &str| {
            div()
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
                    .h(px(BANNER))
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
            let label = |strand: &Value| {
                let block = strand["block_id"].as_str().unwrap_or_default();
                block_label(&self.record, block, self.locale())
            };
            let text = match strands.first() {
                Some(strand) if strands.len() > 1 => activity::plural(
                    self.locale(),
                    "EditorPage",
                    "Paused before \"%1\" (%n strand(s) waiting)",
                    strands.len(),
                )
                .replace("%1", &label(strand)),
                Some(strand) => self
                    .tr("EditorPage", "Paused before \"%1\"")
                    .replace("%1", &label(strand)),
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
            let chips = strands.first().map(|strand| {
                let mut values: Vec<String> = strand["variables"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|v| format!("{} = {}", plain(&v[0]), plain(&v[1])))
                    .collect();
                values.extend(strand["lists"].as_array().into_iter().flatten().map(|l| {
                    let items: Vec<String> =
                        l[1].as_array().into_iter().flatten().map(plain).collect();
                    format!("{}: [{}]", plain(&l[0]), items.join(", "))
                }));
                let mut row = div()
                    .h(px(24.0))
                    .mt(px(6.0))
                    .mb(px(2.0))
                    .flex()
                    .gap(px(6.0))
                    .overflow_hidden();
                if values.is_empty() {
                    row = row.items_center().child(
                        div()
                            .text_size(px(12.0))
                            .text_color(kit.c("textDim"))
                            .child(self.tr("EditorPage", "No variables")),
                    );
                }
                for value in values {
                    row = row.child(
                        div()
                            .h(px(24.0))
                            .max_w(px(320.0))
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .rounded(px(12.0))
                            .bg(kit.c("field"))
                            .border_1()
                            .border_color(kit.c("border"))
                            .text_size(px(12.0))
                            .font_family(blockstitch_gpui::label::mono_family())
                            .child(div().truncate().child(value)),
                    );
                }
                row
            });
            out.push(
                banner(background, border)
                    .h(px(debug_height(chips.is_some())))
                    .flex_col()
                    .items_stretch()
                    .pt(px(7.0))
                    .child(
                        div()
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(frame::icon(
                                &kit,
                                if paused { "pause" } else { "play" },
                                16.0,
                                if paused { "warning" } else { "running" },
                            ))
                            .child({
                                let paused_at = strands
                                    .first()
                                    .and_then(|s| s["block_id"].as_str())
                                    .map(str::to_owned);
                                div()
                                    .id("debug-text")
                                    .flex_1()
                                    .truncate()
                                    .child(text)
                                    .when_some(paused_at, |d, id| {
                                        d.cursor(CursorStyle::PointingHand).on_click(
                                            cx.listener(move |shell, _, _, cx| {
                                                shell.reveal(&id, cx)
                                            }),
                                        )
                                    })
                            })
                            .children(buttons),
                    )
                    .children(chips)
                    .into_any_element(),
            );
        }
        out
    }

    fn editor_page(
        &mut self,
        sidebar_fraction: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let header = self.editor_header(window, cx);
        let banners = self.banners(window, cx);
        let mut page = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .children(banners);
        if let (Some(editor), Some(canvas)) = (self.editor.clone(), self.canvas.clone()) {
            let palette = editor.read(cx).palette.clone();
            let width = palette.read(cx).state.width * sidebar_fraction;
            if self.sidebar.moving() {
                window.request_animation_frame();
            }
            let show = sidebar_fraction == 1.0 && !self.sidebar.moving();
            let resize = show && {
                let palette = palette.read(cx);
                palette.state.layout != "flyout" || palette.flyout_shown()
            };
            page = page
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        // Keep pointer motion in one view from rebuilding its sibling.
                        .child(canvas.cached(gpui::StyleRefinement::default().size_full()))
                        .when(width > 0.0, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .bottom_0()
                                    .w(px(width as f32))
                                    .overflow_hidden()
                                    .occlude()
                                    .child(
                                        palette
                                            .cached(gpui::StyleRefinement::default().size_full()),
                                    )
                                    .when(resize, |panel| {
                                        panel.child(self.sidebar.size.handle(
                                            width,
                                            (180., self.sidebar.max_width.unwrap_or(600.)),
                                            kit.c("accent"),
                                            |shell| &mut shell.sidebar.size,
                                            cx,
                                        ))
                                    }),
                            )
                        })
                        .child(editor.read(cx).overlay(show, cx))
                        .children(self.recording_overlay(cx)),
                )
                .child(self.activity_panel(frame::corner(window), window, cx));
        } else if self.state.is_some() {
            page = page.child(
                div().flex_1().flex().items_center().justify_center().child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.0))
                        .child(frame::icon(&kit, "blocks", 48.0, "textDim"))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.tr("EditorPage", "No macro selected")),
                        )
                        .child(div().text_color(kit.c("textDim")).child(
                            self.tr("EditorPage", "Choose a macro above or create a new one."),
                        )),
                ),
            );
        }
        page
    }

    /// ActivityPanel.qml: a status strip that opens into the run log.
    fn activity_panel(
        &mut self,
        corner: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s| translate(&locale, "ActivityPanel", s).to_owned();
        let macro_id = self.record["id"].as_str().unwrap_or_default().to_owned();
        let empty = vec![];
        let entries = self.state.as_ref().map_or(&empty, |s| &s.run_log);
        let any_entries = !entries.is_empty();
        let now = chrono::Utc::now().timestamp_millis();
        let summary = &self.activity_summary;
        let has_trace = activity::has_trace(&self.completed_trace, &macro_id);
        if !has_trace {
            self.activity.trace = false;
        }
        let ui = self.activity;
        let (status, (dot, tone), errors) = if ui.trace {
            (t("Completed manual run"), ("textDim", "textDim"), 0)
        } else {
            (
                activity::status_text(&locale, summary, now),
                activity::tones(summary),
                summary.recent_errors,
            )
        };
        let count = if ui.all_macros {
            entries.len()
        } else {
            summary.count
        };
        let mut offset = None;
        let rows: Vec<AnyElement> = ui
            .log_rows(entries, &macro_id)
            .enumerate()
            .map(|(i, entry)| {
                let offset = *offset
                    .get_or_insert_with(|| chrono::Local::now().offset().local_minus_utc() as i64);
                let error = entry.level == Level::Error;
                // ActivityPanel's `linked`: an error on a block of this macro.
                let linked = (error && !entry.block_id.is_empty() && entry.macro_id == macro_id)
                    .then(|| entry.block_id.clone());
                div()
                    .id(("activity-row", i))
                    .w_full()
                    .px(px(8.0))
                    .py(px(3.0))
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .rounded(px(4.0))
                    .when(error, |d| d.bg(gpui::rgba(0xff484826)))
                    .child(
                        div()
                            .font_family(blockstitch_gpui::label::mono_family())
                            .text_size(px(11.0))
                            .text_color(kit.c("textDim"))
                            .child(activity::clock(entry.time_ms, offset)),
                    )
                    .when(ui.all_macros, |d| {
                        d.child(
                            div()
                                .w(px(110.0))
                                .flex_none()
                                .truncate()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(kit.c("textDim"))
                                .child(entry.source.clone()),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .text_color(kit.c(if error {
                                "danger"
                            } else if entry.event.is_some() {
                                "textDim"
                            } else {
                                "text"
                            }))
                            .child(entry.message.clone()),
                    )
                    .when_some(linked, |d, id| {
                        d.cursor(CursorStyle::PointingHand)
                            .hover(|s| s.bg(gpui::rgba(0xff484840)))
                            .child(frame::icon(&kit, "crosshair", 14.0, "danger"))
                            .on_click(cx.listener(move |shell, _, _, cx| shell.reveal(&id, cx)))
                    })
                    .into_any_element()
            })
            .collect();
        if count != self.activity_count {
            self.activity_count = count;
            self.activity_scroll.scroll_to_bottom();
        }
        let small = |text: String, on: bool| {
            let mut b = button(text).primary(on).size(None, 22.0);
            b.font_size = Some(11.0);
            b
        };
        let tabs = if ui.expanded {
            let this = self.widget(
                "activity:this",
                Widget::Button(small(t("This macro"), !ui.trace && !ui.all_macros)),
                window,
                cx,
            );
            let all = self.widget(
                "activity:all",
                Widget::Button(small(t("All"), !ui.trace && ui.all_macros)),
                window,
                cx,
            );
            let trace = has_trace.then(|| {
                self.widget(
                    "activity:trace",
                    Widget::Button(small(t("Run trace"), ui.trace)),
                    window,
                    cx,
                )
            });
            let clear_tip = self.tr("ActivityPanel", "Clear the log");
            self.widgets.tip("activity:clear", clear_tip);
            let clear = self.widget(
                "activity:clear",
                Widget::Button(
                    button("")
                        .icon("trash")
                        .size(Some(22.0), 22.0)
                        .enabled(any_entries),
                ),
                window,
                cx,
            );
            Some(
                div()
                    .flex()
                    .gap(px(4.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(this)
                    .child(all)
                    .children(trace)
                    .when(!ui.trace, |d| d.child(clear)),
            )
        } else {
            None
        };
        let strip = div()
            .id("activity-strip")
            .h(px(activity::STRIP))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .cursor(CursorStyle::PointingHand)
            .on_click(cx.listener(|shell, _, _, cx| {
                shell.activity.expanded = !shell.activity.expanded;
                cx.notify();
            }))
            .child(div().size(px(8.0)).rounded(px(4.0)).bg(kit.c(dot)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(kit.c(tone))
                    .child(status),
            )
            .when(errors > 0, |d| {
                d.child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(kit.c("danger"))
                        .child(activity::plural(
                            &locale,
                            "ActivityPanel",
                            "%n error(s)",
                            errors,
                        )),
                )
            })
            .children(tabs)
            .child(frame::icon(
                &kit,
                if ui.expanded {
                    "chevron-down"
                } else {
                    "chevron-up"
                },
                16.0,
                "textDim",
            ));
        let mut panel = div()
            .h(px(if ui.expanded {
                activity::PANEL
            } else {
                activity::STRIP
            }))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_b(corner)
            .bg(kit.c("panel"))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .child(strip);
        if ui.expanded {
            panel = panel.child(div().h(px(1.0)).flex_none().bg(kit.c("borderSoft")));
            let failures = if ui.trace {
                activity::trace_rows(&self.completed_trace)
            } else {
                Vec::new()
            };
            let list = if ui.trace && failures.is_empty() {
                div()
                    .id("activity-trace")
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(t("No explicit errors in the retained trace."))
            } else if ui.trace {
                let mut list = div()
                    .id("activity-trace")
                    .flex_1()
                    .min_h_0()
                    .p(px(4.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.0));
                for (group, ids) in failures.iter().enumerate() {
                    let mut column = div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().h(px(1.0)).w_full().bg(kit.c("borderSoft")));
                    for (i, id) in ids.iter().enumerate() {
                        let failure = i + 1 == ids.len();
                        let label = activity::trace_label(&self.record, id, &locale);
                        let shown = if label.is_empty() {
                            t("Block removed")
                        } else {
                            label.clone()
                        };
                        let text = if failure {
                            t("Failed block - %1").replace("%1", &shown)
                        } else {
                            t("Caller %1 - %2")
                                .replacen("%1", &(i + 1).to_string(), 1)
                                .replacen("%2", &shown, 1)
                        };
                        let mut spec = button(text)
                            .icon("crosshair")
                            .flat()
                            .enabled(!label.is_empty())
                            .size(None, 24.0);
                        spec.danger = failure;
                        spec.font_size = Some(12.0);
                        column = column.child(self.widget(
                            &format!("activity:trace:{group}:{i}"),
                            Widget::Button(spec),
                            window,
                            cx,
                        ));
                    }
                    list = list.child(column);
                }
                list
            } else if rows.is_empty() {
                div()
                    .id("activity-list")
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(t(if ui.all_macros {
                        "Nothing yet. Runs, triggers, log blocks and errors show up here."
                    } else {
                        "Nothing yet for this macro."
                    }))
            } else {
                div()
                    .id("activity-list")
                    .flex_1()
                    .min_h_0()
                    .p(px(4.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.activity_scroll)
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .children(rows)
            };
            panel = panel.child(list);
        }
        panel.into_any_element()
    }

    fn settings_page(
        &mut self,
        pane_cover: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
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
            true,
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
        let (width, _) = self.content_size(window);
        let columns = if width - f64::from(NAV) - 56.0 >= 1120.0 {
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
        div().size_full().flex().flex_col().child(header).child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .child(nav)
                .child(page)
                .when_some(pane_cover, |row, opacity| {
                    row.child(
                        div()
                            .absolute()
                            .inset_0()
                            .left(px(NAV))
                            .rounded_br(frame::corner(window))
                            .bg(kit.c("window").opacity(opacity)),
                    )
                }),
        )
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
                Piece::Control(key, widget) => {
                    if let Some(tip) = settings::tooltip(&key) {
                        let tip = self.tr("SettingsPage", tip);
                        self.widgets.tip(&key, tip);
                    }
                    self.widget(&key, widget, window, cx)
                }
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
                    // SettingsRow's title names its controls, as Accessible.name does in Qt.
                    for piece in &pieces {
                        if let Piece::Control(key, _) = piece {
                            self.widgets.name(key, title.clone());
                        }
                    }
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
                                    .when(mono, |d| {
                                        d.font_family(blockstitch_gpui::label::mono_family())
                                    })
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

/// The debug bar's height: its row, and the variable chips when paused.
fn debug_height(chips: bool) -> f32 {
    7.0 + 28.0 + 7.0 + if chips { 32.0 } else { 0.0 }
}

/// A JSON value as text, strings without quotes.
fn plain(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A paused block's name for the debug bar, as EditorPage.blockLabel words it.
fn block_label(record: &Value, id: &str, locale: &str) -> String {
    let t = |s| translate(locale, "EditorPage", s).to_owned();
    let Some(instruction) = editor::find_instruction(&record["strands"], id) else {
        return t("a block");
    };
    let kind = instruction["type"].as_str().unwrap_or_default();
    if kind == "CallBlock" || kind == "BranchCallBlock" {
        let defined = record["block_defs"]
            .as_array()
            .is_some_and(|defs| defs.iter().any(|d| d["id"] == instruction["block_id"]));
        return t(if defined { "custom block" } else { "a block" });
    }
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in kind.chars() {
        if c.is_ascii_uppercase()
            && prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
        {
            out.push(' ');
        }
        out.push(c);
        prev = Some(c);
    }
    out.to_lowercase()
}

impl Shell {
    fn error_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.state.as_ref()?;
        let message = SharedString::from(self.status.clone()?);
        let label = self.tr("Main", "Dismiss error");
        self.widgets.name("dismiss-error", label.clone());
        self.widgets.tip("dismiss-error", label);
        let dismiss = self.widget(
            "dismiss-error",
            Widget::Button(button("").icon("x").flat().size(Some(28.0), 28.0)),
            window,
            cx,
        );
        let kit = &self.kit;
        Some(
            div()
                .id("app-error-notice")
                .occlude()
                .absolute()
                .top(px(HEADER + 12.0))
                .right(px(16.0))
                .w(px(388.0))
                .min_h(px(48.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(kit.c("dangerBorder"))
                .bg(kit.c("dangerBackground"))
                .px(px(10.0))
                .py(px(9.0))
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(
                    div()
                        .pt(px(6.0))
                        .child(frame::icon(kit, "circle-alert", 16.0, "danger")),
                )
                .child(
                    div()
                        .id("app-error-message")
                        .role(gpui::Role::Alert)
                        .aria_label(message.clone())
                        .flex_1()
                        .min_w_0()
                        .mt(px(4.0))
                        .max_h(px(128.0))
                        .overflow_scroll()
                        .text_size(px(13.0))
                        .line_height(px(block_dialogs::line(kit, 13.0, 400) as f32))
                        .whitespace_normal()
                        .child(message),
                )
                .child(dismiss)
                .into_any_element(),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_dialog(window, cx);
        self.sync_trainer(window, cx);
        self.sync_overlays(window, cx);
        self.widgets.begin();
        let sidebar_fraction = self.sidebar.fraction(Instant::now());
        if !self.settings_page_open()
            && let (Some(canvas), Some(editor)) = (&self.canvas, &self.editor)
        {
            let (width, height) = self.canvas_area(window);
            self.sidebar.max_width = Some((width - 180.).clamp(180., 600.));
            let palette = editor.read(cx).palette.clone();
            palette.update(cx, |palette, cx| {
                let palette_width = if sidebar_fraction == 0.0 {
                    0.0
                } else {
                    self.sidebar.width(palette)
                };
                if (palette.state.width, palette.state.height) != (palette_width, height) {
                    palette.state.width = palette_width;
                    palette.state.height = height;
                    cx.notify();
                }
            });
            canvas.update(cx, |canvas, _| canvas.set_size((width, height)));
        }
        let kit = self.kit.clone();
        use page_motion::Page;
        let route = if self.state.is_none() {
            Page::Starting
        } else if onboarding::shown(&self.state_json) {
            Page::Onboarding
        } else if trainer_page::open(&self.state_json) {
            Page::Trainer
        } else if self.settings_page_open() {
            Page::Settings(self.settings.tab)
        } else {
            Page::Editor
        };
        let scale = self
            .state
            .as_ref()
            .map_or(1.0, |state| state.animation_speed);
        let covers = self.page_motion.update(route, scale, Instant::now());
        if covers.page.is_some() || covers.pane.is_some() {
            window.request_animation_frame();
        }
        let content = match route {
            Page::Starting => {
                let header =
                    self.page_header(vec![div().flex_1().into_any_element()], true, window);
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
            }
            Page::Onboarding => self.onboarding_page(window, cx),
            Page::Trainer => self.trainer_page(window, cx),
            Page::Settings(_) => self.settings_page(covers.pane, window, cx),
            Page::Editor => self.editor_page(sidebar_fraction, window, cx),
        };
        let error = self.error_notice(window, cx);
        self.widgets.end();
        let pages = self.page_views(window, cx);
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
            // Paint above custom canvas drawing without adding a hitbox or retaining old views.
            .when_some(covers.page, |shell, opacity| {
                shell.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(frame::corner(window))
                        .bg(kit.c("window").opacity(opacity)),
                )
            })
            .children(error)
            .children(self.dialog.as_ref().map(|d| d.view.clone()))
            .children(pages)
            .children(self.menu.as_ref().map(|m| m.view.clone()))
            .children(self.slot_time_popup(window, cx))
            .into_any_element();
        frame::frame(page, &kit, window)
    }
}

fn dark_appearance(preference: &str, window: &Window) -> bool {
    match preference {
        "light" => false,
        "dark" => true,
        _ => matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

fn main() {
    crash_log::install();
    if prompt::requested() {
        return prompt::run();
    }
    gpui_platform::application().run(|cx: &mut App| {
        load_fonts(cx).expect("could not load Blockwork fonts");
        // Main.qml: 1220 x 850 content, at least 600 x 640, plus the Linux shadow.
        // On Wayland, Qt's custom frame margins add the shadow again around
        // that window, so the frame Qt shows is 36 px larger each way.
        let shadow = if cfg!(target_os = "linux") {
            4.0 * SHADOW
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
