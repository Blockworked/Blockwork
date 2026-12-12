import QtQuick
import com.blockworked.Blockstitch 1.0
import com.blockworked.Blockstitch 1.0 as Stitch
import com.blockworked.Blockwork 1.0 as Bw

import "BlockCatalogData.js" as Vocabulary

QtObject {
    required property Item page
    readonly property BlockHelp help: BlockHelp {}
    readonly property var paletteSections: materialize(Vocabulary.data.paletteSections)
    readonly property var listInstructionTypes: Vocabulary.data.listInstructionTypes
    readonly property var dictInstructionTypes: Vocabulary.data.dictInstructionTypes
    readonly property string defaultDetector: "http://127.0.0.1:8765/detect"
    readonly property var categories: {
        const out = {};
        for (const s of paletteSections) for (const name of s.items) if (!out[name]) out[name] = s.category;
        return out;
    }
    readonly property var extraOperators: Object.keys(Vocabulary.data.operators).map(op => {
        const descriptor = hostDescriptors.find(d => d.op === op);
        const spec = [op, Vocabulary.data.operators[op].result, descriptor ? descriptor.arity : 0];
        if (op === "GlobalVariable") spec.push([textValue(firstGlobalName())]);
        return spec;
    })

    function categoryOf(name) { return categories[name] || ""; }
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
    function numberValue(n) { return { kind: "Number", value: n }; }
    function textValue(t) { return { kind: "Text", value: t }; }
    function firstGlobalName() { return (page.appState.globals || []).length ? page.appState.globals[0].name : ""; }
    // A fresh block of this type: its prefab from register(), else
    // blockstitch's defaults for the shared control, variable and list blocks.
    function defaultInstruction(type) {
        const fresh = BlockRegistry.prefab(type) || page.sharedPrefab(type);
        fresh.id = BlockRegistry.newId();
        return fresh;
    }
    // Another macro's name, for the Run macro prefab.
    function otherMacroName() {
        const names = page.appState.macro_names || [];
        const mine = page.macro ? page.macro.name : "";
        return names.find(n => n && n !== mine) || "";
    }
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
    function field(record, path) {
        for (const key of path.split(".")) record = record == null ? undefined : record[key];
        return record;
    }

    function matches(rule, instruction) {
        if (rule.all) return rule.all.every(r => matches(r, instruction));
        if (rule.any) return rule.any.some(r => matches(r, instruction));
        if (rule.not) return !matches(rule.not, instruction);
        if (rule.instruction) return !!instruction;
        const value = rule.state ? field(page.appState, rule.state) : field(instruction, rule.field);
        if ("eq" in rule) return value === rule.eq;
        if ("gt" in rule) return value > rule.gt;
        if (rule.nonblank) return typeof value === "string" && value.trim().length > 0;
        return !!value;
    }

    function translated(spec, instruction) {
        let text = qsTranslate("BlockCatalog", spec.$tr);
        if ("arg" in spec) text = text.arg(typeof spec.arg === "object" ? field(instruction, spec.arg.$field) : spec.arg);
        return spec.uppercase ? text.toUpperCase() : text;
    }

    function rowText(spec, instruction) {
        if (typeof spec === "string") return spec;
        if (spec.$field) return field(instruction, spec.$field);
        return translated(spec, instruction);
    }

    function launchSummary(instruction) {
        const launch = instruction && instruction.launch;
        if (!launch) return "";
        const args = (launch.args || "").trim();
        if (args) return args.length > 28 ? args.slice(0, 27) + "…" : args;
        return launch.working_dir || (launch.env && launch.env.length) ? qsTr("custom") : "";
    }

    function options(source) {
        switch (source) {
        case "variables": return page.variableChoices();
        case "globals": return page.globalChoices();
        case "secrets": {
            const names = page.appState.secret_names || [];
            return names.length ? names.map(name => ({ value: name, label: name }))
                                : [{ value: "", label: qsTr("(add one in Settings)") }];
        }
        }
    }

    function display(source, value) {
        switch (source) {
        case "windowApp": return page.appLabel(value, "window");
        case "runningApp": return page.appLabel(value, "process");
        case "nativeUi": return nativeUiLabel(value);
        case "controller": return value || qsTr("Any single controller");
        case "touchPaths": return qsTr("Edit paths");
        case "time": return Schedules.timeLabel(value);
        case "dateTime": return Schedules.dateTimeLabel(value);
        case "schedule": return Schedules.scheduleLabel(value);
        }
    }

    function convert(rule, value, instruction) {
        const [kind, arg, fallback] = rule;
        const schedule = (instruction && instruction.schedule) || { kind: "Daily" };
        switch (kind) {
        case "is": return value === arg;
        case "boolean": return value ? arg : fallback;
        case "default": return value || arg;
        case "number": return Number(value);
        case "string": return String(value);
        case "scheduleRead":
            if (!value) return fallback;
            return arg === "month" || arg === "day" ? String(value[arg]) : value[arg];
        case "scheduleWrite":
            return Object.assign({}, schedule, { [arg]: arg === "weekday" ? value : Number(value) });
        case "scheduleKind":
            switch (value) {
            case "Weekly": return { kind: value, weekday: schedule.weekday || "Monday" };
            case "Monthly": return { kind: value, day: schedule.day || 1 };
            case "Yearly": return { kind: value, month: schedule.month || 1, day: schedule.day || 1 };
            default: return { kind: "Daily" };
            }
        }
    }

    function defaultValue(source) {
        switch (source) {
        case "firstVariable": return page.firstVariableName();
        case "firstList": return page.firstListName();
        case "firstDict": return page.firstDictName();
        case "sidebarKey": return page.sidebarKey;
        case "firstGlobal": return firstGlobalName();
        case "otherMacro": return otherMacroName();
        case "firstSignal": return page.macro && page.macro.signals.length ? page.macro.signals[0] : "go";
        case "nextHour": return Qt.formatDateTime(new Date(Date.now() + 3600000), "yyyy-MM-dd HH:00");
        }
    }

    function materialize(spec) {
        if (Array.isArray(spec)) return spec.map(materialize);
        if (!spec || typeof spec !== "object") return spec;
        if (spec.$tr !== undefined) return translated(spec);
        if (spec.$default) return defaultValue(spec.$default);
        if (spec.$fresh !== undefined) return () => materialize(spec.$fresh);
        if (spec.$month) return Schedules.monthName(spec.$month);
        if (spec.$options) return () => options(spec.$options);
        if (spec.$display) return value => display(spec.$display, value);
        if (spec.$codec) return (value, instruction) => convert(spec.$codec, value, instruction);
        if (spec.$textSource === "launchSummary") return launchSummary;
        if (spec.$textIf) {
            const rule = spec.$textIf;
            return instruction => rowText(field(instruction, rule.field) ? rule.yes : rule.no, instruction);
        }
        if (spec.$conditional) {
            const rule = spec.$conditional;
            return instruction => matches(rule.condition, instruction) ? rule.yes : rule.no;
        }

        const result = {};
        for (const name of Object.keys(spec)) {
            const value = spec[name];
            if (name === "when" || name === "present") result[name] = instruction => matches(value, instruction);
            else result[name] = materialize(value);
        }
        return result;
    }

    function register() {
        const data = Vocabulary.data;
        Stitch.Icons.add(Bw.Icons.paths);
        BlockRegistry.strandMark = materialize(data.strandMark);
        BlockRegistry.registerDescriptors(hostDescriptors);
        BlockRegistry.registerIcons(data.icons);
        BlockRegistry.registerOperators(materialize(data.operators));
        BlockRegistry.registerRows(materialize(data.rows));
        BlockRegistry.registerVariableFields(data.variableFields);
        const prefabs = {};
        for (const type of Object.keys(data.prefabs)) prefabs[type] = () => materialize(data.prefabs[type]);
        BlockRegistry.registerPrefabs(prefabs);
    }
}
