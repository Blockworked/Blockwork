//! The instruction wire shape the editor reads and writes (`InstructionDto`)
//! and its conversions to and from `InstructionKind`.
//!
//! A block whose wire fields are its `InstructionKind` fields, copied, is one
//! line in the `wire_blocks!` table below. A block that needs a real
//! conversion goes under `custom` with a hand-written arm in each direction.
//! `tests/wire_blocks.rs` holds every block's round trip.

use super::*;
use crate::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadPulseMode, GamepadSteerSticks, GamepadStick,
};
use crate::input::index_to_mouse_button;
use crate::input::touch::TouchGestureKind;
use crate::input::ui::{UiAction, UiProperty};
use crate::macros::is_default;
use crate::macros::{Body, StopScope, empty_text};

/// One field's wire form: the same value for most types, the DTO list for a
/// nested body.
trait Wire<W>: Sized {
    fn to_wire(&self) -> W;
    fn from_wire(wire: &W) -> Option<Self>;
}

impl<T: Clone> Wire<T> for T {
    fn to_wire(&self) -> T {
        self.clone()
    }
    fn from_wire(wire: &T) -> Option<T> {
        Some(wire.clone())
    }
}

/// A body is dropped whole if any block in it doesn't convert.
impl Wire<Vec<InstructionDto>> for Vec<Instruction> {
    fn to_wire(&self) -> Vec<InstructionDto> {
        self.iter().map(instruction_to_dto).collect()
    }
    fn from_wire(wire: &Vec<InstructionDto>) -> Option<Self> {
        wire.iter().map(dto_to_instruction).collect()
    }
}

impl Wire<Vec<InstructionDto>> for Body {
    fn to_wire(&self) -> Vec<InstructionDto> {
        self.iter().map(instruction_to_dto).collect()
    }
    fn from_wire(wire: &Vec<InstructionDto>) -> Option<Self> {
        wire.iter().map(dto_to_instruction).collect()
    }
}

