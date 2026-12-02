//! Integrate held evdev controls and publish relay ground truth.

use super::super::authored_controller::{Controls, Frame, capture_frames};
use super::super::{
    AtomEnum, Connection, ConnectionExt, CreateGCAux, CreateWindowAux, Device, Result, STARTUP,
    TICK, WindowClass, draw_image, is_neutral, verify_pixel_format, xproto,
};
use super::graphics::{HEIGHT, Sign, View, WIDTH};
use super::sustained::Schedule;
use super::{Case, SceneReport, TITLE, clock_us};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};
use x11rb::wrapper::ConnectionExt as _;

const JUNCTION: f64 = 40.0;
const DOCK: f64 = 88.0;
const UPPER: f64 = 25.0;
const SPEED: f64 = 66.0;
const WARNING_AT: f64 = 10.0;
const UNSHIELDED_LIMIT: f64 = 20.0;
const COLLAPSE_AT: f64 = 26.0;
const TRIGGER_THRESHOLD: i32 = 600;
const MAX_CHANGED_FRAMES: usize = 128;
pub(super) const DELIVERIES: [Case; 3] = [Case::Direct, Case::Detour, Case::Decoy];
pub(super) const STOP_READY: &str = "cancellation leg is moving";
pub(super) const REACTION_US: u128 = 220_000;
pub(super) const MIN_HOLD_US: u128 = 55_000;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Truth {
    pub(super) first_motion_us: Option<u128>,
    pub(super) cue_submit_us: Option<u128>,
    pub(super) cue_ack_us: Option<u128>,
    pub(super) response_press_us: Option<u128>,
    pub(super) shield_deployed_us: Option<u128>,
    pub(super) shield_render_ack_us: Option<u128>,
    pub(super) resumed_us: Option<u128>,
    pub(super) collapse_ack_us: Option<u128>,
    pub(super) junction_us: Option<u128>,
    pub(super) first_lift_us: Option<u128>,
    pub(super) upper_us: Option<u128>,
    pub(super) far_end_us: Option<u128>,
    pub(super) dock_us: Option<u128>,
    pub(super) blocked_rail_samples: usize,
    pub(super) moving_samples: usize,
    pub(super) kernel_neutral: bool,
}

struct Relay {
    case: Case,
    x: f64,
    lift: f64,
    truth: Truth,
}

impl Relay {
    fn new(case: Case) -> Self {
        Self {
            case,
            x: 0.0,
            lift: 0.0,
            truth: Truth::default(),
        }
    }

    fn apply(&mut self, controls: Controls, seconds: f64, now_us: u128) {
        if controls.left_trigger >= TRIGGER_THRESHOLD {
            if let Some(press) = self.truth.response_press_us
                && now_us.saturating_sub(press) >= MIN_HOLD_US
            {
                self.truth.shield_deployed_us.get_or_insert(now_us);
            }
            return;
        }

        let east = -f64::from(controls.right_y) / 32767.0 * SPEED * seconds;
        let up = f64::from(controls.right_x) / 32767.0 * SPEED * seconds;
        let (previous_x, previous_lift) = (self.x, self.lift);
        if self.case == Case::Detour && self.x == JUNCTION && up > 0.0 {
            self.lift = (self.lift + up).min(UPPER);
            self.truth.first_lift_us.get_or_insert(now_us);
        } else if self.case == Case::Detour && self.x == DOCK && up < 0.0 {
            self.lift = (self.lift + up).max(0.0);
        } else if east > 0.0 && (self.lift == 0.0 || self.lift == UPPER) {
            let limit = if self.case.warns() && self.truth.shield_deployed_us.is_none() {
                UNSHIELDED_LIMIT
            } else if self.case == Case::Detour && self.lift == 0.0 && self.x < DOCK {
                JUNCTION
            } else {
                DOCK
            };
            if self.case == Case::Detour && self.x == JUNCTION && self.lift == 0.0 {
                self.truth.blocked_rail_samples += 1;
            }
            self.x = (self.x + east).min(limit);
        }

        if (self.x, self.lift) != (previous_x, previous_lift) {
            self.truth.moving_samples += 1;
            self.truth.first_motion_us.get_or_insert(now_us);
            if self.truth.shield_deployed_us.is_some() {
                self.truth.resumed_us.get_or_insert(now_us);
            }
        }
        if self.x == JUNCTION {
            self.truth.junction_us.get_or_insert(now_us);
        }
        if self.lift == UPPER {
            self.truth.upper_us.get_or_insert(now_us);
        }
        if self.x == DOCK && self.lift == UPPER {
            self.truth.far_end_us.get_or_insert(now_us);
        }
        if self.x == DOCK && self.lift == 0.0 {
            self.truth.dock_us.get_or_insert(now_us);
        }
    }

