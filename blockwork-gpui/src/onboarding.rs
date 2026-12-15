//! OnboardingPage.qml: the welcome page shown until onboarding is done.

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::list_scroll::ListScroll;
use blockwork_client::i18n::translate;
use gpui::{AnyElement, Context, CursorStyle, FontWeight, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::widgets::{Widget, button};
use crate::{Shell, frame};

/// The preference rows: state key, title, detail and the command a toggle sends.
pub const PREFERENCES: [(&str, &str, &str, &str); 3] = [
    (
        "start_at_startup",
        "Start at system startup",
        "Hotkeys work as soon as you log in.",
        "set_start_at_startup",
    ),
    (
        "close_to_tray",
        "Close to tray",
        "Keep hotkeys active after closing the editor.",
        "set_close_to_tray",
    ),
    (
        "record_mouse_movement",
        "Record mouse movement",
        "Include cursor paths in recordings.",
        "toggle_record_mouse_movement",
    ),
];

/// Qt's Text line height: the font's own height, not GPUI's default 1.618.
pub fn qt_line_height(kit: &blockstitch_gpui::controls::Kit) -> gpui::DefiniteLength {
    use blockstitch_view::measure::{NORMAL, TextMeasure};
    gpui::relative((kit.measure.line_height(13.0, NORMAL) / 13.0) as f32)
}

/// Main.qml shows the welcome page while `onboarding_done` is false.
pub fn shown(state: &Value) -> bool {
    state["onboarding_done"] == false
}

/// The GridLayout's columns for a pane `width` wide.
pub fn columns(width: f64) -> usize {
    if width >= 1120.0 { 2 } else { 1 }
}

/// What a control on the page sends.
pub fn action(key: &str, event: &ControlEvent) -> Option<(&'static str, Value)> {
    match (key, event) {
        ("onboarding:start", ControlEvent::Clicked) => {
            Some(("set_onboarding_done", json!({"done": true})))
        }
        (_, ControlEvent::Toggled(on)) => {
            let state = key.strip_prefix("onboarding:pref:")?;
            let (.., command) = PREFERENCES.iter().find(|(k, ..)| *k == state)?;
            Some((command, json!({"enabled": on})))
        }
        _ => None,
    }
}

impl Shell {
    fn onboarding_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((command, args)) = action(key, event) {
            self.request(command, args, cx);
        }
    }

    /// WelcomeSection: a titled panel around its rows.
    fn welcome_section(&self, title: String, rows: Vec<AnyElement>) -> AnyElement {
        let kit = &self.kit;
        div()
            .w_full()
            .p(px(15.0))
            .flex()
            .flex_col()
            .rounded(px(10.0))
            .bg(kit.c("panel"))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .child(
                div()
                    .pb(px(8.0))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .children(rows)
            .into_any_element()
    }

    pub(crate) fn onboarding_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "OnboardingPage", s).to_owned();
        let header = self.page_header(
            vec![
                div()
                    .text_size(px(17.0))
                    .font_weight(FontWeight::BOLD)
                    .child(t("Welcome to Blockwork"))
                    .into_any_element(),
                div().flex_1().into_any_element(),
            ],
            true,
            window,
        );

        let mut preferences = vec![];
        for (i, (state, title, detail, _)) in PREFERENCES.iter().enumerate() {
            let switch = self.widgets.get(
                &format!("onboarding:pref:{state}"),
                Widget::Switch {
                    name: String::new(),
                    checked: self.state_json[*state] == true,
                    enabled: true,
                },
                Self::onboarding_control,
                window,
                cx,
            );
            preferences.push(
                div()
                    .w_full()
                    .py(px(14.0))
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .when(i > 0, |d| d.border_t_1().border_color(kit.c("borderSoft")))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t(title)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(kit.c("textDim"))
                                    .child(t(detail)),
                            ),
                    )
                    .child(div().flex_none().child(switch))
                    .into_any_element(),
            );
        }

        let templates = self.state_json["templates"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut template_rows = vec![];
        for (i, template) in templates.iter().enumerate() {
            let id = template["id"].as_str().unwrap_or_default().to_owned();
            let text = |key: &str| template[key].as_str().unwrap_or_default().to_owned();
            let hover = kit.c("hover");
            template_rows.push(
                div()
                    .id(gpui::ElementId::Name(
                        format!("onboarding-template-{i}").into(),
                    ))
                    .w_full()
                    .py(px(14.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(px(6.0))
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(hover))
                    .when(i > 0, |d| d.border_t_1().border_color(kit.c("borderSoft")))
                    .child(frame::icon(&kit, &text("icon"), 18.0, "textDim"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(text("name")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(kit.c("textDim"))
                                    .child(text("description")),
                            ),
                    )
                    .child(frame::icon(&kit, "chevron-right", 16.0, "textDim"))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.request("new_macro_from_template", json!({"template": id}), cx);
                        shell.request("set_onboarding_done", json!({"done": true}), cx);
                    }))
                    .into_any_element(),
            );
        }

        let (width, _) = self.content_size(window);
        let preferences = self.welcome_section(t("Preferences"), preferences);
        let templates = self.welcome_section(t("Start from a template"), template_rows);
        let grid = if columns(width - 56.0) == 2 {
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(20.0))
                .child(div().flex_1().min_w_0().child(preferences))
                .child(div().flex_1().min_w_0().child(templates))
        } else {
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(preferences)
                .child(templates)
        };
        let start = self.widgets.get(
            "onboarding:start",
            Widget::Button(button(t("Get started")).primary(true)),
            Self::onboarding_control,
            window,
            cx,
        );
        let page = div()
            .id("onboarding-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .list_scroll_y(window, cx)
            .px(px(28.0))
            .py(px(24.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .child(t("Make it yours")),
            )
            .child(
                div()
                    .mt(px(6.0))
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(t("You can change these any time in Settings.")),
            )
            .child(
                div()
                    .mt(px(24.0))
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(grid)
                    .child(div().flex().justify_end().child(start)),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(kit.c("window"))
            .line_height(qt_line_height(&kit))
            .child(header)
            .child(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_shows_until_onboarding_is_done() {
        assert!(shown(&json!({"onboarding_done": false})));
        assert!(!shown(&json!({"onboarding_done": true})));
        assert!(!shown(&Value::Null));
    }

    #[test]
    fn toggles_send_the_qt_commands() {
        assert_eq!(
            action(
                "onboarding:pref:close_to_tray",
                &ControlEvent::Toggled(true)
            ),
            Some(("set_close_to_tray", json!({"enabled": true})))
        );
        assert_eq!(
            action(
                "onboarding:pref:record_mouse_movement",
                &ControlEvent::Toggled(false)
            ),
            Some(("toggle_record_mouse_movement", json!({"enabled": false})))
        );
        assert_eq!(
            action("onboarding:start", &ControlEvent::Clicked),
            Some(("set_onboarding_done", json!({"done": true})))
        );
        assert_eq!(
            action("onboarding:start", &ControlEvent::Toggled(true)),
            None
        );
    }

    #[test]
    fn two_columns_from_1120() {
        assert_eq!(columns(1164.0), 2);
        assert_eq!(columns(1119.0), 1);
    }
}
