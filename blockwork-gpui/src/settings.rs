//! The settings page as SettingsPage.qml lays it out, and the daemon
//! commands its controls send.

use std::cell::Cell;
use std::collections::HashMap;

use blockwork_client::i18n::{forms, languages, translate};
use serde_json::{Value, json};

use crate::widgets::{Widget, button};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    General,
    Hotkeys,
    Editor,
    Input,
    Access,
    Integrations,
}

pub const TABS: [(Tab, &str, &str); 6] = [
    (Tab::General, "General", "settings"),
    (Tab::Hotkeys, "Hotkeys", "keyboard"),
    (Tab::Editor, "Editor", "blocks"),
    (Tab::Input, "Input", "gamepad-2"),
    (Tab::Access, "Access", "shield-check"),
    (Tab::Integrations, "Integrations", "terminal"),
];

/// Animation speed multipliers, Instant to Slow, as the slider's steps.
const SPEEDS: [f64; 7] = [0.0, 0.25, 0.5, 1.0, 1.5, 2.0, 3.0];
const SCHEMES: [&str; 3] = ["", "light", "dark"];
const CLOCKS: [&str; 3] = ["", "12h", "24h"];
const LAYOUTS: [&str; 5] = ["rail", "chips", "accordion", "flyout", "tiles"];

/// What the page holds besides the daemon's state.
#[derive(Default)]
pub struct Ui {
    pub tab: Tab,
    /// The language dialog's list, made when it opens.
    pub language_list: Option<(
        gpui::Entity<blockstitch_gpui::list::StitchList>,
        gpui::Subscription,
    )>,
    /// The KWin plugin dialog's bar while it installs.
    pub kwin_progress: Option<gpui::Entity<blockstitch_gpui::progress::StitchProgress>>,
    pub confirm_canary: bool,
    /// The webhook token or pairing key while shown.
    pub token: Option<String>,
    pub key: Option<String>,
    show_example: Cell<bool>,
    /// Which copy button says "Copied".
    pub copied: Option<&'static str>,
    pub background: Option<Value>,
    pub gnome_note: String,
    /// Typed text by field key.
    pub fields: HashMap<String, String>,
    /// The combo a shortcut capture is building ("Ctrl +").
    pub capture_preview: String,
}

/// One thing in a row's control strip.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Control(String, Widget),
    /// A colored dot and its text.
    Status(String, &'static str),
    Text(String, &'static str),
    /// Keeps the place of a hidden control.
    Gap(f64),
    /// Labels under the animation slider.
    Scale(Vec<String>, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Row {
        title: String,
        detail: String,
        pieces: Vec<Piece>,
    },
    /// An indented entry in a list (a global, a library, a secret).
    Item {
        icon: Option<(&'static str, &'static str)>,
        title: String,
        detail: String,
        detail_tone: &'static str,
        mono: bool,
        pieces: Vec<Piece>,
    },
    Caption(String),
    Pieces(Vec<Piece>),
    Note(String),
    Rule,
    /// The Canary warning with its buttons.
    Confirm {
        text: String,
        pieces: Vec<Piece>,
    },
}

pub struct Section {
    pub title: String,
    pub blocks: Vec<Block>,
}

fn tr(locale: &str, source: &str) -> String {
    translate(locale, "SettingsPage", source).to_owned()
}

fn plural(locale: &str, source: &str, n: usize) -> String {
    let form = forms(locale, "SettingsPage", source, "")
        .and_then(|forms| if n == 1 { forms.first() } else { forms.last() })
        .map_or(source, String::as_str);
    form.replace("%n", &n.to_string())
}

/// SettingsPage's tooltips on its icon buttons.
pub fn tooltip(key: &str) -> Option<&'static str> {
    Some(match key.split_once(':').map_or(key, |(k, _)| k) {
        "named_reset" => "Reset to default",
        "named_clear" => "Clear shortcut",
        "binding_remove" => "Remove shortcut",
        _ => return None,
    })
}

fn ctl(key: impl Into<String>, widget: Widget) -> Piece {
    Piece::Control(key.into(), widget)
}

fn switch(key: &str, name: String, checked: bool, enabled: bool) -> Piece {
    ctl(
        key,
        Widget::Switch {
            name,
            checked,
            enabled,
        },
    )
}

fn combo(key: &str, labels: Vec<String>, current: usize, enabled: bool) -> Piece {
    ctl(
        key,
        Widget::Combo {
            labels,
            current,
            enabled,
            width: 210.0,
        },
    )
}

fn row(title: String, detail: String, pieces: Vec<Piece>) -> Block {
    Block::Row {
        title,
        detail,
        pieces,
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn str_of<'a>(state: &'a Value, key: &str) -> &'a str {
    state[key].as_str().unwrap_or_default()
}

fn index_of(options: &[&str], value: &str) -> usize {
    options.iter().position(|o| *o == value).unwrap_or(0)
}

/// The step nearest the saved speed (`savedIndex`).
pub fn speed_index(speed: f64) -> usize {
    (0..SPEEDS.len())
        .min_by(|a, b| {
            (SPEEDS[*a] - speed)
                .abs()
                .total_cmp(&(SPEEDS[*b] - speed).abs())
        })
        .unwrap_or(3)
}

/// A language's name in itself (Qt's `nativeLanguageName`).
pub fn language_name(code: &str) -> String {
    let name = match code {
        "ar" => "العربية",
        "bn" => "বাংলা",
        "cs" => "Čeština",
        "da" => "Dansk",
        "de" => "Deutsch",
        "el" => "Ελληνικά",
        "en" => "English",
        "es" => "Español",
        "fi" => "Suomi",
        "fr" => "Français",
        "he" => "עברית",
        "hi" => "हिन्दी",
        "hu" => "Magyar",
        "id" => "Indonesia",
        "it" => "Italiano",
        "ja" => "日本語",
        "ko" => "한국어",
        "nl" => "Nederlands",
        "pirate" => "English (Pirate)",
        "pl" => "Polski",
        "pt_BR" => "Português (Brasil)",
        "pt_PT" => "Português (Portugal)",
        "ro" => "Română",
        "ru" => "Русский",
        "sv" => "Svenska",
        "th" => "ไทย",
        "tr" => "Türkçe",
        "uk" => "Українська",
        "vi" => "Tiếng Việt",
        "zh_Hans" => "简体中文",
        "zh_Hant" => "繁體中文",
        _ => code,
    };
    name.to_owned()
}

/// A name's sort key: accented Latin letters sort with their base letter, as Qt's localeCompare puts Čeština under C.
pub fn name_order(name: &str) -> (String, String) {
    let base = |c: char| match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'ì'..='ï' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ő' => 'o',
        'ř' => 'r',
        'ś' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù'..='ü' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        c => c,
    };
    let lower = name.to_lowercase();
    (lower.chars().map(base).collect(), lower)
}

/// "" (system default) then every catalog, sorted by name.
pub fn language_choices() -> Vec<String> {
    let mut codes: Vec<String> = languages().into_iter().map(str::to_owned).collect();
    codes.sort_by_key(|code| name_order(&language_name(code)));
    codes.insert(0, String::new());
    codes
}