/// Declares `InstructionDto` and both conversions. `unit` blocks carry only an
/// id, `tuple` blocks map `InstructionKind::Name(a, b)` onto named wire fields
/// in that order, `named` blocks share their field names with the kind, and
/// `custom` variants get the hand-written arms in `to_wire`/`from_wire`.
macro_rules! wire_blocks {
    (
        unit { $($unit:ident),* $(,)? }
        tuple { $($tup:ident ( $($(#[$tm:meta])* $tf:ident : $tt:ty),+ )),* $(,)? }
        named { $($(#[$nv:meta])* $nam:ident { $($(#[$nm:meta])* $nf:ident : $nt:ty),+ }),* $(,)? }
        custom { $($cus:ident { $($(#[$cm:meta])* $cf:ident : $ct:ty),* $(,)? }),* $(,)? }
        to_wire($ins:ident, $id:ident) { $($tp:pat $(if $tg:expr)? => $te:expr),* $(,)? }
        from_wire($dto:ident) { $($fp:pat => $fe:expr),* $(,)? }
    ) => {
        #[derive(Serialize, Deserialize, Clone, Debug)]
        #[serde(tag = "type")]
        pub enum InstructionDto {
            $($unit { id: String },)*
            $($tup { id: String, $($(#[$tm])* $tf: $tt,)+ },)*
            $($(#[$nv])* $nam { id: String, $($(#[$nm])* $nf: $nt,)+ },)*
            $($cus { id: String, $($(#[$cm])* $cf: $ct,)* },)*
        }

        pub fn instruction_to_dto($ins: &Instruction) -> InstructionDto {
            let $id = $ins.id.clone();
            match &$ins.kind {
                $(InstructionKind::$unit => InstructionDto::$unit { id: $id },)*
                $(InstructionKind::$tup($($tf),+) => InstructionDto::$tup {
                    id: $id,
                    $($tf: <_ as Wire<$tt>>::to_wire($tf),)+
                },)*
                $(InstructionKind::$nam { $($nf),+ } => InstructionDto::$nam {
                    id: $id,
                    $($nf: <_ as Wire<$nt>>::to_wire($nf),)+
                },)*
                $($tp $(if $tg)? => $te,)*
            }
        }

        pub fn dto_to_instruction($dto: &InstructionDto) -> Option<Instruction> {
            let (id, kind) = match $dto {
                $(InstructionDto::$unit { id } => (id, InstructionKind::$unit),)*
                $(InstructionDto::$tup { id, $($tf),+ } => {
                    (id, InstructionKind::$tup($(<_ as Wire<$tt>>::from_wire($tf)?),+))
                })*
                $(InstructionDto::$nam { id, $($nf),+ } => (id, InstructionKind::$nam {
                    $($nf: <_ as Wire<$nt>>::from_wire($nf)?,)+
                }),)*
                $($fp => $fe,)*
            };
            Some(Instruction { id: id.clone(), kind })
        }

        /// Every block name the wire tables know, in declaration order.
        /// `agent_describe_blocks` serves this so clients never guess names.
        pub const BLOCK_KINDS: &[&str] = &[
            $(stringify!($unit),)*
            $(stringify!($tup),)*
            $(stringify!($nam),)*
            $(stringify!($cus),)*
        ];
    };
}

wire_blocks! {
    unit {
        WhenRan,
        WhenSystemStarts,
        ResetGamepad,
        WhenPowerPluggedIn,
        WhenPowerUnplugged,
        WhenClipboardChanged,
        EscapeLoop,
        ContinueLoop,
        SaveClipboard,
        RestoreClipboard,
    }
    tuple {
        Wait(duration: Value),
        Command(command: String),
        CommandWait(command: String),
        Comment(comment: String),
        WhenBatteryDischargedTo(threshold: Value),
        WhenBatteryChargedTo(threshold: Value),
        WhenTime(schedule: TimeSchedule, #[serde(default = "default_schedule_time")] time: Value),
        SetVariable(name: String, value: Value),
        ChangeVariable(name: String, value: Value),
        SetClipboard(value: Value),
        BlockHeader(block_id: String),
        RunBranch(name: String),
        Return(value: Value),
        Log(value: Value),
        ThrowError(message: Value),
        WhenFileChanged(path: Value),
        StopMacroNamed(target: Value),
        PasteText(text: Value),
        WhenIdle(minutes: Value),
        WhenTrayItem(label: Value),
        WhenCron(expression: Value),
        ShowMessage(message: Value),
        WindowNote(text: Value),
        CloseFormWindow(window: Value),
        WaitForFormWindow(window: Value),
        WhenAt(at: Value),
        DeleteFile(path: Value),
        MakeFolder(path: Value),
        KillProcess(pid: Value),
        SetVolume(volume: Value),
    }
    named {
        GamepadButton {button:GamepadButton,direction:Direction},
        GamepadButtonPulse {button:GamepadButton,duration:Value,#[serde(default, skip_serializing_if = "std::ops::Not::not")] guard_observation:bool,#[serde(default, skip_serializing_if = "is_default")] mode:GamepadPulseMode,#[serde(default, skip_serializing_if = "std::ops::Not::not")] release:bool},
        GamepadStick {stick:GamepadStick,x:Value,y:Value},
        GamepadSteer {left_x:Value,left_y:Value,right_x:Value,right_y:Value,#[serde(default, skip_serializing_if = "is_default")] sticks:GamepadSteerSticks},
        GamepadStickPulse {stick:GamepadStick,x:Value,y:Value,duration:Value,#[serde(default, skip_serializing_if = "std::ops::Not::not")] guard_observation:bool,#[serde(default, skip_serializing_if = "is_default")] mode:GamepadPulseMode},
        GamepadTrigger {left:bool,amount:Value},
        GamepadTriggerPulse {left:bool,amount:Value,duration:Value,#[serde(default, skip_serializing_if = "std::ops::Not::not")] guard_observation:bool,#[serde(default, skip_serializing_if = "is_default")] mode:GamepadPulseMode},
        WhenNativeUiChanged {selector:Value,property:UiProperty},
        WhenGamepadButton {controller:Value,button:GamepadButton,pressed:bool},
        WhenGamepadConnection {controller:Value,connected:bool},
        WhenGamepadAxis {controller:Value,axis:GamepadAxis,threshold:Value,above:bool},
        NativeUiAction {selector: Value, action: UiAction, value: Value},
        InvokeBoundNativeButton { selector: Value, duration: Value, body: Vec<InstructionDto> },
        TouchGesture { gesture: TouchGestureKind, fingers: u8, x: Box<Value>, y: Box<Value>, end_x: Box<Value>, end_y: Box<Value>, duration: Box<Value>, span: Box<Value>, amount: Box<Value>, #[serde(default)] normalized: bool, #[serde(default)] monitor: u32 },
        TouchSequence { sequence: Box<Value>, #[serde(default)] normalized: bool, #[serde(default)] monitor: u32 },
        #[serde(alias = "StopMacro")] Stop { #[serde(default)] scope: StopScope },
        OpenApp { command: String, name: String, icon: Option<String>, #[serde(default)] launch: LaunchOptions },
        CloseApp { command: String, name: String, icon: Option<String> },
        AddToList { value: Value, name: String },
        DeleteOfList { index: Value, name: String },
        DeleteAllOfList { name: String },
        ShiftList { name: String, amount: Value },
        InsertIntoList { value: Value, index: Value, name: String },
        ReplaceItemOfList { index: Value, name: String, value: Value },
        ReverseList { name: String },
        If { condition: Value, body: Vec<InstructionDto> },
        IfElse { condition: Value, then_body: Vec<InstructionDto>, else_body: Vec<InstructionDto> },
        Repeat { count: Value, body: Vec<InstructionDto> },
        Forever { body: Vec<InstructionDto> },
        While { condition: Value, body: Vec<InstructionDto> },
        WriteFile { path: Value, text: Value, append: bool },
        HttpRequest { method: String, url: Value, body: Value, headers: Value, variable: String },
        Notify { title: Value, message: Value },
        RunWithin { duration: Value, body: Vec<InstructionDto> },
        TryCatch { body: Vec<InstructionDto>, catch_body: Vec<InstructionDto> },
        WhenWindow { pattern: Value, #[serde(default, skip_serializing_if = "String::is_empty")] by: String, focused: bool },
        Retry { count: Value, delay: Value, body: Vec<InstructionDto> },
        WindowAction { action: String, pattern: Value, #[serde(default = "match_by_title")] by: String },
        MoveWindow { pattern: Value, #[serde(default = "match_by_title")] by: String, resize: bool, x: Value, y: Value },
        RunMacro { target: Value, wait: bool },
        SetGlobal { name: Value, value: Value },
        ChangeGlobal { name: Value, by: Value },
        WaitUntil { condition: Value, #[serde(default, skip_serializing_if = "Option::is_none")] timeout: Option<Value>, #[serde(default, skip_serializing_if = "Option::is_none")] error_timeout: Option<Value> },
        FindImage { image: String, #[serde(default, skip_serializing_if = "Option::is_none")] tolerance: Option<Value>, x_variable: String, y_variable: String, #[serde(default, skip_serializing_if = "Option::is_none")] pick: Option<crate::macros::ImageMatch>, #[serde(default, skip_serializing_if = "Option::is_none")] region: Option<String>, #[serde(default, skip_serializing_if = "Option::is_none")] count_variable: Option<String> },
        ClickImage { image: String, #[serde(default, skip_serializing_if = "Option::is_none")] tolerance: Option<Value>, button: crate::input::types::MacroButton, #[serde(default, skip_serializing_if = "Option::is_none")] pick: Option<crate::macros::ImageMatch>, #[serde(default, skip_serializing_if = "Option::is_none")] region: Option<String> },
        WaitForImage { image: String, #[serde(default, skip_serializing_if = "Option::is_none")] tolerance: Option<Value>, appear: bool, #[serde(default, skip_serializing_if = "Option::is_none")] timeout: Option<Value>, #[serde(default, skip_serializing_if = "Option::is_none")] region: Option<String>, #[serde(default, skip_serializing_if = "Option::is_none")] error_timeout: Option<Value> },
        WhenTyped { text: Value, erase: bool, #[serde(default, skip_serializing_if = "std::ops::Not::not")] ignore_case: bool, #[serde(default, skip_serializing_if = "Option::is_none")] word: Option<crate::macros::TypedWord>, #[serde(default, skip_serializing_if = "Option::is_none")] only_when: Option<Value> },
        RemapKey { from: Value, to: Value, #[serde(default, skip_serializing_if = "Option::is_none")] only_when: Option<Value> },
        WaitForKey { key: Value, pressed: bool, #[serde(default, skip_serializing_if = "Option::is_none")] timeout: Option<Value> },
        WhenApp { pattern: Value, started: bool },
        WhenScreenLock { locked: bool },
        WithLock { name: Value, body: Vec<InstructionDto> },
        WithInputBlocked { body: Vec<InstructionDto> },
        SplitIntoList { text: Value, separator: Value, name: String },
        SetDictKey { name: String, key: Value, value: Value },
        DeleteDictKey { name: String, key: Value },
        ClearDict { name: String },
        DictFromJson { text: Value, name: String },
        ForEachItem { list: String, variable: String, body: Vec<InstructionDto> },
        ForEachKey { dict: String, variable: String, body: Vec<InstructionDto> },
        ForEachPart { text: Value, separator: Value, variable: String, body: Vec<InstructionDto> },
        ForEachFile { folder: Value, variable: String, body: Vec<InstructionDto> },
        WhenNetwork { connected: bool },
        WhenUsb { pattern: Value, connected: bool },
        AskText { prompt: Value, default: Value, name: String },
        AskYesNo { prompt: Value, name: String },
        AskChoice { prompt: Value, list: String, name: String },
        WhenWebhook { path: Value, variable: String },
        DetectObjectsInWindow { pattern: Value, by: String, detector: Value, label: Value, confidence: Value, sort: String, results_list: String, count_variable: String, #[serde(default)] region: String },
        ObserveWindow { pattern: Value, by: String, detector: Value, label: Value, confidence: Value, timeout: Value, max_age: Value, #[serde(default, skip_serializing_if = "Option::is_none")] max_detector_side: Option<Value>, #[serde(default, skip_serializing_if = "Option::is_none")] max_rate: Option<Value>, variable: String, #[serde(default)] region: String },
        WaitForDetection { pattern: Value, by: String, detector: Value, label: Value, confidence: Value, appear: bool, timeout: Value, #[serde(default)] region: String },
        AimStep { pattern: Value, by: String, target_x: Value, target_y: Value, gain: Value, max_step: Value, deadzone: Value },
        AimAtDetection { results_list: String, index: Value, gain: Value, max_step: Value, deadzone: Value, timeout: Value, settle_ms: Value, status_variable: String },
        BrowserOpen { url: Value, new_tab: bool },
        BrowserClick { selector: Value, #[serde(default, skip_serializing_if = "Option::is_none")] nth: Option<Value> },
        BrowserType { text: Value, selector: Value, #[serde(default, skip_serializing_if = "Option::is_none")] nth: Option<Value> },
        BrowserWaitFor { selector: Value, appear: bool, timeout: Value },
        CopyFile { path: Value, to: Value, move_file: bool },
        AskFile { prompt: Value, folder: bool, name: String },
        WaitForApp { pattern: Value, running: bool, #[serde(default, skip_serializing_if = "Option::is_none")] timeout: Option<Value> },
        SetMute { mode: crate::macros::MuteMode },
        PlaySound { path: Value, #[serde(default, skip_serializing_if = "std::ops::Not::not")] wait: bool },
        Power { action: crate::macros::PowerAction },
        FindColor { color: Value, #[serde(default, skip_serializing_if = "Option::is_none")] tolerance: Option<Value>, x_variable: String, y_variable: String, #[serde(default, skip_serializing_if = "Option::is_none")] region: Option<String> },
        WaitForClipboard { #[serde(default, skip_serializing_if = "Option::is_none")] timeout: Option<Value> },
        UseCoordinates { window: bool, pattern: Value, #[serde(default = "match_by_title")] by: String },
        InWindow { pattern: Value, #[serde(default = "match_by_title")] by: String, #[serde(default)] front: bool, #[serde(default)] or_front: bool, body: Vec<InstructionDto> },
        SetWindow { setting: crate::macros::WindowSetting, pattern: Value, #[serde(default = "match_by_title")] by: String, value: Value },
        ShowTooltip { text: Value, place: crate::macros::TooltipPlace, duration: Value },
        ShowMenu { list: String, name: String },
        ShowWindow { title: Value, body: Vec<InstructionDto> },
        OpenFormWindow { window: Value, title: Value, width: Value, height: Value, body: Vec<InstructionDto> },
        WindowLayout { layout: String, label: Value, key: String, columns: Value, body: Vec<InstructionDto>, #[serde(default = "empty_text")] size: Value, #[serde(default = "empty_text")] icon: Value, #[serde(default)] style: String },
        WindowDisplay { display: String, label: Value, data: Value, #[serde(default)] key: String, #[serde(default = "empty_text")] size: Value, #[serde(default)] tone: String, #[serde(default = "empty_text")] icon: Value },
        WindowInput { input: String, label: Value, name: String, options: Value, #[serde(default)] key: String, #[serde(default = "empty_text")] size: Value, #[serde(default = "empty_text")] icon: Value },
        WindowOnChange { name: String, body: Vec<InstructionDto> },
        SetFormWindowTitle { window: Value, title: Value },
        ResizeFormWindow { window: Value, width: Value, height: Value },
        SetFormComponent { window: Value, component: Value, property: String, state: Value },
        WindowTextBox { label: Value, name: String, #[serde(default)] key: String, #[serde(default = "empty_text")] size: Value },
        WindowCheckbox { label: Value, name: String, #[serde(default)] key: String, #[serde(default = "empty_text")] size: Value },
        WindowChoice { label: Value, list: String, name: String, #[serde(default)] key: String, #[serde(default = "empty_text")] size: Value },
        WindowButton { label: Value, close: bool, body: Vec<InstructionDto>, #[serde(default)] key: String, #[serde(default = "empty_text")] size: Value, #[serde(default = "empty_text")] icon: Value, #[serde(default)] variant: String },
        ReadKeys { name: String, end_keys: Value, #[serde(default, skip_serializing_if = "Option::is_none")] count: Option<Value>, #[serde(default, skip_serializing_if = "Option::is_none")] timeout: Option<Value> },
        BrowserScript { code: Value, variable: String },
    }
    custom {
        Text {
            text: Value,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            speed: Option<crate::input::types::TextSpeed>,
        },
        Key { key: Value, direction: String },
        WhenKey { key: Value, direction: String, #[serde(default, skip_serializing_if = "std::ops::Not::not")] block: bool, #[serde(default, skip_serializing_if = "std::ops::Not::not")] extra_keys: bool, #[serde(default, skip_serializing_if = "Option::is_none")] gesture: Option<crate::macros::KeyGesture>, #[serde(default, skip_serializing_if = "Option::is_none")] only_when: Option<Value> },
        Button { button: String, direction: String },
        MoveMouse { x: Value, y: Value, coordinate: String },
        Scroll { amount: Value, axis: String },
        CallBlock { block_id: String, args: Vec<Value> },
        BranchCallBlock { block_id: String, args: Vec<Value>, branches: Vec<Vec<InstructionDto>> },
        WhenMouseButton { button: String, pressed: bool, #[serde(default, skip_serializing_if = "Option::is_none")] modifiers: Option<Value>, #[serde(default, skip_serializing_if = "std::ops::Not::not")] block: bool, #[serde(default, skip_serializing_if = "Option::is_none")] only_when: Option<Value> },
        WhenSignal { #[serde(default)] expression: bool, name: Value },
        SendSignal { #[serde(default)] expression: bool, name: Value, wait: bool },
    }
    to_wire(ins, id) {
        InstructionKind::WhenKey { key, direction, block, extra_keys, gesture, only_when } => InstructionDto::WhenKey {
            id,
            key: key.clone(),
            direction: direction_to_str(direction).to_string(),
            block: *block,
            extra_keys: *extra_keys,
            gesture: gesture.clone(),
            only_when: only_when.clone(),
        },
        InstructionKind::CallBlock {
            block_id,
            args,
            branches,
        } if branches.is_empty() => InstructionDto::CallBlock {
            id,
            block_id: block_id.clone(),
            args: args.clone(),
        },
        InstructionKind::CallBlock {
            block_id,
            args,
            branches,
        } => InstructionDto::BranchCallBlock {
            id,
            block_id: block_id.clone(),
            args: args.clone(),
            branches: branches
                .iter()
                .map(|branch| branch.iter().map(instruction_to_dto).collect())
                .collect(),
        },
        InstructionKind::WhenMouseButton { button, pressed, modifiers, block, only_when } => InstructionDto::WhenMouseButton {
            id,
            button: get_mouse_button_names()[mouse_button_to_index(button)].to_string(),
            pressed: *pressed,
            modifiers: modifiers.clone(),
            block: *block,
            only_when: only_when.clone(),
        },
        InstructionKind::WhenSignal(name) => InstructionDto::WhenSignal { id, name: name.value.clone(), expression: name.expression },
        InstructionKind::SendSignal { name, wait } => InstructionDto::SendSignal { id, name: name.value.clone(), expression: name.expression, wait: *wait },
        InstructionKind::Token(token) => match token {
            InputToken::Text(t) => InstructionDto::Text {
                id,
                text: t.text.clone(),
                speed: t.speed.clone(),
            },
            InputToken::Key(k, d) => InstructionDto::Key {
                id,
                key: k.clone(),
                direction: direction_to_str(d).to_string(),
            },
            InputToken::Button(b, d) => InstructionDto::Button {
                id,
                button: get_mouse_button_names()[mouse_button_to_index(b)].to_string(),
                direction: direction_to_str(d).to_string(),
            },
            InputToken::MoveMouse(x, y, coord) => InstructionDto::MoveMouse {
                id,
                x: x.clone(),
                y: y.clone(),
                coordinate: coordinate_to_str(coord).to_string(),
            },
            InputToken::Scroll(amt, axis) => InstructionDto::Scroll {
                id,
                amount: amt.clone(),
                axis: axis_to_str(axis).to_string(),
            },
            InputToken::Raw(_, _) => InstructionDto::Comment {
                id,
                comment: "(raw keycode)".to_string(),
            },
        },
    }
    from_wire(dto) {
        InstructionDto::Text { id, text, speed } => (
            id,
            InstructionKind::Token(InputToken::Text(TextToken {
                text: text.clone(),
                speed: speed.clone(),
            })),
        ),
        InstructionDto::Key { id, key, direction } => (
            id,
            InstructionKind::Token(InputToken::Key(key.clone(), str_to_direction(direction))),
        ),
        InstructionDto::WhenKey { id, key, direction, block, extra_keys, gesture, only_when } => (
            id,
            InstructionKind::WhenKey {
                key: key.clone(),
                direction: str_to_direction(direction),
                block: *block,
                extra_keys: *extra_keys,
                gesture: gesture.clone(),
                only_when: only_when.clone(),
            },
        ),
        InstructionDto::Button {
            id,
            button,
            direction,
        } => {
            let names = get_mouse_button_names();
            let idx = names
                .iter()
                .position(|&n| n == button.as_str())
                .unwrap_or(0);
            (
                id,
                InstructionKind::Token(InputToken::Button(
                    index_to_mouse_button(idx),
                    str_to_direction(direction),
                )),
            )
        },
        InstructionDto::MoveMouse {
            id,
            x,
            y,
            coordinate,
        } => (
            id,
            InstructionKind::Token(InputToken::MoveMouse(
                x.clone(),
                y.clone(),
                str_to_coordinate(coordinate),
            )),
        ),
        InstructionDto::Scroll { id, amount, axis } => (
            id,
            InstructionKind::Token(InputToken::Scroll(amount.clone(), str_to_axis(axis))),
        ),
        InstructionDto::CallBlock { id, block_id, args } => (
            id,
            InstructionKind::CallBlock {
                block_id: block_id.clone(),
                args: args.clone(),
                branches: Vec::new(),
            },
        ),
        InstructionDto::BranchCallBlock {
            id,
            block_id,
            args,
            branches,
        } => (
            id,
            InstructionKind::CallBlock {
                block_id: block_id.clone(),
                args: args.clone(),
                branches: branches
                    .iter()
                    .map(|branch| branch.iter().filter_map(dto_to_instruction).collect())
                    .collect(),
            },
        ),
        InstructionDto::WhenMouseButton { id, button, pressed, modifiers, block, only_when } => {
            let index = get_mouse_button_names().iter().position(|&n| n == button.as_str())?;
            (
                id,
                InstructionKind::WhenMouseButton {
                    button: index_to_mouse_button(index),
                    pressed: *pressed,
                    modifiers: modifiers.clone(),
                    block: *block,
                    only_when: only_when.clone(),
                },
            )
        },
        InstructionDto::WhenSignal { id, name, expression } => (id, InstructionKind::WhenSignal(crate::macros::SignalName::new(name.clone(), *expression))),
        InstructionDto::SendSignal { id, name, expression, wait } => (id, InstructionKind::SendSignal { name: crate::macros::SignalName::new(name.clone(), *expression), wait: *wait }),
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct InvalidFieldDto {
    pub location: ValueLocation,
    pub text: String,
}

pub fn direction_to_str(d: &Direction) -> &'static str {
    match d {
        Direction::Click => "Click",
        Direction::Press => "Press",
        Direction::Release => "Release",
    }
}

pub fn str_to_direction(s: &str) -> Direction {
    match s {
        "Press" => Direction::Press,
        "Release" => Direction::Release,
        _ => Direction::Click,
    }
}

pub fn coordinate_to_str(c: &Coordinate) -> &'static str {
    match c {
        Coordinate::Abs => "Absolute",
        Coordinate::Rel => "Relative",
    }
}

pub fn str_to_coordinate(s: &str) -> Coordinate {
    match s {
        "Relative" => Coordinate::Rel,
        _ => Coordinate::Abs,
    }
}

pub fn axis_to_str(a: &Axis) -> &'static str {
    match a {
        Axis::Vertical => "Vertical",
        Axis::Horizontal => "Horizontal",
    }
}

pub fn str_to_axis(s: &str) -> Axis {
    match s {
        "Horizontal" => Axis::Horizontal,
        _ => Axis::Vertical,
    }
}

pub(super) fn default_schedule_time() -> Value {
    Value::text("09:00")
}

pub(super) fn match_by_title() -> String {
    "Title".into()
}
