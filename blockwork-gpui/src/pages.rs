//! The G7 library and tools pages: the block library, the Community page,
//! the window designer and the inspector. Each opens as an AppDialog over the
//! editor (the inspector as its own window); dialogs stack like Qt's popups.

use std::collections::HashMap;

use blockstitch_gpui::{
    controls::ControlEvent,
    popups::{DialogEvent, StitchDialog},
};
use blockstitch_view::{controls::Control, popups::Dialog};
use blockwork_client::{daemon::Reply, i18n::translate};
use gpui::{
    AnyElement, Context, Entity, Render, Subscription, WeakEntity, Window, div, prelude::*,
};
use serde_json::Value;

use crate::page_controls::Controls;
use crate::{Shell, block_library, community, inspector, window_designer};

/// What one stacked dialog shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    /// CommunityCatalogDialog.qml.
    Community,
    /// WindowDesigner.qml.
    Designer,
    /// BlockLibraryBrowser.qml: the list, a pack's page or the account's packs.
    Library,
    /// A pack's settings and private variables (`packDataDialog`).
    PackData {
        pack: String,
        inspect: bool,
    },
    RemovePack {
        pack: String,
        name: String,
        macro_id: String,
    },
    /// A pack waiting for review (`pack_review` in the state).
    PackReview {
        details: bool,
    },
    /// Sharing blocks as a pack file or to the community library.
    Share,
    PackSaved {
        message: String,
        path: String,
    },
    SignIn,
    /// "Something went wrong" with the daemon's message.
    Failed(String),
}

/// A daemon reply a page waits for.
pub enum Wait {
    Community(community::Wait),
    Inspector,
    /// The designer's Apply.
    Designer,
    Library(block_library::Wait),
}

pub struct Open {
    pub id: u64,
    pub page: Page,
    view: Entity<StitchDialog>,
    pub controls: Controls,
    _events: Subscription,
}

#[derive(Default)]
pub struct Pages {
    pub stack: Vec<Open>,
    next_id: u64,
    pub waits: HashMap<String, Wait>,
    pub community: community::Ui,
    pub inspector: Option<gpui::WindowHandle<inspector::Inspector>>,
    pub designer: Option<window_designer::Designer>,
    /// Design Window clicks, opened once the shell renders with a window.
    pub queued_designs: Vec<blockstitch_view::value_drag::InstructionAt>,
    pub library: block_library::Library,
    /// Dialogs to open once the shell renders with a window.
    pub queued_pages: Vec<Page>,
    /// The palette's Browse button was pressed.
    pub queued_browse: bool,
    palette_events: Option<Subscription>,
}

/// Draws one stacked dialog's content from the shell.
struct PageBody {
    shell: WeakEntity<Shell>,
    id: u64,
}

