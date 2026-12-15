//! The community block library (BlockLibrary.qml and BlockLibraryBrowser.qml
//! with CommunityPackPage.qml, CommunityMyPacks.qml and CommunityParts.qml):
//! browse packs, a pack's page, the account's packs, and the dialogs that
//! review, remove, configure and share packs.

use std::{collections::HashMap, path::PathBuf, rc::Rc};

use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_gpui::{canvas::StitchCanvas, controls::ControlEvent, paint_list};
use blockstitch_view::{
    controls::Control,
    layout::{ChipOptions, Context as Layout},
    paint::Painter,
    palette::{custom_instruction, custom_value, definition_label},
    popups::MenuItem,
    rows::Registry,
};
use chrono::TimeZone;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, PathPromptOptions, Window, canvas, div,
    prelude::*, px, relative,
};
use serde_json::{Value, json};

use crate::page_controls::{button, check, combo, field};
use crate::pages::{Page, Ui, Wait as PageWait, count_text, tr};
use crate::{Shell, files, frame};

/// Replies the library waits for.
pub enum Wait {
    Previews,
    /// `block_library_pack` for a pack key and version hash.
    Pack(String, String),
    /// `community_pack` for a pack key.
    Detail(String),
    Mine,
    SignIn,
    /// `pack_variable_candidates` for a selection.
    Candidates(Vec<String>),
    /// Publishing: show the account's packs once sent.
    Published,
    /// `export_block_pack` to a path.
    Exported(String),
    /// Anything else: only an error shows.
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum View {
    #[default]
    List,
    Pack,
    Mine,
}

/// What to do once signing in lands.
#[derive(Debug, Clone, PartialEq)]
pub enum AfterSignIn {
    PublishNew,
    PublishUpdate(Value),
    PublishFile,
    SendFile(String),
}

/// The share dialog's state.
#[derive(Debug, Clone, Default)]
pub struct Share {
    pub publishing: bool,
    pub saved: Option<Value>,
    pub picked: Vec<String>,
    pub candidates: Vec<String>,
    pub roles: HashMap<String, String>,
    pub show_variables: bool,
    /// The text boxes as the dialog opened.
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
}

#[derive(Default)]
pub struct Library {
    pub view: View,
    pub pack_key: String,
    pub tab: String,
    pub version_sha: String,
    pub show_file: bool,
    /// `block_library_pack`'s answer, with the key and hash it was asked for.
    pub pack: Value,
    /// `community_pack`'s answer.
    pub detail: Value,
    pub mine: Value,
    pub previews: serde_json::Map<String, Value>,
    /// When previews were last asked for.
    asked_at: Option<std::time::Instant>,
    pub query: String,
    pub sort: usize,
    pub sort_touched: bool,
    pub uses: usize,
    pub official_only: bool,
    pub hide_installed: bool,
    pub registry: Option<Rc<Registry>>,
    pub after_sign_in: Option<AfterSignIn>,
    pub reported_pack: String,
    pub reported_comment: u64,
    pub posted: String,
    pub share: Share,
    pub expanded_versions: Vec<String>,
    seen_review: String,
    seen_sign_in: u64,
    seen_comment: u64,
    seen_publish: u64,
    seen_revision: u64,
    /// The Source tab's locked canvas and the pack version it shows.
    source: Option<SourceCanvas>,
    /// Comment avatars by URL: None while loading or when they fail.
    avatars: HashMap<String, Option<std::sync::Arc<gpui::Image>>>,
}

/// An image's format from its first bytes.
fn image_format(bytes: &[u8]) -> Option<gpui::ImageFormat> {
    use gpui::ImageFormat::*;
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => Png,
        [0xff, 0xd8, ..] => Jpeg,
        [b'G', b'I', b'F', ..] => Gif,
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Webp,
        [b'B', b'M', ..] => Bmp,
        _ if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") => Svg,
        _ => return None,
    })
}

/// `commentHtml`'s links: http(s) URLs, without trailing punctuation.
pub fn comment_links(body: &str) -> Vec<std::ops::Range<usize>> {
    let stop = |c: char| c.is_whitespace() || "<>\"'".contains(c);
    let mut out = vec![];
    let mut from = 0;
    while let Some(at) = ["http://", "https://"]
        .iter()
        .filter_map(|p| body[from..].find(p).map(|i| from + i))
        .min()
    {
        let rest = &body[at..];
        let mut end = at + rest.find(stop).unwrap_or(rest.len());
        while end > at && body[..end].ends_with(|c: char| ".,;:!?)]".contains(c)) {
            end -= 1;
        }
        let scheme = if rest.starts_with("https") { 8 } else { 7 };
        if end > at + scheme {
            out.push(at..end);
        }
        from = end.max(at + scheme);
    }
    out
}

/// The Source tab's canvas, the pack version it shows and its size.
struct SourceCanvas {
    key: String,
    canvas: gpui::Entity<StitchCanvas>,
    size: Rc<std::cell::Cell<(f64, f64)>>,
}

/// `placeStrands`: strands stack when some share a spot, then the top-left
/// one sits 32 px in. Returns where document (0, 0) goes in the view.
fn place_strands(
    doc: &mut blockstitch_gpui::canvas::Document,
    registry: &Registry,
    kit: &blockstitch_gpui::controls::Kit,
) -> (f64, f64) {
    let spot = |v: &Value| {
        (
            v["x"].as_f64().unwrap_or(0.0),
            v["y"].as_f64().unwrap_or(0.0),
        )
    };
    let spots: Vec<(f64, f64)> = doc.strands.iter().map(spot).collect();
    let shared = spots
        .iter()
        .enumerate()
        .any(|(i, a)| spots[..i].contains(a));
    if shared {
        let layout = Layout {
            registry,
            measure: &kit.measure,
            variables: &doc.variables,
            lists: &doc.lists,
            dicts: &[],
            definitions: &doc.definitions,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        };
        let mut y = 0.0;
        for strand in &mut doc.strands {
            let blocks = strand["instructions"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let h = layout
                .strand(s(strand, "id"), 0.0, 0.0, &blocks)
                .map_or(0.0, |n| n.h);
            strand["x"] = json!(0.0);
            strand["y"] = json!(y);
            y += h + 48.0;
        }
    }
    let (min_x, min_y) = doc
        .strands
        .iter()
        .map(spot)
        .fold((f64::INFINITY, f64::INFINITY), |(x, y), (sx, sy)| {
            (x.min(sx), y.min(sy))
        });
    if min_x.is_finite() {
        (32.0 - min_x, 32.0 - min_y)
    } else {
        (32.0, 32.0)
    }
}

/// `permissionFilters`: key and label.
pub const PERMISSIONS: [(&str, &str); 16] = [
    ("", "Any permissions"),
    ("none", "Needs no permissions"),
    ("safe", "Nothing risky"),
    ("commands", "Runs commands"),
    ("secrets", "Reads secrets"),
    ("network", "Goes online"),
    ("files_write", "Writes files"),
    ("files_read", "Reads files"),
    ("input", "Presses keys and clicks"),
    ("clipboard", "Uses the clipboard"),
    ("windows", "Controls windows"),
    ("triggers", "Starts on its own"),
    ("screen", "Reads the screen"),
    ("macros", "Runs other macros"),
    ("globals", "Uses global variables"),
    ("browser", "Controls the browser"),
];

pub const SORTS: [(&str, &str); 5] = [
    ("match", "Best match"),
    ("name", "Name"),
    ("updated", "Recently updated"),
    ("new", "Newest"),
    ("discussed", "Most discussed"),
];

/// `fold`: lower case without accents, for matching.
pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            other => other,
        })
        .collect()
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

/// `score`: how well a pack matches every word, 0 if one is missing.
pub fn score(pack: &Value, terms: &[String]) -> u64 {
    if terms.is_empty() {
        return 1;
    }
    let name = fold(&format!("{} {}", s(pack, "name"), s(pack, "id")));
    let blocks = fold(&strings(&pack["blocks"]).join(" "));
    let rest = fold(&format!("{} {}", s(pack, "description"), s(pack, "author")));
    let mut total = 0;
    for t in terms {
        let hit = if name.contains(t.as_str()) { 4 } else { 0 }
            + if blocks.contains(t.as_str()) { 2 } else { 0 }
            + if rest.contains(t.as_str()) { 1 } else { 0 };
        if hit == 0 {
            return 0;
        }
        total += hit;
    }
    total
}

/// `shown`: the packs the filters keep, in the chosen order.
pub fn shown(
    packs: &[Value],
    query: &str,
    sort: &str,
    uses: &str,
    official_only: bool,
    hide_installed: bool,
) -> Vec<Value> {
    let terms: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    let mut rows: Vec<(Value, u64)> = packs
        .iter()
        .map(|p| (p.clone(), score(p, &terms)))
        .filter(|(p, score)| {
            if *score == 0
                || (hide_installed && !s(p, "installed").is_empty())
                || (official_only && p["official"] != true)
            {
                return false;
            }
            let caps = p["capabilities"].as_array().cloned().unwrap_or_default();
            match uses {
                "none" => caps.is_empty(),
                "safe" => !caps.iter().any(|c| c["risky"] == true),
                "" => true,
                kind => caps.iter().any(|c| c["kind"] == kind),
            }
        })
        .collect();
    let name = |p: &Value| s(p, "name").to_lowercase();
    let num = |p: &Value, k: &str| p[k].as_u64().unwrap_or(0);
    rows.sort_by(|(a, sa), (b, sb)| {
        let by_name = name(a).cmp(&name(b));
        match sort {
            "match" => sb.cmp(sa).then(by_name),
            "updated" => num(b, "updated").cmp(&num(a, "updated")).then(by_name),
            "new" => num(b, "created").cmp(&num(a, "created")).then(by_name),
            "discussed" => num(b, "comments").cmp(&num(a, "comments")).then(by_name),
            _ => by_name,
        }
    });
    rows.into_iter().map(|(p, _)| p).collect()
}

/// `nextVersion`: the last number in a version, plus one.
pub fn next_version(version: &str) -> String {
    let chars: Vec<char> = version.chars().collect();
    let Some(end) = chars.iter().rposition(char::is_ascii_digit) else {
        return "1.0.0".into();
    };
    let mut start = end;
    while start > 0 && chars[start - 1].is_ascii_digit() {
        start -= 1;
    }
    let n: u64 = chars[start..=end]
        .iter()
        .collect::<String>()
        .parse()
        .unwrap_or(0);
    format!(
        "{}{}{}",
        chars[..start].iter().collect::<String>(),
        n + 1,
        chars[end + 1..].iter().collect::<String>()
    )
}

/// `date`: "Nov 26, 2026" in local time.
pub fn date(ms: u64) -> String {
    if ms == 0 {
        return String::new();
    }
    chrono::Local
        .timestamp_millis_opt(ms as i64)
        .single()
        .map(|d| d.format("%b %-d, %Y").to_string())
        .unwrap_or_default()
}

fn plural(locale: &str, n: usize, one: &str, many: &str) -> String {
    tr(
        locale,
        "BlockLibraryBrowser",
        if n == 1 { one } else { many },
    )
    .replace("%1", &n.to_string())
}

/// `literal`: a parameter's starting value as the page shows it.
fn literal(value: &Value) -> String {
    match value["kind"].as_str() {
        None => String::new(),
        Some("Text") => serde_json::to_string(&value["value"]).unwrap_or_default(),
        _ => match &value["value"] {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            Value::Number(n) => match n.as_f64() {
                Some(f) if f.fract() == 0.0 => format!("{}", f as i64),
                _ => n.to_string(),
            },
            other => other.to_string(),
        },
    }
}

/// Where file dialogs start: Documents, or home.
fn documents() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let documents = home.join("Documents");
    if documents.is_dir() { documents } else { home }
}

impl Shell {
    fn lib(&mut self) -> &mut Library {
        &mut self.pages.library
    }

    fn community_state(&self) -> &Value {
        &self.state_json["community"]
    }

    fn signed_in(&self) -> bool {
        self.community_state()["signed_in"] == true
    }

