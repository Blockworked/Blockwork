use super::{Editor, Kind, MAX_CONTACTS, MAX_FRAMES, Shell, TouchContact, tr};
use crate::widgets::{Widget, button};
use blockstitch_gpui::list_scroll::{ListScroll, vertical_list};
use gpui::{
    AnyElement, Bounds, Context, Div, PathBuilder, Role, Window, canvas, div, fill, point,
    prelude::*, px, rgb, size, uniform_list,
};
use std::rc::Rc;

const COLORS: [u32; MAX_CONTACTS] = [
    0x4c97ff, 0xff6680, 0x59c059, 0xffbf00, 0x9966ff, 0x5ba9d0, 0xff8c1a, 0x19b88e, 0xf27aed,
    0x8080f5,
];

#[derive(Default)]
struct Preview {
    lines: [Vec<(TouchContact, bool)>; MAX_CONTACTS],
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Editor {
    fn preview(&self) -> Preview {
        let mut preview = Preview {
            right: if self.normalized { 1_000_000. } else { 1920. },
            bottom: if self.normalized { 1_000_000. } else { 1080. },
            ..Default::default()
        };
        let mut down = [false; MAX_CONTACTS];
        let frames = &self.sequence.frames;
        let stride = frames.len().div_ceil(2000);
        for (i, frame) in frames.iter().enumerate() {
            let mut active = [false; MAX_CONTACTS];
            for &p in &frame.contacts {
                let id = usize::from(p.id);
                preview.left = preview.left.min(p.x as f32);
                preview.top = preview.top.min(p.y as f32);
                preview.right = preview.right.max(p.x as f32);
                preview.bottom = preview.bottom.max(p.y as f32);
                // Track every release, even when drawing a decimated recording.
                if i % stride == 0 || i == self.selected {
                    preview.lines[id].push((p, down[id]));
                    active[id] = true;
                } else {
                    active[id] = down[id];
                }
            }
            down = active;
        }
        preview
    }
}

fn path_preview(editor: &Editor, height: f32) -> impl IntoElement {
    let data = editor.preview();
    let active = editor.sequence.frames[editor.selected].contacts.clone();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let width = (f32::from(bounds.size.width) - 16.).max(0.);
            let height = (f32::from(bounds.size.height) - 16.).max(0.);
            let position = |p: TouchContact| {
                point(
                    bounds.left()
                        + px(8. + (p.x as f32 - data.left) / (data.right - data.left) * width),
                    bounds.top()
                        + px(8. + (p.y as f32 - data.top) / (data.bottom - data.top) * height),
                )
            };
            for (id, points) in data.lines.iter().enumerate() {
                if points.is_empty() {
                    continue;
                }
                let color = rgb(COLORS[id]);
                let mut path = PathBuilder::stroke(px(2.));
                for &(contact, continuing) in points {
                    let point = position(contact);
                    if continuing {
                        path.line_to(point)
                    } else {
                        path.move_to(point)
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
                for &(contact, _) in points {
                    let p = position(contact);
                    let r = if active.contains(&contact) {
                        px(4.5)
                    } else {
                        px(2.)
                    };
                    window.paint_quad(
                        fill(
                            Bounds::new(point(p.x - r, p.y - r), size(r + r, r + r)),
                            color,
                        )
                        .corner_radii(r),
                    );
                }
            }
        },
    )
    .w_full()
    .h(px(height))
    .flex_none()
}

impl Shell {
    fn touch_list(
        &self,
        editor: &Editor,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let list = uniform_list(
            "touch-frames",
            editor.sequence.frames.len(),
            cx.processor(|shell, range: std::ops::Range<usize>, _, cx| {
                let Some(Kind::TouchPaths(editor)) = shell.dialog.as_ref().map(|d| &d.kind) else {
                    return Vec::new();
                };
                let kit = &shell.kit;
                let hover = kit.c("hover");
                let enabled = editor.valid() && !editor.busy();
                range
                    .filter_map(|i| {
                        let frame = editor.sequence.frames.get(i)?;
                        let selected = i == editor.selected;
                        let label =
                            tr(shell.locale(), "Frame %1 at").replace("%1", &(i + 1).to_string());
                        let time = format!("{} ms", frame.at_ms);
                        Some(
                            div()
                                .id(("touch-frame", i))
                                .role(Role::Button)
                                .tab_index(0)
                                .aria_label(format!("{label} {time}"))
                                .w_full()
                                .h(px(34.))
                                .px_2()
                                .rounded(px(5.))
                                .flex()
                                .items_center()
                                .gap_1()
                                .when(selected, |s| {
                                    s.bg(kit.c("selection")).text_color(kit.c("accent"))
                                })
                                .when(enabled, |s| {
                                    s.cursor_pointer().hover(move |s| s.bg(hover)).on_click(
                                        cx.listener(move |shell, _, _, cx| {
                                            if let Some(editor) = shell.touch_mut() {
                                                editor.select(i);
                                                cx.notify();
                                            }
                                        }),
                                    )
                                })
                                .child(div().flex_1().min_w_0().truncate().child(label))
                                .child(div().flex_none().child(time)),
                        )
                    })
                    .collect()
            }),
        );
        let list = vertical_list(list, &editor.list.0, window, cx).size_full();
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .bg(self.kit.c("field"))
            .rounded(px(6.))
            .p_1()
            .child(list)
    }

