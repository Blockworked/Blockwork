//! Main.qml's startup reveal and page fade, and SettingsPage.qml's tab fade.

use std::time::Instant;

use blockstitch_view::motion::out_cubic;

use crate::settings::Tab;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Starting,
    Onboarding,
    Editor,
    Trainer,
    Settings(Tab),
}

#[derive(Default)]
pub struct Motion {
    page: Page,
    reveal: Option<Fade>,
    pane: Option<Fade>,
}

struct Fade {
    start: Instant,
    startup: bool,
    duration_ms: f64,
}

impl Fade {
    fn cover(active: &mut Option<Self>, now: Instant) -> Option<f32> {
        let fade = active.as_ref()?;
        let elapsed = now.duration_since(fade.start).as_secs_f64() * 1000.0;
        if elapsed >= fade.duration_ms {
            *active = None;
            return None;
        }
        let t = elapsed / fade.duration_ms;
        let progress = if !fade.startup {
            out_cubic(t)
        } else if t < 0.5 {
            4.0 * t.powi(3)
        } else {
            1.0 - 4.0 * (1.0 - t).powi(3)
        };
        Some((1.0 - progress) as f32)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Covers {
    pub page: Option<f32>,
    pub pane: Option<f32>,
}

impl Motion {
    pub fn update(&mut self, page: Page, scale: f64, now: Instant) -> Covers {
        if page == Page::Starting || scale <= 0.0 || !scale.is_finite() {
            *self = Self {
                page,
                ..Self::default()
            };
            return Covers::default();
        }
        if self.page != page {
            // A speed change must not rewind an active fade. Instant cancels it above.
            let startup = self.page == Page::Starting;
            let duration = if startup { 240.0 } else { 170.0 };
            let fade = Fade {
                start: now,
                startup,
                duration_ms: (duration * scale).round(),
            };
            if matches!((self.page, page), (Page::Settings(_), Page::Settings(_))) {
                self.pane = Some(fade);
            } else {
                self.reveal = Some(fade);
                self.pane = None;
            }
            self.page = page;
        }
        Covers {
            page: Fade::cover(&mut self.reveal, now),
            pane: Fade::cover(&mut self.pane, now),
        }
    }
}

/// Reveal the fixed-width palette under a clip, leaving the canvas stationary.
#[derive(Default)]
pub struct Sidebar {
    pub collapsed: bool,
    pub size: blockstitch_gpui::resize::SidebarWidth,
    pub max_width: Option<f64>,
    rail_width: Option<f64>,
    transition: Option<(Instant, f64, f64)>,
}

impl Sidebar {
    /// The closed rail depends only on category labels. Measuring it can paint the entire panel.
    pub fn width(&mut self, palette: &blockstitch_gpui::palette::StitchPalette) -> f64 {
        self.panel_width(&palette.state, || palette.wanted_width(crate::PALETTE))
    }

    fn panel_width(
        &mut self,
        state: &blockstitch_view::palette_panel::State,
        measure: impl FnOnce() -> f64,
    ) -> f64 {
        if state.layout == "flyout" && !state.flyout_shown() {
            *self.rail_width.get_or_insert_with(measure)
        } else {
            self.size
                .width(crate::PALETTE, 180., self.max_width.unwrap_or(600.))
        }
    }

    pub fn categories_changed(&mut self) {
        self.rail_width = None;
    }

    pub fn toggle(&mut self, scale: f64, now: Instant) {
        use blockstitch_view::tokens::motion;
        let from = self.fraction(now);
        self.collapsed = !self.collapsed;
        let duration = motion::dur(motion::NORMAL, scale);
        self.transition = (duration > 0.0 && duration.is_finite()).then_some((now, from, duration));
    }

    pub fn fraction(&mut self, now: Instant) -> f64 {
        let target = if self.collapsed { 0.0 } else { 1.0 };
        if let Some((start, from, duration)) = self.transition {
            let t = now.duration_since(start).as_secs_f64() * 1000.0 / duration;
            if t < 1.0 {
                return from + (target - from) * out_cubic(t);
            }
            self.transition = None;
        }
        target
    }

    pub fn moving(&self) -> bool {
        self.transition.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn flyout_measures_once_across_hover_and_drag_frames() {
        let mut sidebar = Sidebar::default();
        let mut state = blockstitch_view::palette_panel::State {
            layout: "flyout".into(),
            ..Default::default()
        };
        let mut calls = 0;
        for i in 0..120 {
            state.flyout_open = i > 0;
            state.dragging = i >= 10;
            let width = sidebar.panel_width(&state, || {
                calls += 1;
                72.0
            });
            assert_eq!(
                width,
                if (1..10).contains(&i) {
                    crate::PALETTE
                } else {
                    72.0
                }
            );
        }
        assert_eq!(calls, 1);
        sidebar.categories_changed();
        assert_eq!(sidebar.panel_width(&state, || 80.0), 80.0);
    }

    #[test]
    fn sidebar_reverses_without_jumping_and_respects_instant() {
        let mut sidebar = Sidebar::default();
        let now = Instant::now();
        assert_eq!(sidebar.fraction(now), 1.0);
        sidebar.toggle(1.0, now);
        let half = now + Duration::from_millis(85);
        assert_eq!(sidebar.fraction(half), 0.125);
        sidebar.toggle(1.0, half);
        assert_eq!(sidebar.fraction(half), 0.125);
        let end = half + Duration::from_millis(170);
        assert_eq!(sidebar.fraction(end), 1.0);
        assert!(!sidebar.moving());
        sidebar.toggle(0.0, end);
        assert_eq!(sidebar.fraction(end), 0.0);
        assert!(!sidebar.moving());
    }

    #[test]
    fn startup_then_page_changes_follow_qt_timing() {
        let mut motion = Motion::default();
        let start = Instant::now();
        let mut frame = |page, ms| motion.update(page, 1.0, start + Duration::from_millis(ms));
        assert_eq!(frame(Page::Starting, 0), Covers::default());
        assert_eq!(frame(Page::Onboarding, 50).page, Some(1.0));
        assert_eq!(frame(Page::Onboarding, 110).page, Some(0.9375));
        assert_eq!(frame(Page::Onboarding, 230).page, Some(0.0625));
        assert_eq!(frame(Page::Onboarding, 290), Covers::default());
        assert_eq!(frame(Page::Editor, 300).page, Some(1.0));
        assert_eq!(frame(Page::Editor, 385).page, Some(0.125));
        assert_eq!(frame(Page::Trainer, 390).page, Some(1.0));
        assert_eq!(frame(Page::Trainer, 560), Covers::default());
    }

    #[test]
    fn tab_fade_is_independent_and_dropped_on_exit() {
        let mut motion = Motion::default();
        let start = Instant::now();
        let mut frame = |page, ms| motion.update(page, 2.0, start + Duration::from_millis(ms));
        frame(Page::Editor, 0);
        let general = Page::Settings(Tab::General);
        let input = Page::Settings(Tab::Input);
        assert_eq!(frame(general, 500).pane, None);
        assert_eq!(
            frame(input, 670),
            Covers {
                page: Some(0.125),
                pane: Some(1.0)
            }
        );
        assert_eq!(
            frame(input, 840),
            Covers {
                page: None,
                pane: Some(0.125)
            }
        );
        assert_eq!(frame(input, 1010), Covers::default());
        frame(general, 1100);
        assert_eq!(frame(Page::Editor, 1110).pane, None);
        assert_eq!(frame(input, 1120).pane, None);
    }

    #[test]
    fn quarter_speed_duration_rounds_to_milliseconds_and_never_rewinds() {
        let mut motion = Motion::default();
        let now = Instant::now();
        motion.update(Page::Editor, 0.0, now);
        motion.update(Page::Trainer, 0.25, now);
        let mut frame = |ms| motion.update(Page::Trainer, 3.0, now + Duration::from_millis(ms));
        assert!(frame(42).page.is_some());
        assert_eq!(frame(43), Covers::default());
    }

    #[test]
    fn instant_cancels_both_fades_without_replay() {
        let mut motion = Motion::default();
        let now = Instant::now();
        let page = Page::Settings(Tab::Hotkeys);
        motion.update(Page::Settings(Tab::General), 1.0, now);
        motion.update(page, 1.0, now);
        assert_eq!(motion.update(page, 0.0, now), Covers::default());
        assert_eq!(motion.update(page, 1.0, now), Covers::default());
        assert_eq!(motion.update(Page::Editor, 0.0, now), Covers::default());
        assert_eq!(motion.update(Page::Editor, 1.0, now), Covers::default());
    }
}