    fn library_packs(&self) -> Vec<Value> {
        self.state_json["block_library"]["packs"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn has_macro(&self) -> bool {
        !self.state_json["current_macro"].is_null()
    }

    fn current_pack(&self) -> Value {
        let key = &self.pages.library.pack_key;
        self.library_packs()
            .into_iter()
            .find(|p| p["key"] == key.as_str())
            .unwrap_or_else(
                || json!({"key": "", "id": "", "name": "", "blocks": [], "capabilities": []}),
            )
    }

    /// `browse`: the library, loading it the first time.
    pub(crate) fn browse_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let library = &self.state_json["block_library"];
        if library["loaded"] != true && library["loading"] != true {
            self.request("refresh_block_library", json!({}), cx);
        }
        let lib = self.lib();
        lib.view = View::List;
        lib.sort = 1;
        if lib.registry.is_none() {
            let locale = self.locale().to_owned();
            self.pages.library.registry = Some(Rc::new(crate::editor::registry(
                &locale,
                &[],
                &[],
                Rc::default(),
            )));
        }
        if !self.page_is_open(&Page::Library) {
            self.push_page(Page::Library, window, cx);
        }
        self.request_previews(cx);
    }

    pub(crate) fn library_title(&self) -> String {
        let t = |s| tr(self.locale(), "BlockLibraryBrowser", s);
        match self.pages.library.view {
            View::Pack => String::new(),
            View::Mine => t("My packs"),
            View::List => t("Block library"),
        }
    }

    /// `requestPreviews`: block definitions for packs not drawn yet.
    fn request_previews(&mut self, cx: &mut Context<Self>) {
        let lib = &self.pages.library;
        let keys: Vec<String> = self
            .library_packs()
            .iter()
            .filter_map(|p| p["key"].as_str())
            .filter(|k| !k.is_empty() && !lib.previews.contains_key(*k))
            .map(str::to_owned)
            .collect();
        if keys.is_empty() {
            return;
        }
        self.pages.library.asked_at = Some(std::time::Instant::now());
        // Asks again shortly, as a state change would in Qt.
        cx.spawn(async move |shell, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(600))
                .await;
            let _ = shell.update(cx, |_, cx| cx.notify());
        })
        .detach();
        self.page_call(
            "block_library_previews",
            json!({"keys": keys}),
            PageWait::Library(Wait::Previews),
            cx,
        );
    }

    pub(crate) fn show_pack(&mut self, key: String, tab: &str, cx: &mut Context<Self>) {
        let lib = self.lib();
        if lib.pack_key != key {
            lib.pack = Value::Null;
            lib.detail = Value::Null;
            lib.reported_pack.clear();
            lib.reported_comment = 0;
        }
        lib.pack_key = key;
        lib.tab = tab.to_owned();
        lib.version_sha.clear();
        lib.show_file = false;
        lib.view = View::Pack;
        self.load_pack(false, cx);
    }

    /// `load`: the pack file's view, and the site's page for community packs.
    fn load_pack(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let pack = self.current_pack();
        let key = s(&pack, "key").to_owned();
        if key.is_empty() {
            return;
        }
        let sha = self.pages.library.version_sha.clone();
        let view = &self.pages.library.pack;
        if refresh
            || view.is_null()
            || view["loading"] == true
            || view["key"] != key.as_str()
            || view["asked"] != sha.as_str()
        {
            self.page_call(
                "block_library_pack",
                json!({"key": key, "sha256": sha}),
                PageWait::Library(Wait::Pack(key.clone(), sha)),
                cx,
            );
        }
        if pack["community"] == true {
            self.page_call(
                "community_pack",
                json!({"packId": pack["id"], "refresh": refresh}),
                PageWait::Library(Wait::Detail(key)),
                cx,
            );
        } else {
            self.pages.library.detail = Value::Null;
        }
    }

    fn show_mine(&mut self, cx: &mut Context<Self>) {
        self.lib().view = View::Mine;
        self.load_mine(true, cx);
    }

    fn load_mine(&mut self, refresh: bool, cx: &mut Context<Self>) {
        if !self.signed_in() {
            return;
        }
        self.page_call(
            "community_my_packs",
            json!({"refresh": refresh}),
            PageWait::Library(Wait::Mine),
            cx,
        );
    }

    fn library_failed(&mut self, message: String) {
        self.pages.library.after_sign_in = None;
        self.pages.queued_pages.push(Page::Failed(message));
    }

    pub(crate) fn library_reply(
        &mut self,
        wait: Wait,
        data: Option<Value>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let data = data.unwrap_or_default();
        match wait {
            Wait::Previews => {
                if let Some(found) = data.as_object() {
                    self.pages.library.previews.extend(found.clone());
                }
            }
            Wait::Pack(key, sha) => {
                let lib = self.lib();
                if lib.pack_key != key || lib.version_sha != sha {
                    return;
                }
                lib.pack = match error {
                    Some(error) => {
                        json!({"key": key, "asked": sha, "loading": false, "error": error})
                    }
                    None => {
                        let mut v = data;
                        v["key"] = key.into();
                        v["asked"] = sha.into();
                        v
                    }
                };
            }
            Wait::Detail(key) => {
                if error.is_none() && self.pages.library.pack_key == key {
                    self.pages.library.detail = data;
                }
            }
            Wait::Mine => {
                if error.is_none() {
                    self.pages.library.mine = data;
                }
            }
            Wait::SignIn => match error {
                Some(error) => self.library_failed(error),
                None => {
                    if let Some(url) = data["url"].as_str() {
                        cx.open_url(url);
                    }
                    self.pages.queued_pages.push(Page::SignIn);
                }
            },
            Wait::Candidates(picked) => {
                if self.pages.library.share.picked == picked {
                    self.pages.library.share.candidates = strings(&data);
                }
            }
            Wait::Published => match error {
                Some(error) => self.library_failed(error),
                None => {
                    self.show_mine(cx);
                    if !self.page_is_open(&Page::Library) {
                        self.pages.queued_pages.push(Page::Library);
                    }
                }
            },
            Wait::Exported(path) => match error {
                Some(error) => self.library_failed(error),
                None => {
                    let n = data.as_u64().unwrap_or(0);
                    let message = count_text(
                        tr(
                            self.locale(),
                            "BlockLibrary",
                            "Saved %n block(s). Others can add them with My Blocks > Browse > From file, or you can send the pack to the community library, where it's reviewed before it's listed.",
                        ),
                        n,
                    );
                    self.pages
                        .queued_pages
                        .push(Page::PackSaved { message, path });
                }
            },
            Wait::Done => {
                if let Some(error) = error {
                    self.library_failed(error);
                }
            }
        }
    }

    /// Follows the state: pack reviews, sign-in, comments and publishing.
    pub(crate) fn sync_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let review = &self.state_json["pack_review"];
        let review_key = if review.is_null() {
            String::new()
        } else {
            review.to_string()
        };
        if review_key != self.pages.library.seen_review {
            self.pages.library.seen_review = review_key.clone();
            let open = self
                .pages
                .stack
                .iter()
                .any(|o| matches!(o.page, Page::PackReview { .. }));
            if !review_key.is_empty() && !open {
                self.push_page(Page::PackReview { details: false }, window, cx);
            } else if review_key.is_empty() && open {
                self.pages
                    .stack
                    .retain(|o| !matches!(o.page, Page::PackReview { .. }));
            }
        }
        let community = self.community_state().clone();
        let tasks = &community["tasks"];
        let done = |name: &str| tasks[name]["done"].as_u64().unwrap_or(0);
        if done("sign_in") != self.pages.library.seen_sign_in {
            self.pages.library.seen_sign_in = done("sign_in");
            self.close_page(&Page::SignIn, cx);
            let then = self.pages.library.after_sign_in.take();
            let error = s(&tasks["sign_in"], "error").to_owned();
            if !error.is_empty() {
                self.pages.queued_pages.push(Page::Failed(error));
            } else if let Some(then) = then
                && community["signed_in"] == true
            {
                self.after_sign_in(then, window, cx);
            }
            if self.pages.library.view == View::Mine {
                self.load_mine(true, cx);
            }
        }
        if done("comment") != self.pages.library.seen_comment {
            self.pages.library.seen_comment = done("comment");
            let posted = std::mem::take(&mut self.pages.library.posted);
            if s(&tasks["comment"], "error").is_empty() && !posted.is_empty() {
                let page = self
                    .pages
                    .stack
                    .iter_mut()
                    .find(|o| o.page == Page::Library);
                if let Some(open) = page {
                    let key = format!("{}:comment_box", open.id);
                    open.controls.set_text(&key, "", cx);
                }
            }
        }
        if done("publish") != self.pages.library.seen_publish {
            self.pages.library.seen_publish = done("publish");
            self.load_mine(true, cx);
        }
        let revision = community["revision"].as_u64().unwrap_or(0);
        if revision != self.pages.library.seen_revision && self.page_is_open(&Page::Library) {
            self.pages.library.seen_revision = revision;
            match self.pages.library.view {
                View::Pack => self.load_pack(false, cx),
                View::Mine => self.load_mine(false, cx),
                View::List => {}
            }
        }
        // `onLibraryChanged`: packs downloaded since may have previews now.
        let stale = self
            .pages
            .library
            .asked_at
            .is_none_or(|at| at.elapsed() > std::time::Duration::from_millis(500));
        if self.page_is_open(&Page::Library) && stale {
            self.request_previews(cx);
        }
    }

    fn after_sign_in(&mut self, then: AfterSignIn, window: &mut Window, cx: &mut Context<Self>) {
        match then {
            AfterSignIn::PublishNew => self.publish_new(window, cx),
            AfterSignIn::PublishUpdate(pack) => self.publish_update(pack, window, cx),
            AfterSignIn::PublishFile => self.publish_from_file(cx),
            AfterSignIn::SendFile(path) => self.send_pack_file(path, cx),
        }
    }

    /// `whenSignedIn`: now, or after signing in.
    fn when_signed_in(&mut self, then: AfterSignIn, window: &mut Window, cx: &mut Context<Self>) {
        if self.signed_in() {
            self.after_sign_in(then, window, cx);
        } else {
            self.sign_in(Some(then), cx);
        }
    }

    fn sign_in(&mut self, then: Option<AfterSignIn>, cx: &mut Context<Self>) {
        self.pages.library.after_sign_in = then;
        self.page_call(
            "community_sign_in",
            json!({}),
            PageWait::Library(Wait::SignIn),
            cx,
        );
    }

    /// The blocks this macro made itself, which can be shared.
    fn own_defs(&self) -> Vec<Value> {
        self.state_json["current_macro"]["block_defs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["read_only"] != true)
            .cloned()
            .collect()
    }

    fn open_share(&mut self, share: Share, window: &mut Window, cx: &mut Context<Self>) {
        let defs = self.own_defs();
        let mut share = share;
        let saved = share.saved.clone();
        share.name = match &saved {
            Some(saved) => s(&saved["info"], "name").to_owned(),
            None if share.picked.len() == 1 => defs
                .iter()
                .find(|d| d["id"] == share.picked[0].as_str())
                .map(|d| {
                    d["pieces"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|p| p["kind"] == "Label")
                        .map(|p| s(p, "text").to_owned())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default(),
            None => s(&self.state_json["current_macro"], "name").to_owned(),
        };
        share.description = saved
            .as_ref()
            .map(|s| self::s(&s["info"], "description").to_owned())
            .unwrap_or_default();
        share.author = saved
            .as_ref()
            .map(|s| self::s(&s["info"], "author").to_owned())
            .unwrap_or_default();
        share.version = saved
            .as_ref()
            .map(|s| self::s(&s["info"], "version").to_owned())
            .unwrap_or_else(|| "1.0.0".into());
        share.roles = saved
            .as_ref()
            .and_then(|s| s["variable_roles"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .map(|r| (s(r, "name").to_owned(), s(r, "role").to_owned()))
            .collect();
        self.pages.library.share = share;
        self.ask_candidates(cx);
        self.push_page(Page::Share, window, cx);
    }

    fn ask_candidates(&mut self, cx: &mut Context<Self>) {
        let picked = self.pages.library.share.picked.clone();
        if picked.is_empty() {
            self.pages.library.share.candidates.clear();
            return;
        }
        self.page_call(
            "pack_variable_candidates",
            json!({"blockIds": picked}),
            PageWait::Library(Wait::Candidates(picked)),
            cx,
        );
    }

    /// `publishNew`: every block the macro made, sent for review.
    fn publish_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_macro() {
            let message = tr(
                self.locale(),
                "BlockLibrary",
                "Open the macro your blocks are in first.",
            );
            return self.library_failed(message);
        }
        let picked = self
            .own_defs()
            .iter()
            .filter_map(|d| d["id"].as_str().map(str::to_owned))
            .collect();
        let share = Share {
            publishing: true,
            picked,
            ..Default::default()
        };
        self.open_share(share, window, cx);
    }

    /// `publishUpdate`: a new version of one of the account's packs.
    fn publish_update(&mut self, pack: Value, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_macro() {
            let message = tr(
                self.locale(),
                "BlockLibrary",
                "Open the macro your blocks are in first.",
            );
            return self.library_failed(message);
        }
        let latest = pack["versions"][0].clone();
        let exported = self.state_json["current_macro"]["pack_exports"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["info"]["id"] == pack["id"])
            .cloned();
        let defs = self.own_defs();
        let ids: Vec<String> = match &exported {
            Some(e) => strings(&e["block_ids"])
                .into_iter()
                .filter(|id| defs.iter().any(|d| d["id"] == id.as_str()))
                .collect(),
            None => {
                let names = strings(&latest["blocks"]);
                defs.iter()
                    .filter(|d| names.contains(&definition_label(d)))
                    .filter_map(|d| d["id"].as_str().map(str::to_owned))
                    .collect()
            }
        };
        let base = if !s(&latest, "version").is_empty() {
            s(&latest, "version").to_owned()
        } else {
            exported
                .as_ref()
                .map(|e| s(&e["info"], "version").to_owned())
                .unwrap_or_default()
        };
        let saved = json!({
            "info": {
                "id": pack["id"],
                "name": exported.as_ref().map_or(pack["name"].clone(), |e| e["info"]["name"].clone()),
                "description": exported.as_ref().map_or(pack["description"].clone(), |e| e["info"]["description"].clone()),
                "author": "",
                "version": next_version(&base),
            },
            "block_ids": ids,
            "variable_roles": exported.as_ref().map_or(json!([]), |e| e["variable_roles"].clone()),
        });
        let share = Share {
            publishing: true,
            saved: Some(saved),
            picked: ids,
            ..Default::default()
        };
        self.open_share(share, window, cx);
    }

    fn publish_from_file(&mut self, cx: &mut Context<Self>) {
        let prompt = tr(
            self.locale(),
            "BlockLibrary",
            "Send a pack to the community library",
        );
        self.pick_pack_file(prompt, |shell, path, cx| shell.send_pack_file(path, cx), cx);
    }

    fn send_pack_file(&mut self, path: String, cx: &mut Context<Self>) {
        if !self.signed_in() {
            return self.sign_in(Some(AfterSignIn::SendFile(path)), cx);
        }
        self.page_call(
            "community_publish_file",
            json!({"path": path}),
            PageWait::Library(Wait::Published),
            cx,
        );
    }

    fn pick_pack_file(
        &mut self,
        prompt: String,
        then: fn(&mut Shell, String, &mut Context<Shell>),
        cx: &mut Context<Self>,
    ) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = shell.update(cx, |shell, cx| {
                    then(shell, path.to_string_lossy().into_owned(), cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn report(&mut self, comment: u64, reason: &str, cx: &mut Context<Self>) {
        let pack = self.current_pack();
        let lib = self.lib();
        lib.reported_pack = if comment == 0 {
            s(&pack, "id").to_owned()
        } else {
            String::new()
        };
        lib.reported_comment = comment;
        let args = if comment == 0 {
            json!({"packId": pack["id"], "reason": reason})
        } else {
            json!({"packId": pack["id"], "id": comment, "reason": reason})
        };
        self.request("community_report", args, cx);
    }

    /// A footer button or close on one of the library's small dialogs; true keeps it open.
    pub(crate) fn library_dialog_button(
        &mut self,
        page: &Page,
        button: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ok = button == Some(0);
        match page {
            Page::RemovePack { pack, macro_id, .. } if ok => {
                if self.state_json["current_macro"]["id"] == macro_id.as_str() {
                    self.page_call(
                        "remove_block_pack",
                        json!({"packId": pack}),
                        PageWait::Library(Wait::Done),
                        cx,
                    );
                }
            }
            Page::PackReview { .. } => {
                self.pages.library.seen_review.clear();
                let command = if ok {
                    "confirm_block_pack"
                } else {
                    "cancel_block_pack"
                };
                self.request(command, json!({}), cx);
            }
            Page::Share if ok => return self.share_accept(window, cx),
            Page::PackSaved { path, .. } if ok => {
                let path = path.clone();
                self.send_pack_file(path, cx);
            }
            Page::SignIn => {
                self.pages.library.after_sign_in = None;
                self.request("community_cancel_sign_in", json!({}), cx);
            }
            _ => {}
        }
        false
    }

    /// Send for review, or pick where to save the pack file; true keeps the dialog.
    fn share_accept(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let locale = self.locale().to_owned();
        let Some(id) = self
            .pages
            .stack
            .iter()
            .find(|o| o.page == Page::Share)
            .map(|o| o.id)
        else {
            return false;
        };
        let text = |shell: &Self, key: &str, fallback: &str| {
            let typed = shell.page_text(id, key, cx);
            if typed.is_empty() && shell.pages.stack.iter().all(|o| o.id != id) {
                fallback.to_owned()
            } else {
                typed
            }
        };
        let share = self.pages.library.share.clone();
        let name = text(self, "name", &share.name);
        let description = text(self, "description", &share.description);
        let author = text(self, "author", &share.author);
        let version = text(self, "version", &share.version);
        if share.picked.is_empty() {
            self.pages.queued_pages.push(Page::Failed(tr(
                &locale,
                "BlockLibrary",
                "Pick at least one block to share.",
            )));
            return true;
        }
        let roles: Vec<Value> = share
            .candidates
            .iter()
            .map(|n| json!({"name": n, "role": share.roles.get(n).map_or("internal", String::as_str)}))
            .collect();
        let saved_id = share
            .saved
            .as_ref()
            .map(|s| s["info"]["id"].clone())
            .unwrap_or(json!(""));
        if share.publishing {
            self.page_call(
                "community_publish",
                json!({"blockIds": share.picked, "id": saved_id, "name": name, "description": description,
                       "version": version, "variableRoles": roles}),
                PageWait::Library(Wait::Published),
                cx,
            );
            return false;
        }
        let clean: String = {
            let base = if name.trim().is_empty() {
                "blocks"
            } else {
                name.trim()
            };
            base.chars()
                .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
                .collect()
        };
        let picked = cx.prompt_for_new_path(&documents(), Some(&format!("{clean}.blockpack")));
        let args = json!({"blockIds": share.picked, "id": saved_id, "name": name, "description": description,
                          "author": author, "version": version, "variableRoles": roles});
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(path))) = picked.await {
                let _ = shell.update(cx, |shell, cx| {
                    let path = path.to_string_lossy().into_owned();
                    let mut args = args;
                    args["path"] = path.clone().into();
                    shell.page_call(
                        "export_block_pack",
                        args,
                        PageWait::Library(Wait::Exported(path)),
                        cx,
                    );
                });
            }
        })
        .detach();
        let _ = window;
        false
    }

    pub(crate) fn library_closed(&mut self) {
        self.pages.library.view = View::List;
    }

    // ---- sizes ----

    /// Title, width, content height and footer of the library's small dialogs.
    pub(crate) fn library_dialog_spec(
        &self,
        page: &Page,
        wh: f64,
    ) -> (String, f64, f64, Vec<(String, bool)>) {
        let locale = self.locale();
        let t = |s| tr(locale, "BlockLibrary", s);
        let app = |s| tr(locale, "AppDialog", s);
        let lines =
            |text: &str, per: f64| 18.0 * (text.chars().count() as f64 / per).ceil().max(1.0);
        match page {
            Page::PackData { pack, inspect } => (
                s(&self.pack_data(pack), "name").to_owned(),
                504.0,
                self.pack_data_height(pack, *inspect),
                vec![(app("Close"), false)],
            ),
            Page::RemovePack { name, .. } => (
                t("Remove %1?").replace("%1", name),
                444.0,
                54.0,
                vec![(t("Remove pack"), true), (app("Cancel"), false)],
            ),
            Page::PackReview { details } => (
                self.review_title(),
                444.0,
                self.review_height(*details)
                    .min(wh - 32.0 - 58.0 - 4.0 - 6.0 - 64.0),
                vec![(t("Add blocks"), true), (app("Cancel"), false)],
            ),
            Page::Share => (
                self.share_title(),
                624.0,
                (740f64.min(wh - 32.0) - 58.0 - 4.0 - 6.0 - 64.0).max(0.0),
                vec![(self.share_accept_text(), true), (app("Cancel"), false)],
            ),
            Page::PackSaved { message, .. } => (
                t("Pack saved"),
                444.0,
                lines(message, 56.0),
                vec![
                    (t("Send to the community library"), true),
                    (app("Close"), false),
                ],
            ),
            Page::SignIn => (
                t("Sign in with your browser"),
                464.0,
                36.0 + 12.0 + 38.0,
                vec![(app("Cancel"), false)],
            ),
            Page::Failed(message) => (
                t("Something went wrong"),
                464.0,
                lines(message, 60.0),
                vec![(app("OK"), true)],
            ),
            _ => (String::new(), 400.0, 100.0, vec![]),
        }
    }

    pub(crate) fn pack_data_height(&self, pack: &str, inspect: bool) -> f64 {
        let data = self.pack_data(pack);
        let settings = data["variables"]
            .as_array()
            .map_or(0, |v| v.iter().filter(|v| v["role"] == "setting").count());
        let mut h = if settings == 0 {
            16.0
        } else {
            settings as f64 * (18.0 + 4.0 + 34.0) + (settings as f64 - 1.0) * 10.0
        };
        h += 10.0 + 38.0;
        if inspect {
            let vars = data["variables"].as_array().map_or(0, Vec::len).max(1);
            h += 10.0 + 14.0 + 10.0 + (vars as f64 * 22.0).min(260.0);
        }
        h
    }

    fn pack_data(&self, pack: &str) -> Value {
        self.state_json["current_macro"]["pack_data"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["id"] == pack)
            .cloned()
            .unwrap_or_else(|| json!({"name": "", "variables": []}))
    }

    pub(crate) fn review_title(&self) -> String {
        tr(self.locale(), "BlockLibrary", "Add \"%1\"?")
            .replace("%1", s(&self.state_json["pack_review"], "name"))
    }

    pub(crate) fn review_height(&self, details: bool) -> f64 {
        let r = &self.state_json["pack_review"];
        let len = |k: &str| r[k].as_array().map_or(0, Vec::len);
        let risky = r["capabilities"]
            .as_array()
            .map_or(0, |c| c.iter().filter(|c| c["risky"] == true).count());
        let mut parts = vec![];
        if !s(r, "author").is_empty() {
            parts.push(16.0);
        }
        parts.push(18.0);
        if len("replaces") > 0 {
            parts.push(16.0);
        }
        parts.extend((0..risky).map(|_| 18.0));
        parts.push(16.0);
        parts.extend((0..len("notes")).map(|_| 16.0));
        parts.push(38.0);
        if details {
            parts.push(260.0);
        }
        parts.iter().sum::<f64>() + 10.0 * (parts.len() as f64 - 1.0)
    }

    pub(crate) fn share_title(&self) -> String {
        let t = |s| tr(self.locale(), "BlockLibrary", s);
        let share = &self.pages.library.share;
        match (&share.saved, share.publishing) {
            (Some(saved), true) => {
                t("Publish an update to %1").replace("%1", s(&saved["info"], "name"))
            }
            (None, true) => t("Share a pack with the community"),
            _ => t("Share blocks as a pack"),
        }
    }

    pub(crate) fn share_accept_text(&self) -> String {
        let t = |s| tr(self.locale(), "BlockLibrary", s);
        if self.pages.library.share.publishing {
            t("Send for review")
        } else {
            t("Save pack...")
        }
    }

    // ---- drawing ----

    /// One block a pack defines, drawn as the palette draws it.
    fn block_preview(&self, def: &Value, defs: &[Value]) -> Option<AnyElement> {
        let registry = self.pages.library.registry.clone()?;
        let kit = self.kit.clone();
        let layout = Layout {
            registry: &registry,
            measure: &kit.measure,
            variables: &[],
            lists: &[],
            dicts: &[],
            definitions: defs,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        };
        let reporter = matches!(s(def, "shape"), "ReturnsValue" | "ReturnsBool");
        let node = if reporter {
            layout.chip(
                &custom_value(def),
                &ChipOptions {
                    boxed: true,
                    force_boolean: s(def, "shape") == "ReturnsBool",
                    ..Default::default()
                },
            )
        } else {
            layout.block(&custom_instruction(def))
        }
        .ok()?;
        let painter = Painter {
            dark: kit.dark,
            registry: Some(&registry),
            measure: &kit.measure,
            fonts: &kit.fonts,
            icons: &kit.icons,
        };
        let mut items = vec![];
        painter.paint(&node, 0.0, 0.0, &mut items);
        let (w, h) = (node.w, node.h);
        Some(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| paint_list(&items, bounds.origin, window, cx),
            )
            .w(px(w as f32))
            .h(px(h as f32))
            .flex_none()
            .into_any_element(),
        )
    }

    /// The Source tab's blocks on a locked canvas, as Qt's `BlockCanvas { locked: true }`:
    /// the wheel pans and zooms, presses don't edit.
    fn source_canvas(
        &mut self,
        view: &Value,
        width: f64,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let registry = self.pages.library.registry.clone()?;
        let mac = &view["macro"];
        let key = format!(
            "{}:{}:{}",
            s(view, "key"),
            s(view, "asked"),
            s(view, "version")
        );
        let (canvas, shown) = match &self.pages.library.source {
            Some(src) if src.key == key => (src.canvas.clone(), src.size.clone()),
            _ => {
                let mut doc = crate::editor::document(mac).ok()?;
                let origin = place_strands(&mut doc, &registry, &self.kit);
                let kit = self.kit.clone();
                let size = ((width - 2.0).max(100.0), 400.0);
                let canvas = cx.new(|cx| {
                    let mut c = StitchCanvas::new(kit, registry, doc, size, origin, cx);
                    c.set_block_settings_locked(true);
                    c
                });
                let shown = Rc::new(std::cell::Cell::new(size));
                self.pages.library.source = Some(SourceCanvas {
                    key,
                    canvas: canvas.clone(),
                    size: shown.clone(),
                });
                (canvas, shown)
            }
        };
        let (sizer, guard) = (canvas.clone(), canvas.clone());
        Some(
            div()
                .size_full()
                .relative()
                // Presses on blocks would drag or edit them, and menus edit too;
                // empty canvas still pans and the zoom buttons still work.
                .capture_any_mouse_down(move |ev, _, cx| {
                    let c = guard.read(cx);
                    let at = c.to_view(ev.position);
                    let on_block = c.pick_block(at).is_some() || c.pick_leaf(at).is_some();
                    if ev.button == gpui::MouseButton::Right || on_block {
                        cx.stop_propagation();
                    }
                })
                .child(canvas)
                .child(
                    gpui::canvas(
                        move |bounds, window, cx| {
                            let size =
                                (f64::from(bounds.size.width), f64::from(bounds.size.height));
                            let now = shown.get();
                            if (now.0 - size.0).abs() > 0.5 || (now.1 - size.1).abs() > 0.5 {
                                shown.set(size);
                                sizer.update(cx, |c, cx| {
                                    c.set_size(size);
                                    cx.notify();
                                });
                                window.request_animation_frame();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .into_any_element(),
        )
    }

    /// `CommunityParts.Avatar`: a person's picture, or their first letter.
    fn avatar(&mut self, url: &str, name: &str, size: f32, cx: &mut Context<Self>) -> AnyElement {
        let kit = self.kit.clone();
        let picture = if url.is_empty() {
            None
        } else if let Some(cached) = self.pages.library.avatars.get(url) {
            cached.clone()
        } else {
            self.pages.library.avatars.insert(url.to_owned(), None);
            self.fetch_avatar(url.to_owned(), cx);
            None
        };
        let circle = div()
            .size(px(size))
            .flex_none()
            .rounded(px(size / 2.0))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .bg(kit.c("panelRaised"))
            .overflow_hidden();
        match picture {
            Some(image) => circle
                .child(
                    gpui::img(image)
                        .size_full()
                        .rounded(px(size / 2.0))
                        .object_fit(gpui::ObjectFit::Cover),
                )
                .into_any_element(),
            None => {
                let initial = name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "?".into());
                circle
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px((size * 0.45).floor()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(kit.c("textDim"))
                    .child(initial)
                    .into_any_element()
            }
        }
    }

    /// Loads an avatar off the UI thread; a failure keeps the letter.
    fn fetch_avatar(&mut self, url: String, cx: &mut Context<Self>) {
        let task = cx.background_spawn({
            let url = url.clone();
            async move {
                let bytes = if url.starts_with("data:") {
                    crate::trainer_dialogs::data_uri_bytes(&url)
                } else {
                    blockwork_client::http::get_bytes(&url, 2 << 20).ok()
                }?;
                let format = image_format(&bytes)?;
                Some(std::sync::Arc::new(gpui::Image::from_bytes(format, bytes)))
            }
        });
        cx.spawn(async move |shell, cx| {
            let image = task.await;
            let _ = shell.update(cx, |shell, cx| {
                if image.is_some() {
                    shell.pages.library.avatars.insert(url, image);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A comment's text with its web links clickable, as `commentHtml` makes them.
    fn comment_text(&self, id: u64, body: &str) -> AnyElement {
        let links = comment_links(body);
        let accent = self.kit.c("accent");
        let highlights: Vec<_> = links
            .iter()
            .map(|r| {
                (
                    r.clone(),
                    gpui::HighlightStyle {
                        color: Some(accent),
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(1.0),
                            color: Some(accent),
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                )
            })
            .collect();
        let text = gpui::StyledText::new(body.to_owned()).with_highlights(highlights);
        let urls: Vec<String> = links.iter().map(|r| body[r.clone()].to_owned()).collect();
        div()
            .text_size(px(13.0))
            .child(
                gpui::InteractiveText::new(gpui::SharedString::from(format!("comment-{id}")), text)
                    .on_click(links, move |i, _, cx| cx.open_url(&urls[i])),
            )
            .into_any_element()
    }

    fn pill(&self, text: String, accent: bool, warn: bool) -> gpui::Div {
        let kit = &self.kit;
        div()
            .h(px(20.0))
            .px(px(7.0))
            .flex()
            .items_center()
            .flex_none()
            .rounded(px(10.0))
            .border_1()
            .border_color(kit.c(if accent {
                "accent"
            } else if warn {
                "warningBorder"
            } else {
                "border"
            }))
            .when(accent, |d| d.bg(kit.c("selection")))
            .when(warn, |d| d.bg(kit.c("warningBackground")))
            .text_size(px(11.0))
            .text_color(kit.c(if accent {
                "accent"
            } else if warn {
                "warning"
            } else {
                "textDim"
            }))
            .child(text)
    }

    fn link(
        &self,
        id: &'static str,
        text: String,
        then: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .text_size(px(12.0))
            .text_color(self.kit.c("accent"))
            .cursor(CursorStyle::PointingHand)
            .hover(|s| s.underline())
            .child(text)
            .on_click(cx.listener(move |shell, _, window, cx| {
                then(shell, window, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    fn verified(&self) -> gpui::Div {
        div()
            .size(px(13.0))
            .rounded(px(6.5))
            .bg(self.kit.c("accent"))
            .flex()
            .items_center()
            .justify_center()
            .child(frame::icon(&self.kit, "check", 9.0, "#ffffff"))
    }

    /// `Facts`: "by Author" and a few facts, 18 px apart.
    fn facts(&self, author: &str, official: bool, facts: Vec<String>) -> gpui::Div {
        let kit = &self.kit;
        let locale = self.locale();
        let mut row = div()
            .flex()
            .flex_wrap()
            .gap(px(18.0))
            .text_size(px(12.0))
            .text_color(kit.c("textDim"));
        if !author.is_empty() {
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(tr(locale, "CommunityParts", "by %1").replace("%1", author))
                    .when(official, |d| d.child(self.verified())),
            );
        }
        for fact in facts.into_iter().filter(|f| !f.is_empty()) {
            row = row.child(fact);
        }
        row
    }

    /// `Capabilities`: pills on a card, a list on a pack's page.
    fn capabilities(&self, caps: &[Value], compact: bool) -> gpui::Div {
        let kit = &self.kit;
        let locale = self.locale();
        if compact {
            let mut row = div().flex().flex_wrap().gap(px(6.0));
            for cap in caps {
                let risky = cap["risky"] == true;
                row = row.child(
                    div()
                        .h(px(22.0))
                        .px(px(7.0))
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .rounded(px(11.0))
                        .border_1()
                        .border_color(kit.c(if risky { "warningBorder" } else { "borderSoft" }))
                        .when(risky, |d| d.bg(kit.c("warningBackground")))
                        .child(frame::icon(
                            kit,
                            if risky { "triangle-alert" } else { "check" },
                            12.0,
                            if risky { "warning" } else { "textDim" },
                        ))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(kit.c(if risky { "warning" } else { "textDim" }))
                                .child(files::capability_label(locale, cap)),
                        ),
                );
            }
            return row;
        }
        let mut column = div().flex().flex_col().gap(px(4.0));
        for cap in caps {
            let risky = cap["risky"] == true;
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(frame::icon(
                        kit,
                        if risky { "triangle-alert" } else { "check" },
                        16.0,
                        if risky { "warning" } else { "textDim" },
                    ))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(kit.c(if risky { "warning" } else { "text" }))
                            .child(files::capability_label(locale, cap)),
                    ),
            );
        }
        if caps.is_empty() {
            column = column.child(
                div()
                    .text_size(px(13.0))
                    .text_color(kit.c("textDim"))
                    .child(tr(locale, "CommunityParts", "Its blocks only use blocks that stay inside Blockwork, like waits and variables.")),
            );
        }
        column
    }

    /// `Tabs`: labels with a line under the current one.
    fn tabs(
        &self,
        prefix: &'static str,
        tabs: Vec<(String, String)>,
        current: &str,
        pick: fn(&mut Shell, String, &mut Context<Shell>),
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = &self.kit;
        let mut row = div().flex().gap(px(4.0));
        for (i, (key, label)) in tabs.into_iter().enumerate() {
            let active = key == current;
            row = row.child(
                div()
                    .id((prefix, i))
                    .h(px(34.0))
                    .px(px(12.0))
                    .relative()
                    .flex()
                    .items_center()
                    .cursor(CursorStyle::PointingHand)
                    .text_size(px(13.0))
                    .text_color(kit.c(if active { "text" } else { "textDim" }))
                    .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .hover(|s| s.text_color(kit.c("text")))
                    .child(label)
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .h(px(2.0))
                                .rounded(px(1.0))
                                .bg(kit.c("accent")),
                        )
                    })
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        pick(shell, key.clone(), cx);
                        cx.notify();
                    })),
            );
        }
        row
    }

    fn account_button(
        &self,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let locale = self.locale().to_owned();
        let community = self.community_state();
        let signing = community["tasks"]["sign_in"]["running"] == true;
        let text = if community["signed_in"] == true {
            s(&community["user"], "name").to_owned()
        } else if signing {
            tr(&locale, "CommunityParts", "Signing in...")
        } else {
            tr(&locale, "CommunityParts", "Sign in")
        };
        ui.control(
            "account",
            Control::Button(button(text, "user")),
            (None, None),
            window,
            cx,
        )
    }

    fn account_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale().to_owned();
        let item = |icon: &str, text: &str| MenuItem {
            text: tr(&locale, "CommunityParts", text),
            icon_name: icon.into(),
            enabled: true,
            ..Default::default()
        };
        let mut rows = vec![("library:mine".to_owned(), item("package", "My packs"))];
        if !s(&self.community_state()["user"], "page").is_empty() {
            rows.push((
                "library:my_page".to_owned(),
                item("external-link", "My page on the website"),
            ));
        }
        rows.push(("library:sign_out".to_owned(), item("log-out", "Sign out")));
        self.open_menu(
            window.mouse_position(),
            rows,
            blockstitch_view::popups::MENU_WIDTH,
            window,
            cx,
        );
    }

    /// A row of the library's menus (account, report).
    pub(crate) fn library_menu_action(&mut self, action: &str, cx: &mut Context<Self>) {
        match action {
            "mine" => self.show_mine(cx),
            "my_page" => {
                let url = s(&self.community_state()["user"], "page").to_owned();
                cx.open_url(&url);
            }
            "sign_out" => self.request("community_sign_out", json!({}), cx),
            _ => {
                if let Some(reason) = action.strip_prefix("report:") {
                    let reason = reason.to_owned();
                    self.report(0, &reason, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn library_control(
        &mut self,
        id: u64,
        page: &Page,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pack = self.current_pack();
        match (page, key, event) {
            (Page::Library, "search", ControlEvent::Edited(text)) => {
                let lib = self.lib();
                lib.query = text.trim().to_owned();
                // A search sorts by how well packs match, until another order is picked.
                if !lib.query.is_empty() && !lib.sort_touched {
                    lib.sort = 0;
                } else if lib.query.is_empty() && lib.sort == 0 {
                    lib.sort = 1;
                }
            }
            (Page::Library, "refresh", ControlEvent::Clicked) => {
                let lib = self.lib();
                lib.previews.clear();
                self.request("refresh_block_library", json!({}), cx);
            }
            (Page::Library, "from_file", ControlEvent::Clicked) => {
                let prompt = tr(self.locale(), "BlockLibrary", "Add blocks from a pack");
                self.pick_pack_file(
                    prompt,
                    |shell, path, cx| {
                        shell.page_call(
                            "review_block_pack_file",
                            json!({"path": path}),
                            PageWait::Library(Wait::Done),
                            cx,
                        );
                    },
                    cx,
                );
            }
            (Page::Library, "account", ControlEvent::Clicked) => {
                if self.signed_in() {
                    self.account_menu(window, cx);
                } else {
                    self.sign_in(None, cx);
                }
            }
            (Page::Library, "uses", ControlEvent::Selected(i)) => self.lib().uses = *i,
            (Page::Library, "sort", ControlEvent::Selected(i)) => {
                let lib = self.lib();
                lib.sort = *i;
                lib.sort_touched = true;
            }
            (Page::Library, "official", ControlEvent::Toggled(on)) => {
                self.lib().official_only = *on
            }
            (Page::Library, "hide_installed", ControlEvent::Toggled(on)) => {
                self.lib().hide_installed = *on
            }
            (Page::Library, "back", ControlEvent::Clicked) => self.lib().view = View::List,
            (Page::Library, "share_new", ControlEvent::Clicked) => {
                self.when_signed_in(AfterSignIn::PublishNew, window, cx)
            }
            (Page::Library, "send_file", ControlEvent::Clicked) => {
                self.when_signed_in(AfterSignIn::PublishFile, window, cx)
            }
            (Page::Library, "sign_in_big", ControlEvent::Clicked) => self.sign_in(None, cx),
            (Page::Library, "pack_add", ControlEvent::Clicked) => {
                self.request("review_block_pack", json!({"key": pack["key"]}), cx)
            }
            (Page::Library, "pack_settings", ControlEvent::Clicked) => {
                self.pages.queued_pages.push(Page::PackData {
                    pack: s(&pack, "id").to_owned(),
                    inspect: false,
                })
            }
            (Page::Library, "pack_remove", ControlEvent::Clicked) => {
                self.pages.queued_pages.push(Page::RemovePack {
                    pack: s(&pack, "id").to_owned(),
                    name: s(&pack, "name").to_owned(),
                    macro_id: s(&self.state_json["current_macro"], "id").to_owned(),
                })
            }
            (Page::Library, "pack_report", ControlEvent::Clicked) => {
                let locale = self.locale().to_owned();
                let rows = [
                    "Spam",
                    "Harmful or malicious",
                    "Copied from someone else",
                    "Something else",
                ]
                .into_iter()
                .map(|r| {
                    (
                        format!("library:report:{r}"),
                        MenuItem {
                            text: tr(&locale, "CommunityPackPage", r),
                            enabled: true,
                            ..Default::default()
                        },
                    )
                })
                .collect();
                self.open_menu(
                    window.mouse_position(),
                    rows,
                    blockstitch_view::popups::MENU_WIDTH,
                    window,
                    cx,
                );
            }
            (Page::Library, "pack_web", ControlEvent::Clicked) => cx.open_url(s(&pack, "page")),
            (Page::Library, "post_comment", ControlEvent::Clicked) => {
                let body = self.page_text(id, "comment_box", cx);
                self.pages.library.posted = body.clone();
                self.request(
                    "community_post_comment",
                    json!({"packId": pack["id"], "body": body}),
                    cx,
                );
            }
            (Page::Library, "comment_sign_in", ControlEvent::Clicked) => self.sign_in(None, cx),
            (Page::Library, _, ControlEvent::Clicked) => {
                if let Some(rest) = key.strip_prefix("add:") {
                    self.request("review_block_pack", json!({"key": rest}), cx);
                } else if let Some(rest) = key.strip_prefix("settings:") {
                    self.pages.queued_pages.push(Page::PackData {
                        pack: rest.to_owned(),
                        inspect: false,
                    });
                } else if let Some(rest) = key.strip_prefix("remove:") {
                    let name = self
                        .library_packs()
                        .iter()
                        .find(|p| p["id"] == rest)
                        .map(|p| s(p, "name").to_owned())
                        .unwrap_or_default();
                    self.pages.queued_pages.push(Page::RemovePack {
                        pack: rest.to_owned(),
                        name,
                        macro_id: s(&self.state_json["current_macro"], "id").to_owned(),
                    });
                } else if let Some(rest) = key.strip_prefix("report_comment:") {
                    let comment = rest.parse().unwrap_or(0);
                    self.report(comment, "spam", cx);
                } else if let Some(rest) = key.strip_prefix("delete_comment:") {
                    let comment: u64 = rest.parse().unwrap_or(0);
                    self.request(
                        "community_delete_comment",
                        json!({"packId": pack["id"], "id": comment}),
                        cx,
                    );
                } else if let Some(rest) = key.strip_prefix("update:") {
                    let mine = self.pages.library.mine["packs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|p| p["id"] == rest)
                        .cloned();
                    if let Some(mine) = mine {
                        self.when_signed_in(AfterSignIn::PublishUpdate(mine), window, cx);
                    }
                } else if let Some(rest) = key.strip_prefix("view:") {
                    self.show_pack(rest.to_owned(), "overview", cx);
                }
            }
            (Page::PackData { pack, .. }, "inspect", ControlEvent::Clicked) => {
                let pack = pack.clone();
                for open in &mut self.pages.stack {
                    if let Page::PackData { pack: p, inspect } = &mut open.page
                        && *p == pack
                    {
                        *inspect = !*inspect;
                    }
                }
            }
            (Page::PackData { pack, .. }, _, ControlEvent::Toggled(on)) => {
                let name = key.strip_prefix("setting:").unwrap_or_default();
                self.request(
                    "set_pack_setting",
                    json!({"packId": pack, "name": name, "value": {"kind": "Bool", "value": on}}),
                    cx,
                );
            }
            (
                Page::PackData { pack, .. },
                _,
                ControlEvent::EditingFinished | ControlEvent::Accepted,
            ) => {
                let name = key.strip_prefix("setting:").unwrap_or_default().to_owned();
                let text = self.page_text(id, key, cx);
                let data = self.pack_data(pack);
                let Some(var) = data["variables"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|v| v["name"] == name.as_str())
                else {
                    return;
                };
                let kind = s(&var["value"], "kind").to_owned();
                let old = literal_plain(&var["value"]["value"]);
                if text == old {
                    return;
                }
                let value = if kind == "Number" {
                    match text.trim().parse::<f64>() {
                        Ok(n) if n.is_finite() => json!(n),
                        _ => {
                            let key = format!("{id}:{key}");
                            if let Some(open) = self.pages.stack.iter_mut().find(|o| o.id == id) {
                                open.controls.set_text(&key, &old, cx);
                            }
                            return;
                        }
                    }
                } else {
                    json!(text)
                };
                self.request(
                    "set_pack_setting",
                    json!({"packId": pack, "name": name, "value": {"kind": kind, "value": value}}),
                    cx,
                );
            }
            (Page::PackReview { .. }, "details", ControlEvent::Clicked) => {
                for open in &mut self.pages.stack {
                    if let Page::PackReview { details } = &mut open.page {
                        *details = !*details;
                    }
                }
            }
            (Page::SignIn, "open_again", ControlEvent::Clicked) => {
                let url = s(self.community_state(), "sign_in_url").to_owned();
                cx.open_url(&url);
            }
            (Page::Share, _, ControlEvent::Toggled(on)) if key.starts_with("pick:") => {
                let block = key["pick:".len()..].to_owned();
                let share = &mut self.pages.library.share;
                share.picked.retain(|p| *p != block);
                if *on {
                    share.picked.push(block);
                }
                self.ask_candidates(cx);
            }
            (Page::Share, "variables", ControlEvent::Clicked) => {
                let share = &mut self.pages.library.share;
                share.show_variables = !share.show_variables;
            }
            (Page::Share, _, ControlEvent::Selected(i)) if key.starts_with("role:") => {
                let name = key["role:".len()..].to_owned();
                let role = ["internal", "output", "setting"][(*i).min(2)];
                self.pages.library.share.roles.insert(name, role.to_owned());
            }
            _ => {}
        }
    }

    pub(crate) fn library_body(
        &mut self,
        page: &Page,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .line_height(relative(1.33))
            .text_color(kit.c("text"));
        match page {
            Page::Library => match self.pages.library.view {
                View::List => self.library_list(root, ui, window, cx),
                View::Pack => self.pack_page(root, ui, window, cx),
                View::Mine => self.mine_page(root, ui, window, cx),
            },
            Page::PackData { pack, inspect } => self.pack_data_body(root, pack, *inspect, ui, window, cx),
            Page::RemovePack { .. } => root.text_size(px(13.0)).child(tr(
                self.locale(),
                "BlockLibrary",
                "Removes this pack's blocks and their uses from the macro. Blocks shared with another installed pack are kept. Variables and lists are kept. You can undo this change.",
            )),
            Page::PackReview { details } => self.review_body(root, *details, ui, window, cx),
            Page::Share => self.share_body(root, ui, window, cx),
            Page::PackSaved { message, .. } | Page::Failed(message) => root.text_size(px(13.0)).child(message.clone()),
            Page::SignIn => {
                let mut again = button(tr(self.locale(), "BlockLibrary", "Open the page again"), "external-link");
                again.flat = true;
                again.enabled = !s(self.community_state(), "sign_in_url").is_empty();
                root.gap(px(12.0))
                    .child(div().text_size(px(13.0)).child(tr(
                        self.locale(),
                        "BlockLibrary",
                        "Your browser opened the community library. Sign in there with GitHub or Google, then come back here.",
                    )))
                    .child(div().flex().child(ui.control("open_again", Control::Button(again), (None, None), window, cx)))
            }
            _ => root,
        }
        .into_any_element()
    }

    fn library_list(
        &mut self,
        root: gpui::Div,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "BlockLibraryBrowser", s);
        let library = self.state_json["block_library"].clone();
        let packs = self.library_packs();
        let lib = &self.pages.library;
        let (query, sort, uses, official, hide) = (
            lib.query.clone(),
            lib.sort,
            lib.uses,
            lib.official_only,
            lib.hide_installed,
        );
        let list = shown(
            &packs,
            &query,
            SORTS[sort.min(4)].0,
            PERMISSIONS[uses.min(15)].0,
            official,
            hide,
        );
        let filtered = !query.is_empty() || uses != 0 || official || hide;

        let refresh = {
            let mut b = button(t("Refresh"), "refresh-cw");
            b.enabled = library["loading"] != true;
            ui.control("refresh", Control::Button(b), (None, None), window, cx)
        };
        let from_file = ui.control(
            "from_file",
            Control::Button(button(t("From file..."), "folder-open")),
            (None, None),
            window,
            cx,
        );
        let account = self.account_button(ui, window, cx);
        let painter = kit.painter();
        let width_of = |text: String, icon: &str| {
            painter
                .implicit_size(&Control::Button(button(text, icon)))
                .0
        };
        let account_text = if self.signed_in() {
            s(&self.community_state()["user"], "name").to_owned()
        } else {
            tr(&locale, "CommunityParts", "Sign in")
        };
        let buttons_w = width_of(t("Refresh"), "refresh-cw")
            + width_of(t("From file..."), "folder-open")
            + width_of(account_text, "user")
            + 24.0;
        let search = ui.control(
            "search",
            Control::Field(field(query.clone(), t("Search packs, blocks and authors"))),
            (Some(ui.width - buttons_w), None),
            window,
            cx,
        );
        let uses_box = ui.control(
            "uses",
            combo(PERMISSIONS.iter().map(|p| t(p.1)).collect(), uses, true),
            (Some(210.0), None),
            window,
            cx,
        );
        let sort_box = ui.control(
            "sort",
            combo(SORTS.iter().map(|p| t(p.1)).collect(), sort, true),
            (Some(180.0), None),
            window,
            cx,
        );
        let official_box = ui.control(
            "official",
            check(t("Official only"), official),
            (None, Some(34.0)),
            window,
            cx,
        );
        let hide_box = ui.control(
            "hide_installed",
            check(t("Hide installed"), hide),
            (None, Some(34.0)),
            window,
            cx,
        );
        let mut column = root
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(search)
                    .child(refresh)
                    .child(from_file)
                    .child(account),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(uses_box)
                    .child(sort_box)
                    .child(official_box)
                    .child(hide_box),
            );
        let note = |text: String, tone: &str| {
            div()
                .w_full()
                .text_size(px(12.0))
                .text_color(kit.c(tone))
                .child(text)
        };
        if !self.has_macro() {
            column = column.child(note(t("Open a macro to add blocks to it."), "warning"));
        }
        if !s(&library, "error").is_empty() {
            column = column.child(note(s(&library, "error").to_owned(), "danger"));
        }
        for source in library["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| !self::s(s, "error").is_empty())
        {
            column = column.child(note(
                t("Couldn't load %1: %2")
                    .replacen("%1", s(source, "url"), 1)
                    .replacen("%2", s(source, "error"), 1),
                "danger",
            ));
        }
        let count = if library["loading"] == true {
            t("Loading the library...")
        } else if filtered {
            t("%1 of %2 packs")
                .replacen("%1", &list.len().to_string(), 1)
                .replacen("%2", &packs.len().to_string(), 1)
        } else {
            plural(&locale, packs.len(), "%1 pack", "%1 packs")
        };
        let mut count_row = div().flex().items_center().gap(px(12.0)).child(
            div()
                .text_size(px(12.0))
                .text_color(kit.c("textDim"))
                .child(count),
        );
        if filtered {
            count_row = count_row.child(self.link(
                "clear-filters",
                t("Clear filters"),
                |shell, _, cx| {
                    let lib = shell.lib();
                    lib.query.clear();
                    lib.uses = 0;
                    lib.official_only = false;
                    lib.hide_installed = false;
                    for open in &mut shell.pages.stack {
                        if open.page == Page::Library {
                            open.controls
                                .set_text(&format!("{}:search", open.id), "", cx);
                        }
                    }
                },
                cx,
            ));
        }
        column = column.child(count_row);
        if library["loading"] != true && library["loaded"] == true && list.is_empty() {
            column = column.child(
                div().text_size(px(13.0)).text_color(kit.c("textDim")).child(if packs.is_empty() {
                    t("No packs here yet. Add a library in Settings > Block library, or add a pack from a file.")
                } else {
                    t("No packs match that.")
                }),
            );
        }
        let mut cards = div().flex().flex_col().gap(px(8.0)).pr(px(12.0));
        for (i, pack) in list.iter().enumerate() {
            cards = cards.child(self.pack_card(i, pack, &library, ui, window, cx));
        }
        column.child(
            div()
                .id("library-list")
                .flex_1()
                .min_h_0()
                .list_scroll_y(window, cx)
                .child(cards),
        )
    }

    fn pack_card(
        &mut self,
        i: usize,
        pack: &Value,
        library: &Value,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "BlockLibraryBrowser", s);
        let key = s(pack, "key").to_owned();
        let id = s(pack, "id").to_owned();
        let installed = !s(pack, "installed").is_empty();
        let fetching = !key.is_empty() && library["fetching"] == key.as_str();
        let update = pack["update"] == true;
        let available = pack["available"] == true;
        let defs: Vec<Value> = self
            .pages
            .library
            .previews
            .get(&key)
            .and_then(|p| p["defs"].as_array())
            .into_iter()
            .flatten()
            .filter(|d| d["read_only"] != true)
            .cloned()
            .collect();
        let blocks = strings(&pack["blocks"]);

        let mut title = div().flex().items_center().gap(px(8.0)).child(
            div()
                .max_w(px(560.0))
                .truncate()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(s(pack, "name").to_owned()),
        );
        if !s(pack, "version").is_empty() {
            title = title.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(s(pack, "version").to_owned()),
            );
        }
        if installed && !update {
            title = title.child(self.pill(t("Installed"), false, false));
        }
        if update && available {
            title = title.child(self.pill(t("Update available"), true, false));
        }
        title = title.child(div().flex_1());
        let comments = pack["comments"].as_u64().unwrap_or(0);
        if comments > 0 {
            title = title.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(frame::icon(&kit, "message-square", 14.0, "textDim"))
                    .child(comments.to_string()),
            );
        }
        let facts = self.facts(
            s(pack, "author"),
            pack["official"] == true,
            vec![
                plural(&locale, blocks.len(), "%1 block", "%1 blocks"),
                pack["updated"]
                    .as_u64()
                    .filter(|u| *u > 0)
                    .map(|u| t("updated %1").replace("%1", &date(u)))
                    .unwrap_or_default(),
                if !available && installed {
                    t("not in the library any more")
                } else {
                    String::new()
                },
            ],
        );
        let mut actions = div().flex().gap(px(6.0)).flex_none();
        if available && (!installed || update) {
            let mut b = button(
                if fetching {
                    t("Downloading...")
                } else if installed {
                    t("Update")
                } else {
                    t("Add")
                },
                "download",
            );
            b.primary = true;
            b.enabled = self.has_macro() && !fetching && s(library, "fetching").is_empty();
            actions = actions.child(ui.control(
                &format!("add:{key}"),
                Control::Button(b),
                (None, None),
                window,
                cx,
            ));
        }
        if installed {
            actions = actions
                .child(ui.control(
                    &format!("settings:{id}"),
                    Control::Button(button("", "settings")),
                    (None, None),
                    window,
                    cx,
                ))
                .child(ui.control(
                    &format!("remove:{id}"),
                    Control::Button(button(t("Remove"), "trash-2")),
                    (None, None),
                    window,
                    cx,
                ));
        }
        let mut column = div().flex().flex_col().gap(px(6.0)).child(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(title)
                        .child(facts),
                )
                .child(actions),
        );
        if !s(pack, "description").is_empty() {
            column = column.child(
                div()
                    .text_size(px(13.0))
                    .child(s(pack, "description").to_owned()),
            );
        }
        if !defs.is_empty() {
            let mut flow = div().flex().flex_wrap().items_start().gap(px(8.0));
            for def in defs.iter().take(6) {
                if let Some(preview) = self.block_preview(def, &defs) {
                    flow = flow.child(preview);
                }
            }
            if defs.len() > 6 {
                flow = flow.child(
                    div()
                        .h(px(32.0))
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(kit.c("textDim"))
                        .child(t("and %1 more").replace("%1", &(defs.len() - 6).to_string())),
                );
            }
            column = column.child(flow);
        } else if !blocks.is_empty() {
            column = column.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(blocks.join("     ")),
            );
        }
        let caps = pack["capabilities"].as_array().cloned().unwrap_or_default();
        if !caps.is_empty() {
            column = column.child(self.capabilities(&caps, true));
        }
        let open_key = key.clone();
        div()
            .id(("pack-card", i))
            .p(px(11.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .bg(kit.c("panelRaised"))
            .when(!key.is_empty(), |d| {
                d.hover(|s| s.bg(kit.c("hover")))
                    .cursor(CursorStyle::PointingHand)
            })
            .child(column)
            .on_click(cx.listener(move |shell, _, _, cx| {
                if !open_key.is_empty() {
                    shell.show_pack(open_key.clone(), "overview", cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn pack_page(
        &mut self,
        root: gpui::Div,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "CommunityPackPage", s);
        let pack = self.current_pack();
        let library = self.state_json["block_library"].clone();
        let lib = &self.pages.library;
        let (view, detail, tab) = (lib.pack.clone(), lib.detail.clone(), lib.tab.clone());
        let (show_file, version_sha, reported_pack, reported_comment) = (
            lib.show_file,
            lib.version_sha.clone(),
            lib.reported_pack.clone(),
            lib.reported_comment,
        );
        let site = detail["detail"].clone();
        let installed = !s(&pack, "installed").is_empty();
        let fetching = !s(&pack, "key").is_empty() && library["fetching"] == pack["key"];
        let community = pack["community"] == true;
        let signed_in = self.signed_in();
        let tasks = self.community_state()["tasks"].clone();
        let report_task = tasks["report"].clone();
        let reporting = report_task["running"] == true;
        let defs: Vec<Value> = view["macro"]["block_defs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["read_only"] != true)
            .cloned()
            .collect();
        let comments = site["comments"].as_array().cloned().unwrap_or_default();

        let mut back = button(t("All packs"), "arrow-left");
        back.flat = true;
        let top = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(ui.control("back", Control::Button(back), (None, None), window, cx))
            .child(div().flex_1())
            .child(self.account_button(ui, window, cx));

        let mut title = div().flex().items_center().gap(px(10.0)).child(
            div()
                .max_w(px(480.0))
                .truncate()
                .text_size(px(22.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(s(&pack, "name").to_owned()),
        );
        if !s(&pack, "version").is_empty() {
            title = title.child(
                div()
                    .text_size(px(14.0))
                    .text_color(kit.c("textDim"))
                    .child(s(&pack, "version").to_owned()),
            );
        }
        if installed && pack["update"] != true {
            title = title.child(self.pill(
                t("Installed %1").replace("%1", s(&pack, "installed")),
                false,
                false,
            ));
        }
        if pack["update"] == true && pack["available"] == true {
            title = title.child(self.pill(t("Update available"), true, false));
        }
        let mut info = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(title)
            .child(self.facts(
                s(&pack, "author"),
                pack["official"] == true,
                vec![
                        pack["updated"]
                            .as_u64()
                            .filter(|u| *u > 0)
                            .map(|u| t("updated %1").replace("%1", &date(u)))
                            .unwrap_or_default(),
                        pack["created"]
                            .as_u64()
                            .filter(|u| *u > 0)
                            .map(|u| t("first shared %1").replace("%1", &date(u)))
                            .unwrap_or_default(),
                        if !s(&pack, "source").is_empty() && !community {
                            t("from %1").replace("%1", s(&pack, "source"))
                        } else {
                            String::new()
                        },
                    ],
            ));
        let report_text = if !s(&report_task, "error").is_empty() {
            s(&report_task, "error")
        } else {
            s(&report_task, "message")
        };
        if reported_pack == s(&pack, "id") && !reporting && !report_text.is_empty() {
            info = info.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c(if s(&report_task, "error").is_empty() {
                        "textDim"
                    } else {
                        "danger"
                    }))
                    .child(report_text.to_owned()),
            );
        }
        let mut actions = div().flex().gap(px(6.0)).flex_none();
        if pack["available"] == true && (!installed || pack["update"] == true) {
            let mut b = button(
                if fetching {
                    t("Downloading...")
                } else if installed {
                    t("Update")
                } else {
                    t("Add to macro")
                },
                "download",
            );
            b.primary = true;
            b.enabled = self.has_macro() && !fetching && s(&library, "fetching").is_empty();
            actions =
                actions.child(ui.control("pack_add", Control::Button(b), (None, None), window, cx));
        }
        if installed {
            actions = actions
                .child(ui.control(
                    "pack_settings",
                    Control::Button(button(t("Settings"), "settings")),
                    (None, None),
                    window,
                    cx,
                ))
                .child(ui.control(
                    "pack_remove",
                    Control::Button(button(t("Remove"), "trash-2")),
                    (None, None),
                    window,
                    cx,
                ));
        }
        if !site.is_null() && signed_in && site["can_report"] == true {
            let mut b = button("", "flag");
            b.enabled = !reporting;
            actions = actions.child(ui.control(
                "pack_report",
                Control::Button(b),
                (None, None),
                window,
                cx,
            ));
        }
        ui.tip("pack_report", t("Report this pack"), cx);
        if !s(&pack, "page").is_empty() {
            ui.tip("pack_web", t("Open on the website"), cx);
            actions = actions.child(ui.control(
                "pack_web",
                Control::Button(button("", "external-link")),
                (None, None),
                window,
                cx,
            ));
        }
        let mut tabs = vec![
            ("overview".to_owned(), t("Overview")),
            ("source".to_owned(), t("Source")),
        ];
        if community {
            tabs.push((
                "comments".to_owned(),
                if site.is_null() {
                    t("Comments")
                } else {
                    t("Comments (%1)").replace("%1", &comments.len().to_string())
                },
            ));
        }
        let tab_row = self.tabs(
            "pack-tab",
            tabs,
            &tab,
            |shell, key, _| shell.lib().tab = key,
            cx,
        );
        let mut column = root
            .gap(px(10.0))
            .child(top)
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .pb(px(5.0))
                    .child(info)
                    .child(actions),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(tab_row)
                    .child(div().h(px(1.0)).w_full().bg(kit.c("borderSoft"))),
            );
        if !s(&view, "error").is_empty() {
            column = column.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c("danger"))
                    .child(s(&view, "error").to_owned()),
            );
        }
        let heading = |text: String| {
            div()
                .pt(px(6.0))
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
        };
        let dim = |text: String, size: f32| {
            div()
                .text_size(px(size))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        let body = match tab.as_str() {
            "source" => {
                let mut sub = div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(self.tabs(
                        "pack-source",
                        vec![
                            ("blocks".to_owned(), t("Blocks")),
                            ("file".to_owned(), t("Pack file")),
                        ],
                        if show_file { "file" } else { "blocks" },
                        |shell, key, _| shell.lib().show_file = key == "file",
                        cx,
                    ))
                    .child(div().flex_1());
                if !version_sha.is_empty() {
                    let shown_version = if s(&view, "version").is_empty() {
                        version_sha.chars().take(8).collect()
                    } else {
                        s(&view, "version").to_owned()
                    };
                    sub = sub
                        .child(dim(
                            t("Showing version %1").replace("%1", &shown_version),
                            12.0,
                        ))
                        .child(self.link(
                            "show-current",
                            t("Show current"),
                            |shell, _, cx| {
                                shell.lib().version_sha.clear();
                                shell.load_pack(false, cx);
                            },
                            cx,
                        ));
                }
                let mut boxed = div()
                    .id("pack-source")
                    .flex_1()
                    .min_h_0()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(kit.c("borderSoft"))
                    .bg(kit.c("canvas"))
                    .p(px(10.0))
                    .list_scroll_y(window, cx);
                if view["loading"] == true || view.is_null() {
                    boxed = boxed
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(dim(t("Loading the pack..."), 13.0));
                } else if show_file {
                    boxed = boxed.child(
                        div()
                            .font_family(blockstitch_gpui::label::mono_family())
                            .text_size(px(12.0))
                            .whitespace_nowrap()
                            .children(s(&view, "file").lines().map(|l| div().child(l.to_owned()))),
                    );
                } else if let Some(canvas) = self.source_canvas(&view, ui.width, cx) {
                    boxed = boxed.p_0().overflow_hidden().child(canvas);
                }
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(sub)
                    .child(boxed)
                    .into_any_element()
            }
            "comments" => {
                let mut list = div().flex().flex_col().gap(px(12.0)).pr(px(12.0));
                if site.is_null() && detail["loading"] == true {
                    list = list.child(dim(t("Loading comments..."), 13.0));
                }
                if !site.is_null() && comments.is_empty() {
                    list = list.child(dim(t("No comments yet."), 13.0));
                }
                for c in &comments {
                    let cid = c["id"].as_u64().unwrap_or(0);
                    let avatar = self.avatar(s(c, "avatar"), s(c, "author"), 32.0, cx);
                    let mut head = div().flex().items_center().gap(px(8.0)).child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(s(c, "author").to_owned()),
                    );
                    if c["official"] == true {
                        head = head.child(self.verified());
                    }
                    if c["pack_author"] == true {
                        head = head.child(self.pill(t("author"), false, false));
                    }
                    head = head
                        .child(dim(date(c["created"].as_u64().unwrap_or(0)), 12.0))
                        .child(div().flex_1());
                    let task = &tasks["report"];
                    if reported_comment == cid && !reporting {
                        let text = if !s(task, "error").is_empty() {
                            s(task, "error").to_owned()
                        } else if !s(task, "message").is_empty() {
                            t("Reported")
                        } else {
                            String::new()
                        };
                        head = head.child(dim(text, 12.0));
                    }
                    if signed_in && c["can_report"] == true && reported_comment != cid {
                        let mut b = button(t("Report"), "flag");
                        b.flat = true;
                        b.implicit_height = Some(28.0);
                        b.enabled = !reporting;
                        head = head.child(ui.control(
                            &format!("report_comment:{cid}"),
                            Control::Button(b),
                            (None, None),
                            window,
                            cx,
                        ));
                    }
                    if c["can_delete"] == true {
                        let mut b = button(t("Delete"), "trash-2");
                        b.flat = true;
                        b.implicit_height = Some(28.0);
                        b.enabled = tasks["comment"]["running"] != true;
                        head = head.child(ui.control(
                            &format!("delete_comment:{cid}"),
                            Control::Button(b),
                            (None, None),
                            window,
                            cx,
                        ));
                    }
                    list = list.child(
                        div().flex().gap(px(10.0)).child(avatar).child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(head)
                                .child(self.comment_text(cid, s(c, "body"))),
                        ),
                    );
                }
                if !site.is_null() {
                    list = list.child(div().h(px(1.0)).w_full().bg(kit.c("borderSoft")));
                    if signed_in && site["can_comment"] == true {
                        let mut f = field(
                            "",
                            t("Ask a question, share how you use it, or report a problem"),
                        );
                        f.multiline = true;
                        f.padding = Some(10.0);
                        let typed = self.page_text(ui.id, "comment_box", cx);
                        let mut post = button(t("Post comment"), "");
                        post.primary = true;
                        post.enabled = !typed.trim().is_empty()
                            && typed.chars().count() <= 2000
                            && tasks["comment"]["running"] != true;
                        let err = s(&tasks["comment"], "error").to_owned();
                        list = list
                            .child(ui.control(
                                "comment_box",
                                Control::Field(f),
                                (Some(ui.width - 12.0), Some(90.0)),
                                window,
                                cx,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(div().flex_1())
                                    .when(!err.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(kit.c("danger"))
                                                .child(err),
                                        )
                                    })
                                    .child(ui.control(
                                        "post_comment",
                                        Control::Button(post),
                                        (None, None),
                                        window,
                                        cx,
                                    )),
                            );
                    } else if signed_in {
                        list = list.child(dim(t("This account can't comment."), 13.0));
                    } else {
                        list = list.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(dim(t("Sign in to comment."), 13.0))
                                .child(ui.control(
                                    "comment_sign_in",
                                    Control::Button(button(t("Sign in"), "user")),
                                    (None, None),
                                    window,
                                    cx,
                                )),
                        );
                    }
                }
                div()
                    .id("pack-comments")
                    .flex_1()
                    .min_h_0()
                    .list_scroll_y(window, cx)
                    .child(list)
                    .into_any_element()
            }
            _ => {
                let mut list = div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .pt(px(4.0))
                    .pr(px(12.0));
                if !s(&pack, "description").is_empty() {
                    list = list.child(
                        div()
                            .text_size(px(15.0))
                            .child(s(&pack, "description").to_owned()),
                    );
                }
                if !self.has_macro() {
                    list = list.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(kit.c("warning"))
                            .child(t("Open a macro to add these blocks to it.")),
                    );
                }
                let caps = view["capabilities"]
                    .as_array()
                    .or(pack["capabilities"].as_array())
                    .cloned()
                    .unwrap_or_default();
                list = list
                    .child(heading(t("What it can do")))
                    .child(self.capabilities(&caps, false));
                let n = if defs.is_empty() {
                    strings(&pack["blocks"]).len()
                } else {
                    defs.len()
                };
                list = list.child(heading(plural(&locale, n, "%1 block", "%1 blocks")));
                if view["loading"] == true || view.is_null() {
                    list = list.child(dim(t("Loading its blocks..."), 12.0));
                }
                for def in &defs {
                    let mut card = div().flex().flex_col().gap(px(6.0));
                    if let Some(preview) = self.block_preview(def, &defs) {
                        card = card.child(div().py(px(3.0)).child(preview));
                    }
                    if !s(def, "description").is_empty() {
                        card = card.child(
                            div()
                                .text_size(px(13.0))
                                .child(s(def, "description").to_owned()),
                        );
                    }
                    if !s(def, "identifier").is_empty() {
                        card =
                            card.child(dim(t("ID %1").replace("%1", s(def, "identifier")), 11.0));
                    }
                    for input in def["pieces"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|p| p["kind"] == "Input")
                    {
                        let start = literal(&input["default_value"]);
                        let mut line = t(if input["value_type"] == "Bool" {
                            "%1: true or false"
                        } else {
                            "%1: any value"
                        })
                        .replace("%1", s(input, "name"));
                        if !start.is_empty() {
                            line += &format!("   {}", t("starts as %1").replace("%1", &start));
                        }
                        card = card.child(dim(line, 12.0));
                    }
                    list = list.child(
                        div()
                            .p(px(9.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(kit.c("borderSoft"))
                            .bg(kit.c("panelRaised"))
                            .child(card),
                    );
                }
                if !defs.is_empty() {
                    list = list.child(self.link(
                        "see-how",
                        t("See how they work"),
                        |shell, _, _| shell.lib().tab = "source".into(),
                        cx,
                    ));
                }
                if !site.is_null() {
                    list = list.child(heading(t("Versions")));
                    for (i, v) in site["versions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                    {
                        let label = if s(v, "version").is_empty() {
                            s(v, "sha256").chars().take(8).collect()
                        } else {
                            s(v, "version").to_owned()
                        };
                        let sha = if i == 0 {
                            String::new()
                        } else {
                            s(v, "sha256").to_owned()
                        };
                        let view_source = self.link(
                            Box::leak(format!("version-{i}").into_boxed_str()),
                            t("View source"),
                            move |shell, _, cx| {
                                let lib = shell.lib();
                                lib.version_sha = sha.clone();
                                lib.tab = "source".into();
                                shell.load_pack(false, cx);
                            },
                            cx,
                        );
                        let mut row = div().flex().items_center().gap(px(12.0)).child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label),
                        );
                        if i == 0 {
                            row = row.child(self.pill(t("current"), false, false));
                        }
                        list = list.child(
                            row.child(dim(date(v["date"].as_u64().unwrap_or(0)), 12.0))
                                .child(div().flex_1())
                                .child(view_source),
                        );
                    }
                }
                if community && site.is_null() && !s(&detail, "error").is_empty() {
                    list = list.child(dim(
                        t("Couldn't load its versions and comments: %1")
                            .replace("%1", s(&detail, "error")),
                        12.0,
                    ));
                }
                div()
                    .id("pack-overview")
                    .flex_1()
                    .min_h_0()
                    .list_scroll_y(window, cx)
                    .child(list)
                    .into_any_element()
            }
        };
        column.child(body)
    }

    fn mine_page(
        &mut self,
        root: gpui::Div,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "CommunityMyPacks", s);
        let community = self.community_state().clone();
        let publish = community["tasks"]["publish"].clone();
        let running = publish["running"] == true;
        let mine = self.pages.library.mine.clone();
        let mut back = button(t("All packs"), "arrow-left");
        back.flat = true;
        let mut column = root.gap(px(10.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(ui.control("back", Control::Button(back), (None, None), window, cx))
                .child(div().flex_1())
                .child(self.account_button(ui, window, cx)),
        );
        if community["signed_in"] != true {
            let mut b = button(t("Sign in with your browser"), "user");
            b.primary = true;
            return column
                .child(div().text_size(px(14.0)).child(t("Sign in to share packs with the community library and publish updates to them. Your browser opens to sign in with GitHub or Google.")))
                .child(div().flex().child(ui.control("sign_in_big", Control::Button(b), (None, None), window, cx)));
        }
        let name = s(&community["user"], "name").to_owned();
        let mut share = button(t("Share a new pack..."), "upload");
        share.primary = true;
        share.enabled = !running;
        let mut send = button(t("Send a pack file..."), "folder-open");
        send.enabled = !running;
        column = column.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .size(px(40.0))
                        .rounded(px(20.0))
                        .border_1()
                        .border_color(kit.c("borderSoft"))
                        .bg(kit.c("panelRaised"))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(kit.c("textDim"))
                        .child(
                            name.chars()
                                .next()
                                .map(|c| c.to_uppercase().to_string())
                                .unwrap_or_default(),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(ui.control(
                    "share_new",
                    Control::Button(share),
                    (None, None),
                    window,
                    cx,
                ))
                .child(ui.control("send_file", Control::Button(send), (None, None), window, cx)),
        );
        let error = s(&publish, "error").to_owned();
        let message = s(&publish, "message").to_owned();
        if running || !error.is_empty() || !message.is_empty() {
            let (bg, border) = if !error.is_empty() {
                ("dangerBackground", "dangerBorder")
            } else if running {
                ("panelRaised", "borderSoft")
            } else {
                ("successBackground", "successBorder")
            };
            column = column.child(
                div()
                    .p(px(9.0))
                    .rounded(px(6.0))
                    .bg(kit.c(bg))
                    .border_1()
                    .border_color(kit.c(border))
                    .text_size(px(13.0))
                    .text_color(kit.c(if error.is_empty() { "text" } else { "danger" }))
                    .child(if running {
                        t("Sending your pack...")
                    } else if !error.is_empty() {
                        error
                    } else {
                        message
                    }),
            );
        }
        let dim = |text: String, tone: &str, size: f32| {
            div()
                .text_size(px(size))
                .text_color(kit.c(tone))
                .child(text)
        };
        if !self.has_macro() {
            column = column.child(dim(
                t("Open the macro your blocks are in to share them or publish an update."),
                "warning",
                12.0,
            ));
        }
        if !s(&mine, "error").is_empty() {
            column = column.child(dim(s(&mine, "error").to_owned(), "danger", 12.0));
        }
        let packs = mine["packs"].as_array().cloned().unwrap_or_default();
        if mine.is_null() || (mine["loading"] == true && packs.is_empty()) {
            column = column.child(dim(t("Loading your packs..."), "textDim", 13.0));
        } else if packs.is_empty() && s(&mine, "error").is_empty() {
            column = column.child(dim(t("You haven't shared any packs yet. Pick some of this macro's blocks with Share a new pack."), "textDim", 13.0));
        }
        let status = |v: &Value| match s(v, "status") {
            "approved" => t("Listed"),
            "pending" => t("Waiting for review"),
            _ => t("Not listed"),
        };
        let listed_packs = self.library_packs();
        let mut cards = div().flex().flex_col().gap(px(8.0)).pr(px(12.0));
        for p in &packs {
            let pid = s(p, "id").to_owned();
            let latest = p["versions"][0].clone();
            let listed = listed_packs
                .iter()
                .find(|l| {
                    l["id"] == pid.as_str() && l["community"] == true && !s(l, "key").is_empty()
                })
                .cloned();
            let mut head = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(s(p, "name").to_owned()),
                )
                .child(self.pill(
                    format!(
                        "{}{}",
                        status(&latest),
                        if s(&latest, "version").is_empty() {
                            String::new()
                        } else {
                            format!(" {}", s(&latest, "version"))
                        }
                    ),
                    latest["status"] == "approved",
                    latest["status"] == "pending",
                ));
            if p["listed"] != true {
                head = head.child(self.pill(t("Taken down"), false, true));
            }
            let mut actions = div().flex().gap(px(6.0)).flex_none();
            if p["listed"] == true {
                let mut b = button(t("Publish update..."), "upload");
                b.primary = true;
                b.enabled = !running && self.has_macro();
                actions = actions.child(ui.control(
                    &format!("update:{pid}"),
                    Control::Button(b),
                    (None, None),
                    window,
                    cx,
                ));
            }
            if let Some(l) = &listed {
                actions = actions.child(ui.control(
                    &format!("view:{}", s(l, "key")),
                    Control::Button(button(t("View"), "package")),
                    (None, None),
                    window,
                    cx,
                ));
            }
            let mut card = div().flex().flex_col().gap(px(6.0)).child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(head)
                            .child(self.facts(
                                "",
                                false,
                                vec![
                                    t("ID %1").replace("%1", &pid),
                                    if s(p, "live").is_empty() {
                                        t("not listed yet")
                                    } else {
                                        t("listed version %1").replace("%1", s(p, "live"))
                                    },
                                    t("last sent %1").replace(
                                        "%1",
                                        &date(latest["submitted"].as_u64().unwrap_or(0)),
                                    ),
                                ],
                            )),
                    )
                    .child(actions),
            );
            if latest["status"] == "rejected" && !s(&latest, "reason").is_empty() {
                card = card.child(dim(
                    t("Not listed: %1").replace("%1", s(&latest, "reason")),
                    "warning",
                    12.0,
                ));
            }
            if !s(p, "description").is_empty() {
                card = card.child(
                    div()
                        .text_size(px(13.0))
                        .child(s(p, "description").to_owned()),
                );
            }
            let versions = p["versions"].as_array().cloned().unwrap_or_default();
            if versions.len() > 1 {
                let expanded = self.pages.library.expanded_versions.contains(&pid);
                let toggle = pid.clone();
                card = card.child(self.link(
                    Box::leak(format!("versions-{pid}").into_boxed_str()),
                    if expanded {
                        t("Hide earlier uploads")
                    } else {
                        t("Earlier uploads (%1)").replace("%1", &(versions.len() - 1).to_string())
                    },
                    move |shell, _, _| {
                        let list = &mut shell.lib().expanded_versions;
                        if list.contains(&toggle) {
                            list.retain(|p| *p != toggle)
                        } else {
                            list.push(toggle.clone())
                        }
                    },
                    cx,
                ));
                if expanded {
                    for v in &versions[1..] {
                        card = card.child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .text_size(px(12.0))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(
                                    if s(v, "version").is_empty() {
                                        s(v, "sha256").chars().take(8).collect()
                                    } else {
                                        s(v, "version").to_owned()
                                    },
                                ))
                                .child(dim(status(v), "textDim", 12.0))
                                .child(dim(
                                    date(v["submitted"].as_u64().unwrap_or(0)),
                                    "textDim",
                                    12.0,
                                ))
                                .child(dim(s(v, "reason").to_owned(), "textDim", 12.0)),
                        );
                    }
                }
            }
            cards = cards.child(
                div()
                    .p(px(11.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(kit.c("borderSoft"))
                    .bg(kit.c("panelRaised"))
                    .child(card),
            );
        }
        column.child(
            div()
                .id("my-packs")
                .flex_1()
                .min_h_0()
                .list_scroll_y(window, cx)
                .child(cards),
        )
    }

    fn pack_data_body(
        &mut self,
        root: gpui::Div,
        pack: &str,
        inspect: bool,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "BlockLibrary", s);
        let data = self.pack_data(pack);
        let vars = data["variables"].as_array().cloned().unwrap_or_default();
        let mut column = root.gap(px(10.0));
        let settings: Vec<&Value> = vars.iter().filter(|v| v["role"] == "setting").collect();
        for v in &settings {
            let name = s(v, "name").to_owned();
            let mut row = div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_size(px(13.0)).child(s(v, "label").to_owned()));
            row = if v["value"]["kind"] == "Bool" {
                row.child(ui.control(
                    &format!("setting:{name}"),
                    check(t("Enabled"), v["value"]["value"] == true),
                    (None, None),
                    window,
                    cx,
                ))
            } else {
                row.child(ui.control(
                    &format!("setting:{name}"),
                    Control::Field(field(literal_plain(&v["value"]["value"]), "")),
                    (Some(ui.width), None),
                    window,
                    cx,
                ))
            };
            column = column.child(row);
        }
        if settings.is_empty() {
            column = column.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(t(
                        "This pack has no settings. Use its block inputs to configure it.",
                    )),
            );
        }
        let mut b = button(
            t("Inspect variables"),
            if inspect {
                "chevron-up"
            } else {
                "chevron-down"
            },
        );
        b.flat = true;
        column = column.child(div().flex().child(ui.control(
            "inspect",
            Control::Button(b),
            (None, None),
            window,
            cx,
        )));
        if inspect {
            let mut list = div().flex().flex_col().gap(px(6.0));
            for v in &vars {
                list = list.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(kit.c("textDim"))
                        .child(format!(
                            "{} = {}",
                            s(v, "label"),
                            literal_plain(&v["value"]["value"])
                        )),
                );
            }
            if vars.is_empty() {
                list = list.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(kit.c("textDim"))
                        .child(t("No private variables")),
                );
            }
            column = column
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(kit.c("textDim"))
                        .child(t("Values from the last completed run.")),
                )
                .child(
                    div()
                        .id("pack-vars")
                        .max_h(px(260.0))
                        .list_scroll_y(window, cx)
                        .child(list),
                );
        }
        column
    }

    fn review_body(
        &mut self,
        root: gpui::Div,
        details: bool,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "BlockLibrary", s);
        let r = self.state_json["pack_review"].clone();
        let list = |k: &str| r[k].as_array().cloned().unwrap_or_default();
        let (blocks, replaces, caps, notes) = (
            strings(&r["blocks"]),
            list("replaces"),
            list("capabilities"),
            strings(&r["notes"]),
        );
        let dim = |text: String| {
            div()
                .text_size(px(12.0))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        let text = |text: String| div().text_size(px(13.0)).child(text);
        let macro_name = s(&r, "macro_name").to_owned();
        let mut column = root.gap(px(10.0));
        if !s(&r, "author").is_empty() {
            column = column.child(dim(t("by %1").replace("%1", s(&r, "author"))));
        }
        column = column.child(text(if blocks.len() == 1 {
            t("1 block will be added to \"%1\".").replace("%1", &macro_name)
        } else {
            t("%1 blocks will be added to \"%2\".")
                .replacen("%1", &blocks.len().to_string(), 1)
                .replacen("%2", &macro_name, 1)
        }));
        if !replaces.is_empty() {
            column = column.child(div().text_size(px(12.0)).text_color(kit.c("warning")).child(count_text(
                t("Replaces %n existing block definition(s). Blocks that use them keep working."),
                replaces.len() as u64,
            )));
        }
        for cap in caps.iter().filter(|c| c["risky"] == true) {
            column = column.child(
                div()
                    .text_size(px(13.0))
                    .text_color(kit.c("warning"))
                    .child(files::capability_label(&locale, cap)),
            );
        }
        column = column.child(dim(t("Only add blocks from people you trust.")));
        for note in notes {
            column = column.child(dim(format!("\u{2022} {note}")));
        }
        let mut b = button(
            if details {
                t("Hide details")
            } else {
                t("Show details")
            },
            if details {
                "chevron-up"
            } else {
                "chevron-down"
            },
        );
        b.flat = true;
        column = column.child(div().flex().child(ui.control(
            "details",
            Control::Button(b),
            (None, None),
            window,
            cx,
        )));
        if details {
            let mut more = div().flex().flex_col().gap(px(10.0));
            let facts = [
                if s(&r, "version").is_empty() {
                    String::new()
                } else {
                    t("Version %1").replace("%1", s(&r, "version"))
                },
                if s(&r, "author").is_empty() {
                    String::new()
                } else {
                    t("by %1").replace("%1", s(&r, "author"))
                },
                t("from %1").replace("%1", s(&r, "source")),
            ]
            .into_iter()
            .filter(|f| !f.is_empty())
            .collect::<Vec<_>>()
            .join(" - ");
            let verified = r["verified"] == true;
            more = more.child(dim(facts)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(frame::icon(
                        &kit,
                        if verified { "check" } else { "info" },
                        14.0,
                        if verified { "#4cc38a" } else { "textDim" },
                    ))
                    .child(dim(if verified {
                        t("Matches the checksum its library lists.")
                    } else {
                        t("From a file, so there's no checksum to compare.")
                    })),
            );
            if !s(&r, "description").is_empty() {
                more = more.child(text(s(&r, "description").to_owned()));
            }
            more = more.child(text(
                t("Adds these blocks to \"%1\":").replace("%1", &macro_name),
            ));
            for b in &blocks {
                more = more.child(dim(format!("\u{2022} {b}")));
            }
            more = more.child(text(if caps.is_empty() {
                t("These blocks only use blocks that stay inside Blockwork, like waits and variables.")
            } else {
                t("These blocks can:")
            }));
            more = more.child(self.capabilities(&caps, false));
            if caps.iter().any(|c| c["guarded"] == true) {
                more = more.child(dim(t("Blocks use this macro's permissions.")));
            }
            column = column.child(
                div()
                    .id("review-details")
                    .h(px(260.0))
                    .list_scroll_y(window, cx)
                    .child(more),
            );
        }
        let _ = cx;
        column
    }

    fn share_body(
        &mut self,
        root: gpui::Div,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "BlockLibrary", s);
        let share = self.pages.library.share.clone();
        let defs = self.own_defs();
        let label = |text: String| {
            div()
                .text_size(px(12.0))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        let w = ui.width - 12.0;
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .pr(px(12.0))
            .child(label(t("Name")))
            .child(ui.control(
                "name",
                Control::Field(field(share.name.clone(), "")),
                (Some(w), None),
                window,
                cx,
            ))
            .child(label(t("What the blocks do")))
            .child(ui.control(
                "description",
                Control::Field(field(share.description.clone(), "")),
                (Some(w), None),
                window,
                cx,
            ));
        let version = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(label(t("Version")))
            .child(ui.control(
                "version",
                Control::Field(field(share.version.clone(), "")),
                (Some(110.0), None),
                window,
                cx,
            ));
        let mut row = div().flex().gap(px(8.0));
        if share.publishing {
            row = row.child(div().flex_1());
        } else {
            row = row.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(label(t("Author")))
                    .child(ui.control(
                        "author",
                        Control::Field(field(share.author.clone(), "")),
                        (Some(w - 118.0), None),
                        window,
                        cx,
                    )),
            );
        }
        column = column
            .child(row.child(version))
            .child(label(t("Blocks")).pt(px(4.0)));
        if defs.is_empty() {
            column = column.child(div().text_size(px(13.0)).text_color(kit.c("warning")).child(match &share.saved {
                Some(saved) => t("This macro has no blocks of its own. Open the macro you made %1's blocks in to publish an update.").replace("%1", s(&saved["info"], "name")),
                None => t("This macro has no blocks of its own yet. Make one with Make a Block in the Custom category first."),
            }));
        }
        for def in &defs {
            let id = s(def, "id").to_owned();
            let picked = share.picked.contains(&id);
            let check_box = ui.control(
                &format!("pick:{id}"),
                check("", picked),
                (None, None),
                window,
                cx,
            );
            let preview = self
                .block_preview(def, &defs)
                .unwrap_or_else(|| div().child(definition_label(def)).into_any_element());
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(check_box)
                    .child(div().py(px(4.0)).child(preview)),
            );
        }
        if !share.candidates.is_empty() {
            let mut b = button(
                t("Pack variables"),
                if share.show_variables {
                    "chevron-up"
                } else {
                    "chevron-down"
                },
            );
            b.flat = true;
            column = column.child(div().flex().child(ui.control(
                "variables",
                Control::Button(b),
                (None, None),
                window,
                cx,
            )));
        }
        if share.show_variables {
            column = column.child(label(t("Keep working variables internal. Outputs become reporter blocks; settings appear in the pack's settings. Use block inputs for per-call options.")));
            for name in &share.candidates {
                let role = share.roles.get(name).map_or("internal", String::as_str);
                let current = ["internal", "output", "setting"]
                    .iter()
                    .position(|r| *r == role)
                    .unwrap_or(0);
                column = column.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(px(12.0))
                                .child(name.clone()),
                        )
                        .child(ui.control(
                            &format!("role:{name}"),
                            combo(
                                vec![t("Internal"), t("Output"), t("Setting")],
                                current,
                                true,
                            ),
                            (Some(140.0), None),
                            window,
                            cx,
                        )),
                );
            }
        }
        root.child(
            div()
                .id("share-pack")
                .size_full()
                .list_scroll_y(window, cx)
                .child(column),
        )
    }
}

