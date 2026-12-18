//! ScreenPicker.qml: hides the editor and lets the user pick from the live
//! screen (an image for an image block, a region for a find block, a point or
//! region for a screen reporter, a window or a native element), then writes
//! the result into the block with the same commands as Qt.

use std::{collections::HashMap, rc::Rc, time::Duration};

use blockstitch_gpui::canvas::CanvasEvent;
use blockwork_client::daemon::Reply;
use gpui::{AnyWindowHandle, Context, Entity, Subscription, Window, WindowHandle, prelude::*};
use serde_json::{Value, json};

use crate::Shell;
use crate::device_pickers::Hint;
use crate::element_picker::{self, ElementEvent, ElementPick, ElementView, Mode};
use crate::overlay_window::{self, Rect};
use crate::pages::tr;
use crate::screen_overlay::{PickEvent, ScreenPick, ScreenView};

/// Blocks whose region is in screen coordinates rather than a window's.
pub const SCREEN_REGION_TYPES: [&str; 3] = ["FindImage", "ClickImage", "WaitForImage"];

/// What a pick is for: `pickRequest` in ScreenPicker.qml.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Pin a reading in the inspector without touching a macro.
    Inspect,
    /// captureImage: grab the dragged region into the block's image.
    Image {
        strand: String,
        path: Value,
        instruction: Value,
    },
    /// pickRegion: a find or detect block's search region.
    Region {
        strand: String,
        path: Value,
        instruction: Value,
    },
    /// pickScreenPoint and pickScreenRegion: a screen reporter's arguments.
    Value {
        location: Value,
        value: Value,
        point: bool,
    },
    /// pickNativeUi: a native element's selector into a slot.
    Element { location: Value },
    /// pickWindow: a window's title into the block's pattern (or a slot).
    Window {
        strand: String,
        path: Value,
        instruction: Value,
        location: Option<Value>,
    },
}

impl Request {
    /// A canvas button's request, for the block as it is now.
    pub fn for_action(action: &str, strand: &str, path: Value, instruction: Value) -> Option<Self> {
        let strand = strand.to_owned();
        Some(match action {
            "captureImage" => Request::Image {
                strand,
                path,
                instruction,
            },
            "pickRegion" => Request::Region {
                strand,
                path,
                instruction,
            },
            "pickWindow" => Request::Window {
                strand,
                path,
                instruction,
                location: None,
            },
            _ => return None,
        })
    }

    fn element_mode(&self) -> Option<Mode> {
        match self {
            Request::Element { .. } => Some(Mode::Element),
            Request::Inspect => Some(Mode::Inspect),
            Request::Window { .. } => Some(Mode::Window),
            _ => None,
        }
    }

    /// The overlay's instruction text and whether only a dragged region counts.
    pub fn hint(&self, locale: &str) -> (String, bool) {
        let t = |s| tr(locale, "ScreenPicker", s);
        match self {
            Request::Region { instruction, .. }
                if SCREEN_REGION_TYPES.contains(&instruction["type"].as_str().unwrap_or("")) =>
            {
                (t("Drag out the part of the screen to search"), true)
            }
            Request::Region { .. } => (t("Drag out the part of the window to search"), true),
            Request::Image { .. } => (t("Drag around the image to look for"), true),
            Request::Value { point: true, .. } => (t("Click the point to read"), false),
            Request::Value { .. } => (t("Drag out the part of the screen to read"), true),
            Request::Inspect | Request::Element { .. } | Request::Window { .. } => {
                (String::new(), false)
            }
        }
    }
}

fn number(n: f64) -> Value {
    json!({"kind": "Number", "value": n.round()})
}

fn text_value(text: &str) -> Value {
    json!({"kind": "Text", "value": text})
}

/// setValueRegion: the reporter with its x, y (and width, height) filled in.
pub fn value_region(value: &Value, point: bool, (x, y, w, h): Rect) -> Value {
    let mut updated = value.clone();
    updated["args"] = if point {
        json!([number(x), number(y)])
    } else {
        json!([number(x), number(y), number(w), number(h)])
    };
    updated
}

