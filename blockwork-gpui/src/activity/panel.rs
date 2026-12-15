//! The activity list follows the tail until the user scrolls up or clicks a marker.
use super::{PANEL, STRIP, Ui};
use crate::{Shell, frame};
use blockwork_client::run_log::{Entry, Level};
use gpui::{
    AnyElement, Context, CursorStyle, DispatchPhase, Div, FollowMode, FontWeight, ListAlignment,
    ListOffset, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Task, Window,
    canvas, div, list, prelude::*, px,
};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Panel {
    preferred: Option<f32>,
    drag: Option<(f32, f32)>,
    log: Log,
    highlight: Option<u64>,
    pending: bool,
    timer: Option<Task<()>>,
}

impl Panel {
    pub(crate) fn height(&self, expanded: bool, available: f32) -> f32 {
        if expanded {
            self.preferred
                .unwrap_or(PANEL)
                .clamp(120., (available * 0.7).max(120.))
        } else {
            STRIP
        }
    }

    fn resize(&mut self, y: f32, available: f32) -> bool {
        let Some((start, height)) = self.drag else {
            return false;
        };
        let next = (height + start - y)
            .round()
            .clamp(120., (available * 0.7).max(120.));
        if self.preferred == Some(next) {
            return false;
        }
        self.preferred = Some(next);
        true
    }

    pub(crate) fn reset_focus(&mut self) {
        self.highlight = None;
        self.pending = false;
        self.timer = None;
    }

    pub(crate) fn stop_resize(&mut self) {
        self.drag = None;
    }
}

// Positions in the daemon's bounded log. Sequence numbers survive evictions.
struct Log {
    scroll: ListState,
    rows: Vec<(usize, u64)>,
    scope: Option<(String, bool)>,
    last: Option<u64>,
}

impl Default for Log {
    fn default() -> Self {
        Self {
            scroll: ListState::new(0, ListAlignment::Top, px(120.)),
            rows: Vec::new(),
            scope: None,
            last: None,
        }
    }
}

impl Log {
    fn update(&mut self, entries: &[Entry], macro_id: &str, ui: Ui) {
        let last = entries.last().map(|e| e.seq);
        let changed_scope = self
            .scope
            .as_ref()
            .is_none_or(|(id, all)| *all != ui.all_macros || id != macro_id);
        if !changed_scope && self.last == last {
            return;
        }
        let rows = ui
            .log_rows(entries, macro_id)
            .map(|(i, e)| (i, e.seq))
            .collect::<Vec<_>>();
        if changed_scope {
            self.scope = Some((macro_id.to_owned(), ui.all_macros));
        }
        self.last = last;
        // Preserve measurements and the logical top row when the 300-entry buffer rolls.
        let removed = rows
            .first()
            .and_then(|(_, first)| self.rows.iter().position(|(_, seq)| seq == first))
            .unwrap_or(self.rows.len());
        let retained = &self.rows[removed..];
        if changed_scope
            || retained.is_empty()
            || retained.len() > rows.len()
            || !retained.iter().zip(&rows).all(|(a, b)| a.1 == b.1)
        {
            self.scroll.reset(rows.len());
            self.scroll.set_follow_mode(FollowMode::Tail);
        } else {
            if removed != 0 {
                self.scroll.splice(0..removed, 0);
            }
            if rows.len() > retained.len() {
                self.scroll
                    .splice(retained.len()..retained.len(), rows.len() - retained.len());
            }
        }
        self.rows = rows;
    }

    fn position(&self, seq: u64) -> Option<usize> {
        self.rows.iter().position(|(_, n)| *n == seq)
    }
}

fn last_failure(entries: &[Entry], macro_id: &str, block_id: &str) -> Option<u64> {
    entries
        .iter()
        .rev()
        .find(|e| e.macro_id == macro_id && e.block_id == block_id && e.level == Level::Error)
        .map(|e| e.seq)
}

