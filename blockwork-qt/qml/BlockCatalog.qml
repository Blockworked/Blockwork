import QtQuick
import com.blockworked.Blockstitch 1.0
import com.blockworked.Blockstitch 1.0 as Stitch
import com.blockworked.Blockwork 1.0 as Bw

// Blockwork's block vocabulary, in one place. The palette sections list
// every block once and give it its category; the rest is what blockstitch
// needs to draw and create them: fresh blocks' defaults, the reporters'
// result types and arities, dropdown options and the rows, operators, icons
// and prefabs handed to BlockRegistry. Help texts live in BlockHelp.qml.
//
// Adding a block or a reporter: see CONTRIBUTING.md, which lists every place
// (tests/wire_blocks.rs checks most of them against each other).
QtObject {
    id: catalog
    // The EditorPage these blocks are for: its macro, state and dialogs.
    required property Item page
    readonly property BlockHelp help: BlockHelp {}

    function numberValue(n) { return { kind: "Number", value: n }; }
    // "Save · Text Editor" for a selector, in either of its spellings.
    function nativeUiLabel(text) {
        text = String(text || "");
        let selector = {};
        try { selector = JSON.parse(text) || {}; }
        catch (e) {
            for (const part of text.split(";")) {
                const at = part.indexOf("=");
                if (at > 0) selector[part.slice(0, at).trim()] = part.slice(at + 1).trim();
            }
        }
        const what = selector.name || selector.id || selector.role;
        if (!what) return text ? (text.length > 90 ? text.slice(0, 90) + "…" : text) : qsTr("Choose element");
        const where = selector.app || selector.window || qsTr("focused window");
        const label = what + " · " + where;
        return label.length > 90 ? label.slice(0, 90) + "…" : label;
    }
    function textValue(t) { return { kind: "Text", value: t }; }
    function firstGlobalName() { return (page.appState.globals || []).length ? page.appState.globals[0].name : ""; }
    // A fresh block of this type: its prefab from register(), else
    // blockstitch's defaults for the shared control, variable and list blocks.
    function defaultInstruction(type) {
        const fresh = BlockRegistry.prefab(type) || page.sharedPrefab(type);
        fresh.id = BlockRegistry.newId();
        return fresh;
    }
    readonly property var listInstructionTypes: ["AddToList", "DeleteOfList", "DeleteAllOfList", "ShiftList", "InsertIntoList", "ReplaceItemOfList", "ReverseList", "SplitIntoList"]
    readonly property var dictInstructionTypes: ["SetDictKey", "DeleteDictKey", "ClearDict", "DictFromJson"]

    // Blockwork's reporters as blockstitch-core describes them (arity, slot
    // types, defaults), for BlockRegistry.freshValue.
    // BEGIN GENERATED operator descriptors (blockwork-core tests/operator_descriptors.rs; BLESS=1 rewrites)
    readonly property var hostDescriptors: [
        {"kind":"NativeUiExists","op":"NativeUiExists","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"scope=Focused;name=Save;role=push button"}}],"host":true},
        {"kind":"NativeUiEnabled","op":"NativeUiEnabled","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"scope=Focused;name=Save;role=push button"}}],"host":true},
        {"kind":"NativeUiText","op":"NativeUiText","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"scope=Focused;name=Save;role=push button"}}],"host":true},
        {"kind":"NativeUiValue","op":"NativeUiValue","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"scope=Focused;name=Save;role=push button"}}],"host":true},
        {"kind":"GamepadConnected","op":"GamepadConnected","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":""}}],"host":true},
        {"kind":"GamepadButtonDown","op":"GamepadButtonDown","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":"South"}}],"host":true},
        {"kind":"GamepadAxisValue","op":"GamepadAxisValue","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":"LeftX"}}],"host":true},
        {"kind":"BatteryPercentage","op":"BatteryPercentage","arity":0,"args":[],"host":true},
        {"kind":"PluggedIn","op":"PluggedIn","arity":0,"args":[],"host":true},
        {"kind":"ClipboardText","op":"ClipboardText","arity":0,"args":[],"host":true},
        {"kind":"ClipboardHasImage","op":"ClipboardHasImage","arity":0,"args":[],"host":true},
        {"kind":"ClipboardHasFiles","op":"ClipboardHasFiles","arity":0,"args":[],"host":true},
        {"kind":"ReadFile","op":"ReadFile","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"~/notes.txt"}}],"host":true},
        {"kind":"FileExists","op":"FileExists","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"~/notes.txt"}}],"host":true},
        {"kind":"ListDirectory","op":"ListDirectory","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"~"}}],"host":true},
        {"kind":"FileInfo","op":"FileInfo","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"size"}},{"type":"text","default":{"kind":"Text","value":"~/notes.txt"}}],"host":true},
        {"kind":"HttpGet","op":"HttpGet","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"https://example.com"}}],"host":true},
        {"kind":"JsonGet","op":"JsonGet","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"name"}},{"type":"text","default":{"kind":"Text","value":"{\"name\": \"Blockwork\"}"}}],"host":true},
        {"kind":"ShellOutput","op":"ShellOutput","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"echo hello"}}],"host":true},
        {"kind":"ShellSucceeded","op":"ShellSucceeded","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"true"}}],"host":true},
        {"kind":"CommandExitCode","op":"CommandExitCode","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"true"}}],"host":true},
        {"kind":"ActiveWindowTitle","op":"ActiveWindowTitle","arity":0,"args":[],"host":true},
        {"kind":"ActiveWindowApp","op":"ActiveWindowApp","arity":0,"args":[],"host":true},
        {"kind":"FormWindowOpen","op":"FormWindowOpen","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"my-window"}}],"host":true},
        {"kind":"WindowExists","op":"WindowExists","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"Firefox"}}],"host":true},
        {"kind":"WindowInfo","op":"WindowInfo","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"Firefox"}},{"type":"text","default":{"kind":"Text","value":"center x"}}],"host":true},
        {"kind":"Detection","op":"Detection","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"center x"}},{"type":"text","default":{"kind":"Op","op":"ListItem","args":[{"kind":"Number","value":1.0},{"kind":"Text","value":"detections"}],"saved":{"kind":"Number","value":0.0}}}],"host":true},
        {"kind":"DetectionRecords","op":"DetectionRecords","arity":1,"args":[{"type":"text","default":{"kind":"Op","op":"ListAsJson","args":[{"kind":"Text","value":"detections"}],"saved":{"kind":"Number","value":0.0}}}],"host":true},
        {"kind":"MacroRunning","op":"MacroRunning","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":""}}],"host":true},
        {"kind":"GlobalVariable","op":"GlobalVariable","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":""}}],"host":true},
        {"kind":"PixelColor","op":"PixelColor","arity":2,"args":[{"type":"number","default":{"kind":"Number","value":100.0}},{"type":"number","default":{"kind":"Number","value":100.0}}],"host":true},
        {"kind":"AverageColor","op":"AverageColor","arity":4,"args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":100.0}},{"type":"number","default":{"kind":"Number","value":100.0}}],"host":true},
        {"kind":"ColorsMatch","op":"ColorsMatch","arity":3,"args":[{"type":"text","default":{"kind":"Text","value":"#ffffff"}},{"type":"text","default":{"kind":"Text","value":"#fafafa"}},{"type":"number","default":{"kind":"Number","value":10.0}}],"host":true},
        {"kind":"ScreenText","op":"ScreenText","arity":4,"args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":400.0}},{"type":"number","default":{"kind":"Number","value":100.0}}],"host":true},
        {"kind":"MousePosition","op":"MousePosition","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"x"}}],"host":true},
        {"kind":"KeyHeld","op":"KeyHeld","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"Shift"}}],"host":true},
        {"kind":"ScreenSize","op":"ScreenSize","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"width"}}],"host":true},
        {"kind":"MonitorCount","op":"MonitorCount","arity":0,"args":[],"host":true},
        {"kind":"MonitorInfo","op":"MonitorInfo","arity":2,"args":[{"type":"number","default":{"kind":"Number","value":1.0}},{"type":"text","default":{"kind":"Text","value":"width"}}],"host":true},
        {"kind":"AppRunning","op":"AppRunning","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"firefox"}}],"host":true},
        {"kind":"WindowList","op":"WindowList","arity":0,"args":[],"host":true},
        {"kind":"WindowPid","op":"WindowPid","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"Firefox"}}],"host":true},
        {"kind":"AppPid","op":"AppPid","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"firefox"}}],"host":true},
        {"kind":"SystemInfo","op":"SystemInfo","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"user name"}}],"host":true},
        {"kind":"EnvVar","op":"EnvVar","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"HOME"}}],"host":true},
        {"kind":"Volume","op":"Volume","arity":0,"args":[],"host":true},
        {"kind":"Muted","op":"Muted","arity":0,"args":[],"host":true},
        {"kind":"IdleSeconds","op":"IdleSeconds","arity":0,"args":[],"host":true},
        {"kind":"ScreenLocked","op":"ScreenLocked","arity":0,"args":[],"host":true},
        {"kind":"NetworkConnected","op":"NetworkConnected","arity":0,"args":[],"host":true},
        {"kind":"UsbConnected","op":"UsbConnected","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":""}}],"host":true},
        {"kind":"Secret","op":"Secret","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"api token"}}],"host":true},
        {"kind":"BrowserConnected","op":"BrowserConnected","arity":0,"args":[],"host":true},
        {"kind":"PageUrl","op":"PageUrl","arity":0,"args":[],"host":true},
        {"kind":"PageTitle","op":"PageTitle","arity":0,"args":[],"host":true},
        {"kind":"ElementText","op":"ElementText","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"h1"}}],"host":true},
        {"kind":"ElementExists","op":"ElementExists","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"text=Sign in"}}],"host":true},
        {"kind":"ElementCount","op":"ElementCount","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"button"}}],"host":true},
        {"kind":"TextCheck","op":"TextCheck","arity":3,"args":[{"type":"text","default":{"kind":"Text","value":"hello world"}},{"type":"text","default":{"kind":"Text","value":"contains"}},{"type":"text","default":{"kind":"Text","value":"world"}}],"host":true},
        {"kind":"TextReplace","op":"TextReplace","arity":3,"args":[{"type":"text","default":{"kind":"Text","value":"world"}},{"type":"text","default":{"kind":"Text","value":"hello world"}},{"type":"text","default":{"kind":"Text","value":"there"}}],"host":true},
        {"kind":"RegexReplace","op":"RegexReplace","arity":3,"args":[{"type":"text","default":{"kind":"Text","value":"[0-9]+"}},{"type":"text","default":{"kind":"Text","value":"order 1234"}},{"type":"text","default":{"kind":"Text","value":"#"}}],"host":true},
        {"kind":"RegexFind","op":"RegexFind","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"[0-9]+"}},{"type":"text","default":{"kind":"Text","value":"order 1234"}}],"host":true},
        {"kind":"SplitPart","op":"SplitPart","arity":3,"args":[{"type":"number","default":{"kind":"Number","value":1.0}},{"type":"text","default":{"kind":"Text","value":"a,b,c"}},{"type":"text","default":{"kind":"Text","value":","}}],"host":true},
        {"kind":"SplitCount","op":"SplitCount","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"a,b,c"}},{"type":"text","default":{"kind":"Text","value":","}}],"host":true},
        {"kind":"Substring","op":"Substring","arity":3,"args":[{"type":"number","default":{"kind":"Number","value":1.0}},{"type":"number","default":{"kind":"Number","value":3.0}},{"type":"text","default":{"kind":"Text","value":"hello"}}],"host":true},
        {"kind":"Trim","op":"Trim","arity":1,"args":[{"type":"text","default":{"kind":"Text","value":"  hello  "}}],"host":true},
        {"kind":"FormatNumber","op":"FormatNumber","arity":2,"args":[{"type":"number","default":{"kind":"Number","value":12.3456}},{"type":"number","default":{"kind":"Number","value":2.0}}],"host":true},
        {"kind":"Timestamp","op":"Timestamp","arity":0,"args":[],"host":true},
        {"kind":"FormatDate","op":"FormatDate","arity":2,"args":[{"type":"text","default":{"kind":"Op","op":"Timestamp","args":[],"saved":{"kind":"Number","value":0.0}}},{"type":"text","default":{"kind":"Text","value":"%Y-%m-%d %H:%M"}}],"host":true},
        {"kind":"ParseDate","op":"ParseDate","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"2026-01-31 09:00"}},{"type":"text","default":{"kind":"Text","value":""}}],"host":true},
        {"kind":"DatePart","op":"DatePart","arity":2,"args":[{"type":"text","default":{"kind":"Text","value":"day"}},{"type":"text","default":{"kind":"Op","op":"Timestamp","args":[],"saved":{"kind":"Number","value":0.0}}}],"host":true},
        {"kind":"LastError","op":"LastError","arity":0,"args":[],"host":true}
    ]
    // END GENERATED operator descriptors
    // Blockwork's reporters for the palette: [op, result, arity, args?], from
    // operatorRows() and the generated descriptors. A fresh one takes
    // hostDescriptors' defaults unless it gives its own args.
    readonly property var extraOperators: {
        const rows = operatorRows();
        return Object.keys(rows).map(op => {
            const descriptor = hostDescriptors.find(d => d.op === op);
            const spec = [op, rows[op].result, descriptor ? descriptor.arity : 0];
            if (op === "GlobalVariable") spec.push([textValue(firstGlobalName())]);
            return spec;
        });
    }
    // Blockwork's reporters: label pieces and result type, by operator. The
    // palette list above and BlockRegistry both come from this one table.
    readonly property var gamepadButtonOptions: ["South", "East", "North", "West", "LeftShoulder", "RightShoulder", "LeftStick", "RightStick", "Select", "Start", "Mode", "DPadUp", "DPadDown", "DPadLeft", "DPadRight"].map(name => ({value: name,label: name}))
    readonly property var gamepadAxisOptions: ["LeftX", "LeftY", "RightX", "RightY", "LeftTrigger", "RightTrigger"].map(name => ({value: name,label: name}))
    function operatorRows() {
        const windowPicker = { index: 0, action: "pickWindow", icon: "scan" };
        return {
            GamepadConnected: {prefix: qsTr("controller"), suffix: qsTr("connected?"), result: "bool", pickArg: {index: 0, action: "pickController", icon: "gamepad-2"}},
            GamepadButtonDown: {prefix: qsTr("controller"), infix: qsTr("button pressed"), result: "bool", enumArg: {index: 1, options: gamepadButtonOptions}, pickArg: {index: 0, action: "pickController", icon: "gamepad-2"}},
            GamepadAxisValue: {prefix: qsTr("controller"), infix: qsTr("axis"), result: "number", enumArg: {index: 1, options: gamepadAxisOptions}, pickArg: {index: 0, action: "pickController", icon: "gamepad-2"}},
            NativeUiExists: {prefix: qsTr("native element"), suffix: qsTr("exists?"), result: "bool", pickArg: {index: 0, action: "pickNativeUi", icon: "scan"}},
            NativeUiEnabled: {prefix: qsTr("native element"), suffix: qsTr("enabled?"), result: "bool", pickArg: {index: 0, action: "pickNativeUi", icon: "scan"}},
            NativeUiText: {prefix: qsTr("text of native element"), result: "text", pickArg: {index: 0, action: "pickNativeUi", icon: "scan"}},
            NativeUiValue: {prefix: qsTr("value of native element"), result: "number", pickArg: {index: 0, action: "pickNativeUi", icon: "scan"}},
            BatteryPercentage: { prefix: qsTr("battery percentage"), result: "number" }, PluggedIn: { prefix: qsTr("plugged in?"), result: "bool" },
            ClipboardText: { prefix: qsTr("clipboard text"), result: "text" }, ClipboardHasImage: { prefix: qsTr("clipboard has image"), result: "bool" },
            ClipboardHasFiles: { prefix: qsTr("clipboard has files"), result: "bool" },
            ReadFile: { prefix: qsTr("contents of file"), result: "text" }, FileExists: { prefix: qsTr("file"), suffix: qsTr("exists?"), result: "bool" },
            ListDirectory: { prefix: qsTr("files in folder"), result: "text" },
            FileInfo: { infix: qsTr("of file"), result: "number",
                enumArg: { index: 0, options: choices([["size", qsTr("size in bytes")], ["modified", qsTr("time changed")]]) } }, HttpGet: { prefix: qsTr("fetch"), result: "text" },
            JsonGet: { prefix: qsTr("get"), infix: qsTr("from JSON"), result: "text" },
            ShellOutput: { prefix: qsTr("output of command"), result: "text" }, ShellSucceeded: { prefix: qsTr("command"), suffix: qsTr("succeeds?"), result: "bool" },
            CommandExitCode: { prefix: qsTr("exit code of command"), result: "number" },
            ActiveWindowTitle: { prefix: qsTr("active window title"), result: "text" }, ActiveWindowApp: { prefix: qsTr("active app"), result: "text" },
            FormWindowOpen: { prefix: qsTr("form window"), suffix: qsTr("is open?"), result: "bool" },
            WindowExists: { prefix: qsTr("window"), suffix: qsTr("exists?"), result: "bool", pickArg: windowPicker },
            WindowList: { prefix: qsTr("window titles"), result: "text" },
            WindowPid: { prefix: qsTr("process ID of window"), result: "number", pickArg: windowPicker },
            LastError: { prefix: qsTr("error message"), result: "text" },
            MacroRunning: { prefix: qsTr("macro"), suffix: qsTr("is running?"), result: "bool" },
            GlobalVariable: { prefix: qsTr("global"), result: "text", enumArg: { index: 0, options: () => page.globalChoices() } },
            PixelColor: { prefix: qsTr("color at x"), infix: [qsTr("y")], result: "text",
                pickOp: { action: "pickScreenPoint", icon: "crosshair", tip: qsTr("Click a point on screen") } },
            AverageColor: { prefix: qsTr("average color at x"), infix: [qsTr("y"), qsTr("width"), qsTr("height")], result: "text",
                pickOp: { action: "pickScreenRegion", icon: "square-dashed", tip: qsTr("Drag out a region on screen") } },
            ColorsMatch: { infix: [qsTr("matches"), qsTr("within")], suffix: "%", result: "bool" },
            ScreenText: { prefix: qsTr("text on screen at x"), infix: [qsTr("y"), qsTr("width"), qsTr("height")], result: "text",
                pickOp: { action: "pickScreenRegion", icon: "square-dashed", tip: qsTr("Drag out a region on screen") } },
            KeyHeld: { prefix: qsTr("key"), suffix: qsTr("held?"), result: "bool", keyArg: { index: 0 } },
            MousePosition: { prefix: qsTr("mouse"), result: "number", enumArg: { index: 0, options: [{ value: "x", label: qsTr("x") }, { value: "y", label: qsTr("y") }] } },
            ScreenSize: { prefix: qsTr("screen"), result: "number", enumArg: { index: 0, options: [{ value: "width", label: qsTr("width") }, { value: "height", label: qsTr("height") }] } },
            MonitorCount: { prefix: qsTr("number of monitors"), result: "number" },
            MonitorInfo: { prefix: qsTr("monitor"), result: "number",
                enumArg: { index: 1, options: choices([["x", qsTr("x")], ["y", qsTr("y")], ["width", qsTr("width")], ["height", qsTr("height")]]) } },
            WindowInfo: { prefix: qsTr("window"), result: "number", pickArg: windowPicker,
                enumArg: { index: 1, options: choices([["x", qsTr("x")], ["y", qsTr("y")], ["width", qsTr("width")], ["height", qsTr("height")], ["center x", qsTr("center x")], ["center y", qsTr("center y")]]) } },
            Detection: { infix: qsTr("of detection"), result: "text",
                enumArg: { index: 0, options: choices([["center x", qsTr("center x")], ["center y", qsTr("center y")], ["x", qsTr("x")], ["y", qsTr("y")], ["width", qsTr("width")], ["height", qsTr("height")], ["score", qsTr("score")], ["label", qsTr("label")], ["id", qsTr("id")], ["record", qsTr("record")]]) } },
            DetectionRecords: { prefix: qsTr("detection records from"), result: "text" },
            AppRunning: { prefix: qsTr("app"), suffix: qsTr("is running?"), result: "bool", pickArg: { index: 0, action: "pickRunningApp", icon: "app-window" } },
            AppPid: { prefix: qsTr("process ID of app"), result: "number", pickArg: { index: 0, action: "pickRunningApp", icon: "app-window" } },
            SystemInfo: { prefix: qsTr("computer"), result: "text",
                enumArg: { index: 0, options: choices([["user name", qsTr("user name")], ["computer name", qsTr("name")], ["system", qsTr("system")],
                    ["system version", qsTr("system version")], ["home folder", qsTr("home folder")], ["display scale", qsTr("display scale")]]) } },
            EnvVar: { prefix: qsTr("environment variable"), result: "text" },
            Volume: { prefix: qsTr("volume"), result: "number" },
            Muted: { prefix: qsTr("sound muted?"), result: "bool" },
            IdleSeconds: { prefix: qsTr("seconds idle"), result: "number" },
            ScreenLocked: { prefix: qsTr("screen is locked?"), result: "bool" },
            NetworkConnected: { prefix: qsTr("online?"), result: "bool" },
            UsbConnected: { prefix: qsTr("USB device"), suffix: qsTr("plugged in?"), result: "bool", pickArg: { index: 0, action: "pickUsb", icon: "list" } },
            Secret: { prefix: qsTr("secret"), result: "text", enumArg: { index: 0, options: () => {
                const names = page.appState.secret_names || [];
                return names.length ? names.map(n => ({ value: n, label: n })) : [{ value: "", label: qsTr("(add one in Settings)") }];
            } } },
            TextCheck: { infix: ["", ""], suffix: "?", result: "bool",
                enumArg: { index: 1, options: choices([["contains", qsTr("contains")], ["starts with", qsTr("starts with")], ["ends with", qsTr("ends with")], ["matches regex", qsTr("matches regex")]]) } },
            TextReplace: { prefix: qsTr("replace"), infix: [qsTr("in"), qsTr("with")], result: "text" },
            RegexReplace: { prefix: qsTr("replace regex"), infix: [qsTr("in"), qsTr("with")], result: "text" },
            RegexFind: { prefix: qsTr("match of regex"), infix: qsTr("in"), result: "text" },
            SplitPart: { prefix: qsTr("part"), infix: [qsTr("of"), qsTr("split by")], result: "text" },
            SplitCount: { prefix: qsTr("number of parts in"), infix: qsTr("split by"), result: "number" },
            Substring: { prefix: qsTr("letters"), infix: [qsTr("to"), qsTr("of")], result: "text" },
            Trim: { prefix: qsTr("trim"), result: "text" },
            FormatNumber: { infix: qsTr("with"), suffix: qsTr("decimals"), result: "text" },
            Timestamp: { prefix: qsTr("timestamp now"), result: "number" },
            FormatDate: { prefix: qsTr("date of"), infix: qsTr("as"), result: "text" },
            ParseDate: { prefix: qsTr("timestamp of"), infix: qsTr("in format"), result: "number" },
            DatePart: { infix: qsTr("of"), result: "number",
                enumArg: { index: 0, options: choices([["year", qsTr("year")], ["month", qsTr("month")], ["day", qsTr("day")], ["hour", qsTr("hour")], ["minute", qsTr("minute")], ["second", qsTr("second")], ["weekday", qsTr("weekday")]]) } },
            BrowserConnected: { prefix: qsTr("browser connected?"), result: "bool" },
            PageUrl: { prefix: qsTr("page address"), result: "text" }, PageTitle: { prefix: qsTr("page title"), result: "text" },
            ElementText: { prefix: qsTr("text of element"), result: "text" },
            ElementExists: { prefix: qsTr("element"), suffix: qsTr("exists?"), result: "bool" },
            ElementCount: { prefix: qsTr("number of elements matching"), result: "number" }
        };
    }
    // The palette's sections, in order. Statements come before reporters,
    // except where a section holds data: there the reporter comes first.
    readonly property var paletteSections: [
        { category: "events", title: qsTr("Start"), items: ["WhenRan", "WhenTrayItem", "WhenSystemStarts", "WhenSignal", "WhenWebhook"] },
        { category: "events", title: qsTr("Keyboard and mouse"), items: ["WhenKey", "RemapKey", "WhenTyped", "WhenMouseButton"] },
        { category: "events", title: qsTr("Controllers"), items: ["WhenGamepadButton", "WhenGamepadConnection", "WhenGamepadAxis"] },
        { category: "events", title: qsTr("Time"), items: ["WhenTime", "WhenAt", "WhenCron", "WhenIdle"] },
        { category: "events", title: qsTr("Apps and windows"), items: ["WhenApp", "WhenWindow"] },
        { category: "events", title: qsTr("Files and clipboard"), items: ["WhenFileChanged", "WhenClipboardChanged"] },
        { category: "events", title: qsTr("Computer"), items: ["WhenPowerPluggedIn", "WhenPowerUnplugged", "WhenBatteryDischargedTo", "WhenBatteryChargedTo",
            "WhenScreenLock", "WhenNetwork", "WhenUsb"] },
        { category: "input", title: qsTr("Keyboard"), items: ["Text", "PasteText", "Key", "KeyHeld", "WaitForKey", "ReadKeys"] },
        { category: "input", title: qsTr("Blocking input"), items: ["WithInputBlocked"] },
        { category: "input", title: qsTr("Controller input"), items: ["GamepadConnected", "GamepadButtonDown", "GamepadAxisValue", "GamepadButton", "GamepadButtonPulse", "GamepadStick", "GamepadStickPulse", "GamepadSteer", "GamepadTrigger", "GamepadTriggerPulse", "ResetGamepad"] },
        { category: "system", title: qsTr("Native UI"), items: ["WhenNativeUiChanged", "NativeUiAction", "NativeUiExists", "NativeUiEnabled", "NativeUiText", "NativeUiValue"] },
        { category: "input", title: qsTr("Touch"), items: ["TouchGesture", "TouchSequence"] },
        { category: "input", title: qsTr("Mouse"), items: ["Button", "MoveMouse", "Scroll", "MousePosition"] },
        { category: "control", title: qsTr("Waiting"), items: ["Wait", "WaitUntil", "RunWithin"] },
        { category: "control", title: qsTr("Conditions"), items: ["If", "IfElse"] },
        { category: "control", title: qsTr("Loops"), items: ["Repeat", "Forever", "While", "ForEachItem", "ForEachKey", "ForEachPart",
            "ForEachFile", "EscapeLoop", "ContinueLoop"] },
        { category: "control", title: qsTr("Errors"), items: ["TryCatch", "Retry", "ThrowError", "LastError"] },
        { category: "control", title: qsTr("Stopping"), items: ["Stop", "Return"] },
        { category: "control", title: qsTr("Other macros"), items: ["RunMacro", "StopMacroNamed", "MacroRunning"] },
        { category: "control", title: qsTr("Signals and locks"), items: ["SendSignal", "WithLock"] },
        { category: "data", title: qsTr("Variables"), action: "makeVariable", items: ["@variables", "SetVariable", "ChangeVariable"] },
        { category: "data", title: qsTr("Global variables"), action: "makeGlobal", actionText: qsTr("Make a Global"), items: ["GlobalVariable", "SetGlobal", "ChangeGlobal"] },
        { category: "data", title: qsTr("Lists"), action: "makeList", items: ["@lists", "ListItem", "ListItemNumber", "ListAmount", "ListLength",
            "ListContains", "ListItemExists", "ListIsEmpty", "ListAsJson", "AddToList", "DeleteOfList", "DeleteAllOfList", "ShiftList",
            "InsertIntoList", "ReplaceItemOfList", "ReverseList", "SplitIntoList"] },
        { category: "data", title: qsTr("Dicts"), action: "makeDict", items: ["@dicts", "DictValue", "DictHasKey", "DictSize", "DictKeys",
            "DictAsJson", "DictIsEmpty", "SetDictKey", "DeleteDictKey", "ClearDict", "DictFromJson"] },
        { category: "data", title: qsTr("Secrets"), items: ["Secret"] },
        { category: "operators", title: qsTr("Math"), items: ["Add", "Sub", "Mul", "Div", "Mod", "Round", "Math", "Random", "FormatNumber"] },
        { category: "operators", title: qsTr("Text"), items: ["Join", "Join3", "NewLine", "Tab", "Length", "LetterOf", "IndexOf", "LastIndexOf",
            "Substring", "Case", "Trim", "TextCheck", "TextReplace", "SplitPart", "SplitCount", "RegexFind", "RegexReplace"] },
        { category: "operators", title: qsTr("Comparisons and logic"), items: ["Eq", "Neq", "Gt", "Lt", "Gte", "Lte", "And", "Or", "Not", "True", "False"] },
        { category: "operators", title: qsTr("Dates and times"), items: ["CurrentTime", "Timestamp", "FormatDate", "ParseDate", "DatePart"] },
        { category: "system", title: qsTr("Apps and commands"), items: ["OpenApp", "CloseApp", "Command", "CommandWait", "AppRunning",
            "WaitForApp", "AppPid", "KillProcess", "ShellOutput", "ShellSucceeded", "CommandExitCode"] },
        { category: "system", title: qsTr("Windows"), items: ["WindowAction", "MoveWindow", "SetWindow", "UseCoordinates", "InWindow", "ActiveWindowTitle", "ActiveWindowApp", "WindowExists",
            "WindowInfo", "WindowList", "WindowPid"] },
        { category: "system", title: qsTr("Clipboard"), items: ["ClipboardText", "ClipboardHasImage", "ClipboardHasFiles", "SetClipboard",
            "WaitForClipboard", "SaveClipboard", "RestoreClipboard"] },
        { category: "system", title: qsTr("Files"), items: ["WriteFile", "ReadFile", "FileExists", "ListDirectory", "CopyFile", "DeleteFile", "MakeFolder", "FileInfo"] },
        { category: "system", title: qsTr("Web"), items: ["HttpRequest", "HttpGet", "JsonGet"] },
        { category: "system", title: qsTr("Messages and dialogs"), items: ["Notify", "ShowMessage", "ShowTooltip", "AskText", "AskYesNo", "AskChoice", "AskFile", "ShowMenu", "Log"] },
        { category: "system", title: qsTr("Your own windows"), items: ["ShowWindow", "WindowTextBox", "WindowCheckbox", "WindowChoice", "WindowButton", "WindowNote",
            "WindowLayout", "WindowDisplay", "WindowInput", "WindowOnChange"] },
        { category: "system", title: qsTr("Manage form windows"), items: ["OpenFormWindow", "FormWindowOpen", "CloseFormWindow",
            "WaitForFormWindow", "SetFormWindowTitle", "ResizeFormWindow", "SetFormComponent"] },
        { category: "system", title: qsTr("Computer"), items: ["PluggedIn", "BatteryPercentage", "IdleSeconds", "ScreenLocked", "NetworkConnected", "UsbConnected",
            "SystemInfo", "EnvVar", "Power"] },
        { category: "system", title: qsTr("Sound"), items: ["SetVolume", "SetMute", "PlaySound", "Volume", "Muted"] },
        { category: "screen", title: qsTr("Images"), items: ["FindImage", "ClickImage", "WaitForImage"] },
        { category: "screen", title: qsTr("Colors and text"), items: ["PixelColor", "AverageColor", "ColorsMatch", "FindColor", "ScreenText"] },
        { category: "screen", title: qsTr("Monitors"), items: ["ScreenSize", "MonitorCount", "MonitorInfo"] },
        { category: "screen", title: qsTr("Object detection"), items: ["DetectObjectsInWindow", "ObserveWindow", "WaitForDetection", "Detection", "DetectionRecords", "AimStep", "AimAtDetection"] },
        { category: "browser", title: qsTr("Tabs"), items: ["BrowserOpen", "BrowserConnected", "PageUrl", "PageTitle"] },
        { category: "browser", title: qsTr("Page elements"), items: ["BrowserClick", "BrowserType", "BrowserWaitFor", "ElementText", "ElementExists", "ElementCount"] },
        { category: "browser", title: qsTr("Scripts"), items: ["BrowserScript"] }
    ]
    // A block's category: the first section that lists it.
    readonly property var categories: {
        const out = {};
        for (const s of paletteSections) for (const name of s.items) if (!out[name]) out[name] = s.category;
        return out;
    }
    function categoryOf(name) { return categories[name] || ""; }
    // [[value, label]] as dropdown options.
    function choices(pairs) { return pairs.map(p => ({ value: p[0], label: p[1] })); }
    readonly property var mouseButtonOptions: [["Left", qsTr("left button")], ["Right", qsTr("right button")], ["Middle", qsTr("middle button")],
        ["Back", qsTr("back button")], ["Forward", qsTr("forward button")], ["ScrollUp", qsTr("wheel up")], ["ScrollDown", qsTr("wheel down")],
        ["ScrollLeft", qsTr("wheel left")], ["ScrollRight", qsTr("wheel right")]].map(b => ({ value: b[0], label: b[1] }))
    // Which part of a window the window blocks match against.
    readonly property var windowMatchOptions: [{ value: "Title", label: qsTr("window") }, { value: "App", label: qsTr("app") },
        { value: "Exact", label: qsTr("window titled exactly") }, { value: "Regex", label: qsTr("window matching regex") }]
    // How a detect block orders its results list.
    readonly property var imagePickOptions: [{ value: "Nth", label: qsTr("match number") },
        { value: "NearMouse", label: qsTr("match nearest the mouse") }, { value: "NearPoint", label: qsTr("match nearest") }]
    readonly property var detectionSortOptions: [{ value: "Closest", label: qsTr("closest first") }, { value: "Score", label: qsTr("best first") },
        { value: "Largest", label: qsTr("largest first") }]
    readonly property string defaultDetector: "http://127.0.0.1:8765/detect"
    // Another macro's name, for the Run macro prefab.
    function otherMacroName() {
        const names = page.appState.macro_names || [];
        const mine = page.macro ? page.macro.name : "";
        return names.find(n => n && n !== mine) || "";
    }
    // BEGIN block rows: one function per palette category.
    // Pieces several rows share, handed to each row function below.
    function rowPieces() {
        const label = text => ({ kind: "label", text: text });
        const commandField = { kind: "text", key: "command", placeholder: qsTr("command"), minWidth: 92, maxWidth: 480 };
        // The image blocks' picture: click to capture from the screen, or load a file.
        const imagePieces = [
            { kind: "button", action: "captureImage", image: "image", icon: "crosshair", text: i => i && i.image ? "" : qsTr("capture image") },
            { kind: "button", action: "loadImage", icon: "folder-open" }
        ];
        const value = (field, key) => ({ kind: "value", field: field, key: key });
        // A text slot drawn as a box of its own under the row, for text with several lines.
        const box = (field, key, caption) => ({ kind: "value", field: field, key: key, box: true, boxLabel: caption });
        function windowTarget(shown) {
            const byTitle = i => (!shown || shown(i)) && (!i || i.by !== "App");
            return [
                Object.assign(value("WindowPattern", "pattern"), { when: byTitle }),
                { kind: "button", action: "pickWindow", icon: "scan", text: qsTr("Pick window"), when: byTitle },
                Object.assign(value("WindowPattern", "pattern"), { when: i => (!shown || shown(i)) && !!i && i.by === "App",
                    pick: { action: "pickWindowApp", icon: "app-window", display: t => page.appLabel(t, "window"),
                            tip: qsTr("Click to choose an app, or drop a reporter here") } })
            ];
        }
        // A running program's name, chosen from the installed apps.
        const appPattern = Object.assign(value("AppPattern", "pattern"), { pick: { action: "pickRunningApp", icon: "app-window",
            display: t => page.appLabel(t, "process"), tip: qsTr("Click to choose an app, or drop a reporter here") } });
        const signalPieces = [{ kind: "value", field: "SignalName", key: "name", pickAction: "pickSignal", expression: "expression" }];
        // The detect blocks' search area: the whole window, or a part picked on screen.
        const regionPieces = [
            { kind: "button", action: "pickRegion", icon: "square-dashed", text: i => i && i.region ? qsTr("region %1").arg(i.region) : qsTr("whole window") },
            { kind: "button", action: "clearRegion", icon: "x", when: i => !!i && !!i.region }
        ];
        const timeoutComponent = { key: "timeout", conflicts: ["error_timeout"], label: qsTr("for up to"), icon: "timer", fresh: () => numberValue(10000), pieces: [
            label(qsTr("for up to")), value("WaitTimeout", "timeout"), label(qsTr("ms"))
        ] };
        const errorTimeoutComponent = { key: "error_timeout", conflicts: ["timeout"], label: qsTr("or error after"), icon: "timer", fresh: () => numberValue(10000), pieces: [
            label(qsTr("or error after")), value("WaitErrorTimeout", "error_timeout"), label(qsTr("ms"))
        ] };
        const toleranceComponent = { key: "tolerance", label: qsTr("within %"), icon: "scan", fresh: () => numberValue(10), pieces: [
            label(qsTr("within")), value("ImageTolerance", "tolerance"), label("%")
        ] };
        // The image blocks' optional components, added from the block's "+".
        // The search area, in screen coordinates.
        const regionComponent = { key: "region", label: qsTr("search region"), icon: "square-dashed", fresh: "", pieces: [
            { kind: "button", action: "pickRegion", icon: "square-dashed", text: i => i && i.region ? qsTr("in region %1").arg(i.region) : qsTr("in a region (pick it)") }
        ] };
        // Which match to use when the picture is on screen more than once; the best without this.
        const picked = (mode, piece) => Object.assign(piece, { when: i => !!i && !!i.pick && i.pick.mode === mode });
        const pickComponent = { key: "pick", label: qsTr("which match"), icon: "list-ordered",
            fresh: () => ({ mode: "Nth", index: numberValue(1), near_x: numberValue(0), near_y: numberValue(0) }), pieces: [
            { kind: "dropdown", key: "pick", index: "mode", options: imagePickOptions },
            picked("Nth", { kind: "value", field: "ImageIndex", key: "pick", index: "index" }),
            picked("NearPoint", label(qsTr("x"))), picked("NearPoint", { kind: "value", field: "ImageNearX", key: "pick", index: "near_x" }),
            picked("NearPoint", label(qsTr("y"))), picked("NearPoint", { kind: "value", field: "ImageNearY", key: "pick", index: "near_y" })
        ] };
        // Which of the browser selector's matches to use; the first without this.
        const browserMatchComponent = { key: "nth", label: qsTr("which match"), icon: "list-ordered", fresh: () => numberValue(1), pieces: [
            label(qsTr("match")), value("BrowserNth", "nth")
        ] };
        const countComponent = { key: "count_variable", label: qsTr("count matches"), icon: "hash",
            fresh: () => page.firstVariableName(), pieces: [
            label(qsTr("count in")), { kind: "dropdown", key: "count_variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }
        ] };
        // "when [every week] [Monday] at [09:00]": the recurrence as drop-downs,
        // the time as a value slot that opens the time picker.
        const scheduleOf = i => (i && i.schedule) || { kind: "Daily" };
        const withSchedule = (i, changes) => Object.assign({}, scheduleOf(i), changes);
        const whenTimeHead = [
            label(qsTr("WHEN")),
            { kind: "dropdown", key: "schedule", decode: s => s ? s.kind : "Daily",
              options: choices([["Daily", qsTr("every day")], ["Weekly", qsTr("every week on")], ["Monthly", qsTr("every month on day")], ["Yearly", qsTr("every year on")]]),
              encode: (kind, i) => {
                  const s = scheduleOf(i), day = s.day || 1;
                  if (kind === "Weekly") return { kind: kind, weekday: s.weekday || "Monday" };
                  if (kind === "Monthly") return { kind: kind, day: day };
                  if (kind === "Yearly") return { kind: kind, month: s.month || 1, day: day };
                  return { kind: "Daily" };
              } },
            { kind: "dropdown", key: "schedule", when: i => scheduleOf(i).kind === "Weekly", decode: s => s ? s.weekday : "",
              options: choices([["Sunday", qsTr("Sunday")], ["Monday", qsTr("Monday")], ["Tuesday", qsTr("Tuesday")], ["Wednesday", qsTr("Wednesday")],
                                     ["Thursday", qsTr("Thursday")], ["Friday", qsTr("Friday")], ["Saturday", qsTr("Saturday")]]),
              encode: (w, i) => withSchedule(i, { weekday: w }) },
            { kind: "dropdown", key: "schedule", when: i => scheduleOf(i).kind === "Yearly", decode: s => s ? String(s.month) : "",
              options: Array.from({ length: 12 }, (_, m) => ({ value: String(m + 1), label: Schedules.monthName(m + 1) })),
              encode: (m, i) => withSchedule(i, { month: Number(m) }) },
            { kind: "dropdown", key: "schedule", when: i => ["Monthly", "Yearly"].indexOf(scheduleOf(i).kind) >= 0, decode: s => s ? String(s.day) : "",
              options: Array.from({ length: 31 }, (_, d) => ({ value: String(d + 1), label: String(d + 1) })),
              encode: (d, i) => withSchedule(i, { day: Number(d) }) },
            label(qsTr("at")),
            Object.assign(value("ScheduleTime", "time"), { pick: { action: "pickTime", icon: "clock", display: t => Schedules.timeLabel(t), tip: qsTr("Click to pick a time, or drop a reporter here") } })
        ];
        const launchSummary = i => {
            const l = i && i.launch;
            if (!l) return "";
            const args = (l.args || "").trim();
            if (args) return args.length > 28 ? args.slice(0, 27) + "…" : args;
            return l.working_dir || (l.env && l.env.length) ? qsTr("custom") : "";
        };
        const direction = (pairs) => ({ kind: "dropdown", key: "direction", options: choices(pairs) });
        const keyValue = { kind: "value", field: "KeyValue", key: "key", keyCapture: true };
        // Input triggers' "only when": they fire (and block) only while it's true.
        const onlyWhenComponent = { key: "only_when", label: qsTr("only when"), icon: "filter", fresh: () => ({ kind: "Bool" }), pieces: [
            label(qsTr("ONLY WHEN")), { kind: "value", field: "OnlyWhen", key: "only_when", bool: true }
        ] };
        // A switch with nothing to fill in: on while the instruction's flag is true.
        const flagComponent = (key, text, icon) => ({ key: key, label: text, icon: icon, fresh: true,
            present: i => !!i && i[key] === true, pieces: [label(text.toUpperCase())] });
        return { onlyWhenComponent, flagComponent, label, commandField, imagePieces, value, box, windowTarget, appPattern, signalPieces, regionPieces, timeoutComponent, errorTimeoutComponent, toleranceComponent, regionComponent, pickComponent, browserMatchComponent, countComponent, whenTimeHead, launchSummary, direction, keyValue };
    }
    // Triggers (the When... headers).
    function eventRows(p) {
        const { label, value, signalPieces, whenTimeHead, direction, keyValue, onlyWhenComponent, flagComponent, appPattern, windowTarget } = p;
        const blockComponent = flagComponent("block", qsTr("and block it"), "hand");
        return {
            WhenNativeUiChanged: {shape: "header",icon:"scan",head:[label(qsTr("WHEN NATIVE ELEMENT")),Object.assign(value("NativeUiSelector","selector"),{pick:{action:"pickNativeUi",icon:"scan",display:t=>nativeUiLabel(t)}}),
                {kind:"dropdown",key:"property",options:choices([["Exists",qsTr("existence")],["Enabled",qsTr("enabled state")],["Text",qsTr("text")],["Value",qsTr("value")]])},label(qsTr("CHANGES"))]},
            WhenGamepadButton: {shape: "header",icon:"gamepad-2",head:[label(qsTr("WHEN CONTROLLER")),Object.assign(value("GamepadController","controller"),{pick:{action:"pickController",icon:"gamepad-2",display:t=>t || qsTr("Any single controller")}}),
                {kind:"dropdown",key:"button",options:gamepadButtonOptions},{kind:"dropdown",key:"pressed",options:choices([["press",qsTr("pressed")],["release",qsTr("released")]]),encode:v=>v==="press",decode:v=>v ? "press" : "release"}]},
            WhenGamepadConnection: {shape: "header",icon:"gamepad-2",head:[label(qsTr("WHEN CONTROLLER")),Object.assign(value("GamepadController","controller"),{pick:{action:"pickController",icon:"gamepad-2",display:t=>t || qsTr("Any single controller")}}),
                {kind:"dropdown",key:"connected",options:choices([["in",qsTr("connects")],["out",qsTr("disconnects")]]),encode:v=>v==="in",decode:v=>v ? "in" : "out"}]},
            WhenGamepadAxis: {shape: "header",icon:"gamepad-2",head:[label(qsTr("WHEN CONTROLLER")),Object.assign(value("GamepadController","controller"),{pick:{action:"pickController",icon:"gamepad-2",display:t=>t || qsTr("Any single controller")}}),
                {kind:"dropdown",key:"axis",options:gamepadAxisOptions},{kind:"dropdown",key:"above",options:choices([["above",qsTr("rises above")],["below",qsTr("falls below")]]),encode:v=>v==="above",decode:v=>v ? "above" : "below"},value("GamepadThreshold","threshold")]},
            WhenBatteryDischargedTo: { shape: "header", head: [label(qsTr("WHEN BATTERY DISCHARGED TO")),
                value("BatteryDischargeThreshold", "threshold"), label("%")] },
            WhenBatteryChargedTo: { shape: "header", head: [label(qsTr("WHEN BATTERY CHARGED TO")),
                value("BatteryChargeThreshold", "threshold"), label("%")] },
            WhenPowerPluggedIn: { shape: "header", head: [label(qsTr("WHEN POWER PLUGGED IN"))] },
            WhenPowerUnplugged: { shape: "header", head: [label(qsTr("WHEN POWER UNPLUGGED"))] },
            WhenClipboardChanged: { shape: "header", head: [label(qsTr("WHEN CLIPBOARD CHANGES"))] },
            WhenKey: { shape: "header", components: [
                blockComponent,
                flagComponent("extra_keys", qsTr("even with other keys held"), "keyboard"),
                { key: "gesture", label: qsTr("double or long press"), icon: "timer",
                  fresh: () => ({ kind: "Double", ms: numberValue(400) }), pieces: [
                    { kind: "dropdown", key: "gesture", index: "kind",
                      options: choices([["Double", qsTr("Twice within")], ["Hold", qsTr("Held for")]]) },
                    Object.assign(value("KeyGestureMs", "gesture"), { index: "ms", unit: qsTr("ms") })
                ] },
                onlyWhenComponent
            ], head: [label(qsTr("WHEN")), keyValue,
                direction([["Press", qsTr("Pressed")], ["Release", qsTr("Released")]])] },
            RemapKey: { shape: "header", icon: "arrow-right", components: [onlyWhenComponent], head: [label(qsTr("REMAP")),
                { kind: "value", field: "RemapFrom", key: "from", keyCapture: true }, label(qsTr("TO")),
                { kind: "value", field: "RemapTo", key: "to", keyCapture: true }] },
            WhenSystemStarts: { shape: "header", icon: "monitor", head: [label(qsTr("WHEN SYSTEM STARTS")), {kind: "label", text: qsTr("(enable system startup in Settings)"), when: () => !page.appState.start_at_startup}] },
            WhenRan: { shape: "header", icon: "play", head: [label(qsTr("WHEN RUN"))] },
            WhenAt: { shape: "header", icon: "clock", head: [label(qsTr("ONCE AT")),
                Object.assign(value("AtTime", "at"), { pick: { action: "pickDateTime", icon: "calendar", display: t => Schedules.dateTimeLabel(t), tip: qsTr("Click to pick a date and time, or drop a reporter here") } })] },
            WhenSignal: { shape: "header", icon: "corner-down-right", head: [label(qsTr("WHEN I RECEIVE")), ...signalPieces] },
            WhenWebhook: { shape: "header", icon: "link", head: [label(qsTr("WHEN WEBHOOK")), value("WebhookPath", "path"), label(qsTr("IS CALLED, BODY IN")),
                { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            // Older blocks have no `by` and match the title or the app.
            WhenWindow: { shape: "header", icon: "app-window", head: [label(qsTr("WHEN")),
                { kind: "dropdown", key: "by", options: [{ value: "Any", label: qsTr("window or app") }].concat(windowMatchOptions), decode: v => v || "Any" },
                ...windowTarget(), label(qsTr("IS")),
                { kind: "dropdown", key: "focused", options: [{ value: "focused", label: qsTr("focused") }, { value: "unfocused", label: qsTr("unfocused") }],
                  encode: v => v === "focused", decode: v => v ? "focused" : "unfocused" }] },
            WhenFileChanged: { shape: "header", icon: "file", head: [label(qsTr("WHEN FILE")), value("WatchedFilePath", "path"), label(qsTr("CHANGES"))] },
            WhenTyped: { shape: "header", icon: "type", components: [
                flagComponent("ignore_case", qsTr("in any case"), "type"),
                { key: "word", label: qsTr("word position"), icon: "text-select", fresh: "Whole", pieces: [
                    { kind: "dropdown", key: "word", options: choices([["Start", qsTr("At a word's start")], ["Whole", qsTr("As a whole word")]]) }
                ] },
                onlyWhenComponent
            ], head: [label(qsTr("WHEN I TYPE")), value("TypedText", "text"), label(qsTr("THEN")),
                { kind: "dropdown", key: "erase", options: [{ value: "erase", label: qsTr("erase it") }, { value: "keep", label: qsTr("keep it") }],
                  encode: v => v === "erase", decode: v => v ? "erase" : "keep" }] },
            WhenApp: { shape: "header", icon: "app-window", head: [label(qsTr("WHEN APP")), appPattern,
                { kind: "dropdown", key: "started", options: [{ value: "starts", label: qsTr("starts") }, { value: "exits", label: qsTr("exits") }],
                  encode: v => v === "starts", decode: v => v ? "starts" : "exits" }] },
            WhenTrayItem: { shape: "header", icon: "menu", head: [label(qsTr("WHEN TRAY ITEM")), value("TrayLabel", "label"), label(qsTr("IS CLICKED"))] },
            WhenIdle: { shape: "header", icon: "moon", head: [label(qsTr("WHEN IDLE FOR")), value("IdleMinutes", "minutes"), label(qsTr("MINUTES"))] },
            WhenScreenLock: { shape: "header", icon: "lock", head: [label(qsTr("WHEN SCREEN IS")),
                { kind: "dropdown", key: "locked", options: [{ value: "locked", label: qsTr("locked") }, { value: "unlocked", label: qsTr("unlocked") }],
                  encode: v => v === "locked", decode: v => v ? "locked" : "unlocked" }] },
            WhenCron: { shape: "header", icon: "calendar-clock", head: [label(qsTr("ON SCHEDULE")),
                Object.assign(value("CronExpression", "expression"), { pick: { action: "pickSchedule", icon: "calendar-clock", display: t => Schedules.scheduleLabel(t), tip: qsTr("Click to choose when it runs, or drop a reporter here") } })] },
            WhenTime: { shape: "header", icon: "clock", head: whenTimeHead },
            WhenNetwork: { shape: "header", icon: "radio", head: [label(qsTr("WHEN NETWORK")),
                { kind: "dropdown", key: "connected", options: [{ value: "on", label: qsTr("connects") }, { value: "off", label: qsTr("disconnects") }],
                  encode: v => v === "on", decode: v => v ? "on" : "off" }] },
            WhenUsb: { shape: "header", icon: "plug-zap", head: [label(qsTr("WHEN USB DEVICE")), value("UsbPattern", "pattern"), { kind: "button", action: "pickUsb", icon: "list" }, label(qsTr("IS")),
                { kind: "dropdown", key: "connected", options: [{ value: "in", label: qsTr("plugged in") }, { value: "out", label: qsTr("unplugged") }],
                  encode: v => v === "in", decode: v => v ? "in" : "out" }] },
            WhenMouseButton: { shape: "header", icon: "mouse", components: [
                blockComponent, onlyWhenComponent,
                { key: "modifiers", label: qsTr("with keys"), icon: "keyboard", fresh: () => textValue("Control"),
                  present: i => !!i && !!i.modifiers && (i.modifiers.kind !== "Text" || i.modifiers.value.trim().length > 0), pieces: [
                    label(qsTr("WITH KEYS")), value("MouseModifiers", "modifiers")
                ] }
            ], head: [label(qsTr("WHEN")),
                { kind: "dropdown", key: "button", options: mouseButtonOptions },
                { kind: "dropdown", key: "pressed", options: [{ value: "down", label: qsTr("is pressed") }, { value: "up", label: qsTr("is released") }],
                  encode: v => v === "down", decode: v => v ? "down" : "up" }] }
        };
    }

    // Keyboard and mouse.
    function inputRows(p) {
        const { label, value, direction, keyValue } = p;
        const triggerSide = {kind: "dropdown", key: "left",
            options: choices([["left", qsTr("left")], ["right", qsTr("right")]]),
            encode: v => v === "left", decode: v => v ? "left" : "right"};
        const pulseOptions = [
            label(qsTr("for up to")), value("WaitDuration", "duration"), label(qsTr("ms")),
            {kind: "dropdown", key: "guard_observation", options: choices([["off", qsTr("any window")], ["on", qsTr("observed window focused")]]),
                encode: v => v === "on", decode: v => v ? "on" : "off"}
        ];
        return {
            Text: {
                head: [label(qsTr("Text")), value("TextValue", "text")],
                components: [{
                    key: "speed", label: qsTr("typing speed"), icon: "timer",
                    fresh: () => ({ mode: "PerCharacter", value: numberValue(50) }),
                    pieces: [
                        label(qsTr("typing")),
                        { kind: "dropdown", key: "speed", index: "mode",
                          options: choices([["PerCharacter", qsTr("per character")], ["Total", qsTr("total time")]]) },
                        Object.assign(value("TextSpeed", "speed"), { index: "value", unit: qsTr("ms") })
                    ]
                }]
            },
            GamepadButton:{icon:"gamepad-2",head:[label(qsTr("virtual controller button")),{kind:"dropdown",key:"button",options:gamepadButtonOptions},direction([["Click",qsTr("click")],["Press",qsTr("press")],["Release",qsTr("release")]])]},
            GamepadButtonPulse: {icon: "gamepad-2", head: [label(qsTr("pulse controller button")),
                {kind: "dropdown", key: "button", options: gamepadButtonOptions}, ...pulseOptions]},
            GamepadStick:{icon:"gamepad-2",head:[label(qsTr("virtual controller stick")),{kind:"dropdown",key:"stick",options:choices([["Left",qsTr("left")],["Right",qsTr("right")]])},label("x"),value("GamepadX","x"),label("y"),value("GamepadY","y")]},
            GamepadSteer: {icon: "gamepad-2", head: [label(qsTr("steer observed window")),
                label(qsTr("left x")), value("GamepadX", "left_x"), label("y"), value("GamepadY", "left_y"),
                label(qsTr("right x")), value("GamepadRightX", "right_x"), label("y"), value("GamepadRightY", "right_y")]},
            GamepadStickPulse: {icon: "gamepad-2", head: [label(qsTr("pulse controller stick")),
                {kind: "dropdown", key: "stick", options: choices([["Left", qsTr("left")], ["Right", qsTr("right")]])},
                label("x"), value("GamepadX", "x"), label("y"), value("GamepadY", "y"), ...pulseOptions]},
            GamepadTrigger: {icon: "gamepad-2", head: [label(qsTr("virtual controller trigger")), triggerSide, value("GamepadTriggerValue", "amount")]},
            GamepadTriggerPulse: {icon: "gamepad-2", head: [label(qsTr("pulse controller trigger")), triggerSide,
                value("GamepadTriggerValue", "amount"), ...pulseOptions]},
            ResetGamepad:{icon:"gamepad-2",head:[label(qsTr("reset virtual controller"))]},
            TouchGesture: {icon: "hand", head: [label(qsTr("touch")),
                {kind: "dropdown", key: "gesture", options: choices([["Tap", qsTr("tap")], ["LongPress", qsTr("long press")], ["Swipe", qsTr("swipe")], ["Pinch", qsTr("pinch")], ["Rotate", qsTr("rotate")]])},
                {kind: "dropdown", key: "fingers", options: Array.from({length: 10}, (_, i) => ({value: String(i+1), label: qsTr("%1 fingers").arg(i+1)})), encode: v => Number(v), decode: v => String(v), when: i => i.gesture !== "Pinch" && i.gesture !== "Rotate"},
                label(qsTr("at")), value("TouchX", "x"), value("TouchY", "y"),
                Object.assign(label(qsTr("to")), {when: i => i.gesture === "Swipe"}),
                Object.assign(value("TouchEndX", "end_x"), {when: i => i.gesture === "Swipe"}), Object.assign(value("TouchEndY", "end_y"), {when: i => i.gesture === "Swipe"}),
                label(qsTr("over")), value("TouchDuration", "duration"), label(qsTr("ms")),
                Object.assign(label(qsTr("spread")), {when: i => i.fingers > 1 || i.gesture === "Pinch" || i.gesture === "Rotate"}),
                Object.assign(value("TouchSpan", "span"), {when: i => i.fingers > 1 || i.gesture === "Pinch" || i.gesture === "Rotate"}),
                {kind: "label", text: qsTr("scale"), when: i => i.gesture === "Pinch"}, {kind: "label", text: qsTr("degrees"), when: i => i.gesture === "Rotate"},
                Object.assign(value("TouchAmount", "amount"), {when: i => i.gesture === "Pinch" || i.gesture === "Rotate"}),
                {kind: "dropdown", key: "normalized", options: choices([["percent", qsTr("percent of monitor")], ["pixels", qsTr("screen pixels")]]), encode: v => v === "percent", decode: v => v ? "percent" : "pixels"},
                label(qsTr("monitor")), {kind: "dropdown", key: "monitor", options: Array.from({length: 8}, (_, i) => ({value: String(i), label: String(i+1)})), encode: v => Number(v), decode: v => String(v)}]},
            TouchSequence: {icon: "hand", head: [label(qsTr("touch paths")), Object.assign(value("TouchPaths", "sequence"), {pick: {action: "touchPathsValue", icon: "hand", display: () => qsTr("Edit paths"), tip: qsTr("Edit finger positions and timing, or drop a reporter here")}}),
                {kind: "dropdown", key: "normalized", options: choices([["percent", qsTr("normalized monitor coordinates")], ["pixels", qsTr("screen pixels")]]), encode: v => v === "percent", decode: v => v ? "percent" : "pixels"},
                label(qsTr("monitor")), {kind: "dropdown", key: "monitor", options: Array.from({length: 8}, (_, i) => ({value: String(i), label: String(i+1)})), encode: v => Number(v), decode: v => String(v)}]},
            Key: { head: [label(qsTr("Key")), keyValue,
                direction([["Click", qsTr("Click")], ["Press", qsTr("Press")], ["Release", qsTr("Release")]])] },
            Button: { head: [label(qsTr("Mouse button")),
                { kind: "dropdown", key: "button", options: choices([["Left", qsTr("Left")], ["Right", qsTr("Right")], ["Middle", qsTr("Middle")],
                    ["Side", qsTr("Side")], ["Extra", qsTr("Extra")]]) },
                direction([["Click", qsTr("Click")], ["Press", qsTr("Press")], ["Release", qsTr("Release")]])] },
            MoveMouse: { head: [label(qsTr("Move mouse")),
                { kind: "dropdown", key: "coordinate", options: choices([["Relative", qsTr("Relative")], ["Absolute", qsTr("Absolute")]]) },
                Object.assign(value("MoveMouseX", "x"), { unit: "x" }), Object.assign(value("MoveMouseY", "y"), { unit: "y" })] },
            Scroll: { head: [label(qsTr("Scroll")), Object.assign(value("ScrollAmount", "amount"), { unit: qsTr("amount") }),
                { kind: "dropdown", key: "axis", options: choices([["Vertical", qsTr("Vertical")], ["Horizontal", qsTr("Horizontal")]]) }] },
            PasteText: { icon: "clipboard-paste", head: [label(qsTr("paste")), value("PasteValue", "text")] }
        };
    }

    // Waiting, errors, other macros, signals and locks.
    function controlRows(p) {
        const { label, value, signalPieces, timeoutComponent, errorTimeoutComponent, keyValue, appPattern } = p;
        // A wait's limit that ends the strand with an error, kept in "timeout".
        const errorAfter = () => ({ key: "timeout", label: qsTr("or error after"), icon: "timer", fresh: () => numberValue(10000), pieces: [
            label(qsTr("or error after")), value("WaitTimeout", "timeout"), label(qsTr("ms"))] });
        return {
            Wait: { head: [label(qsTr("Wait")), Object.assign(value("WaitDuration", "duration"), { unit: qsTr("ms") })] },
            SendSignal: { icon: "navigation", head: [label(qsTr("send signal")), ...signalPieces,
                { kind: "dropdown", key: "wait", options: [{ value: "start", label: qsTr("and continue") }, { value: "wait", label: qsTr("and wait") }],
                  encode: v => v === "wait", decode: v => v ? "wait" : "start" }] },
            WithLock: { icon: "lock", mouths: ["body"], head: [label(qsTr("with lock")), value("LockName", "name")] },
            WithInputBlocked: { icon: "hand", mouths: ["body"], head: [label(qsTr("with keyboard and mouse blocked"))] },
            ForEachItem: { icon: "list", mouths: ["body"], head: [label(qsTr("for each item of")), { kind: "dropdown", key: "list", options: "lists" },
                label(qsTr("as")), { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            ForEachKey: { icon: "book-key", mouths: ["body"], head: [label(qsTr("for each key of")), { kind: "dropdown", key: "dict", options: "dicts" },
                label(qsTr("as")), { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            ForEachPart: { icon: "scissors", mouths: ["body"], head: [label(qsTr("for each part of")), value("SplitText", "text"), label(qsTr("split by")),
                value("SplitSeparator", "separator"), label(qsTr("as")), { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            ForEachFile: { icon: "folder-open", mouths: ["body"], head: [label(qsTr("for each file in")), value("EachFolder", "folder"),
                label(qsTr("as")), { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            TryCatch: { icon: "circle-alert", mouths: ["body", "catch_body"], separators: [qsTr("on error")], head: [label(qsTr("try"))] },
            RunWithin: { icon: "timer", mouths: ["body"], head: [label(qsTr("run within")),
                Object.assign(value("WaitDuration", "duration"), { unit: qsTr("ms") })] },
            ThrowError: { shape: "cap", icon: "triangle-alert", head: [label(qsTr("throw error")), value("ErrorMessage", "message")] },
            Stop: { shape: i => i.scope === "OtherStrands" ? "stack" : "cap", icon: "octagon", head: [label(qsTr("stop")),
                { kind: "dropdown", key: "scope", options: choices([["All", qsTr("all")], ["ThisStrand", qsTr("this strand")], ["OtherStrands", qsTr("other strands in macro")]]) }] },
            Retry: { icon: "refresh-cw", mouths: ["body"], head: [label(qsTr("try up to")), value("RetryCount", "count"), label(qsTr("times,")),
                value("RetryDelay", "delay"), label(qsTr("ms apart"))] },
            RunMacro: { icon: "play", head: [label(qsTr("run macro")), value("MacroTarget", "target"),
                { kind: "dropdown", key: "wait", options: [{ value: "start", label: qsTr("and continue") }, { value: "wait", label: qsTr("and wait") }],
                  encode: v => v === "wait", decode: v => v ? "wait" : "start" }] },
            StopMacroNamed: { icon: "square", head: [label(qsTr("stop macro")), value("MacroTarget", "target")] },
            WaitForApp: { icon: "app-window", components: [errorAfter()], head: [label(qsTr("wait until app")), appPattern,
                { kind: "dropdown", key: "running", options: choices([["running", qsTr("is running")], ["closed", qsTr("has closed")]]),
                  encode: v => v === "running", decode: v => v ? "running" : "closed" }] },
            WaitForClipboard: { icon: "clipboard-check", components: [errorAfter()], head: [label(qsTr("wait until the clipboard changes"))] },
            ReadKeys: { icon: "keyboard", components: [
                { key: "count", label: qsTr("or after some characters"), icon: "hash", fresh: () => numberValue(5), pieces: [
                    label(qsTr("or after")), value("ReadCount", "count"), label(qsTr("characters"))] },
                { key: "timeout", label: qsTr("or after a time"), icon: "timer", fresh: () => numberValue(10000), pieces: [
                    label(qsTr("or after")), value("WaitTimeout", "timeout"), label(qsTr("ms"))] }
            ], head: [label(qsTr("read typing into")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                label(qsTr("until key")), value("EndKeys", "end_keys")] },
            WaitForKey: { icon: "keyboard", components: [{ key: "timeout", label: qsTr("or error after"), icon: "timer", fresh: () => numberValue(10000), pieces: [
                    label(qsTr("or error after")), value("WaitTimeout", "timeout"), label(qsTr("ms"))
                ] }],
                head: [label(qsTr("wait until key")), keyValue,
                    { kind: "dropdown", key: "pressed", options: choices([["down", qsTr("is pressed")], ["up", qsTr("is released")]]),
                      encode: v => v === "down", decode: v => v ? "down" : "up" }] },
            WaitUntil: { icon: "loader", components: [timeoutComponent, errorTimeoutComponent],
                head: [label(qsTr("wait until")), { kind: "value", field: "Condition", key: "condition", bool: true }] }
        };
    }

    // Variables, globals and lists.
    function dataRows(p) {
        const { label, value } = p;
        return {
            SetVariable: { head: [label(qsTr("set")),
                { kind: "dropdown", key: "name", options: () => page.variableChoices() },
                label(qsTr("to")), value("SetVariableValue", "value")] },
            ChangeVariable: { head: [label(qsTr("change")),
                { kind: "dropdown", key: "name", options: () => page.variableChoices() },
                label(qsTr("by")), value("ChangeVariableValue", "value")] },
            SplitIntoList: { icon: "scissors", head: [label(qsTr("split")), value("SplitText", "text"), label(qsTr("by")), value("SplitSeparator", "separator"),
                label(qsTr("into")), { kind: "dropdown", key: "name", options: "lists" }] },
            SetDictKey: { icon: "book-key", head: [label(qsTr("set key")), value("DictKey", "key"), label(qsTr("of")), { kind: "dropdown", key: "name", options: "dicts" },
                label(qsTr("to")), value("DictEntryValue", "value")] },
            DeleteDictKey: { icon: "eraser", head: [label(qsTr("delete key")), value("DictKey", "key"), label(qsTr("of")), { kind: "dropdown", key: "name", options: "dicts" }] },
            ClearDict: { icon: "trash-2", head: [label(qsTr("clear dict")), { kind: "dropdown", key: "name", options: "dicts" }] },
            DictFromJson: { icon: "braces", head: [label(qsTr("fill dict")), { kind: "dropdown", key: "name", options: "dicts" }, label(qsTr("from JSON")), value("DictJson", "text")] },
            SetGlobal: { icon: "variable", head: [label(qsTr("set global")), { kind: "value", field: "GlobalName", key: "name", options: () => page.globalChoices(), placeholder: qsTr("(no global variable)") }, label(qsTr("to")), value("GlobalValue", "value")] },
            ChangeGlobal: { icon: "variable", head: [label(qsTr("change global")), { kind: "value", field: "GlobalName", key: "name", options: () => page.globalChoices(), placeholder: qsTr("(no global variable)") }, label(qsTr("by")), value("GlobalValue", "by")] }
        };
    }

    // Apps, windows, clipboard, files, web and dialogs.
    function systemRows(p) {
        const { label, commandField, value, box, launchSummary, flagComponent, windowTarget } = p;
        return {
            CopyFile: { icon: "copy", head: [
                { kind: "dropdown", key: "move_file", options: choices([["copy", qsTr("copy")], ["move", qsTr("move")]]),
                  encode: v => v === "move", decode: v => v ? "move" : "copy" },
                label(qsTr("file")), value("FilePath", "path"), label(qsTr("to")), value("FileTarget", "to")] },
            DeleteFile: { icon: "trash-2", head: [label(qsTr("delete file")), value("FilePath", "path")] },
            MakeFolder: { icon: "folder-plus", head: [label(qsTr("make folder")), value("FilePath", "path")] },
            AskFile: { icon: "folder-open", head: [label(qsTr("ask for a")),
                { kind: "dropdown", key: "folder", options: choices([["file", qsTr("file")], ["folder", qsTr("folder")]]),
                  encode: v => v === "folder", decode: v => v ? "folder" : "file" },
                value("AskPrompt", "prompt"), label(qsTr("into")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            KillProcess: { icon: "square-x", head: [label(qsTr("end process")), value("ProcessId", "pid")] },
            SetVolume: { icon: "volume-2", head: [label(qsTr("set volume to")), Object.assign(value("Volume", "volume"), { unit: "%" })] },
            SetMute: { icon: "volume-1", head: [{ kind: "dropdown", key: "mode",
                options: choices([["Mute", qsTr("mute sound")], ["Unmute", qsTr("unmute sound")], ["Toggle", qsTr("toggle mute")]]) }] },
            PlaySound: { icon: "music", components: [flagComponent("wait", qsTr("and wait until done"), "timer")],
                head: [label(qsTr("play sound")), value("SoundPath", "path")] },
            Power: { icon: "moon", head: [{ kind: "dropdown", key: "action", options: choices([["Lock", qsTr("lock the screen")], ["Sleep", qsTr("sleep")],
                ["LogOut", qsTr("log out")], ["Restart", qsTr("restart")], ["ShutDown", qsTr("shut down")]]) }] },
            SaveClipboard: { icon: "save", head: [label(qsTr("save clipboard"))] },
            RestoreClipboard: { icon: "clipboard-paste", head: [label(qsTr("restore saved clipboard"))] },
            NativeUiAction: {icon: "scan", head: [label(qsTr("native element")), Object.assign(value("NativeUiSelector", "selector"), {pick: {action: "pickNativeUi", icon: "scan", display: t => nativeUiLabel(t), tip: qsTr("Choose a desktop app element")}}),
                {kind: "dropdown", key: "action", options: choices([["Invoke", qsTr("invoke")], ["SetText", qsTr("set text")], ["SetValue", qsTr("set value")], ["Focus", qsTr("focus")]])},
                Object.assign(value("NativeUiValue", "value"), {when: i => i.action === "SetText" || i.action === "SetValue"})]},
            InvokeBoundNativeButton: { icon: "scan", mouths: ["body"], head: [label(qsTr("invoke bound native button")),
                value("NativeUiSelector", "selector"), label(qsTr("within")), Object.assign(value("WaitDuration", "duration"), { unit: "ms" }),
                label(qsTr("after"))] },
            CloseApp: { head: [label(qsTr("Close app")),
                { kind: "button", action: "pickApp", palette: true, image: "icon", icon: "square-x", text: i => i && i.name ? i.name : qsTr("Choose app...") }] },
            SetClipboard: { head: [label(qsTr("set clipboard to")), value("SetClipboardValue", "value")] },
            AskText: { icon: "text-cursor-input", head: [label(qsTr("ask")), value("AskPrompt", "prompt"), label(qsTr("default")), value("AskDefault", "default"),
                label(qsTr("into")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            AskYesNo: { icon: "circle-check", head: [label(qsTr("ask yes or no")), value("AskPrompt", "prompt"),
                label(qsTr("into")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            AskChoice: { icon: "list-checks", head: [label(qsTr("choose from")), { kind: "dropdown", key: "list", options: "lists" }, label(qsTr("asking")),
                value("AskPrompt", "prompt"), label(qsTr("into")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            ShowMessage: { icon: "message-square", head: [label(qsTr("show message")), value("MessageText", "message")] },
            // The app, then a gear for its launch options, labelled with the
            // arguments or just that something else is set.
            OpenApp: { icon: "app-window", head: [label(qsTr("Open app")),
                { kind: "button", action: "pickApp", palette: true, image: "icon", icon: "app-window", text: i => i && i.name ? i.name : qsTr("Choose app...") },
                { kind: "button", action: "launchOptions", icon: "settings", text: launchSummary }] },
            Command: { icon: "terminal", head: [label(qsTr("Run command")), commandField] },
            CommandWait: { icon: "terminal", head: [label(qsTr("Run command")), commandField, label(qsTr("and wait"))] },
            WriteFile: { icon: "file-text", head: [
                { kind: "dropdown", key: "append", options: [{ value: "write", label: qsTr("write") }, { value: "append", label: qsTr("append") }],
                  encode: v => v === "append", decode: v => v ? "append" : "write" },
                label(qsTr("to file")), value("WriteFilePath", "path"), box("WriteFileText", "text", qsTr("text"))] },
            // Target first, like "set", so it isn't lost at the end of a long row.
            HttpRequest: { icon: "cloud", head: [
                label(qsTr("set")), { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                label(qsTr("to response of")), { kind: "dropdown", key: "method", options: ["GET", "POST", "PUT", "PATCH", "DELETE"].map(m => ({ value: m, label: m })) },
                value("HttpUrl", "url"),
                Object.assign(box("HttpBody", "body", qsTr("body")), { when: i => !i || i.method !== "GET" }),
                box("HttpHeaders", "headers", qsTr("headers"))] },
            Notify: { icon: "message-square", head: [label(qsTr("notify")), value("NotifyTitle", "title"), box("NotifyMessage", "message", qsTr("saying"))] },
            Log: { icon: "list", head: [label(qsTr("log")), value("LogValue", "value")] },
            WindowAction: { icon: "app-window", head: [
                { kind: "dropdown", key: "action", options: choices([["Focus", qsTr("focus")], ["Minimize", qsTr("minimize")], ["Maximize", qsTr("maximize")], ["Restore", qsTr("restore")], ["Close", qsTr("close")],
                    ["AlwaysOnTop", qsTr("keep on top")], ["NotOnTop", qsTr("stop keeping on top")], ["Hide", qsTr("hide")], ["Show", qsTr("show")]]) },
                { kind: "dropdown", key: "by", options: windowMatchOptions }, ...windowTarget()] },
            SetWindow: { icon: "app-window", head: [label(qsTr("set")),
                { kind: "dropdown", key: "setting", options: choices([["Opacity", qsTr("opacity %")], ["Title", qsTr("title")], ["Monitor", qsTr("monitor")]]) },
                label(qsTr("of")), { kind: "dropdown", key: "by", options: windowMatchOptions }, ...windowTarget(),
                label(qsTr("to")), value("WindowValue", "value")] },
            UseCoordinates: { icon: "crosshair", head: [label(qsTr("use coordinates of")),
                { kind: "dropdown", key: "window", options: choices([["screen", qsTr("the screen")], ["window", qsTr("a window:")]]),
                  encode: v => v === "window", decode: v => v ? "window" : "screen" },
                Object.assign({ kind: "dropdown", key: "by", options: windowMatchOptions }, { when: i => !!i && i.window }),
                ...windowTarget(i => !!i && i.window)] },
            InWindow: { icon: "app-window", mouths: ["body"], head: [label(qsTr("in")),
                { kind: "dropdown", key: "by", options: windowMatchOptions }, ...windowTarget(),
                { kind: "dropdown", key: "front", options: choices([["background", qsTr("in the background")], ["front", qsTr("brought to front")]]),
                  encode: v => v === "front", decode: v => v ? "front" : "background" },
                Object.assign({ kind: "dropdown", key: "or_front", options: choices([["stop", qsTr("else stop")], ["front", qsTr("else bring it to front")]]),
                  encode: v => v === "front", decode: v => v ? "front" : "stop" }, { when: i => !!i && !i.front })] },
            ShowTooltip: { icon: "message-square", head: [label(qsTr("show tooltip")), value("TooltipText", "text"),
                { kind: "dropdown", key: "place", options: choices([["Mouse", qsTr("at the mouse")], ["TopLeft", qsTr("top left")], ["TopRight", qsTr("top right")],
                    ["BottomLeft", qsTr("bottom left")], ["BottomRight", qsTr("bottom right")], ["Center", qsTr("in the middle")]]) },
                label(qsTr("for")), Object.assign(value("TooltipDuration", "duration"), { unit: qsTr("ms") })] },
            OpenFormWindow: { icon: "app-window", mouths: ["body"], mouthConnectors: ["part"], head: [label(qsTr("open form window")), value("FormWindowId", "window"),
                label(qsTr("titled")), value("WindowTitle", "title"), label(qsTr("size")), value("FormWidth", "width"), label("×"), value("FormHeight", "height"), designWindow] },
            CloseFormWindow: { icon: "app-window", head: [label(qsTr("close form window")), value("FormWindowId", "window")] },
            WaitForFormWindow: { icon: "app-window", head: [label(qsTr("wait for form window")), value("FormWindowId", "window"), label(qsTr("to close"))] },
            SetFormWindowTitle: { icon: "app-window", head: [label(qsTr("set title of form window")), value("FormWindowId", "window"), label(qsTr("to")), value("WindowTitle", "title")] },
            ResizeFormWindow: { icon: "app-window", head: [label(qsTr("resize form window")), value("FormWindowId", "window"),
                label(qsTr("to")), value("FormWidth", "width"), label("×"), value("FormHeight", "height")] },
            SetFormComponent: { icon: "layout-grid", head: [label(qsTr("set component")), value("FormComponent", "component"), label(qsTr("in form window")), value("FormWindowId", "window"),
                { kind: "dropdown", key: "property", options: [{ value: "visible", label: qsTr("visible") }, { value: "enabled", label: qsTr("enabled") }] },
                label(qsTr("to")), value("FormState", "state")] },
            WindowLayout: { icon: "layout-grid", connector: "part", mouths: ["body"], mouthConnectors: ["part"], head: [
                { kind: "dropdown", key: "layout", options: [
                    { value: "column", label: qsTr("column") }, { value: "row", label: qsTr("row") },
                    { value: "grid", label: qsTr("grid") }, { value: "scroll", label: qsTr("scroll area") },
                    { value: "group", label: qsTr("group") }, { value: "spacer", label: qsTr("spacer") },
                    { value: "tabs", label: qsTr("tabs") }, { value: "split", label: qsTr("split panes") }] },
                value("WindowLabel", "label"), { kind: "text", key: "key", placeholder: qsTr("optional ID") },
                Object.assign(label(qsTr("columns")), { when: i => i.layout === "grid" }),
                Object.assign(value("FormColumns", "columns"), { when: i => i.layout === "grid" }),
                label(qsTr("size")), Object.assign(value("FormSize", "size"), { placeholder: qsTr("w:fill h:auto") }),
                Object.assign(label(qsTr("icon")), { when: i => ["column", "row", "grid", "group"].indexOf(i.layout) >= 0 }),
                Object.assign(value("FormIcon", "icon"), { when: i => ["column", "row", "grid", "group"].indexOf(i.layout) >= 0,
                    placeholder: qsTr("icon name") }),
                { kind: "dropdown", key: "style", options: [
                    { value: "", label: qsTr("plain") }, { value: "card", label: qsTr("card") }, { value: "panel", label: qsTr("panel") }],
                  when: i => ["column", "row", "grid", "group"].indexOf(i.layout) >= 0 }] },
            WindowDisplay: { icon: "info", connector: "part", head: [
                { kind: "dropdown", key: "display", options: [
                    { value: "heading", label: qsTr("heading") }, { value: "subheading", label: qsTr("subheading") },
                    { value: "body", label: qsTr("text") }, { value: "caption", label: qsTr("caption") },
                    { value: "divider", label: qsTr("divider") }, { value: "icon", label: qsTr("icon") },
                    { value: "table", label: qsTr("table") }, { value: "progress", label: qsTr("progress bar") },
                    { value: "chart", label: qsTr("bar chart") }, { value: "image", label: qsTr("image") }] },
                value("WindowLabel", "label"), { kind: "text", key: "key", placeholder: qsTr("optional ID") },
                Object.assign(label(qsTr("data")), { when: i => i.display !== "heading" && i.display !== "divider" }),
                Object.assign(value("FormData", "data"), { when: i => i.display !== "heading" && i.display !== "divider" }),
                { kind: "dropdown", key: "tone", options: [
                    { value: "", label: qsTr("default") }, { value: "muted", label: qsTr("muted") },
                    { value: "accent", label: qsTr("accent") }, { value: "success", label: qsTr("success") },
                    { value: "warning", label: qsTr("warning") }, { value: "danger", label: qsTr("danger") }],
                  when: i => ["heading", "subheading", "body", "caption", "icon"].indexOf(i.display) >= 0 },
                label(qsTr("size")), Object.assign(value("FormSize", "size"), { placeholder: qsTr("w:fill h:auto") }),
                Object.assign(label(qsTr("icon")), { when: i => i.display !== "divider" && i.display !== "icon" }),
                Object.assign(value("FormIcon", "icon"), { when: i => i.display !== "divider" && i.display !== "icon",
                    placeholder: qsTr("icon name") })] },
            WindowInput: { icon: "text-cursor-input", connector: "part", head: [
                { kind: "dropdown", key: "input", options: [
                    { value: "slider", label: qsTr("slider") }, { value: "multiline", label: qsTr("multiline text") },
                    { value: "list", label: qsTr("selectable list") }, { value: "table", label: qsTr("selectable table") },
                    { value: "file", label: qsTr("file picker") }, { value: "folder", label: qsTr("folder picker") }] },
                value("WindowLabel", "label"), label(qsTr("for")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                Object.assign(label(qsTr("items")), { when: i => i.input === "list" || i.input === "table" }),
                Object.assign(value("FormData", "options"), { when: i => i.input === "list" || i.input === "table" }),
                { kind: "text", key: "key", placeholder: qsTr("optional ID") },
                label(qsTr("size")), Object.assign(value("FormSize", "size"), { placeholder: qsTr("w:fill h:auto") }),
                label(qsTr("icon")), Object.assign(value("FormIcon", "icon"), { placeholder: qsTr("icon name") })] },
            WindowOnChange: { icon: "refresh-cw", connector: "part", mouths: ["body"], head: [label(qsTr("when this window edits")),
                { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }, label(qsTr("run"))] },
            ShowWindow: { icon: "app-window", mouths: ["body"], mouthConnectors: ["part"], head: [label(qsTr("show window")), value("WindowTitle", "title"), designWindow] },
            WindowTextBox: { icon: "text-cursor-input", connector: "part", head: [label(qsTr("text box")), value("WindowLabel", "label"),
                label(qsTr("for")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                { kind: "text", key: "key", placeholder: qsTr("optional ID") },
                label(qsTr("size")), Object.assign(value("FormSize", "size"), { placeholder: qsTr("w:fill h:auto") })] },
            WindowCheckbox: { icon: "circle-check", connector: "part", head: [label(qsTr("checkbox")), value("WindowLabel", "label"),
                label(qsTr("for")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                { kind: "text", key: "key", placeholder: qsTr("optional ID") },
                label(qsTr("size")), Object.assign(value("FormSize", "size"), { placeholder: qsTr("w:fill h:auto") })] },
            WindowChoice: { icon: "chevron-down", connector: "part", head: [label(qsTr("drop-down")), value("WindowLabel", "label"), label(qsTr("of")),
                { kind: "dropdown", key: "list", options: "lists" },
                label(qsTr("for")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                { kind: "text", key: "key", placeholder: qsTr("optional ID") },
                label(qsTr("size")), Object.assign(value("FormSize", "size"), { placeholder: qsTr("w:fill h:auto") })] },
            WindowButton: { icon: "square-mouse-pointer", connector: "part", mouths: ["body"], head: [label(qsTr("button")), value("WindowLabel", "label"),
                { kind: "dropdown", key: "close", options: [{ value: "stay", label: qsTr("that keeps it open") }, { value: "close", label: qsTr("that closes it") }],
                  encode: v => v === "close", decode: v => v ? "close" : "stay" }, label(qsTr("runs on click")),
                { kind: "text", key: "key", placeholder: qsTr("optional ID") },
                label(qsTr("size")), Object.assign(value("FormSize", "size"), { placeholder: qsTr("w:fill h:auto") }),
                label(qsTr("icon")), Object.assign(value("FormIcon", "icon"), { placeholder: qsTr("icon name") }),
                { kind: "dropdown", key: "variant", options: [
                    { value: "", label: qsTr("auto") }, { value: "primary", label: qsTr("primary") },
                    { value: "quiet", label: qsTr("quiet") }, { value: "danger", label: qsTr("danger") }] }] },
            WindowNote: { icon: "info", connector: "part", head: [label(qsTr("label")), value("WindowLabel", "text")] },
            ShowMenu: { icon: "list", head: [label(qsTr("menu of")), { kind: "dropdown", key: "list", options: "lists" },
                label(qsTr("at the mouse into")), { kind: "dropdown", key: "name", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            MoveWindow: { icon: "move", head: [
                { kind: "dropdown", key: "resize", options: [{ value: "move", label: qsTr("move") }, { value: "resize", label: qsTr("resize") }],
                  encode: v => v === "resize", decode: v => v ? "resize" : "move" },
                { kind: "dropdown", key: "by", options: windowMatchOptions }, ...windowTarget(),
                Object.assign(label(qsTr("to x")), { when: i => !i || !i.resize }), Object.assign(label(qsTr("to width")), { when: i => !!i && i.resize }),
                value("WindowX", "x"),
                Object.assign(label(qsTr("y")), { when: i => !i || !i.resize }), Object.assign(label(qsTr("height")), { when: i => !!i && i.resize }),
                value("WindowY", "y")] }
        };
    }

    // Images and object detection.
    function screenRows(p) {
        const { label, imagePieces, value, box, regionPieces, timeoutComponent, errorTimeoutComponent, toleranceComponent, regionComponent, pickComponent, countComponent, windowTarget } = p;
        const detectorSizeComponent = { key: "max_detector_side", label: qsTr("detector image size"), icon: "scan",
            fresh: () => numberValue(768), pieces: [
                label(qsTr("detector image at most")), value("ObservationMaxDetectorSide", "max_detector_side"), label(qsTr("px on its longest side"))
            ] };
        return {
            FindColor: { icon: "pipette", head: [label(qsTr("find color")), value("ColorValue", "color"), label(qsTr("put x in")),
                { kind: "dropdown", key: "x_variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                label(qsTr("y in")), { kind: "dropdown", key: "y_variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }],
                components: [toleranceComponent, regionComponent] },
            FindImage: { icon: "search", head: [label(qsTr("find")), ...imagePieces, label(qsTr("put x in")),
                { kind: "dropdown", key: "x_variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                label(qsTr("y in")), { kind: "dropdown", key: "y_variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }],
                components: [toleranceComponent, pickComponent, regionComponent, countComponent] },
            ClickImage: { icon: "mouse-pointer-click", head: [label(qsTr("click")),
                { kind: "dropdown", key: "button", options: [{ value: "Left", label: qsTr("left") }, { value: "Right", label: qsTr("right") }, { value: "Middle", label: qsTr("middle") }] },
                label(qsTr("on")), ...imagePieces],
                components: [toleranceComponent, pickComponent, regionComponent] },
            WaitForImage: { icon: "eye", components: [timeoutComponent, errorTimeoutComponent, toleranceComponent, regionComponent], head: [label(qsTr("wait until")), ...imagePieces,
                { kind: "dropdown", key: "appear", options: [{ value: "appears", label: qsTr("appears") }, { value: "gone", label: qsTr("disappears") }],
                  encode: v => v === "appears", decode: v => v ? "appears" : "gone" }] },
            DetectObjectsInWindow: { icon: "aperture", head: [label(qsTr("detect")), value("DetectLabel", "label"), label(qsTr("in")),
                { kind: "dropdown", key: "by", options: windowMatchOptions }, ...windowTarget(), ...regionPieces,
                label(qsTr("with")), value("DetectorUrl", "detector"), { kind: "button", action: "pickModel", icon: "box" }, label(qsTr("at least")), value("DetectConfidence", "confidence"), label(qsTr("% into")),
                { kind: "dropdown", key: "results_list", options: "lists" },
                { kind: "dropdown", key: "sort", options: detectionSortOptions },
                label(qsTr("count in")), { kind: "dropdown", key: "count_variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            ObserveWindow: { icon: "eye", components: [detectorSizeComponent], head: [label(qsTr("observe")), value("DetectLabel", "label"), label(qsTr("in")),
                { kind: "dropdown", key: "by", options: windowMatchOptions }, ...windowTarget(), ...regionPieces,
                label(qsTr("with")), value("DetectorUrl", "detector"), { kind: "button", action: "pickModel", icon: "box" },
                label(qsTr("at least")), value("DetectConfidence", "confidence"), label(qsTr("% within")), value("WaitTimeout", "timeout"),
                label(qsTr("ms, frame age at most")), value("ObservationMaxAge", "max_age"), label(qsTr("ms, store in")),
                { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] },
            WaitForDetection: { icon: "eye", head: [label(qsTr("wait until")), value("DetectLabel", "label"),
                { kind: "dropdown", key: "appear", options: [{ value: "appears", label: qsTr("appears") }, { value: "gone", label: qsTr("disappears") }],
                  encode: v => v === "appears", decode: v => v ? "appears" : "gone" },
                label(qsTr("in")), { kind: "dropdown", key: "by", options: windowMatchOptions }, ...windowTarget(), ...regionPieces,
                label(qsTr("with")), value("DetectorUrl", "detector"), { kind: "button", action: "pickModel", icon: "box" }, label(qsTr("at least")), value("DetectConfidence", "confidence"),
                label(qsTr("% for up to")), value("WaitTimeout", "timeout"), label(qsTr("ms"))] },
            AimStep: { icon: "crosshair", head: [label(qsTr("aim from center of")), { kind: "dropdown", key: "by", options: windowMatchOptions },
                ...windowTarget(), label(qsTr("toward x")), value("AimTargetX", "target_x"), label(qsTr("y")), value("AimTargetY", "target_y"),
                label(qsTr("gain")), value("AimGain", "gain"), label(qsTr("max step")), value("AimMaxStep", "max_step"),
                label(qsTr("deadzone")), value("AimDeadzone", "deadzone")] },
            AimAtDetection: { icon: "target", head: [label(qsTr("aim at item")), value("AimIndex", "index"), label(qsTr("of")),
                { kind: "dropdown", key: "results_list", options: "lists" },
                label(qsTr("gain")), value("AimGain", "gain"), label(qsTr("max step")), value("AimMaxStep", "max_step"),
                label(qsTr("deadzone")), value("AimDeadzone", "deadzone"), label(qsTr("hold")), value("AimSettle", "settle_ms"),
                label(qsTr("ms, up to")), value("WaitTimeout", "timeout"), label(qsTr("ms, result in")),
                { kind: "dropdown", key: "status_variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") }] }
        };
    }

    // The browser extension.
    function browserRows(p) {
        const { label, value, box, browserMatchComponent } = p;
        return {
            BrowserOpen: { icon: "external-link", head: [label(qsTr("open")), value("BrowserUrl", "url"),
                { kind: "dropdown", key: "new_tab", options: [{ value: "here", label: qsTr("in this tab") }, { value: "new", label: qsTr("in a new tab") }],
                  encode: v => v === "new", decode: v => v ? "new" : "here" }] },
            BrowserClick: { icon: "mouse-pointer-click", head: [label(qsTr("click element")), value("BrowserSelector", "selector")],
                components: [browserMatchComponent] },
            BrowserType: { icon: "text-cursor-input", head: [label(qsTr("type")), value("BrowserText", "text"), label(qsTr("into element")),
                value("BrowserSelector", "selector")], components: [browserMatchComponent] },
            BrowserWaitFor: { icon: "eye", head: [label(qsTr("wait until element")), value("BrowserSelector", "selector"),
                { kind: "dropdown", key: "appear", options: [{ value: "appears", label: qsTr("appears") }, { value: "gone", label: qsTr("disappears") }],
                  encode: v => v === "appears", decode: v => v ? "appears" : "gone" },
                label(qsTr("for up to")), value("WaitTimeout", "timeout"), label(qsTr("ms"))] },
            BrowserScript: { icon: "square-code", head: [label(qsTr("set")), { kind: "dropdown", key: "variable", options: () => page.variableChoices(), placeholder: qsTr("(no variable)") },
                label(qsTr("to result of JavaScript")), Object.assign(box("BrowserCode", "code", ""), { monospace: true })] }
        };
    }
    // END block rows
    // Hands every row, operator, icon and prefab to blockstitch's BlockRegistry.
    // Labels are read once, so the page calls this again in a new language.
    readonly property var designWindow: ({kind: "button", action: "designWindow", icon: "layout-grid", text: qsTr("Design Window")})
    function register() {
        // Blockwork's own icon set covers every icon below; the blocks draw
        // with blockstitch's, so hand it the ones it lacks.
        Stitch.Icons.add(Bw.Icons.paths);
        // Blockwork's own features and vocabulary; a neutral blockstitch host has none of these.
        BlockRegistry.strandMark = { text: qsTr("Recording target"), color: "" };
        BlockRegistry.registerDescriptors(hostDescriptors);
        BlockRegistry.registerIcons({
            WhenRan: "play", WhenBatteryDischargedTo: "battery-warning", WhenBatteryChargedTo: "battery-charging", WhenTime: "clock",
            WhenPowerPluggedIn: "plug-zap", WhenPowerUnplugged: "unplug", WhenClipboardChanged: "clipboard-check", WhenKey: "keyboard",
            Text: "text-cursor", Key: "keyboard", Button: "mouse-pointer-click", MoveMouse: "move", Scroll: "mouse", Command: "terminal",
            OpenApp: "app-window", CloseApp: "square-x", SetClipboard: "clipboard", Wait: "clock"
        });
        BlockRegistry.registerOperators(operatorRows());
        const p = rowPieces();
        const rows = Object.assign({}, eventRows(p), inputRows(p), controlRows(p), dataRows(p), systemRows(p), screenRows(p), browserRows(p));
        BlockRegistry.registerRows(rows);
        BlockRegistry.registerVariableFields({
            WhenWebhook: ["variable"], AskText: ["name"], AskYesNo: ["name"], AskChoice: ["name"],
            HttpRequest: ["variable"], BrowserScript: ["variable"],
            FindImage: ["x_variable", "y_variable", "count_variable"], FindColor: ["x_variable", "y_variable"],
            AskFile: ["name"], ReadKeys: ["name"], ShowMenu: ["name"],
            WindowTextBox: ["name"], WindowCheckbox: ["name"], WindowChoice: ["name"], WindowInput: ["name"], WindowOnChange: ["name"],
            DetectObjectsInWindow: ["count_variable"], ObserveWindow: ["variable"], AimAtDetection: ["status_variable"],
            ForEachItem: ["variable"], ForEachKey: ["variable"], ForEachPart: ["variable"], ForEachFile: ["variable"]
        });
        BlockRegistry.registerPrefabs({
            GamepadButton:{button:"South",direction:"Click"},
            GamepadButtonPulse: {button: "South", duration: numberValue(100), guard_observation: true},
            GamepadStick:{stick:"Left",x:numberValue(0),y:numberValue(0)},
            GamepadSteer: {left_x: numberValue(0), left_y: numberValue(0), right_x: numberValue(0), right_y: numberValue(0)},
            GamepadStickPulse: {stick: "Left", x: numberValue(0), y: numberValue(0), duration: numberValue(100)},
            GamepadTrigger:{left:true,amount:numberValue(0)},
            GamepadTriggerPulse: {left: true, amount: numberValue(1), duration: numberValue(100), guard_observation: true},
            WhenNativeUiChanged:{selector:textValue("scope=Focused;name=Save;role=push button"),property:"Enabled"},
            WhenGamepadButton:{controller:textValue(""),button:"South",pressed:true},
            WhenGamepadConnection:{controller:textValue(""),connected:true},
            WhenGamepadAxis:{controller:textValue(""),axis:"LeftX",threshold:numberValue(0.5),above:true},
            NativeUiAction: {selector: textValue("scope=Focused;name=Save;role=push button"),action: "Invoke",value: textValue("")},
            TouchGesture: {gesture: "Swipe", fingers: 1, x: numberValue(25), y: numberValue(50), end_x: numberValue(75), end_y: numberValue(50), duration: numberValue(500), span: numberValue(10), amount: numberValue(1.5), normalized: true, monitor: 0},
            TouchSequence: {sequence: textValue(JSON.stringify({version: 1, frames: [{at_ms: 0, contacts: [{id: 0, x: 250000, y: 500000}]}, {at_ms: 250, contacts: [{id: 0, x: 750000, y: 500000}]}, {at_ms: 251, contacts: []}]})), normalized: true, monitor: 0},
            Command: { command: "" },
            WhenBatteryDischargedTo: { threshold: numberValue(20) },
            WhenBatteryChargedTo: { threshold: numberValue(100) },
            Wait: { duration: numberValue(1000) },
            Text: { text: textValue("text") },
            Key: () => ({ key: textValue(page.sidebarKey), direction: "Click" }),
            WhenKey: () => ({ key: textValue(page.sidebarKey), direction: "Press" }),
            RemapKey: { from: textValue("CapsLock"), to: textValue("Escape") },
            WaitForKey: () => ({ key: textValue(page.sidebarKey), pressed: true }),
            ReadKeys: () => ({ name: page.firstVariableName(), end_keys: textValue("Return") }),
            WaitForApp: { pattern: textValue("firefox"), running: true },
            WaitForClipboard: {},
            CopyFile: { path: textValue("~/notes.txt"), to: textValue("~/Documents"), move_file: false },
            DeleteFile: { path: textValue("~/old.txt") },
            MakeFolder: { path: textValue("~/new folder") },
            AskFile: () => ({ prompt: textValue(qsTr("Pick a file")), folder: false, name: page.firstVariableName() }),
            KillProcess: { pid: numberValue(0) },
            SetVolume: { volume: numberValue(50) },
            SetMute: { mode: "Toggle" },
            PlaySound: { path: textValue("~/sound.wav") },
            Power: { action: "Lock" },
            SetWindow: { setting: "Opacity", pattern: textValue("Firefox"), by: "Title", value: numberValue(80) },
            UseCoordinates: { window: true, pattern: textValue("Firefox"), by: "Title" },
            InWindow: { pattern: textValue("Kate"), by: "App", front: false, or_front: false, body: [] },
            ShowTooltip: { text: textValue(qsTr("Hello!")), place: "Mouse", duration: numberValue(3000) },
            ShowMenu: () => ({ list: page.firstListName(), name: page.firstVariableName() }),
            OpenFormWindow: { window: textValue("my-window"), title: textValue(qsTr("My window")), width: numberValue(640), height: numberValue(480), body: [] },
            CloseFormWindow: { window: textValue("my-window") },
            WaitForFormWindow: { window: textValue("my-window") },
            SetFormWindowTitle: { window: textValue("my-window"), title: textValue(qsTr("My window")) },
            ResizeFormWindow: { window: textValue("my-window"), width: numberValue(640), height: numberValue(480) },
            SetFormComponent: { window: textValue("my-window"), component: textValue("details"), property: "visible", state: numberValue(1) },
            WindowLayout: { layout: "column", label: textValue(""), key: "", columns: numberValue(2), body: [], size: textValue(""), icon: textValue(""), style: "" },
            WindowDisplay: { display: "heading", label: textValue(qsTr("Heading")), data: textValue(""), key: "", size: textValue(""), tone: "", icon: textValue("") },
            WindowInput: () => ({ input: "slider", label: textValue(qsTr("Value")), name: page.firstVariableName(), options: textValue('["First", "Second"]'), key: "", size: textValue(""), icon: textValue("") }),
            WindowOnChange: () => ({ name: page.firstVariableName(), body: [] }),
            ShowWindow: { title: textValue(qsTr("My window")), body: [] },
            WindowTextBox: () => ({ label: textValue(qsTr("Name")), name: page.firstVariableName(), key: "", size: textValue("") }),
            WindowCheckbox: () => ({ label: textValue(qsTr("Turned on")), name: page.firstVariableName(), key: "", size: textValue("") }),
            WindowChoice: () => ({ label: textValue(qsTr("Pick one")), list: page.firstListName(), name: page.firstVariableName(), key: "", size: textValue("") }),
            WindowButton: { label: textValue(qsTr("Go")), close: false, body: [], key: "", size: textValue(""), icon: textValue(""), variant: "" },
            WindowNote: { text: textValue("") },
            FindColor: () => ({ color: textValue("#ff0000"), x_variable: page.firstVariableName(), y_variable: page.firstVariableName() }),
            Button: { button: "Left", direction: "Click" },
            MoveMouse: { x: numberValue(0), y: numberValue(0), coordinate: "Relative" },
            Scroll: { amount: numberValue(4), axis: "Vertical" },
            OpenApp: { command: "", name: "", icon: null },
            CloseApp: { command: "", name: "", icon: null },
            SetClipboard: { value: textValue("text") },
            CommandWait: { command: "" },
            WhenAt: () => ({ at: textValue(Qt.formatDateTime(new Date(Date.now() + 3600000), "yyyy-MM-dd HH:00")) }),
            WhenSignal: () => ({ name: textValue(page.macro && page.macro.signals.length ? page.macro.signals[0] : "go"), expression: false }),
            WhenWebhook: () => ({ path: textValue("hello"), variable: page.firstVariableName() }),
            SendSignal: () => ({ name: textValue(page.macro && page.macro.signals.length ? page.macro.signals[0] : "go"), expression: false, wait: true }),
            AskText: () => ({ prompt: textValue(qsTr("What's your name?")), default: textValue(""), name: page.firstVariableName() }),
            AskYesNo: () => ({ prompt: textValue(qsTr("Continue?")), name: page.firstVariableName() }),
            AskChoice: () => ({ prompt: textValue(qsTr("Pick one")), list: page.firstListName(), name: page.firstVariableName() }),
            ShowMessage: { message: textValue(qsTr("Done!")) },
            WhenWindow: { pattern: textValue("Firefox"), by: "Any", focused: true },
            WhenFileChanged: { path: textValue("~/notes.txt") },
            WhenTyped: { text: textValue(";addr"), erase: true },
            WhenApp: { pattern: textValue("firefox"), started: true },
            WhenIdle: { minutes: numberValue(5) },
            WhenTrayItem: { label: textValue(qsTr("Run my macro")) },
            WhenScreenLock: { locked: true },
            WhenCron: { expression: textValue("0 9 * * mon-fri") },
            WhenTime: { schedule: { kind: "Daily" }, time: textValue("09:00") },
            WhenNetwork: { connected: true },
            WhenUsb: { pattern: textValue(""), connected: true },
            WhenMouseButton: { button: "Back", pressed: true },
            SplitIntoList: () => ({ text: textValue("a,b,c"), separator: textValue(","), name: page.firstListName() }),
            SetDictKey: () => ({ name: page.firstDictName(), key: textValue("key"), value: textValue("value") }),
            DeleteDictKey: () => ({ name: page.firstDictName(), key: textValue("key") }),
            ClearDict: () => ({ name: page.firstDictName() }),
            DictFromJson: () => ({ text: textValue('{"key": "value"}'), name: page.firstDictName() }),
            ForEachItem: () => ({ list: page.firstListName(), variable: page.firstVariableName(), body: [] }),
            ForEachKey: () => ({ dict: page.firstDictName(), variable: page.firstVariableName(), body: [] }),
            ForEachPart: () => ({ text: textValue("a,b,c"), separator: textValue(","), variable: page.firstVariableName(), body: [] }),
            ForEachFile: () => ({ folder: textValue("~"), variable: page.firstVariableName(), body: [] }),
            PasteText: { text: textValue(qsTr("Hello!")) },
            WithLock: { name: textValue("keyboard"), body: [] },
            WithInputBlocked: { body: [] },
            WriteFile: { path: textValue("~/notes.txt"), text: textValue("hello"), append: true },
            HttpRequest: () => ({ method: "GET", url: textValue("https://example.com"), body: textValue(""), headers: textValue(""),
                variable: page.firstVariableName() }),
            Notify: { title: textValue("Blockwork"), message: textValue(qsTr("Done!")) },
            Log: { value: textValue(qsTr("checkpoint")) },
            TryCatch: { body: [], catch_body: [] },
            RunWithin: { duration: numberValue(1000), body: [] },
            ThrowError: { message: textValue(qsTr("something went wrong")) },
            Stop: { scope: "All" },
            Retry: { count: numberValue(3), delay: numberValue(1000), body: [] },
            WindowAction: { action: "Focus", by: "Title", pattern: textValue("Firefox") },
            MoveWindow: { pattern: textValue("Firefox"), by: "Title", resize: false, x: numberValue(0), y: numberValue(0) },
            RunMacro: () => ({ target: textValue(otherMacroName()), wait: true }),
            StopMacroNamed: () => ({ target: textValue(otherMacroName()) }),
            SetGlobal: () => ({ name: textValue(firstGlobalName()), value: numberValue(0) }),
            ChangeGlobal: () => ({ name: textValue(firstGlobalName()), by: numberValue(1) }),
            WaitUntil: { condition: { kind: "Bool" } },
            FindImage: () => ({ image: "", x_variable: page.firstVariableName(),
                y_variable: page.firstVariableName() }),
            ClickImage: { image: "", button: "Left" },
            WaitForImage: { image: "", appear: true },
            DetectObjectsInWindow: () => ({ pattern: textValue("Minecraft"), by: "Title", detector: textValue(defaultDetector),
                label: textValue("player"), confidence: numberValue(50), sort: "Closest", results_list: page.firstListName(), region: "",
                count_variable: page.firstVariableName() }),
            ObserveWindow: () => ({ pattern: textValue(""), by: "Title", detector: textValue(defaultDetector),
                label: textValue(""), confidence: numberValue(50), timeout: numberValue(750), max_age: numberValue(250),
                variable: page.firstVariableName(), region: "" }),
            WaitForDetection: { pattern: textValue("Minecraft"), by: "Title", detector: textValue(defaultDetector),
                label: textValue("player"), confidence: numberValue(50), appear: true, timeout: numberValue(10000), region: "" },
            AimStep: { pattern: textValue("Minecraft"), by: "Title", target_x: numberValue(0), target_y: numberValue(0),
                gain: numberValue(0.5), max_step: numberValue(40), deadzone: numberValue(6) },
            AimAtDetection: () => ({ results_list: page.firstListName(), index: numberValue(1), gain: numberValue(0.5),
                max_step: numberValue(40), deadzone: numberValue(6), settle_ms: numberValue(150), timeout: numberValue(3000),
                status_variable: page.firstVariableName() }),
            BrowserOpen: { url: textValue("https://example.com"), new_tab: false },
            BrowserClick: { selector: textValue("text=Sign in") },
            BrowserType: { text: textValue(qsTr("Hello!")), selector: textValue("focused") },
            BrowserWaitFor: { selector: textValue("text=Done"), appear: true, timeout: numberValue(10000) },
            BrowserScript: () => ({ code: textValue("document.title"), variable: page.firstVariableName() })
        });
    }
}