    pub(crate) fn touch_body(
        &mut self,
        body: Div,
        editor: Rc<Editor>,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let locale = self.locale().to_owned();
        let t = |source| tr(&locale, source);
        if let Some(pending) = &editor.pending {
            let status = match pending {
                super::Pending::Validate(..) => t("Validating touch paths…"),
                super::Pending::Write(_) => t("Saving touch paths…"),
            };
            return body.items_center().justify_center().child(status);
        }
        let kit = self.kit.clone();
        let dim = kit.c("textDim");
        let wide = width >= 610.;
        let list_width = if wide { 178. } else { 122. };
        let valid = editor.valid();
        let frames = &editor.sequence.frames;
        let frame = &frames[editor.selected];
        let release = editor.selected == frames.len() - 1;
        let scale = if editor.normalized { 10_000. } else { 1. };
        let prefix = format!("touch:{}:", editor.revision);
        let mut widget = |key: &str, name: &str, widget: Widget| -> AnyElement {
            let id = format!("{prefix}{key}");
            if key == "delete" || key.starts_with("remove:") {
                self.dialog_widgets.tip(&id, name);
            }
            self.dialog_widgets.name(&id, name);
            self.dialog_widget(&id, widget, window, cx)
        };
        let field = |key: &str, initial: String, w: f64| Widget::Field {
            text: editor.drafts.get(key).cloned().unwrap_or(initial),
            placeholder: String::new(),
            width: w,
        };
        let append = widget(
            "append",
            &t("Add frame"),
            Widget::Button(
                button(t("Add frame"))
                    .icon("plus")
                    .enabled(valid && frames.len() < MAX_FRAMES)
                    .size(None, 30.),
            ),
        );
        let mut toolbar = div()
            .flex()
            .flex_none()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(t("Frame %1 at").replace("%1", &(editor.selected + 1).to_string()));
        if editor.selected == 0 {
            toolbar = toolbar.child("0");
        } else {
            toolbar = toolbar.child(widget(
                "time",
                &t("Frame time in milliseconds"),
                field("time", frame.at_ms.to_string(), 88.),
            ));
        }
        toolbar = toolbar.child(t("ms")).child(div().flex_1());
        if !release {
            toolbar = toolbar
                .child(widget(
                    "add",
                    &t("Add finger"),
                    Widget::Button(
                        button(t("Add finger"))
                            .icon("plus")
                            .enabled(valid && frame.contacts.len() < MAX_CONTACTS)
                            .size(None, 30.),
                    ),
                ))
                .child(widget(
                    "delete",
                    "Remove frame",
                    Widget::Button(
                        button("")
                            .icon("trash-2")
                            .flat()
                            .enabled(valid && frames.len() > 2)
                            .size(Some(30.), 30.),
                    ),
                ));
        }
        let mut details = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(toolbar);
        let mut fingers = div()
            .id(("touch-contacts", editor.selected))
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_1();
        if frame.contacts.is_empty() {
            fingers = fingers.child(div().text_color(dim).child(t("Release all fingers")));
        }
        let w = ((width - list_width - 200.) / 2.).clamp(72., 160.);
        for contact in &frame.contacts {
            let id = contact.id;
            let label = t("Finger %1").replace("%1", &(id + 1).to_string());
            let mut line = div()
                .flex_none()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .child(
                    div()
                        .size(px(8.))
                        .rounded_full()
                        .bg(rgb(COLORS[id as usize])),
                )
                .child(div().w(px(71.)).truncate().child(label.clone()));
            for (axis, n) in [("x", contact.x), ("y", contact.y)] {
                let key = format!("{axis}:{id}");
                let axis = axis.to_uppercase();
                let ctl = widget(
                    &key,
                    &format!("{label} {axis}"),
                    field(&key, (f64::from(n) / scale).to_string(), w),
                );
                line = line.child(div().text_color(dim).child(axis)).child(ctl);
            }
            line = line.child(widget(
                &format!("remove:{id}"),
                &format!("Remove {label}"),
                Widget::Button(
                    button("")
                        .icon("x")
                        .flat()
                        .size(Some(30.), 30.)
                        .enabled(valid && (editor.selected > 0 || frame.contacts.len() > 1)),
                ),
            ));
            fingers = fingers.child(line);
        }
        details = details.child(fingers.list_scroll_y(window, cx));
        let list = self.touch_list(&editor, list_width as f32, window, cx);
        let h = if f32::from(window.viewport_size().height) < 570. {
            72.
        } else {
            125.
        };
        let units = if editor.normalized {
            t("Positions are percentages of the selected monitor.")
        } else {
            t("Positions are screen pixels.")
        };
        let help = t(
            "Every frame lists all fingers still touching. Missing fingers are released. The last frame releases every finger.",
        );
        let mut body = body
            .text_size(px(13.))
            .gap_2()
            .child(
                div()
                    .flex_none()
                    .whitespace_normal()
                    .text_color(dim)
                    .child(help),
            )
            .child(
                div()
                    .w_full()
                    .flex_none()
                    .bg(kit.c("field"))
                    .rounded(px(6.))
                    .overflow_hidden()
                    .child(path_preview(&editor, h)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(append)
                    .child(
                        div()
                            .flex_1()
                            .text_color(dim)
                            .whitespace_normal()
                            .child(units),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(list)
                    .child(details),
            );
        let error = if valid {
            editor.error.clone()
        } else {
            Some(t("Enter valid numbers before applying."))
        };
        if let Some(error) = error {
            body = body.child(
                div()
                    .id("touch-error")
                    .max_h(px(56.))
                    .flex_none()
                    .list_scroll_y(window, cx)
                    .text_color(kit.c("danger"))
                    .whitespace_normal()
                    .child(error),
            );
        }
        body
    }
}

#[test]
fn preview_does_not_connect_contacts_across_a_release() {
    let (record, at) = super::tests::fixture();
    let mut paths = Editor::open(&record, &at, "").unwrap();
    paths.action("append");
    paths.select(1);
    paths.action("remove:0");
    let preview = paths.preview();
    assert_eq!(preview.lines[0].len(), 2);
    assert!(!preview.lines[0][1].1);
    paths.action("add");
    let preview = paths.preview();
    assert_eq!(preview.lines[0].len(), 3);
    assert!(preview.lines[0][1].1);
    assert!(preview.lines[0][2].1);
}