/// A value as plain text, as `String(value)` gives it.
fn literal_plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_links_match_comment_html() {
        let body = "See https://blockworked.com, or (http://a.b/c?d=1).\nhttps:// alone";
        let found: Vec<&str> = comment_links(body).into_iter().map(|r| &body[r]).collect();
        assert_eq!(found, ["https://blockworked.com", "http://a.b/c?d=1"]);
        assert!(comment_links("no links").is_empty());
    }

    fn pack(name: &str, extra: Value) -> Value {
        let mut p = json!({"id": name.to_lowercase(), "name": name, "description": "", "author": "Ann",
            "blocks": [], "capabilities": [], "installed": "", "official": false});
        if let (Some(p), Some(e)) = (p.as_object_mut(), extra.as_object()) {
            p.extend(e.clone());
        }
        p
    }

    #[test]
    fn filters_and_orders_follow_the_browser() {
        let packs = vec![
            pack(
                "Timing",
                json!({"blocks": ["wait (seconds) seconds"], "updated": 5, "comments": 1}),
            ),
            pack(
                "Mouse helpers",
                json!({"capabilities": [{"kind": "input", "risky": true}], "updated": 9, "installed": "1.0"}),
            ),
            pack(
                "Text helpers",
                json!({"description": "Wait for text", "official": true, "updated": 1}),
            ),
        ];
        let names = |v: Vec<Value>| {
            v.iter()
                .map(|p| s(p, "name").to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(shown(&packs, "", "name", "", false, false)),
            ["Mouse helpers", "Text helpers", "Timing"]
        );
        assert_eq!(
            names(shown(&packs, "", "updated", "", false, false)),
            ["Mouse helpers", "Timing", "Text helpers"]
        );
        // Names count most: "wait" is in Timing's blocks and Text helpers' description.
        assert_eq!(
            names(shown(&packs, "wait", "match", "", false, false)),
            ["Timing", "Text helpers"]
        );
        assert_eq!(
            names(shown(&packs, "", "name", "safe", false, false)),
            ["Text helpers", "Timing"]
        );
        assert_eq!(
            names(shown(&packs, "", "name", "input", false, false)),
            ["Mouse helpers"]
        );
        assert_eq!(
            names(shown(&packs, "", "name", "", true, true)),
            ["Text helpers"]
        );
        assert_eq!(fold("Café"), "cafe");
    }

    #[test]
    fn versions_and_dates() {
        assert_eq!(next_version("1.0.9"), "1.0.10");
        assert_eq!(next_version("v2-beta"), "v3-beta");
        assert_eq!(next_version(""), "1.0.0");
        assert_eq!(date(0), "");
        assert!(date(1_796_000_000_000).ends_with("2026"));
        assert_eq!(literal(&json!({"kind": "Text", "value": "hi"})), "\"hi\"");
        assert_eq!(literal(&json!({"kind": "Number", "value": 3.0})), "3");
    }
}