fn action_label(locale: &str, action: &Value) -> String {
    let ty = action["type"].as_str().unwrap_or_default();
    let label = match ty {
        "RunMacro" => "Run Macro",
        "StopLoop" => "Stop Macro",
        "EmergencyStop" => "Emergency Stop (pauses triggers)",
        "NextMacro" => "Next Macro",
        "PrevMacro" => "Previous Macro",
        "StartRecordingImmediate" => "Start Recording (immediate)",
        "StopRecording" => "Stop Recording",
        "Undo" => "Undo",
        "Redo" => "Redo",
        "CaptureExample" => "Capture example",
        "CaptureNegative" => "Capture negative",
        "" => "Hotkey",
        other => return other.to_owned(),
    };
    tr(locale, label)
}

fn capturing(state: &Value, kind: &str, matches: impl Fn(&Value) -> bool) -> bool {
    let capture = &state["combo_capture"];
    capture["kind"] == kind && matches(capture)
}

fn binding_for<'a>(state: &'a Value, action: &Value) -> Option<&'a Value> {
    state["hotkey_bindings"]
        .as_array()?
        .iter()
        .find(|binding| binding["action"] == *action)
}

fn update_busy(state: &Value) -> bool {
    matches!(
        state["update_check_state"]["state"].as_str(),
        Some("Checking" | "Applying")
    )
}

pub fn sections(state: &Value, ui: &Ui) -> Vec<Section> {
    let locale = str_of(state, "language");
    let t = |s: &str| tr(locale, s);
    match ui.tab {
        Tab::General => general(state, ui, locale),
        Tab::Hotkeys => hotkeys(state, ui, locale),
        Tab::Editor => editor(state, ui, locale),
        Tab::Input => vec![
            Section {
                title: t("Controllers"),
                blocks: vec![
                    row(
                        t("Controller input"),
                        t("Read physical controller buttons, sticks and connection events."),
                        vec![switch(
                            "controller_input",
                            t("Controller input"),
                            truthy(&state["controller_input_enabled"]),
                            true,
                        )],
                    ),
                    row(
                        t("Controller deadzone"),
                        t("Ignore small stick movements near the center."),
                        vec![
                            ctl(
                                "controller_deadzone",
                                Widget::Slider {
                                    value: state["controller_deadzone"].as_f64().unwrap_or(0.12),
                                    from: 0.0,
                                    to: 0.95,
                                    step: 0.01,
                                    ticks: false,
                                    width: 140.0,
                                },
                            ),
                            Piece::Text(
                                format!(
                                    "{}%",
                                    (state["controller_deadzone"].as_f64().unwrap_or(0.12) * 100.0)
                                        .round()
                                ),
                                "text",
                            ),
                        ],
                    ),
                    row(
                        t("Virtual controller output"),
                        t(
                            "Create a virtual gamepad for playback. Currently requires Linux and /dev/uinput access.",
                        ),
                        vec![switch(
                            "virtual_gamepad",
                            t("Virtual controller output"),
                            truthy(&state["virtual_gamepad_enabled"]),
                            true,
                        )],
                    ),
                ],
            },
            Section {
                title: t("Diagnostics"),
                blocks: vec![row(
                    t("Input diagnostics"),
                    t(
                        "See which devices, permissions and services recording and playback can use, to copy into a bug report.",
                    ),
                    vec![ctl(
                        "diagnostics",
                        Widget::Button(button(t("Show")).icon("activity")),
                    )],
                )],
            },
        ],
        Tab::Access => access(state, ui, locale),
        Tab::Integrations => integrations(state, ui, locale),
    }
}

fn general(state: &Value, ui: &Ui, locale: &str) -> Vec<Section> {
    let t = |s: &str| tr(locale, s);
    let system = t("System default");
    let language = str_of(state, "language");
    let speed = speed_index(state["animation_speed"].as_f64().unwrap_or(1.0));
    let preferences = vec![
        row(
            t("Appearance"),
            String::new(),
            vec![combo(
                "color_scheme",
                vec![system.clone(), t("Light"), t("Dark")],
                index_of(&SCHEMES, str_of(state, "color_scheme")),
                true,
            )],
        ),
        row(
            t("Interface"),
            t("Reopens the editor in the other interface. Hotkeys and schedules stay active."),
            vec![ctl(
                "switch_interface",
                Widget::Button(button(t("Switch to Qt"))),
            )],
        ),
        row(
            t("Close to tray"),
            t("Keep hotkeys and schedules active after closing the editor."),
            vec![switch(
                "close_to_tray",
                String::new(),
                truthy(&state["close_to_tray"]),
                true,
            )],
        ),
        row(
            t("Start at system startup"),
            String::new(),
            vec![switch(
                "start_at_startup",
                String::new(),
                state["start_at_startup"] == true,
                true,
            )],
        ),
        row(
            t("Language"),
            String::new(),
            vec![ctl(
                "language",
                Widget::Button(
                    button(if language.is_empty() {
                        system.clone()
                    } else {
                        language_name(language)
                    })
                    .size(Some(210.0), 38.0),
                ),
            )],
        ),
        row(
            t("Time format"),
            String::new(),
            vec![combo(
                "clock_format",
                vec![system.clone(), t("12-hour (9:30 PM)"), t("24-hour (21:30)")],
                index_of(&CLOCKS, str_of(state, "clock_format")),
                true,
            )],
        ),
        row(
            t("Animation speed"),
            t(
                "How long menus, dialogs, scrolling and other transitions take. Instant turns animations off.",
            ),
            vec![
                ctl(
                    "animation_speed",
                    Widget::Slider {
                        value: speed as f64,
                        from: 0.0,
                        to: (SPEEDS.len() - 1) as f64,
                        step: 1.0,
                        ticks: true,
                        width: 230.0,
                    },
                ),
                Piece::Scale(
                    ["Instant", "Normal", "Slow"]
                        .iter()
                        .map(|s| {
                            forms(locale, "SettingsPage", s, "animation speed")
                                .and_then(|f| f.first().cloned())
                                .unwrap_or_else(|| (*s).to_owned())
                        })
                        .collect(),
                    230.0,
                ),
            ],
        ),
    ];

    let self_update = truthy(&state["supports_self_update"]);
    let busy = update_busy(state);
    let update = &state["update_check_state"];
    let available = update["state"] == "UpdateAvailable";
    let update_title = if !self_update {
        t("Software downloads")
    } else {
        match update["state"].as_str() {
            Some("Checking") => t("Checking for updates..."),
            Some("Applying") => t("Installing update..."),
            Some("UpdateAvailable") => t("Blockwork %1 is available")
                .replace("%1", update["version"].as_str().unwrap_or_default()),
            Some("UpToDate") => t("Blockwork is up to date"),
            Some("Error") => t("Update failed"),
            _ => t("Software updates"),
        }
    };
    let update_detail = if self_update {
        update["error"]
            .as_str()
            .filter(|e| !e.is_empty())
            .map_or_else(|| t("Check for a new release of Blockwork."), str::to_owned)
    } else {
        String::new()
    };
    let mut app = vec![row(
        t("Version channel"),
        if self_update {
            t(
                "Choose which releases Blockwork checks for. Canary also switches the Community site to its in-development copy.",
            )
        } else {
            t(
                "Choose which releases to get from the Blockwork website. Canary also switches the Community site to its in-development copy.",
            )
        },
        vec![combo(
            "update_channel",
            vec![t("Stable"), t("Canary")],
            usize::from(state["update_channel"] == "nightly"),
            !busy,
        )],
    )];
    if ui.confirm_canary {
        app.push(Block::Confirm {
            text: t("When you open Canary, it converts your macros to a newer format. Older Stable releases cannot load the converted macros. Back up your macros before switching. Canary also switches the Community site to its in-development copy, which has its own sign-in."),
            pieces: vec![
                ctl("canary_cancel", Widget::Button(button(t("Cancel")))),
                ctl(
                    "canary_confirm",
                    Widget::Button(button(t("Switch to Canary")).primary(true)),
                ),
            ],
        });
    }
    app.push(row(
        update_title,
        update_detail,
        vec![ctl(
            "update",
            Widget::Button(
                button(if !self_update {
                    t("Open download page")
                } else if available {
                    t("Install update")
                } else {
                    t("Check for updates")
                })
                .primary(self_update && available)
                .enabled(!busy),
            ),
        )],
    ));
    let globals = state["globals"].as_array().cloned().unwrap_or_default();
    app.push(row(
        t("Global variables"),
        if globals.is_empty() {
            t("None yet. The \"set global\" block makes one: a value every macro can read, kept after restarts.")
        } else {
            t("Shared by every macro and kept after restarts. Set them with the \"set global\" block.")
        },
        vec![],
    ));
    for global in &globals {
        let name = global["name"].as_str().unwrap_or_default();
        app.push(Block::Item {
            icon: None,
            title: name.to_owned(),
            detail: global["value"].as_str().unwrap_or_default().to_owned(),
            detail_tone: "textDim",
            mono: false,
            pieces: vec![ctl(
                format!("global_delete:{name}"),
                Widget::Button(button(t("Delete")).icon("trash-2")),
            )],
        });
    }
    app.push(Block::Rule);
    app.push(Block::Pieces(vec![ctl(
        "welcome_tour",
        Widget::Button(button(t("Replay welcome tour")).icon("play")),
    )]));
    vec![
        Section {
            title: t("Preferences"),
            blocks: preferences,
        },
        Section {
            title: t("App and data"),
            blocks: app,
        },
    ]
}