impl Shell {
    pub(crate) fn show_block_error(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(macro_id) = self.record["id"].as_str() else {
            return;
        };
        self.activity = Ui {
            expanded: true,
            ..Default::default()
        };
        self.panel.reset_focus();
        if let Some(seq) = self
            .state
            .as_ref()
            .and_then(|s| last_failure(&s.run_log, macro_id, id))
        {
            self.panel.highlight = Some(seq);
            self.panel.pending = true;
            self.panel.timer = Some(cx.spawn(async move |shell, cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let _ = shell.update(cx, |shell, cx| {
                    shell.panel.highlight = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    pub(crate) fn activity_height(&self, window: &Window) -> f32 {
        self.panel
            .height(self.activity.expanded, self.content_size(window).1 as f32)
    }

    pub(crate) fn activity_handle(&self, window: &Window, cx: &Context<Self>) -> Div {
        let height = self.activity_height(window);
        let active = self.panel.drag.is_some();
        let owner = cx.entity();
        let accent = self.kit.c("accent");
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(5.))
            .occlude()
            .cursor(CursorStyle::ResizeUpDown)
            .hover(|s| s.bg(accent.opacity(0.45)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        shell.panel.preferred = None;
                        shell.panel.drag = None;
                    } else {
                        shell.panel.drag = Some((event.position.y.into(), height));
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .when(active, |d| {
                d.bg(accent.opacity(0.5)).child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, window: &mut Window, _| {
                            let moving = owner.clone();
                            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                                if phase != DispatchPhase::Capture {
                                    return;
                                }
                                moving.update(cx, |shell, cx| {
                                    if !window.is_window_active()
                                        || e.pressed_button != Some(MouseButton::Left)
                                    {
                                        shell.panel.stop_resize();
                                    } else {
                                        cx.stop_propagation();
                                        let available = shell.content_size(window).1 as f32;
                                        if !shell.panel.resize(e.position.y.into(), available) {
                                            return;
                                        }
                                    }
                                    cx.notify();
                                })
                            });
                            window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                                if phase == DispatchPhase::Capture && e.button == MouseButton::Left
                                {
                                    owner.update(cx, |shell, cx| {
                                        let available = shell.content_size(window).1 as f32;
                                        shell.panel.resize(e.position.y.into(), available);
                                        shell.panel.stop_resize();
                                        cx.notify();
                                    })
                                }
                            });
                        },
                    )
                    .size_full(),
                )
            })
    }

    pub(crate) fn activity_log(
        &mut self,
        macro_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let entries = self
            .state
            .as_ref()
            .map_or(&[][..], |s| s.run_log.as_slice());
        self.panel.log.update(entries, macro_id, self.activity);
        let log = &self.panel.log;
        let container = div()
            .id("activity-list")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .p(px(4.));
        if log.rows.is_empty() {
            return container
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .text_color(self.kit.c("textDim"))
                .child(self.tr(
                    "ActivityPanel",
                    if self.activity.all_macros {
                        "Nothing yet. Runs, triggers, log blocks and errors show up here."
                    } else {
                        "Nothing yet for this macro."
                    },
                ));
        }
        if std::mem::take(&mut self.panel.pending)
            && let Some(seq) = self.panel.highlight
            && let Some(index) = log.position(seq)
        {
            log.scroll.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
            let owner = cx.weak_entity();
            window.on_next_frame(move |_, cx| {
                let _ = owner.update(cx, |shell, cx| {
                    if shell.panel.highlight != Some(seq) {
                        return;
                    }
                    let log = &shell.panel.log;
                    if let Some(index) = log.position(seq)
                        && let Some(bounds) = log.scroll.bounds_for_item(index)
                    {
                        let view = log.scroll.viewport_bounds();
                        let center = (view.size.height - bounds.size.height).max(px(0.)) / 2.;
                        log.scroll.scroll_by(bounds.top() - view.top() - center);
                        cx.notify();
                    }
                });
            });
        }
        let offset = chrono::Local::now().offset().local_minus_utc() as i64;
        container.child(
            list(
                log.scroll.clone(),
                cx.processor(move |shell, i: usize, _, cx| {
                    let (index, _) = shell.panel.log.rows[i];
                    let entry = &shell.state.as_ref().expect("visible log").run_log[index];
                    shell.activity_row(entry, offset, cx)
                }),
            )
            .size_full(),
        )
    }

    fn activity_row(&self, entry: &Entry, offset: i64, cx: &mut Context<Self>) -> AnyElement {
        let kit = &self.kit;
        let ui = self.activity;
        let macro_id = self.record["id"].as_str().unwrap_or_default();
        let error = entry.level == Level::Error;
        // ActivityPanel's `linked`: an error on a block of this macro.
        let linked = (error && !entry.block_id.is_empty() && entry.macro_id == macro_id)
            .then(|| entry.block_id.clone());
        div()
            .id(("activity-row", entry.seq as usize))
            .w_full()
            .px(px(8.0))
            .py(px(3.0))
            .flex()
            .items_start()
            .gap(px(10.0))
            .rounded(px(4.0))
            .when(error, |d| d.bg(gpui::rgba(0xff484826)))
            .when(self.panel.highlight == Some(entry.seq), |d| {
                d.bg(gpui::rgba(0xff48484d))
            })
            .child(
                div()
                    .font_family(blockstitch_gpui::label::mono_family())
                    .text_size(px(11.0))
                    .text_color(kit.c("textDim"))
                    .child(super::clock(entry.time_ms, offset)),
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
                    .child(frame::icon(kit, "crosshair", 14.0, "danger"))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.reveal(&id, cx)))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(seq: u64) -> Entry {
        Entry {
            seq,
            time_ms: 0,
            source: "Farm".into(),
            macro_id: "m".into(),
            block_id: "b".into(),
            level: Level::Error,
            event: None,
            message: "Failed".into(),
        }
    }

    #[test]
    fn marker_selects_latest_error_from_the_same_block_and_macro() {
        let mut entries: Vec<_> = (1..=5).map(error).collect();
        entries[2].level = Level::Info;
        entries[3].macro_id = "other".into();
        entries[4].block_id = "other".into();
        assert_eq!(last_failure(&entries, "m", "b"), Some(2));
        assert_eq!(last_failure(&entries, "m", "missing"), None);
    }

    #[test]
    fn resizing_preserves_preference_through_collapse_and_window_changes() {
        let mut panel = Panel::default();
        panel.drag = Some((500., panel.height(true, 800.)));
        assert!(panel.resize(380., 800.));
        assert_eq!(panel.height(true, 800.), 340.);
        assert_eq!(panel.height(false, 800.), STRIP);
        assert_eq!(panel.height(true, 400.), 280.);
        assert_eq!(panel.height(true, 800.), 340.);
        assert!(panel.resize(680., 800.));
        assert_eq!(panel.height(true, 800.), 120.);
        panel.stop_resize();
        assert!(!panel.resize(480., 800.));
    }

    #[test]
    fn log_keeps_the_readers_position_as_the_buffer_rolls() {
        let mut entries: Vec<_> = (0..300).map(error).collect();
        let mut log = Log::default();
        let ui = Ui {
            expanded: true,
            ..Default::default()
        };
        log.update(&entries, "m", ui);
        assert!(log.scroll.is_following_tail());
        log.scroll.scroll_to(ListOffset {
            item_ix: 90,
            offset_in_item: px(4.),
        });
        entries.remove(0);
        entries.push(error(300));
        log.update(&entries, "m", ui);
        assert!(!log.scroll.is_following_tail());
        assert_eq!(log.scroll.logical_scroll_top().item_ix, 89);
        assert_eq!(log.position(90), Some(89));
        assert_eq!(log.position(300), Some(299));
        assert_eq!(log.scroll.item_count(), 300);
        let rows = log.rows.as_ptr();
        for _ in 0..120 {
            log.update(&entries, "m", ui);
            assert_eq!(log.rows.as_ptr(), rows);
        }
    }

    #[test]
    fn changing_log_scope_reindexes_the_same_buffer_and_resumes_tailing() {
        let mut entries: Vec<_> = (0..4).map(error).collect();
        entries[1].macro_id = "other".into();
        let mut log = Log::default();
        let mut ui = Ui {
            expanded: true,
            ..Default::default()
        };
        log.update(&entries, "m", ui);
        assert_eq!(log.rows, [(0, 0), (2, 2), (3, 3)]);
        log.scroll.pause_following_tail();
        log.update(&entries, "other", ui);
        assert_eq!(log.rows, [(1, 1)]);
        assert!(log.scroll.is_following_tail());
        ui.all_macros = true;
        log.update(&entries, "other", ui);
        assert_eq!(log.scroll.item_count(), 4);
        log.update(&[], "other", ui);
        assert_eq!(log.scroll.item_count(), 0);
    }
}