impl Render for PageBody {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = self.id;
        self.shell
            .update(cx, |shell, cx| shell.page_body(id, window, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

pub fn tr(locale: &str, context: &str, source: &str) -> String {
    translate(locale, context, source).to_owned()
}

/// StitchDialog's width in a window `ww` wide, as `Math.min(w, parent.width - 32)`.
pub fn width(preferred: f64, ww: f64) -> f64 {
    preferred.min((ww - 32.0).max(0.0))
}

/// Content height for a footerless dialog `total` tall.
pub fn content_height(title: &str, total: f64) -> f64 {
    let header = if title.is_empty() { 0.0 } else { 58.0 };
    (total - header - 4.0 - 22.0).max(0.0)
}

impl Shell {
    /// Sends `command` and keeps `wait` for its reply.
    pub(crate) fn page_call(
        &mut self,
        command: &str,
        args: Value,
        wait: Wait,
        cx: &mut Context<Self>,
    ) -> String {
        let key = self.send(command, args, None, cx);
        self.pages.waits.insert(key.clone(), wait);
        key
    }

    /// Takes a reply one of the pages waits for; false when it isn't one.
    pub(crate) fn page_reply(&mut self, reply: &Reply, cx: &mut Context<Self>) -> bool {
        let Some(wait) = self.pages.waits.remove(&reply.key) else {
            return false;
        };
        let (data, error) = (reply.data.clone(), reply.error.clone());
        match wait {
            Wait::Community(w) => self.community_reply(w, data, error, cx),
            Wait::Designer => self.designer_reply(error, cx),
            Wait::Library(w) => self.library_reply(w, data, error, cx),
            Wait::Inspector => {
                if let Some(handle) = self.pages.inspector {
                    let _ = handle.update(cx, |i, _, cx| i.reading(data, error, cx));
                }
            }
        }
        cx.notify();
        true
    }

    /// Opens what `BLOCKWORK_GPUI_OPEN` names among the pages; false otherwise.
    pub(crate) fn page_startup(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match action {
            "community" => self.open_community(window, cx),
            "inspector" => self.open_inspector(cx),
            "block_library" => self.browse_blocks(window, cx),
            "window_designer" => {
                if let Some(at) = window_designer::first_window_block(&self.record) {
                    self.open_designer(at, window, cx);
                }
            }
            _ => {
                let Some(key) = action.strip_prefix("block_library:") else {
                    return false;
                };
                self.browse_blocks(window, cx);
                self.show_pack(key.to_owned(), "overview", cx);
            }
        }
        true
    }

    /// Listens to the palette's Browse button.
    pub(crate) fn watch_palette(
        &mut self,
        palette: &Entity<blockstitch_gpui::palette::StitchPalette>,
        cx: &mut Context<Self>,
    ) {
        self.pages.palette_events = Some(cx.subscribe(palette, |shell, _, event, cx| {
            if let blockstitch_gpui::palette::PaletteEvent::Action(action) = event
                && action == "browseBlocks"
            {
                shell.pages.queued_browse = true;
                cx.notify();
            }
        }));
    }

    /// The frame a page's dialog has in a window `ww` by `wh`.
    fn page_spec(&self, page: &Page, (ww, wh): (f64, f64)) -> Dialog {
        let (title, preferred, height, buttons) = match page {
            Page::Community => (
                self.community_title(),
                680.0,
                self.community_height(wh),
                vec![],
            ),
            Page::Designer => {
                let title = tr(self.locale(), "WindowDesigner", "Design Window");
                let h = 720f64.min(wh - 32.0);
                (title.clone(), 1080.0, content_height(&title, h), vec![])
            }
            Page::Library => {
                let title = self.library_title();
                let h = 780f64.min(wh - 32.0);
                (title.clone(), 1000.0, content_height(&title, h), vec![])
            }
            _ => self.library_dialog_spec(page, wh),
        };
        Dialog {
            title,
            show_close: !self.page_busy(page),
            width: width(preferred, ww),
            content_height: height,
            buttons,
        }
    }

    /// A page that is downloading or saving keeps its close button hidden.
    fn page_busy(&self, page: &Page) -> bool {
        match page {
            Page::Community => self.pages.community.downloading,
            Page::Designer => self.pages.designer.as_ref().is_some_and(|d| d.saving),
            _ => false,
        }
    }

    pub(crate) fn push_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        let size = (f64::from(viewport.width), f64::from(viewport.height));
        let spec = self.page_spec(&page, size);
        self.pages.next_id += 1;
        let id = self.pages.next_id;
        let shell = cx.entity().downgrade();
        let body = cx.new(|_| PageBody { shell, id });
        let kit = self.kit.clone();
        let view = cx.new(|cx| StitchDialog::new(kit, spec, body.into(), window, cx));
        let events = cx.subscribe_in(
            &view,
            window,
            move |shell, _, event: &DialogEvent, window, cx| {
                shell.page_dialog_event(id, event, window, cx)
            },
        );
        self.pages.stack.push(Open {
            id,
            page,
            view,
            controls: Controls::new(self.kit.clone()),
            _events: events,
        });
        cx.notify();
    }

    /// Closes the topmost dialog showing `page`.
    pub(crate) fn close_page(&mut self, page: &Page, cx: &mut Context<Self>) {
        if let Some(i) = self.pages.stack.iter().rposition(|o| o.page == *page) {
            self.pages.stack.remove(i);
        }
        cx.notify();
    }

    pub(crate) fn page_is_open(&self, page: &Page) -> bool {
        self.pages.stack.iter().any(|o| o.page == *page)
    }

    fn page_dialog_event(
        &mut self,
        id: u64,
        event: &DialogEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self
            .pages
            .stack
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.page.clone())
        else {
            return;
        };
        if matches!(event, DialogEvent::Rejected) && self.page_busy(&page) {
            return;
        }
        match &page {
            Page::Community => self.community_closed(),
            Page::Designer => self.pages.designer = None,
            Page::Library => self.library_closed(),
            _ => {
                let button = match event {
                    DialogEvent::Button(i) => Some(*i),
                    DialogEvent::Rejected => None,
                };
                if self.library_dialog_button(&page, button, window, cx) {
                    return;
                }
            }
        }
        self.pages.stack.retain(|o| o.id != id);
        cx.notify();
    }

    /// The stacked dialogs, bottom first.
    pub(crate) fn page_views(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        for at in std::mem::take(&mut self.pages.queued_designs) {
            self.open_designer(at, window, cx);
        }
        if std::mem::take(&mut self.pages.queued_browse) {
            self.browse_blocks(window, cx);
        }
        self.sync_library(window, cx);
        for page in std::mem::take(&mut self.pages.queued_pages) {
            if page == Page::Library {
                if !self.page_is_open(&page) {
                    self.push_page(page, window, cx);
                }
            } else {
                self.push_page(page, window, cx);
            }
        }
        let viewport = window.viewport_size();
        let size = (f64::from(viewport.width), f64::from(viewport.height));
        let specs: Vec<Dialog> = self
            .pages
            .stack
            .iter()
            .map(|o| self.page_spec(&o.page, size))
            .collect();
        // AppDialog keeps its dim inside the frame, clear of the shadow.
        let framed = f32::from(crate::frame::corner(window)) > 0.0;
        let (margin, radius) = if framed {
            (f64::from(crate::frame::SHADOW), 10.0)
        } else {
            (0.0, 0.0)
        };
        for (open, spec) in self.pages.stack.iter().zip(specs) {
            open.view.update(cx, |dialog, cx| {
                dialog.dim_margin = margin;
                dialog.dim_radius = radius;
                if dialog.spec.show_close != spec.show_close {
                    dialog.set_show_close(spec.show_close, window, cx);
                }
                if dialog.spec.title != spec.title
                    || dialog.spec.width != spec.width
                    || dialog.spec.content_height != spec.content_height
                {
                    dialog.spec.title = spec.title;
                    dialog.spec.width = spec.width;
                    dialog.spec.content_height = spec.content_height;
                    cx.notify();
                }
            });
        }
        self.pages
            .stack
            .iter()
            .map(|o| o.view.clone().into_any_element())
            .collect()
    }

    /// One dialog's content, with its own keyed controls.
    fn page_body(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(index) = self.pages.stack.iter().position(|o| o.id == id) else {
            return div().into_any_element();
        };
        let page = self.pages.stack[index].page.clone();
        let spec = self.pages.stack[index].view.read(cx).spec.clone();
        let mut controls = std::mem::replace(
            &mut self.pages.stack[index].controls,
            Controls::new(self.kit.clone()),
        );
        controls.begin();
        let mut ui = Ui {
            controls: &mut controls,
            id,
            width: spec.width - 44.0,
            height: spec.content_height,
        };
        let body = match &page {
            Page::Community => self.community_body(&mut ui, window, cx),
            Page::Designer => self.designer_body(&mut ui, window, cx),
            _ => self.library_body(&page, &mut ui, window, cx),
        };
        controls.end();
        if let Some(open) = self.pages.stack.iter_mut().find(|o| o.id == id) {
            open.controls = controls;
        }
        body
    }

    /// Controls in a page: `key` is `<dialog id>:<local key>`.
    fn page_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((id, key)) = key
            .split_once(':')
            .and_then(|(id, key)| Some((id.parse::<u64>().ok()?, key)))
        else {
            return;
        };
        let Some(page) = self
            .pages
            .stack
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.page.clone())
        else {
            return;
        };
        match page {
            Page::Community => self.community_control(id, key, event, window, cx),
            Page::Designer => self.designer_control(id, key, event, window, cx),
            _ => self.library_control(id, &page, key, event, window, cx),
        }
        cx.notify();
    }

    /// Canvas requests the pages answer: the Design Window button.
    pub(crate) fn canvas_page_event(
        &mut self,
        event: &blockstitch_gpui::canvas::CanvasEvent,
        cx: &mut Context<Self>,
    ) {
        if let blockstitch_gpui::canvas::CanvasEvent::PieceActionRequested { action, at } = event
            && action == "designWindow"
            && !crate::header::recording_busy(&self.state_json)
        {
            self.pages.queued_designs.push(at.clone());
            cx.notify();
        }
    }

    /// The text typed in dialog `id`'s field `key`.
    pub(crate) fn page_text(&self, id: u64, key: &str, cx: &gpui::App) -> String {
        self.pages
            .stack
            .iter()
            .find(|o| o.id == id)
            .and_then(|o| o.controls.text(&format!("{id}:{key}"), cx))
            .unwrap_or_default()
    }
}

/// What a page body draws its controls with.
pub struct Ui<'a> {
    pub controls: &'a mut Controls,
    pub id: u64,
    /// The content box StitchDialog gives the body.
    pub width: f64,
    pub height: f64,
}

impl Ui<'_> {
    /// The hover tooltip of control `key`, once it has been asked for.
    pub fn tip(&self, key: &str, text: String, cx: &mut gpui::App) {
        self.controls
            .tip(&format!("{}:{key}", self.id), Some(text), cx);
    }

    /// A keyed control, sized `size` (implicit when `None`).
    pub fn control(
        &mut self,
        key: &str,
        spec: Control,
        size: (Option<f64>, Option<f64>),
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> AnyElement {
        let key = format!("{}:{key}", self.id);
        self.controls
            .get(&key, spec, size, Shell::page_control, window, cx)
    }
}

/// Qt's `%n` plural for English and languages with one form.
pub fn count_text(text: String, n: u64) -> String {
    let text = text.replace("%n", &n.to_string());
    if n == 1 {
        text.replace("(s)", "")
    } else {
        text.replace("(s)", "s")
    }
}