/// "x,y,w,h", rounded, as a block's region stores it.
pub fn region_text((x, y, w, h): Rect) -> String {
    [x, y, w, h]
        .iter()
        .map(|v| v.round().to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// A title as a regex matching exactly it.
pub fn exact_regex(title: &str) -> String {
    let mut out = String::from("^");
    for c in title.chars() {
        if ".*+?^${}()|[]\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('$');
    out
}

/// What waits on a daemon reply.
enum Wait {
    Grab,
    Bounds(Rect),
    Element { ticket: u64, pick: bool },
}

struct Pick {
    request: Request,
    macro_id: String,
    main: AnyWindowHandle,
    screen: Option<Entity<ScreenPick>>,
    screen_windows: Vec<WindowHandle<ScreenView>>,
    element: Option<Entity<ElementPick>>,
    element_windows: Vec<WindowHandle<ElementView>>,
    _events: Option<Subscription>,
}

#[derive(Default)]
pub struct Picker {
    pick: Option<Pick>,
    queued: Option<Request>,
    /// A message for the "Couldn't read the screen" dialog.
    failure: Option<(String, String)>,
    waits: HashMap<String, Wait>,
    /// The detect block a window lookup is for.
    bounds_for: Option<(String, Value, Value)>,
    /// A slot and hint for the native element list, once a window is at hand.
    list: Option<(Value, Option<Hint>)>,
}

impl Shell {
    fn picker(&mut self) -> &mut Picker {
        &mut self.overlays.picker
    }

    /// The canvas buttons the pickers answer, and clearRegion.
    pub(crate) fn canvas_overlay_event(&mut self, event: &CanvasEvent, cx: &mut Context<Self>) {
        let CanvasEvent::PieceActionRequested { action, at } = event else {
            return;
        };
        let path = serde_json::to_value(&at.path).unwrap_or_default();
        let id = at.instruction["id"].as_str().unwrap_or_default();
        let current = crate::editor::find_instruction(&self.record["strands"], id)
            .cloned()
            .unwrap_or_else(|| at.instruction.clone());
        if action == "clearRegion" {
            let mut updated = current;
            updated["region"] = "".into();
            self.request(
                "edit_instruction",
                json!({"strandId": at.strand, "path": path, "instruction": updated}),
                cx,
            );
        } else if let Some(request) = Request::for_action(action, &at.strand, path, current) {
            self.queue_pick(request, cx);
        }
    }

    pub(crate) fn queue_pick(&mut self, request: Request, cx: &mut Context<Self>) {
        self.picker().queued = Some(request);
        cx.notify();
    }

    /// Starts a queued pick and shows a failed one's message, once a window is at hand.
    pub(crate) fn sync_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(request) = self.picker().queued.take() {
            self.start_pick(request, window, cx);
        }
        if let Some((location, hint)) = self.picker().list.take() {
            self.open_native_ui(location, hint, window, cx);
        }
        if let Some((title, text)) = self.picker().failure.take() {
            self.open_dialog(crate::dialogs::Kind::Message { title, text }, window, cx);
        }
    }

    fn fail(&mut self, message: Option<String>, cx: &mut Context<Self>) {
        let title = self.tr("EditorPage", "Couldn't read the screen");
        let text = message
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| self.tr("EditorPage", "Unknown error"));
        self.picker().failure = Some((title, text));
        cx.notify();
    }

    pub(crate) fn start_pick(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picker().pick.is_some() {
            return;
        }
        let macro_id = self.record["id"].as_str().unwrap_or_default().to_owned();
        self.picker().pick = Some(Pick {
            request: request.clone(),
            macro_id,
            main: window.window_handle(),
            screen: None,
            screen_windows: vec![],
            element: None,
            element_windows: vec![],
            _events: None,
        });
        // Out of the way, so whatever is behind the editor can be picked.
        window.minimize_window();
        let locale = self.locale().to_owned();
        let kit = self.kit.clone();
        let scale = self.state_json["animation_speed"].as_f64().unwrap_or(1.0);
        let automation = self.state_json["ui_automation_enabled"] == true;
        self.after_unmap(cx, move |shell, cx| {
            if let Some(mode) = request.element_mode() {
                let off = mode == Mode::Element && !automation;
                let model = cx.new(|_| ElementPick::new(mode, off, locale, kit, scale));
                shell.open_element(model, cx);
            } else {
                let (hint, region_only) = request.hint(&locale);
                let model = cx.new(|_| ScreenPick::new(region_only, hint, locale, kit));
                shell.open_screen(model, cx);
            }
        });
    }

    /// Gives the compositor a moment to take a window off screen.
    fn after_unmap(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |shell, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = shell.update(cx, then);
        })
        .detach();
    }

    fn open_screen(&mut self, model: Entity<ScreenPick>, cx: &mut Context<Self>) {
        let events = cx.subscribe(&model, |shell, _, event: &PickEvent, cx| {
            shell.screen_event(event.clone(), cx)
        });
        let Some(pick) = self.picker().pick.as_mut() else {
            return;
        };
        pick.screen = Some(model.clone());
        pick._events = Some(events);
        let title = tr(self.locale(), "ScreenOverlay", "Pick from the screen");
        let shell = cx.entity().downgrade();
        let shown = model.clone();
        overlay_window::open(
            cx,
            &title,
            false,
            Rc::new(move |target, _, cx| ScreenView::new(shown.clone(), target, cx)),
            move |mut handles, cx| {
                let kept = shell.update(cx, |shell, _| match shell.picker().pick.as_mut() {
                    Some(pick) if pick.screen.as_ref() == Some(&model) => {
                        pick.screen_windows = std::mem::take(&mut handles);
                        true
                    }
                    _ => false,
                });
                if !kept.unwrap_or(false) {
                    overlay_window::close(&mut handles, cx);
                }
            },
        );
    }

    fn open_element(&mut self, model: Entity<ElementPick>, cx: &mut Context<Self>) {
        let events = cx.subscribe(&model, |shell, model, event: &ElementEvent, cx| {
            shell.element_event(model, event.clone(), cx)
        });
        let Some(pick) = self.picker().pick.as_mut() else {
            return;
        };
        pick.element = Some(model.clone());
        pick._events = Some(events);
        let shell = cx.entity().downgrade();
        let shown = model.clone();
        overlay_window::open(
            cx,
            element_picker::TITLE,
            true,
            Rc::new(move |target, _, cx| ElementView::new(shown.clone(), target, cx)),
            move |mut handles, cx| {
                let kept = shell.update(cx, |shell, _| match shell.picker().pick.as_mut() {
                    Some(pick) if pick.element.as_ref() == Some(&model) => {
                        pick.element_windows = std::mem::take(&mut handles);
                        true
                    }
                    _ => false,
                });
                if !kept.unwrap_or(false) {
                    overlay_window::close(&mut handles, cx);
                }
            },
        );
    }

    /// Ends the pick: brings the editor back, then closes the overlays. On
    /// Wayland the editor's activation needs the overlay that took the last
    /// press, so it goes first.
    fn end_pick(&mut self, cx: &mut Context<Self>) -> Option<(Request, String)> {
        let mut pick = self.picker().pick.take()?;
        // Deferred: the editor's window may be the one updating now.
        let (main, mut screens, mut elements) = (
            pick.main,
            std::mem::take(&mut pick.screen_windows),
            std::mem::take(&mut pick.element_windows),
        );
        cx.defer(move |cx| {
            restore(main, cx);
            overlay_window::close(&mut screens, cx);
            overlay_window::close(&mut elements, cx);
        });
        self.picker()
            .waits
            .retain(|_, w| !matches!(w, Wait::Element { .. }));
        Some((pick.request, pick.macro_id))
    }

    fn screen_event(&mut self, event: PickEvent, cx: &mut Context<Self>) {
        match event {
            PickEvent::Canceled => {
                self.end_pick(cx);
            }
            // The overlays already draw nothing; they stay until the grab is
            // back, so the editor can be activated from them.
            PickEvent::Picked(rect)
                if matches!(
                    self.picker().pick.as_ref().map(|p| &p.request),
                    Some(Request::Image { .. })
                ) =>
            {
                self.after_unmap(cx, move |shell, cx| {
                    let (x, y, width, height) = rect;
                    let key = shell.send(
                        "screen_grab",
                        json!({"x": x, "y": y, "width": width, "height": height}),
                        None,
                        cx,
                    );
                    shell.picker().waits.insert(key, Wait::Grab);
                });
            }
            PickEvent::Picked(rect) => {
                let Some((request, _)) = self.end_pick(cx) else {
                    return;
                };
                match request {
                    Request::Region {
                        strand,
                        path,
                        instruction,
                    } => self.set_block_region(&strand, &path, &instruction, rect, cx),
                    Request::Value {
                        location,
                        value,
                        point,
                    } => self.request(
                        "put_value",
                        json!({"location": location, "value": value_region(&value, point, rect)}),
                        cx,
                    ),
                    _ => {}
                }
            }
        }
    }

    /// setBlockRegion: an image block's region is plain screen coordinates,
    /// a detect block's is relative to its window, so look the window up.
    fn set_block_region(
        &mut self,
        strand: &str,
        path: &Value,
        instruction: &Value,
        rect: Rect,
        cx: &mut Context<Self>,
    ) {
        let kind = instruction["type"].as_str().unwrap_or_default();
        if SCREEN_REGION_TYPES.contains(&kind) {
            let mut updated = instruction.clone();
            updated["region"] = region_text(rect).into();
            self.request(
                "edit_instruction",
                json!({"strandId": strand, "path": path, "instruction": updated}),
                cx,
            );
            return;
        }
        let pattern = &instruction["pattern"];
        if pattern["kind"] != "Text" {
            let message = self.tr(
                "ScreenPicker",
                "Type the window's name into the block to pick a region of it.",
            );
            return self.fail(Some(message), cx);
        }
        let by = instruction["by"].as_str().unwrap_or("Title");
        let key = self.send(
            "window_bounds",
            json!({"pattern": pattern["value"], "by": by}),
            None,
            cx,
        );
        self.picker().waits.insert(key, Wait::Bounds(rect));
        self.picker().bounds_for = Some((strand.to_owned(), path.clone(), instruction.clone()));
    }

    fn element_event(
        &mut self,
        model: Entity<ElementPick>,
        event: ElementEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            ElementEvent::Ask {
                command,
                args,
                ticket,
                pick,
            } => {
                let key = self.send(command, args, None, cx);
                self.picker()
                    .waits
                    .insert(key, Wait::Element { ticket, pick });
                let _ = model;
            }
            ElementEvent::TurnOnAutomation => {
                self.request("set_ui_automation_enabled", json!({"enabled": true}), cx)
            }
            ElementEvent::Canceled => {
                self.end_pick(cx);
            }
            ElementEvent::SearchInstead => {
                if let Some((request, _)) = self.end_pick(cx) {
                    self.element_list(&request, None, cx);
                }
            }
            ElementEvent::Inspected(result) => {
                if let Some((Request::Inspect, _)) = self.end_pick(cx)
                    && let Some(handle) = self.pages.inspector
                {
                    let _ = handle.update(cx, |inspector, _, cx| inspector.reading(result, cx));
                }
            }
            ElementEvent::Picked(picked) => {
                let window_mode = model.read(cx).mode == Mode::Window;
                let Some((request, macro_id)) = self.end_pick(cx) else {
                    return;
                };
                if window_mode {
                    let title = picked["title"].as_str().unwrap_or_default();
                    if let Err(error) = self.write_window(&request, title, &macro_id, cx) {
                        self.fail(Some(error), cx);
                    }
                    return;
                }
                let node = &picked["node"];
                if node.is_object() && node["matches"] == 1 {
                    let text = node["text"].as_str().unwrap_or_default();
                    if let Err(error) = self.write_native(&request, text, &macro_id, cx) {
                        self.fail(Some(error), cx);
                    }
                    return;
                }
                let hit = &picked["hit"];
                let (app, name) = if node.is_object() {
                    (node["app"].as_str(), node["name"].as_str())
                } else {
                    (None, None)
                };
                let notice = if node.is_object() {
                    self.tr("ScreenPicker", "%1 elements in %2 look the same as the one you clicked. Choose one that can be told apart, or give the element a name in its app.")
                        .replace("%1", &node["matches"].to_string())
                        .replace("%2", node["app"].as_str().unwrap_or_default())
                } else {
                    let app = hit["app"]
                        .as_str()
                        .filter(|a| !a.is_empty())
                        .or(hit["window"].as_str())
                        .unwrap_or_default();
                    self.tr("ScreenPicker", "%1 doesn't describe that part of its window to Blockwork. If the app is listed, its elements may still be found here.")
                        .replace("%1", app)
                };
                let hint = Hint {
                    app: app.unwrap_or_default().to_owned(),
                    name: name.unwrap_or_default().to_owned(),
                    notice,
                };
                self.element_list(&request, Some(hint), cx);
            }
        }
    }

    /// `elementList`: NativeUiPickerDialog for the slot, with what the pick found.
    fn element_list(&mut self, request: &Request, hint: Option<Hint>, cx: &mut Context<Self>) {
        if let Request::Element { location } = request {
            self.picker().list = Some((location.clone(), hint));
            cx.notify();
        }
    }

    /// ScreenPicker.writeWindow.
    fn write_window(
        &mut self,
        request: &Request,
        title: &str,
        macro_id: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Request::Window {
            strand,
            path,
            instruction,
            location,
        } = request
        else {
            return Ok(());
        };
        if self.record["id"] != macro_id {
            return Err(self.tr("ScreenPicker", "The macro changed. Pick the window again."));
        }
        if crate::header::recording_busy(&self.state_json) {
            return Err(self.tr("ScreenPicker", "Stop recording before changing this input."));
        }
        let mut pattern = title.to_owned();
        let location = match location {
            Some(location) => location.clone(),
            None => {
                let id = instruction["id"].as_str().unwrap_or_default();
                let current = crate::editor::find_instruction(&self.record["strands"], id);
                let Some(current) = current.filter(|c| {
                    c["by"] == instruction["by"] && c["window"] == instruction["window"]
                }) else {
                    return Err(
                        self.tr("ScreenPicker", "The block changed. Pick the window again.")
                    );
                };
                if current["by"] == "Regex" {
                    pattern = exact_regex(title);
                }
                json!({"kind": "Field", "strand_id": strand, "index": path, "field_id": "WindowPattern", "path": []})
            }
        };
        self.request(
            "put_value",
            json!({"location": location, "value": text_value(&pattern)}),
            cx,
        );
        Ok(())
    }

    /// NativeUiPickerDialog.write.
    fn write_native(
        &mut self,
        request: &Request,
        text: &str,
        macro_id: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Request::Element { location } = request else {
            return Ok(());
        };
        if self.record["id"] != macro_id {
            return Err(self.tr(
                "NativeUiPickerDialog",
                "The macro changed. Pick the element again.",
            ));
        }
        if crate::header::recording_busy(&self.state_json) {
            return Err(self.tr(
                "NativeUiPickerDialog",
                "Stop recording before changing this input.",
            ));
        }
        self.request(
            "put_value",
            json!({"location": location, "value": text_value(text)}),
            cx,
        );
        Ok(())
    }

    /// Replies the pickers wait for; false when `reply` isn't one.
    pub(crate) fn overlay_reply(&mut self, reply: &Reply, cx: &mut Context<Self>) -> bool {
        let Some(wait) = self.picker().waits.remove(&reply.key) else {
            return false;
        };
        let (data, error) = (reply.data.clone(), reply.error.clone());
        match wait {
            Wait::Element { ticket, pick } => {
                let model = self.picker().pick.as_ref().and_then(|p| p.element.clone());
                if let Some(model) = model {
                    model.update(cx, |m, cx| m.answer(ticket, pick, data, error, cx));
                }
            }
            Wait::Grab => {
                let Some((
                    Request::Image {
                        strand,
                        path,
                        instruction,
                    },
                    _,
                )) = self.end_pick(cx)
                else {
                    return true;
                };
                match data.filter(|d| d["image"].is_string()) {
                    Some(result) if error.is_none() => {
                        let mut updated = instruction;
                        updated["image"] = result["image"].clone();
                        self.request(
                            "edit_instruction",
                            json!({"strandId": strand, "path": path, "instruction": updated}),
                            cx,
                        );
                    }
                    _ => self.fail(error, cx),
                }
            }
            Wait::Bounds((x, y, w, h)) => {
                let Some((strand, path, instruction)) = self.picker().bounds_for.take() else {
                    return true;
                };
                match data.filter(|d| d.is_object()) {
                    Some(b) if error.is_none() => {
                        let n = |k: &str| b[k].as_f64().unwrap_or(0.0);
                        let mut updated = instruction;
                        updated["region"] = region_text((x - n("x"), y - n("y"), w, h)).into();
                        self.request(
                            "edit_instruction",
                            json!({"strandId": strand, "path": path, "instruction": updated}),
                            cx,
                        );
                    }
                    _ => self.fail(error, cx),
                }
            }
        }
        cx.notify();
        true
    }
}

