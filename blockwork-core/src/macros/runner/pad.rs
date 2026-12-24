//! The whole controller one session owns, and which block wins each control.

use crate::input::gamepad::{GamepadButton, GamepadState, GamepadStick};
use std::time::{Duration, Instant};

/// One control and what a block wants of it. A stick is one control, so two
/// blocks never mix their x and y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Control {
    Button(GamepadButton, bool),
    Stick(GamepadStick, i16, i16),
    Trigger { left: bool, amount: u16 },
}

impl Control {
    pub(super) fn apply(self, state: &mut GamepadState) {
        match self {
            Self::Button(button, true) => {
                state.buttons.insert(button);
            }
            Self::Button(button, false) => {
                state.buttons.remove(&button);
            }
            Self::Stick(GamepadStick::Left, x, y) => (state.left_x, state.left_y) = (x, y),
            Self::Stick(GamepadStick::Right, x, y) => (state.right_x, state.right_y) = (x, y),
            Self::Trigger { left: true, amount } => state.left_trigger = amount,
            Self::Trigger {
                left: false,
                amount,
            } => state.right_trigger = amount,
        }
    }

    fn same_control(self, other: Self) -> bool {
        match (self, other) {
            (Self::Button(a, _), Self::Button(b, _)) => a == b,
            (Self::Stick(a, ..), Self::Stick(b, ..)) => a == b,
            (Self::Trigger { left: a, .. }, Self::Trigger { left: b, .. }) => a == b,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Pulse {
    id: u64,
    control: Control,
    urgent: bool,
    length: Duration,
    /// Set once the controller has the pulse, so a slow write can't shorten it.
    until: Option<Instant>,
}

/// Each control goes to its urgent pulse, else its pulse, else what is held
/// or steered. The newest wins within a level.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Pad {
    held: GamepadState,
    /// A steered stick centers when the picture it was chosen from is too old.
    steered_until: [Option<Instant>; 2],
    /// Urgent ones last, so they apply over the others.
    pulses: Vec<Pulse>,
    next_id: u64,
}

impl Pad {
    /// Holds a control until another block changes it.
    pub(super) fn hold(&mut self, control: Control) {
        if let Control::Stick(stick, ..) = control {
            self.steered_until[stick as usize] = None;
        }
        control.apply(&mut self.held);
    }

    pub(super) fn steer(&mut self, stick: GamepadStick, (x, y): (i16, i16), until: Instant) {
        self.hold(Control::Stick(stick, x, y));
        self.steered_until[stick as usize] = Some(until);
    }

    /// Takes a control for `length`, replacing a pulse of the same level on it.
    pub(super) fn pulse(&mut self, control: Control, urgent: bool, length: Duration) {
        self.pulses
            .retain(|pulse| pulse.urgent != urgent || !pulse.control.same_control(control));
        self.pulses.push(Pulse {
            id: self.next_id,
            control,
            urgent,
            length,
            until: None,
        });
        self.pulses.sort_by_key(|pulse| pulse.urgent);
        self.next_id += 1;
    }

    pub(super) fn clear(&mut self) {
        *self = Self {
            next_id: self.next_id,
            ..Self::default()
        };
    }

    /// The full state to send at `now`.
    pub(super) fn at(&self, now: Instant) -> GamepadState {
        let mut state = self.held.clone();
        for stick in [GamepadStick::Left, GamepadStick::Right] {
            if self.steered_until[stick as usize].is_some_and(|until| now >= until) {
                Control::Stick(stick, 0, 0).apply(&mut state);
            }
        }
        for pulse in &self.pulses {
            if pulse.until.is_none_or(|until| now < until) {
                pulse.control.apply(&mut state);
            }
        }
        state
    }

    /// Whether a pulse is waiting to be sent or let go.
    pub(super) fn due(&self, now: Instant) -> bool {
        self.pulses
            .iter()
            .any(|pulse| pulse.until.is_none_or(|until| now >= until))
    }

    /// When the next running pulse ends.
    pub(super) fn next_end(&self) -> Option<Instant> {
        self.pulses.iter().filter_map(|pulse| pulse.until).min()
    }

    /// Marks which pulses `sent` has to be told about, for the state just read.
    pub(super) fn mark(&self) -> u64 {
        self.next_id
    }

    /// The controller took the state read at `read`: its new pulses start now,
    /// covered ones too, and those it had already dropped are done.
    pub(super) fn sent(&mut self, mark: u64, read: Instant, now: Instant) {
        self.pulses
            .retain(|pulse| pulse.until.is_none_or(|until| read < until));
        for pulse in &mut self.pulses {
            if pulse.id < mark {
                pulse.until.get_or_insert(now + pulse.length);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GamepadButton::{East, North};

    const MS: Duration = Duration::from_millis(1);

    fn zl(amount: u16) -> Control {
        Control::Trigger { left: true, amount }
    }

    fn send(pad: &mut Pad, now: Instant) -> GamepadState {
        let state = pad.at(now);
        pad.sent(pad.mark(), now, now);
        state
    }

    #[test]
    fn steering_changes_only_the_sticks_it_names() {
        let now = Instant::now();
        let mut pad = Pad::default();
        pad.hold(zl(1023));
        pad.hold(Control::Button(East, true));
        pad.hold(Control::Stick(GamepadStick::Right, 5, 6));
        pad.steer(GamepadStick::Left, (1, 2), now + 100 * MS);
        let steered = GamepadState {
            buttons: [East].into(),
            left_x: 1,
            left_y: 2,
            right_x: 5,
            right_y: 6,
            left_trigger: 1023,
            right_trigger: 0,
        };
        assert_eq!(pad.at(now), steered);
        // Steering from an old picture centers; what is held stays.
        assert_eq!(
            pad.at(now + 100 * MS),
            GamepadState {
                left_x: 0,
                left_y: 0,
                ..steered
            }
        );
    }

    #[test]
    fn a_pulse_hands_its_control_back_to_the_latest_hold() {
        let now = Instant::now();
        let mut pad = Pad::default();
        pad.hold(zl(1023));
        pad.pulse(zl(0), true, 50 * MS);
        assert_eq!(send(&mut pad, now).left_trigger, 0);
        pad.hold(zl(300));
        assert_eq!(pad.at(now + 49 * MS).left_trigger, 0);
        assert_eq!(pad.next_end(), Some(now + 50 * MS));
        assert!(pad.due(now + 50 * MS));
        assert_eq!(send(&mut pad, now + 50 * MS).left_trigger, 300);
        assert!(!pad.due(now + 50 * MS));
    }

    #[test]
    fn urgent_beats_ordinary_whatever_the_order() {
        let now = Instant::now();
        let stick = |x| Control::Stick(GamepadStick::Left, x, 0);
        let mut pad = Pad::default();
        pad.steer(GamepadStick::Left, (1, 0), now + 500 * MS);
        pad.pulse(stick(9), true, 30 * MS);
        pad.pulse(stick(5), false, 60 * MS);
        assert_eq!(send(&mut pad, now).left_x, 9);
        // The covered pulse kept running, so only what is left of it shows.
        assert_eq!(send(&mut pad, now + 30 * MS).left_x, 5);
        assert_eq!(send(&mut pad, now + 60 * MS).left_x, 1);
    }

    #[test]
    fn a_pulse_can_let_go_of_a_held_button() {
        let now = Instant::now();
        let mut pad = Pad::default();
        pad.hold(Control::Button(North, true));
        pad.pulse(Control::Button(North, false), true, 20 * MS);
        pad.pulse(Control::Button(North, true), false, 10 * MS);
        assert!(send(&mut pad, now).buttons.is_empty());
        assert_eq!(pad.at(now + 20 * MS).buttons, [North].into());
    }

    #[test]
    fn the_newest_pulse_on_a_control_replaces_the_last_one() {
        let now = Instant::now();
        let mut pad = Pad::default();
        pad.pulse(Control::Button(North, true), false, 80 * MS);
        send(&mut pad, now);
        pad.pulse(Control::Button(North, true), false, 10 * MS);
        send(&mut pad, now + 5 * MS);
        assert!(pad.at(now + 14 * MS).buttons.contains(&North));
        assert_eq!(pad.at(now + 15 * MS), GamepadState::default());
    }

    #[test]
    fn a_pulse_added_during_a_write_waits_for_its_own() {
        let now = Instant::now();
        let mut pad = Pad::default();
        pad.pulse(Control::Button(North, true), false, 10 * MS);
        let mark = pad.mark();
        pad.pulse(Control::Button(East, true), false, 10 * MS);
        pad.sent(mark, now, now);
        assert_eq!(pad.at(now + 10 * MS).buttons, [East].into());
        assert!(pad.due(now + 10 * MS));
    }

    #[test]
    fn clearing_drops_holds_steering_and_pulses() {
        let now = Instant::now();
        let mut pad = Pad::default();
        pad.hold(zl(1023));
        pad.steer(GamepadStick::Left, (1, 2), now + 100 * MS);
        pad.pulse(Control::Button(North, true), true, 10 * MS);
        pad.clear();
        assert_eq!(pad.at(now), GamepadState::default());
        assert!(!pad.due(now));
    }
}