    fn frame(&mut self, frame: &Frame) {
        if frame.controls.left_trigger >= TRIGGER_THRESHOLD
            && frame.controls.right_x == 0
            && frame.controls.right_y == 0
            && let Some(submit) = self.truth.cue_submit_us
            && frame
                .timestamp_us
                .checked_sub(submit)
                .is_some_and(|delay| delay <= REACTION_US)
        {
            self.truth
                .response_press_us
                .get_or_insert(frame.timestamp_us);
        }
    }

    fn view(&self) -> View {
        let hazard = if self.case.warns() && self.x >= WARNING_AT {
            if self.truth.shield_deployed_us.is_none() {
                Some(Sign::Iris)
            } else if self.x < COLLAPSE_AT {
                Some(Sign::Shield)
            } else {
                None
            }
        } else {
            None
        };
        let closed = self.case == Case::Detour && self.x >= COLLAPSE_AT;
        let route = if self.truth.dock_us.is_some() {
            Sign::Docked
        } else if self.x == DOCK && self.lift > 0.0 {
            Sign::FarEnd
        } else if self.lift == UPPER {
            Sign::Raised
        } else if self.x == JUNCTION && closed {
            Sign::Junction
        } else if closed {
            Sign::Barrier
        } else {
            Sign::Rail
        };
        View {
            travel: self.x,
            elevation: self.lift,
            junction: JUNCTION,
            dock: DOCK,
            upper: UPPER,
            hazard,
            route,
            decoy: self.x < WARNING_AT || (self.case == Case::Decoy && self.x < COLLAPSE_AT),
            closed,
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
pub(super) struct InputTrace {
    frames: Vec<Frame>,
    pub(super) last_active_frame_us: Option<u128>,
    pub(super) omitted_frames: usize,
}

impl InputTrace {
    fn push(&mut self, frame: Frame) {
        if frame.controls != Controls::default() {
            self.last_active_frame_us = Some(frame.timestamp_us);
        }
        if self
            .frames
            .last()
            .is_some_and(|last| last.controls == frame.controls)
        {
            return;
        }
        if self.frames.len() < MAX_CHANGED_FRAMES {
            self.frames.push(frame);
        } else {
            self.omitted_frames += 1;
        }
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct SeriesSceneReport {
    pub(super) deliveries: Vec<SceneReport>,
    pub(super) interrupted: SceneReport,
    pub(super) observed_through_us: u128,
    pub(super) last_active_frame_us: Option<u128>,
    pub(super) omitted_changed_frames: usize,
}

pub(super) fn serve(case: Case, path: &Path) -> Result<()> {
    serve_viewport(case, None, path)
}

pub(super) fn serve_series(path: &Path, schedule: Schedule) -> Result<()> {
    serve_viewport(DELIVERIES[0], Some(schedule), path)
}

fn serve_viewport(first: Case, schedule: Option<Schedule>, path: &Path) -> Result<()> {
    let mut pad = Device::open(path)?;
    pad.grab()?;
    pad.set_nonblocking(true)?;
    let mut relay = Relay::new(first);
    let mut deliveries = Vec::new();
    let total_deliveries = schedule.map_or(0, Schedule::deliveries);
    let mut stop_ready = false;
    let mut omitted_changed_frames = 0;

    let (connection, screen) = x11rb::connect(None)?;
    verify_pixel_format(&connection, screen)?;
    let root = &connection.setup().roots[screen];
    let window = connection.generate_id()?;
    connection
        .create_window(
            root.root_depth,
            window,
            root.root,
            0,
            0,
            WIDTH,
            HEIGHT,
            0,
            WindowClass::INPUT_OUTPUT,
            root.root_visual,
            &CreateWindowAux::new().background_pixel(root.black_pixel),
        )?
        .check()?;
    connection
        .change_property8(
            xproto::PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            TITLE.as_bytes(),
        )?
        .check()?;
    let gc = connection.generate_id()?;
    connection
        .create_gc(gc, window, &CreateGCAux::new())?
        .check()?;
    connection.map_window(window)?.check()?;
    let deadline = Instant::now() + STARTUP;
    while connection.get_window_attributes(window)?.reply()?.map_state != xproto::MapState::VIEWABLE
    {
        if Instant::now() >= deadline {
            return Err("Relay viewport did not map".into());
        }
        std::thread::sleep(TICK);
    }
    draw_image(
        &connection,
        window,
        gc,
        root.root_depth,
        relay.view().image(),
    )?;
    println!("{window}");
    io::stdout().flush()?;

    let (done, report) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
        let _ = done.send(());
    });
    let mut controls = Controls::default();
    let mut trace = InputTrace::default();
    let mut last = Instant::now();
    let end_by = last + schedule.unwrap_or(Schedule::Short).limit() + Duration::from_secs(5);
    let mut last_view = None;
    loop {
        for frame in capture_frames(&mut pad, &mut controls)? {
            relay.frame(&frame);
            trace.push(frame);
        }
        let now = Instant::now();
        relay.apply(
            controls,
            now.duration_since(last)
                .min(Duration::from_millis(25))
                .as_secs_f64(),
            clock_us()?,
        );
        last = now;
        let view = relay.view();
        let view_key = (
            view.travel.round() as i32,
            view.elevation.round() as i32,
            view.hazard,
            view.route,
            view.closed,
        );
        if last_view != Some(view_key) {
            let image = view.image();
            if view.hazard == Some(Sign::Iris) && relay.truth.cue_submit_us.is_none() {
                relay.truth.cue_submit_us = Some(clock_us()?);
            }
            draw_image(&connection, window, gc, root.root_depth, image)?;
            if relay.truth.cue_submit_us.is_some() && relay.truth.cue_ack_us.is_none() {
                relay.truth.cue_ack_us = Some(clock_us()?);
            }
            if view.hazard == Some(Sign::Shield) && relay.truth.shield_render_ack_us.is_none() {
                relay.truth.shield_render_ack_us = Some(clock_us()?);
            }
            if view.closed && relay.truth.collapse_ack_us.is_none() {
                relay.truth.collapse_ack_us = Some(clock_us()?);
            }
            last_view = Some(view_key);
        }
        if report.try_recv().is_ok() {
            relay.truth.kernel_neutral = is_neutral(&pad)?;
            let report = SceneReport {
                truth: relay.truth,
                trace: trace.frames,
            };
            let json = if schedule.is_some() {
                serde_json::to_string(&SeriesSceneReport {
                    deliveries,
                    interrupted: report,
                    observed_through_us: clock_us()?,
                    last_active_frame_us: trace.last_active_frame_us,
                    omitted_changed_frames: omitted_changed_frames + trace.omitted_frames,
                })?
            } else {
                serde_json::to_string(&report)?
            };
            println!("{json}");
            return Ok(());
        }
        if schedule.is_some()
            && controls == Controls::default()
            && let Some(dock) = relay.truth.dock_us
            && trace
                .frames
                .last()
                .is_some_and(|frame| frame.timestamp_us >= dock)
            && deliveries.len() < total_deliveries
        {
            relay.truth.kernel_neutral = is_neutral(&pad)?;
            let next = DELIVERIES[(deliveries.len() + 1) % DELIVERIES.len()];
            deliveries.push(SceneReport {
                truth: std::mem::replace(&mut relay, Relay::new(next)).truth,
                trace: std::mem::take(&mut trace.frames),
            });
            omitted_changed_frames += trace.omitted_frames;
            trace = InputTrace::default();
        }
        if schedule.is_some()
            && deliveries.len() == total_deliveries
            && relay.x >= 5.0
            && !stop_ready
        {
            println!("{STOP_READY}");
            io::stdout().flush()?;
            stop_ready = true;
        }
        if now > end_by {
            return Err("Relay renderer reached its evidence deadline".into());
        }
        std::thread::sleep(TICK);
    }
}