/// Brings the editor back, as restoreWindow does.
fn restore(main: AnyWindowHandle, cx: &mut gpui::App) {
    let _ = main.update(cx, |_, window, _| overlay_window::activate(window));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_buttons_make_requests() {
        let ins = json!({"id": "f", "type": "FindImage", "image": ""});
        let path = json!([{"index": 1}]);
        let image = Request::for_action("captureImage", "main", path.clone(), ins.clone()).unwrap();
        assert_eq!(
            image.hint(""),
            ("Drag around the image to look for".into(), true)
        );
        let region = Request::for_action("pickRegion", "main", path.clone(), ins).unwrap();
        assert_eq!(
            region.hint(""),
            ("Drag out the part of the screen to search".into(), true)
        );
        let detect = json!({"id": "d", "type": "DetectObjects"});
        let region = Request::for_action("pickRegion", "main", path.clone(), detect).unwrap();
        assert_eq!(
            region.hint("").0,
            "Drag out the part of the window to search"
        );
        let window = Request::for_action("pickWindow", "main", path, json!({})).unwrap();
        assert_eq!(window.element_mode(), Some(Mode::Window));
        assert_eq!(Request::Inspect.element_mode(), Some(Mode::Inspect));
        assert_eq!(
            Request::for_action("loadImage", "main", json!([]), json!({})),
            None
        );
        let point = Request::Value {
            location: json!({}),
            value: json!({}),
            point: true,
        };
        assert_eq!(point.hint(""), ("Click the point to read".into(), false));
    }

    #[test]
    fn picks_become_block_values() {
        assert_eq!(region_text((10.4, 20.6, 300.0, 40.5)), "10,21,300,41");
        let op = json!({"kind": "Op", "op": "PixelColor", "args": [], "saved": {"kind": "Number", "value": 0}});
        let point = value_region(&op, true, (1930.2, 20.7, 0.0, 0.0));
        assert_eq!(
            point["args"],
            json!([{"kind": "Number", "value": 1930.0}, {"kind": "Number", "value": 21.0}])
        );
        assert_eq!(point["op"], "PixelColor");
        let region = value_region(&op, false, (1.0, 2.0, 3.0, 4.0));
        assert_eq!(region["args"].as_array().unwrap().len(), 4);
        assert_eq!(exact_regex("a.b (1) [x]"), "^a\\.b \\(1\\) \\[x\\]$");
    }
}