/// The macro picker shows the first entry even before the daemon has a selection.
struct PendingShortcut<'a> {
    index: Option<usize>,
    combo: Option<&'a str>,
    capturing: bool,
}

impl<'a> PendingShortcut<'a> {
    fn new(state: &'a Value) -> Self {
        let pending = &state["pending_macro_hotkey"];
        let index = pending["macro_index"].as_u64().unwrap_or(0) as usize;
        Self {
            index: state["macro_names"]
                .get(index)
                .and_then(Value::as_str)
                .map(|_| index),
            combo: pending["combo_display"].as_str().filter(|s| !s.is_empty()),
            capturing: state["combo_capture"]["kind"] == "Pending",
        }
    }

    fn can_add(&self) -> bool {
        self.index.is_some() && self.combo.is_some() && !self.capturing
    }
}

fn hotkeys(state: &Value, ui: &Ui, locale: &str) -> Vec<Section> {
    let t = |s: &str| tr(locale, s);
    let pressing = || {
        if ui.capture_preview.is_empty() {
            t("Press shortcut...")
        } else {
            ui.capture_preview.clone()
        }
    };
    let mut global = vec![];
    for (i, default) in state["named_hotkey_defaults"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let action = &default["action"];
        let binding = binding_for(state, action);
        let capture = capturing(state, "Named", |c| c["action"] == *action);
        let at_default = default["combo_display"].is_null()
            || binding.map(|b| &b["combo_display"]) == Some(&default["combo_display"]);
        let mut pieces = vec![ctl(
            format!("named:{i}"),
            Widget::Button(
                button(if capture {
                    pressing()
                } else {
                    binding
                        .and_then(|b| b["combo_display"].as_str())
                        .map_or_else(|| t("Not set"), str::to_owned)
                })
                .primary(capture)
                .size(Some(190.0), 36.0),
            ),
        )];
        pieces.push(if !capture && !at_default {
            ctl(
                format!("named_reset:{i}"),
                Widget::Button(button("").icon("rotate-ccw").size(Some(36.0), 36.0)),
            )
        } else {
            Piece::Gap(36.0)
        });
        pieces.push(if !capture && binding.is_some() {
            ctl(
                format!("named_clear:{i}"),
                Widget::Button(button("").icon("x").flat().size(Some(36.0), 36.0)),
            )
        } else {
            Piece::Gap(36.0)
        });
        global.push(row(action_label(locale, action), String::new(), pieces));
    }
    let mut shortcuts = vec![];
    for binding in state["hotkey_bindings"].as_array().into_iter().flatten() {
        if binding["action"]["type"] != "RunSpecificMacro" {
            continue;
        }
        let index = binding["binding_index"].as_u64().unwrap_or_default();
        let capture = capturing(state, "Binding", |c| c["binding_index"] == index);
        shortcuts.push(row(
            binding["macro_name"]
                .as_str()
                .map_or_else(|| t("Macro"), str::to_owned),
            String::new(),
            vec![
                ctl(
                    format!("binding:{index}"),
                    Widget::Button(
                        button(if capture {
                            pressing()
                        } else {
                            binding["combo_display"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned()
                        })
                        .primary(capture)
                        .size(Some(190.0), 36.0),
                    ),
                ),
                ctl(
                    format!("binding_remove:{index}"),
                    Widget::Button(button("").icon("x").flat().size(Some(36.0), 36.0)),
                ),
            ],
        ));
    }
    let names: Vec<String> = state["macro_names"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str().map(str::to_owned))
        .collect();
    let pending = PendingShortcut::new(state);
    let has_macros = !names.is_empty();
    shortcuts.push(Block::Caption(t("Add a macro shortcut")));
    shortcuts.push(Block::Pieces(vec![
        ctl(
            "pending_macro",
            Widget::Choose {
                labels: names,
                current: pending.index,
                placeholder: t("Macro"),
                enabled: has_macros,
                width: 210.0,
            },
        ),
        ctl(
            "pending_combo",
            Widget::Button(
                button(if pending.capturing {
                    pressing()
                } else {
                    pending.combo.map_or_else(|| t("Set combo"), str::to_owned)
                })
                .primary(pending.capturing)
                .enabled(has_macros),
            ),
        ),
        ctl(
            "add_shortcut",
            Widget::Button(button(t("Add")).icon("plus").enabled(pending.can_add())),
        ),
    ]));
    vec![
        Section {
            title: t("Global shortcuts"),
            blocks: global,
        },
        Section {
            title: t("Macro shortcuts"),
            blocks: shortcuts,
        },
    ]
}

fn editor(state: &Value, ui: &Ui, locale: &str) -> Vec<Section> {
    let t = |s: &str| tr(locale, s);
    let layout = state["palette_layout"].as_str().unwrap_or("rail");
    let mut library = vec![row(t("Block library"), String::new(), vec![])];
    for source in state["block_library"]["sources"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let url = source["url"].as_str().unwrap_or_default();
        let name = source["name"].as_str().unwrap_or_default();
        let error = source["error"].as_str().unwrap_or_default();
        let builtin = source["builtin"] == true;
        library.push(Block::Item {
            icon: Some(if error.is_empty() {
                ("book-open", "textDim")
            } else {
                ("triangle-alert", "warning")
            }),
            title: if name.is_empty() { url } else { name }.to_owned(),
            detail: if !error.is_empty() {
                error.to_owned()
            } else if !name.is_empty() {
                format!(
                    "{} - {url}",
                    plural(
                        locale,
                        "%n pack(s)",
                        source["packs"].as_u64().unwrap_or(0) as usize
                    )
                )
            } else {
                url.to_owned()
            },
            detail_tone: if error.is_empty() {
                "textDim"
            } else {
                "warning"
            },
            mono: false,
            pieces: vec![if builtin {
                Piece::Text(t("Built-in"), "textDim")
            } else {
                ctl(
                    format!("source_remove:{url}"),
                    Widget::Button(button(t("Remove")).icon("trash-2")),
                )
            }],
        });
    }
    let source = ui.fields.get("library_source").cloned().unwrap_or_default();
    let typed = !source.trim().is_empty();
    library.push(Block::Pieces(vec![
        ctl(
            "library_source",
            Widget::Field {
                text: source,
                placeholder: "https://example.com/blocks/index.json".into(),
                width: 300.0,
            },
        ),
        ctl(
            "library_add",
            Widget::Button(button(t("Add library")).icon("plus").enabled(typed)),
        ),
        ctl(
            "library_refresh",
            Widget::Button(button(t("Refresh")).icon("refresh-cw")),
        ),
    ]));
    vec![
        Section {
            title: String::new(),
            blocks: vec![row(
                t("Block palette layout"),
                t("How the block sidebar is organized in the editor."),
                vec![combo(
                    "palette_layout",
                    vec![
                        t("Category rail"),
                        t("Chip strip"),
                        t("Accordion"),
                        t("Rail with flyout"),
                        t("Tile grid"),
                    ],
                    index_of(&LAYOUTS, layout),
                    true,
                )],
            )],
        },
        Section {
            title: String::new(),
            blocks: library,
        },
    ]
}

fn access(state: &Value, ui: &Ui, locale: &str) -> Vec<Section> {
    let t = |s: &str| tr(locale, s);
    let status = ui.background.as_ref();
    let plugin = status.map(|s| &s["plugin"]).filter(|p| p.is_object());
    let installed = plugin.is_some_and(|p| truthy(&p["installed_for"]));
    let mut detail = status
        .and_then(|s| s["detail"].as_str())
        .map(|d| format!("{d}\n"))
        .unwrap_or_default();
    detail += &if cfg!(target_os = "linux") {
        t(
            "Lets the In window block type and click into one window while you keep using yours. Needs KDE Plasma and Blockwork's KWin plugin, which installs from here for your user only.",
        )
    } else {
        t("Lets the In window block type and click into one window while you keep using yours.")
    };
    let ready = status.is_some_and(|s| s["ready"] == true);
    let indicator = Piece::Status(
        match status {
            None => t("Checking"),
            Some(_) if ready => t("Ready"),
            Some(_) => t("Not available"),
        },
        if ready { "running" } else { "textDim" },
    );
    let mut pieces = vec![];
    let plugin_state = plugin.and_then(|p| p["state"].as_str()).unwrap_or_default();
    if cfg!(target_os = "linux") && (matches!(plugin_state, "missing" | "stale") || installed) {
        pieces.push(ctl(
            "kwin_install",
            Widget::Button(
                button(t(if installed {
                    "Update plugin"
                } else {
                    "Install plugin"
                }))
                .icon("download")
                .primary(!matches!(plugin_state, "ready" | "relogin")),
            ),
        ));
    }
    if cfg!(target_os = "linux") && plugin_state == "relogin" {
        pieces.push(ctl(
            "kwin_build",
            Widget::Button(button(t("Build here instead")).icon("hammer")),
        ));
    }
    if installed {
        pieces.push(ctl(
            "kwin_remove",
            Widget::Button(button(t("Remove plugin")).icon("trash-2")),
        ));
    }
    pieces.push(ctl(
        "background_refresh",
        Widget::Button(button(t("Check again")).icon("refresh-cw")),
    ));
    // Let the plugin buttons wrap below the status in narrow columns.
    let mut desktop = if pieces.len() == 1 {
        pieces.insert(0, indicator);
        vec![row(t("Background input"), detail, pieces)]
    } else {
        vec![
            row(t("Background input"), detail, vec![indicator]),
            Block::Pieces(pieces),
        ]
    };
    desktop.push(row(
        t("Native UI automation"),
        t(
            "Read and control desktop app elements through accessibility (AT-SPI on Linux, UI Automation on Windows). Imported macros still need permission.",
        ),
        vec![switch(
            "ui_automation",
            t("Native UI automation"),
            state["ui_automation_enabled"] == true,
            true,
        )],
    ));
    if cfg!(target_os = "linux") {
        desktop.push(row(
            t("GNOME window extension"),
            if ui.gnome_note.is_empty() {
                t("GNOME on Wayland only lets window blocks see and move windows through a small Shell extension. Install it, then log out and back in.")
            } else {
                ui.gnome_note.clone()
            },
            vec![ctl(
                "gnome_install",
                Widget::Button(button(t("Install")).icon("download")),
            )],
        ));
    }
    let agent = state["agent_enabled"] == true;
    vec![
        Section {
            title: t("Desktop access"),
            blocks: desktop,
        },
        Section {
            title: t("Agent access"),
            blocks: vec![
                row(
                    t("Agent access"),
                    t(
                        "Let AI agents and scripts use blockwork-agent to read, edit and run your macros and see the screen.",
                    ),
                    vec![switch("agent", t("Agent access"), agent, true)],
                ),
                row(
                    t("Agent input"),
                    t(
                        "Let the agent press keys, move and click the mouse, and drive the virtual controller. Needs agent access.",
                    ),
                    vec![switch(
                        "agent_input",
                        t("Agent input"),
                        state["agent_input_allowed"] == true,
                        agent,
                    )],
                ),
            ],
        },
    ]
}

/// The webhook call `How to call it` shows.
pub fn webhook_example(token: &str, port: u64) -> String {
    format!("curl -X POST -H 'X-Blockwork-Token: {token}' -d 'hello' http://127.0.0.1:{port}/hello")
}

fn secret_line(
    t: &dyn Fn(&str) -> String,
    label: String,
    shown: Option<&String>,
    prefix: &str,
    copied: bool,
    new_label: String,
) -> Block {
    Block::Item {
        icon: Some(("lock", "textDim")),
        title: label,
        detail: shown.cloned().unwrap_or_else(|| "\u{2022}".repeat(24)),
        detail_tone: if shown.is_some() { "text" } else { "textDim" },
        mono: true,
        pieces: vec![
            ctl(
                format!("{prefix}_show"),
                Widget::Button(if shown.is_some() {
                    button(t("Hide")).icon("lock")
                } else {
                    button(t("Show")).icon("eye")
                }),
            ),
            ctl(
                format!("{prefix}_copy"),
                Widget::Button(if copied {
                    button(t("Copied")).icon("check")
                } else {
                    button(t("Copy")).icon("copy")
                }),
            ),
            ctl(
                format!("{prefix}_new"),
                Widget::Button(button(new_label).icon("refresh-cw")),
            ),
        ],
    }
}

struct Service {
    field: &'static str,
    command: &'static str,
    default_port: u16,
}

const WEBHOOK: Service = Service {
    field: "webhook_port",
    command: "set_webhook",
    default_port: 8787,
};
const BROWSER: Service = Service {
    field: "browser_port",
    command: "set_browser_bridge",
    default_port: 8788,
};

impl Service {
    fn saved_port(&self, status: &Value) -> u16 {
        status["port"]
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .filter(|n| *n > 0)
            .unwrap_or(self.default_port)
    }

    fn port_field(&self, status: &Value) -> Piece {
        ctl(
            self.field,
            Widget::Field {
                text: self.saved_port(status).to_string(),
                placeholder: String::new(),
                width: 80.0,
            },
        )
    }

    fn configure(&self, enabled: bool, port: u16) -> Effect {
        Effect::Send(self.command, json!({"enabled":enabled,"port":port}))
    }

    fn finish(&self, status: &Value, text: &str) -> Vec<Effect> {
        // EditingFinished also fires on an untouched field. Reconfiguring restarts the service.
        match port(text) {
            Some(p) if p != self.saved_port(status) => {
                vec![self.configure(status["enabled"] == true, p)]
            }
            _ => vec![Effect::ClearField(self.field)],
        }
    }

    fn toggle(&self, status: &Value, ui: &Ui, on: bool, hide: Effect) -> Vec<Effect> {
        // A click can arrive before the daemon echoes the preceding port edit.
        let draft = ui.fields.get(self.field);
        let edited = draft.and_then(|s| port(s));
        let mut effects = Vec::new();
        if draft.is_some() {
            effects.push(Effect::ClearField(self.field));
            if on && edited.is_none() {
                effects.push(Effect::Reset);
                return effects;
            }
        }
        if !on {
            effects.push(hide);
        }
        effects.push(self.configure(on, edited.unwrap_or_else(|| self.saved_port(status))));
        effects
    }
}

fn integrations(state: &Value, ui: &Ui, locale: &str) -> Vec<Section> {
    let t = |s: &str| tr(locale, s);
    let port = &state["ipc_active_port"];
    let mut servers = vec![
        row(
            if port.is_null() {
                t("TCP server stopped")
            } else {
                t("TCP server listening on port %1").replace("%1", &port.to_string())
            },
            t("Allow local integrations to run Blockwork macros."),
            vec![
                ctl(
                    "ipc_port",
                    Widget::Field {
                        text: state["ipc_port_text"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("47821")
                            .to_owned(),
                        placeholder: String::new(),
                        width: 100.0,
                    },
                ),
                ctl(
                    "ipc_toggle",
                    Widget::Button(
                        button(if port.is_null() {
                            t("Start")
                        } else {
                            t("Stop")
                        })
                        .primary(port.is_null()),
                    ),
                ),
            ],
        ),
        row(
            t("Start automatically"),
            String::new(),
            vec![switch(
                "ipc_auto_start",
                t("Start TCP server automatically"),
                truthy(&state["ipc_auto_start"]),
                true,
            )],
        ),
    ];
    let hook = &state["webhook"];
    let hook_on = hook["enabled"] == true;
    let hook_error = hook["error"].as_str().unwrap_or_default();
    servers.push(row(
        t("Webhook server"),
        if hook_error.is_empty() {
            t("Lets other programs start macros with a web request to a \"when webhook is called\" block. Only reachable from this computer.")
        } else {
            hook_error.to_owned()
        },
        vec![
            Piece::Status(
                if !hook_on {
                    t("Off")
                } else if !hook_error.is_empty() {
                    t("Not running")
                } else {
                    t("Listening")
                },
                if !hook_on {
                    "textDim"
                } else if !hook_error.is_empty() {
                    "warning"
                } else {
                    "running"
                },
            ),
            WEBHOOK.port_field(hook),
            switch("webhook", String::new(), hook_on, true),
        ],
    ));
    if hook_on {
        servers.push(secret_line(
            &t,
            t("Token"),
            ui.token.as_ref(),
            "token",
            ui.copied == Some("token"),
            t("New token"),
        ));
        let expanded = ui.show_example.get();
        let mut example = vec![ctl(
            "example_toggle",
            Widget::Button(button(t("How to call it")).flat().icon(if expanded {
                "chevron-down"
            } else {
                "chevron-right"
            })),
        )];
        if expanded {
            example.push(ctl(
                "example_copy",
                Widget::Button(if ui.copied == Some("example") {
                    button(t("Copied")).icon("check")
                } else {
                    button(t("Copy")).icon("copy")
                }),
            ));
        }
        servers.push(Block::Pieces(example));
        if expanded {
            servers.push(Block::Note(t("Send the token in an X-Blockwork-Token header (or ?token= in the address). For a block listening on \"hello\":")));
            servers.push(Block::Note(webhook_example(
                ui.token.as_deref().unwrap_or("<token>"),
                WEBHOOK.saved_port(hook).into(),
            )));
        }
    }

    let bridge = &state["browser"];
    let bridge_on = bridge["enabled"] == true;
    let bridge_error = bridge["error"].as_str().unwrap_or_default();
    let browsers: Vec<&str> = bridge["browsers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut browser = vec![row(
        t("Browser extension"),
        if !bridge_error.is_empty() {
            bridge_error.to_owned()
        } else if !browsers.is_empty() {
            t("Connected: %1").replace("%1", &browsers.join(", "))
        } else {
            let mut text = t(
                "Lets macros click, type and read on web pages with the Browser blocks, by element instead of by picture. Install the Blockwork extension in Chrome, Edge or Firefox and paste the pairing key into it.",
            );
            if bridge["unlocked"] != true {
                text += " ";
                text += &t("The Browser blocks show up in the editor once a browser connects.");
            }
            text
        },
        vec![
            Piece::Status(
                if !bridge_on {
                    t("Off")
                } else if !bridge_error.is_empty() {
                    t("Not running")
                } else if !browsers.is_empty() {
                    t("Connected")
                } else {
                    t("Waiting for a browser")
                },
                if bridge_on && !bridge_error.is_empty() {
                    "warning"
                } else if bridge_on && !browsers.is_empty() {
                    "running"
                } else {
                    "textDim"
                },
            ),
            BROWSER.port_field(bridge),
            switch("browser", String::new(), bridge_on, true),
        ],
    )];
    if bridge_on {
        browser.push(secret_line(
            &t,
            t("Pairing key"),
            ui.key.as_ref(),
            "key",
            ui.copied == Some("key"),
            t("New key"),
        ));
        browser.push(Block::Note(t("Open the extension's menu in your browser, choose Pairing and paste the key. A new key disconnects every browser until it gets the new one.")));
    }

    let mut secrets: Vec<Block> = state["secret_names"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|name| Block::Item {
            icon: Some(("lock", "textDim")),
            title: name.to_owned(),
            detail: String::new(),
            detail_tone: "textDim",
            mono: false,
            pieces: vec![
                ctl(
                    format!("secret_change:{name}"),
                    Widget::Button(button(t("Change")).icon("pencil")),
                ),
                ctl(
                    format!("secret_delete:{name}"),
                    Widget::Button(button(t("Delete")).icon("trash-2")),
                ),
            ],
        })
        .collect();
    secrets.push(Block::Pieces(vec![ctl(
        "secret_add",
        Widget::Button(button(t("Add secret...")).icon("plus")),
    )]));
    vec![
        Section {
            title: t("Local servers"),
            blocks: servers,
        },
        Section {
            title: t("Browser extension"),
            blocks: browser,
        },
        Section {
            title: t("Secrets"),
            blocks: secrets,
        },
    ]
}

/// A control's input, as far as the page cares.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Click,
    Toggle(bool),
    Pick(usize),
    Slide(f64),
    /// A field lost focus or took Enter with this text.
    Finished(String),
}

/// Something the page reads back from the daemon's reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    RevealToken,
    CopyToken,
    CopyExample,
    RevealKey,
    CopyKey,
    Background,
    Gnome,
    /// Checks background input again once it lands.
    Refresh,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Send(&'static str, Value),
    Call(&'static str, Value, Reply),
    /// Puts the control back to what the state says.
    Reset,
    ConfirmCanary(bool),
    HideToken,
    HideKey,
    ClearBackground,
    OpenUrl(String),
    /// Empties a field once its text is used.
    ClearField(&'static str),
    Dialog(crate::dialogs::Kind),
}

fn port(text: &str) -> Option<u16> {
    text.trim().parse().ok().filter(|p| *p > 0)
}

/// What a settings control does when used.
pub fn action(key: &str, input: Input, state: &Value, ui: &Ui) -> Vec<Effect> {
    use Effect::*;
    use Input::*;
    let (name, arg) = key.split_once(':').unwrap_or((key, ""));
    let named = |arg: &str| {
        let i: usize = arg.parse().ok()?;
        Some(state["named_hotkey_defaults"].get(i)?["action"].clone())
    };
    let index = || arg.parse::<u64>().ok();
    let pick = |options: &[&str], i: usize| options.get(i).map(|v| v.to_string());
    match (name, input) {
        ("switch_interface", Click) => vec![Send("switch_interface", json!({"interface": "qt"}))],
        ("color_scheme", Pick(i)) => pick(&SCHEMES, i)
            .map(|scheme| vec![Send("set_color_scheme", json!({"scheme":scheme}))])
            .unwrap_or_default(),
        ("close_to_tray", Toggle(on)) => vec![Send("set_close_to_tray", json!({"enabled":on}))],
        ("start_at_startup", Toggle(on)) => {
            vec![Send("set_start_at_startup", json!({"enabled":on}))]
        }
        ("language", Click) => vec![Dialog(crate::dialogs::Kind::Language {
            selected: str_of(state, "language").to_owned(),
        })],
        ("diagnostics", Click) => vec![Dialog(crate::dialogs::Kind::Diagnostics {
            report: None,
            error: String::new(),
        })],
        ("kwin_install" | "kwin_build", Click) => vec![Dialog(crate::dialogs::Kind::KwinPlugin {
            plugin: ui
                .background
                .as_ref()
                .map(|s| s["plugin"].clone())
                .unwrap_or_default(),
            build: key == "kwin_build",
            busy: false,
            outcome: String::new(),
            failed: false,
        })],
        ("language", Pick(i)) => language_choices()
            .get(i)
            .map(|language| vec![Send("set_language", json!({"language":language}))])
            .unwrap_or_default(),
        ("clock_format", Pick(i)) => pick(&CLOCKS, i)
            .map(|format| vec![Send("set_clock_format", json!({"format":format}))])
            .unwrap_or_default(),
        ("animation_speed", Slide(value)) => {
            let i = (value.round() as usize).min(SPEEDS.len() - 1);
            let saved = speed_index(state["animation_speed"].as_f64().unwrap_or(1.0));
            if i == saved {
                vec![]
            } else {
                vec![Send("set_animation_speed", json!({"speed":SPEEDS[i]}))]
            }
        }
        ("update_channel", Pick(i)) => {
            let saved = usize::from(state["update_channel"] == "nightly");
            match i {
                _ if i == saved => vec![Reset],
                1 => vec![Reset, ConfirmCanary(true)],
                _ => vec![
                    Reset,
                    Send("set_update_channel", json!({"channel":"stable"})),
                ],
            }
        }
        ("canary_confirm", Click) => vec![
            ConfirmCanary(false),
            Send(
                "set_update_channel",
                json!({"channel":"nightly","confirmed":true}),
            ),
        ],
        ("canary_cancel", Click) => vec![ConfirmCanary(false)],
        ("update", Click) => {
            if !truthy(&state["supports_self_update"]) {
                vec![OpenUrl(str_of(state, "update_download_url").to_owned())]
            } else if state["update_check_state"]["state"] == "UpdateAvailable" {
                vec![Send("apply_update", json!({}))]
            } else {
                vec![Send("check_for_updates", json!({}))]
            }
        }
        ("global_delete", Click) => vec![Send("delete_global", json!({"name":arg}))],
        ("welcome_tour", Click) => vec![Send("set_onboarding_done", json!({"done":false}))],
        ("named", Click) => match named(arg) {
            Some(action) if !capturing(state, "Named", |c| c["action"] == action) => {
                vec![Send("start_combo_capture", json!({"action":action}))]
            }
            _ => vec![],
        },
        ("named_reset", Click) => named(arg)
            .map(|action| vec![Send("reset_hotkey_to_default", json!({"action":action}))])
            .unwrap_or_default(),
        ("named_clear", Click) => named(arg)
            .map(|action| vec![Send("clear_named_hotkey", json!({"action":action}))])
            .unwrap_or_default(),
        ("binding", Click) => match index() {
            Some(i) if !capturing(state, "Binding", |c| c["binding_index"] == i) => {
                vec![Send("start_binding_combo_capture", json!({"index":i}))]
            }
            _ => vec![],
        },
        ("binding_remove", Click) => index()
            .map(|i| vec![Send("remove_hotkey_binding", json!({"index":i}))])
            .unwrap_or_default(),
        ("pending_macro", Pick(i)) if state["macro_names"][i].is_string() => {
            vec![Send("set_pending_macro_idx", json!({"index":i}))]
        }
        ("pending_combo", Click)
            if state["macro_names"][0].is_string() && !PendingShortcut::new(state).capturing =>
        {
            vec![Send("start_pending_combo_capture", json!({}))]
        }
        ("add_shortcut", Click) if PendingShortcut::new(state).can_add() => {
            // add_macro_hotkey consumes the draft even when its index is missing.
            let mut effects = Vec::new();
            if state["pending_macro_hotkey"]["macro_index"].is_null() {
                effects.push(Send("set_pending_macro_idx", json!({"index":0})));
            }
            effects.push(Send("add_macro_hotkey", json!({})));
            effects
        }
        ("palette_layout", Pick(i)) => pick(&LAYOUTS, i)
            .map(|layout| vec![Send("set_palette_layout", json!({"layout":layout}))])
            .unwrap_or_default(),
        ("source_remove", Click) => {
            vec![Send("remove_block_library_source", json!({"url":arg}))]
        }
        ("library_add", Click) => {
            let url = ui
                .fields
                .get("library_source")
                .map(|t| t.trim().to_owned())
                .unwrap_or_default();
            if url.is_empty() {
                vec![]
            } else {
                vec![
                    Send("add_block_library_source", json!({"url":url})),
                    ClearField("library_source"),
                ]
            }
        }
        ("library_refresh", Click) => vec![Send("refresh_block_library", json!({}))],
        ("controller_input", Toggle(on)) => {
            vec![Send("set_controller_input_enabled", json!({"enabled":on}))]
        }
        ("controller_deadzone", Slide(value)) => {
            vec![Send("set_controller_deadzone", json!({"value":value}))]
        }
        ("virtual_gamepad", Toggle(on)) => {
            vec![Send("set_virtual_gamepad_enabled", json!({"enabled":on}))]
        }
        ("background_refresh", Click) => vec![
            ClearBackground,
            Call("background_input_status", json!({}), Reply::Background),
        ],
        ("kwin_remove", Click) => vec![Call("kwin_plugin_remove", json!({}), Reply::Refresh)],
        ("ui_automation", Toggle(on)) => {
            vec![Send("set_ui_automation_enabled", json!({"enabled":on}))]
        }
        ("gnome_install", Click) => {
            vec![Call("install_gnome_extension", json!({}), Reply::Gnome)]
        }
        ("agent", Toggle(on)) => vec![Send("set_agent_enabled", json!({"enabled":on}))],
        ("agent_input", Toggle(on)) => {
            vec![Send("set_agent_input_allowed", json!({"enabled":on}))]
        }
        ("ipc_port", Finished(text)) => match port(&text) {
            Some(_) => vec![Send("set_ipc_port_text", json!({"text":text.trim()}))],
            None => vec![Reset],
        },
        ("ipc_toggle", Click) => vec![Send(
            if state["ipc_active_port"].is_null() {
                "start_ipc_server"
            } else {
                "stop_ipc_server"
            },
            json!({}),
        )],
        ("ipc_auto_start", Toggle(on)) => vec![Send("set_ipc_auto_start", json!({"enabled":on}))],
        ("webhook", Toggle(on)) => WEBHOOK.toggle(&state["webhook"], ui, on, HideToken),
        ("webhook_port", Finished(text)) => WEBHOOK.finish(&state["webhook"], &text),
        ("example_toggle", Click) => {
            ui.show_example.set(!ui.show_example.get());
            vec![]
        }
        ("token_show", Click) if ui.token.is_some() => vec![HideToken],
        ("token_show", Click) => vec![Call("webhook_token", json!({}), Reply::RevealToken)],
        ("token_copy", Click) => vec![Call("webhook_token", json!({}), Reply::CopyToken)],
        ("example_copy", Click) => vec![Call("webhook_token", json!({}), Reply::CopyExample)],
        ("token_new", Click) => vec![HideToken, Send("new_webhook_token", json!({}))],
        ("browser", Toggle(on)) => BROWSER.toggle(&state["browser"], ui, on, HideKey),
        ("browser_port", Finished(text)) => BROWSER.finish(&state["browser"], &text),
        ("key_show", Click) if ui.key.is_some() => vec![HideKey],
        ("key_show", Click) => vec![Call("browser_key", json!({}), Reply::RevealKey)],
        ("key_copy", Click) => vec![Call("browser_key", json!({}), Reply::CopyKey)],
        ("key_new", Click) => vec![HideKey, Send("new_browser_key", json!({}))],
        ("secret_delete", Click) => vec![Send("delete_secret", json!({"name":arg}))],
        ("secret_change", Click) => vec![Dialog(crate::dialogs::Kind::Secret {
            editing: arg.to_owned(),
        })],
        ("secret_add", Click) => vec![Dialog(crate::dialogs::Kind::Secret {
            editing: String::new(),
        })],
        _ => vec![],
    }
}

/// What the GNOME installer's reply means.
pub fn gnome_note(locale: &str, note: &str) -> String {
    match note {
        "running" => tr(locale, "Installed and running."),
        "log_out" => tr(locale, "Installed. Log out and back in to start it."),
        "turn_on" => tr(
            locale,
            "Installed. Log out and back in, then turn on \"Blockwork windows\" in the Extensions app.",
        ),
        other => other.to_owned(),
    }
}

/// A key's DOM `code`, as Main.qml's `webCode` sends it, from GPUI's key name.
pub fn web_code(key: &str) -> Option<String> {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphabetic() {
            return Some(format!("Key{}", c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Some(format!("Digit{c}"));
        }
    }
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok())
        && (1..=24).contains(&n)
    {
        return Some(format!("F{n}"));
    }
    Some(
        match key {
            "space" => "Space",
            "enter" => "Enter",
            "escape" => "Escape",
            "tab" => "Tab",
            "backspace" => "Backspace",
            "delete" => "Delete",
            "insert" => "Insert",
            "home" => "Home",
            "end" => "End",
            "pageup" => "PageUp",
            "pagedown" => "PageDown",
            "left" => "ArrowLeft",
            "right" => "ArrowRight",
            "up" => "ArrowUp",
            "down" => "ArrowDown",
            "-" => "Minus",
            "=" => "Equal",
            "[" => "BracketLeft",
            "]" => "BracketRight",
            "\\" => "Backslash",
            ";" => "Semicolon",
            "'" => "Quote",
            "," => "Comma",
            "." => "Period",
            "/" => "Slash",
            _ => return None,
        }
        .to_owned(),
    )
}

/// Main.qml's modifier bits: Ctrl 1, Shift 2, Alt 4, Meta 8.
pub fn modifier_bits(m: &gpui::Modifiers) -> u8 {
    u8::from(m.control) | u8::from(m.shift) << 1 | u8::from(m.alt) << 2 | u8::from(m.platform) << 3
}

/// The combo a capture is building from held modifiers ("Ctrl +").
pub fn capture_preview(m: &gpui::Modifiers) -> String {
    let names: Vec<&str> = [
        (m.control, "Ctrl"),
        (m.shift, "Shift"),
        (m.alt, "Alt"),
        (m.platform, if cfg!(windows) { "Windows" } else { "Super" }),
    ]
    .iter()
    .filter(|(held, _)| *held)
    .map(|(_, name)| *name)
    .collect();
    if names.is_empty() {
        String::new()
    } else {
        format!("{} +", names.join(" + "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sends(effects: Vec<Effect>) -> Vec<(&'static str, Value)> {
        effects
            .into_iter()
            .filter_map(|e| match e {
                Effect::Send(c, a) => Some((c, a)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn preferences_send_what_the_qt_page_sends() {
        let ui = Ui::default();
        let state = json!({"animation_speed": 1.0});
        let act = |key, input| sends(action(key, input, &state, &ui));
        assert_eq!(
            act("color_scheme", Input::Pick(2)),
            [("set_color_scheme", json!({"scheme":"dark"}))]
        );
        assert_eq!(
            act("clock_format", Input::Pick(0)),
            [("set_clock_format", json!({"format":""}))]
        );
        assert_eq!(
            act("close_to_tray", Input::Toggle(true)),
            [("set_close_to_tray", json!({"enabled":true}))]
        );
        assert_eq!(
            act("palette_layout", Input::Pick(3)),
            [("set_palette_layout", json!({"layout":"flyout"}))]
        );
        assert_eq!(
            act("language", Input::Pick(0)),
            [("set_language", json!({"language":""}))]
        );
        // The slider sends only a step that differs from the saved speed.
        assert!(act("animation_speed", Input::Slide(3.0)).is_empty());
        assert_eq!(
            act("animation_speed", Input::Slide(0.2)),
            [("set_animation_speed", json!({"speed":0.0}))]
        );
        assert_eq!(speed_index(1.4), 4);
    }

    #[test]
    fn canary_waits_for_confirmation() {
        let mut ui = Ui::default();
        let state = json!({"update_channel": "stable"});
        let effects = action("update_channel", Input::Pick(1), &state, &ui);
        assert_eq!(effects, [Effect::Reset, Effect::ConfirmCanary(true)]);
        ui.confirm_canary = true;
        assert!(
            sections(&json!({"update_channel":"stable"}), &ui)[1]
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Confirm { .. }))
        );
        assert_eq!(
            sends(action("canary_confirm", Input::Click, &state, &ui)),
            [(
                "set_update_channel",
                json!({"channel":"nightly","confirmed":true})
            )]
        );
    }

    #[test]
    fn shortcut_buttons_follow_the_capture() {
        let action_json = json!({"type":"RunMacro"});
        let state = json!({
            "language": "",
            "named_hotkey_defaults": [{"action": action_json, "combo_display": "F9"}],
            "hotkey_bindings": [
                {"binding_index": 0, "action": action_json, "combo_display": "F10"},
                {"binding_index": 3, "action": {"type":"RunSpecificMacro","macro_id":"m"}, "combo_display": "Ctrl + M", "macro_name": "Mine"}
            ],
            "combo_capture": null,
        });
        let ui = Ui::default();
        assert_eq!(
            sends(action("named:0", Input::Click, &state, &ui)),
            [("start_combo_capture", json!({"action":{"type":"RunMacro"}}))]
        );
        assert_eq!(
            sends(action("binding_remove:3", Input::Click, &state, &ui)),
            [("remove_hotkey_binding", json!({"index":3}))]
        );
        let tab = Ui {
            tab: Tab::Hotkeys,
            ..Default::default()
        };
        let page = sections(&state, &tab);
        // Not at its default F9, so the reset button shows.
        let Block::Row { title, pieces, .. } = &page[0].blocks[0] else {
            panic!()
        };
        assert_eq!(title, "Run Macro");
        assert!(matches!(&pieces[1], Piece::Control(key, _) if key == "named_reset:0"));
        let Block::Row { title, .. } = &page[1].blocks[0] else {
            panic!()
        };
        assert_eq!(title, "Mine");

        let mut capturing = state.clone();
        capturing["combo_capture"] = json!({"kind":"Named","action":action_json});
        assert!(action("named:0", Input::Click, &capturing, &ui).is_empty());
    }

    #[test]
    fn ports_and_servers() {
        let state = json!({"ipc_active_port": null, "webhook": {"enabled": false, "port": 8787}});
        let mut ui = Ui::default();
        assert_eq!(
            action("ipc_port", Input::Finished("abc".into()), &state, &ui),
            [Effect::Reset]
        );
        assert_eq!(
            sends(action("ipc_toggle", Input::Click, &state, &ui)),
            [("start_ipc_server", json!({}))]
        );
        ui.fields.insert("webhook_port".into(), "9000".into());
        assert_eq!(
            sends(action("webhook", Input::Toggle(true), &state, &ui)),
            [("set_webhook", json!({"enabled":true,"port":9000}))]
        );
        assert_eq!(
            action("token_show", Input::Click, &state, &ui),
            [Effect::Call("webhook_token", json!({}), Reply::RevealToken)]
        );
        ui.token = Some("secret".into());
        assert_eq!(
            action("token_show", Input::Click, &state, &ui),
            [Effect::HideToken]
        );
        assert_eq!(
            webhook_example("t", 8787),
            "curl -X POST -H 'X-Blockwork-Token: t' -d 'hello' http://127.0.0.1:8787/hello"
        );
    }

    #[test]
    fn library_add_uses_the_typed_url() {
        let mut ui = Ui::default();
        assert!(action("library_add", Input::Click, &json!({}), &ui).is_empty());
        ui.fields
            .insert("library_source".into(), " https://x/index.json ".into());
        assert_eq!(
            action("library_add", Input::Click, &json!({}), &ui),
            [
                Effect::Send(
                    "add_block_library_source",
                    json!({"url":"https://x/index.json"})
                ),
                Effect::ClearField("library_source")
            ]
        );
    }

    #[test]
    fn every_tab_builds() {
        for (tab, ..) in TABS {
            let ui = Ui {
                tab,
                ..Default::default()
            };
            assert!(!sections(&json!({}), &ui).is_empty());
        }
    }

    #[test]
    fn capture_keys_use_dom_codes() {
        assert_eq!(web_code("a").as_deref(), Some("KeyA"));
        assert_eq!(web_code("7").as_deref(), Some("Digit7"));
        assert_eq!(web_code("f12").as_deref(), Some("F12"));
        assert_eq!(web_code("pageup").as_deref(), Some("PageUp"));
        assert_eq!(web_code("shift"), None);
        let m = gpui::Modifiers {
            control: true,
            alt: true,
            ..Default::default()
        };
        assert_eq!(modifier_bits(&m), 5);
        assert_eq!(capture_preview(&m), "Ctrl + Alt +");
    }

    #[test]
    fn languages_list_every_catalog() {
        let choices = language_choices();
        let at = |code: &str| choices.iter().position(|c| c == code).unwrap();
        assert!(at("cs") < at("da"), "Čeština sorts under C");
        assert_eq!(choices[0], "");
        assert!(choices.iter().any(|c| c == "de"));
        assert!(choices.iter().skip(1).all(|c| language_name(c) != *c));
    }
}

#[cfg(test)]
mod workflows;
