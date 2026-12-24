.pragma library

// Shared with the Rust editor. Keep this object valid JSON.
var data = {
  "paletteSections": [
    {
      "category": "events",
      "title": {"$tr": "Start"},
      "items": ["WhenRan", "WhenTrayItem", "WhenSystemStarts", "WhenSignal", "WhenWebhook"]
    },
    {
      "category": "events",
      "title": {"$tr": "Keyboard and mouse"},
      "items": ["WhenKey", "RemapKey", "WhenTyped", "WhenMouseButton"]
    },
    {
      "category": "events",
      "title": {"$tr": "Controllers"},
      "items": ["WhenGamepadButton", "WhenGamepadConnection", "WhenGamepadAxis"]
    },
    {"category": "events", "title": {"$tr": "Time"}, "items": ["WhenTime", "WhenAt", "WhenCron", "WhenIdle"]},
    {"category": "events", "title": {"$tr": "Apps and windows"}, "items": ["WhenApp", "WhenWindow"]},
    {"category": "events", "title": {"$tr": "Files and clipboard"}, "items": ["WhenFileChanged", "WhenClipboardChanged"]},
    {
      "category": "events",
      "title": {"$tr": "Computer"},
      "items": [
        "WhenPowerPluggedIn",
        "WhenPowerUnplugged",
        "WhenBatteryDischargedTo",
        "WhenBatteryChargedTo",
        "WhenScreenLock",
        "WhenNetwork",
        "WhenUsb"
      ]
    },
    {
      "category": "input",
      "title": {"$tr": "Keyboard"},
      "items": ["Text", "PasteText", "Key", "KeyHeld", "WaitForKey", "ReadKeys"]
    },
    {"category": "input", "title": {"$tr": "Blocking input"}, "items": ["WithInputBlocked"]},
    {
      "category": "input",
      "title": {"$tr": "Controller input"},
      "items": [
        "GamepadConnected",
        "GamepadButtonDown",
        "GamepadAxisValue",
        "GamepadButton",
        "GamepadButtonPulse",
        "GamepadStick",
        "GamepadStickPulse",
        "GamepadSteer",
        "GamepadTrigger",
        "GamepadTriggerPulse",
        "ResetGamepad"
      ]
    },
    {
      "category": "system",
      "title": {"$tr": "Native UI"},
      "items": ["WhenNativeUiChanged", "NativeUiAction", "NativeUiExists", "NativeUiEnabled", "NativeUiText", "NativeUiValue"]
    },
    {"category": "input", "title": {"$tr": "Touch"}, "items": ["TouchGesture", "TouchSequence"]},
    {"category": "input", "title": {"$tr": "Mouse"}, "items": ["Button", "MoveMouse", "Scroll", "MousePosition"]},
    {"category": "control", "title": {"$tr": "Waiting"}, "items": ["Wait", "WaitUntil", "RunWithin"]},
    {"category": "control", "title": {"$tr": "Conditions"}, "items": ["If", "IfElse"]},
    {
      "category": "control",
      "title": {"$tr": "Loops"},
      "items": ["Repeat", "Forever", "While", "ForEachItem", "ForEachKey", "ForEachPart", "ForEachFile", "EscapeLoop", "ContinueLoop"]
    },
    {"category": "control", "title": {"$tr": "Errors"}, "items": ["TryCatch", "Retry", "ThrowError", "LastError"]},
    {"category": "control", "title": {"$tr": "Stopping"}, "items": ["Stop", "Return"]},
    {"category": "control", "title": {"$tr": "Other macros"}, "items": ["RunMacro", "StopMacroNamed", "MacroRunning"]},
    {"category": "control", "title": {"$tr": "Signals and locks"}, "items": ["SendSignal", "WithLock"]},
    {
      "category": "data",
      "title": {"$tr": "Variables"},
      "action": "makeVariable",
      "items": ["@variables", "SetVariable", "ChangeVariable"]
    },
    {
      "category": "data",
      "title": {"$tr": "Global variables"},
      "action": "makeGlobal",
      "actionText": {"$tr": "Make a Global"},
      "items": ["GlobalVariable", "SetGlobal", "ChangeGlobal"]
    },
    {
      "category": "data",
      "title": {"$tr": "Lists"},
      "action": "makeList",
      "items": [
        "@lists",
        "ListItem",
        "ListItemNumber",
        "ListAmount",
        "ListLength",
        "ListContains",
        "ListItemExists",
        "ListIsEmpty",
        "ListAsJson",
        "AddToList",
        "DeleteOfList",
        "DeleteAllOfList",
        "ShiftList",
        "InsertIntoList",
        "ReplaceItemOfList",
        "ReverseList",
        "SplitIntoList"
      ]
    },
    {
      "category": "data",
      "title": {"$tr": "Dicts"},
      "action": "makeDict",
      "items": [
        "@dicts",
        "DictValue",
        "DictHasKey",
        "DictSize",
        "DictKeys",
        "DictAsJson",
        "DictIsEmpty",
        "SetDictKey",
        "DeleteDictKey",
        "ClearDict",
        "DictFromJson"
      ]
    },
    {"category": "data", "title": {"$tr": "Secrets"}, "items": ["Secret"]},
    {
      "category": "operators",
      "title": {"$tr": "Math"},
      "items": ["Add", "Sub", "Mul", "Div", "Mod", "Round", "Math", "Random", "FormatNumber"]
    },
    {
      "category": "operators",
      "title": {"$tr": "Text"},
      "items": [
        "Join",
        "Join3",
        "NewLine",
        "Tab",
        "Length",
        "LetterOf",
        "IndexOf",
        "LastIndexOf",
        "Substring",
        "Case",
        "Trim",
        "TextCheck",
        "TextReplace",
        "SplitPart",
        "SplitCount",
        "RegexFind",
        "RegexReplace"
      ]
    },
    {
      "category": "operators",
      "title": {"$tr": "Comparisons and logic"},
      "items": ["Eq", "Neq", "Gt", "Lt", "Gte", "Lte", "And", "Or", "Not", "True", "False"]
    },
    {
      "category": "operators",
      "title": {"$tr": "Dates and times"},
      "items": ["CurrentTime", "Timestamp", "FormatDate", "ParseDate", "DatePart"]
    },
    {
      "category": "system",
      "title": {"$tr": "Apps and commands"},
      "items": [
        "OpenApp",
        "CloseApp",
        "Command",
        "CommandWait",
        "AppRunning",
        "WaitForApp",
        "AppPid",
        "KillProcess",
        "ShellOutput",
        "ShellSucceeded",
        "CommandExitCode"
      ]
    },
    {
      "category": "system",
      "title": {"$tr": "Windows"},
      "items": [
        "WindowAction",
        "MoveWindow",
        "SetWindow",
        "UseCoordinates",
        "InWindow",
        "ActiveWindowTitle",
        "ActiveWindowApp",
        "WindowExists",
        "WindowInfo",
        "WindowList",
        "WindowPid"
      ]
    },
    {
      "category": "system",
      "title": {"$tr": "Clipboard"},
      "items": [
        "ClipboardText",
        "ClipboardHasImage",
        "ClipboardHasFiles",
        "SetClipboard",
        "WaitForClipboard",
        "SaveClipboard",
        "RestoreClipboard"
      ]
    },
    {
      "category": "system",
      "title": {"$tr": "Files"},
      "items": ["WriteFile", "ReadFile", "FileExists", "ListDirectory", "CopyFile", "DeleteFile", "MakeFolder", "FileInfo"]
    },
    {"category": "system", "title": {"$tr": "Web"}, "items": ["HttpRequest", "HttpGet", "JsonGet"]},
    {
      "category": "system",
      "title": {"$tr": "Messages and dialogs"},
      "items": ["Notify", "ShowMessage", "ShowTooltip", "AskText", "AskYesNo", "AskChoice", "AskFile", "ShowMenu", "Log"]
    },
    {
      "category": "system",
      "title": {"$tr": "Your own windows"},
      "items": [
        "ShowWindow",
        "WindowTextBox",
        "WindowCheckbox",
        "WindowChoice",
        "WindowButton",
        "WindowNote",
        "WindowLayout",
        "WindowDisplay",
        "WindowInput",
        "WindowOnChange"
      ]
    },
    {
      "category": "system",
      "title": {"$tr": "Manage form windows"},
      "items": [
        "OpenFormWindow",
        "FormWindowOpen",
        "CloseFormWindow",
        "WaitForFormWindow",
        "SetFormWindowTitle",
        "ResizeFormWindow",
        "SetFormComponent"
      ]
    },
    {
      "category": "system",
      "title": {"$tr": "Computer"},
      "items": [
        "PluggedIn",
        "BatteryPercentage",
        "IdleSeconds",
        "ScreenLocked",
        "NetworkConnected",
        "UsbConnected",
        "SystemInfo",
        "EnvVar",
        "Power"
      ]
    },
    {"category": "system", "title": {"$tr": "Sound"}, "items": ["SetVolume", "SetMute", "PlaySound", "Volume", "Muted"]},
    {"category": "screen", "title": {"$tr": "Images"}, "items": ["FindImage", "ClickImage", "WaitForImage"]},
    {
      "category": "screen",
      "title": {"$tr": "Colors and text"},
      "items": ["PixelColor", "AverageColor", "ColorsMatch", "FindColor", "ScreenText"]
    },
    {"category": "screen", "title": {"$tr": "Monitors"}, "items": ["ScreenSize", "MonitorCount", "MonitorInfo"]},
    {
      "category": "screen",
      "title": {"$tr": "Object detection"},
      "items": ["DetectObjectsInWindow", "ObserveWindow", "WaitForDetection", "Detection", "DetectionRecords", "AimStep", "AimAtDetection"]
    },
    {"category": "browser", "title": {"$tr": "Tabs"}, "items": ["BrowserOpen", "BrowserConnected", "PageUrl", "PageTitle"]},
    {
      "category": "browser",
      "title": {"$tr": "Page elements"},
      "items": ["BrowserClick", "BrowserType", "BrowserWaitFor", "ElementText", "ElementExists", "ElementCount"]
    },
    {"category": "browser", "title": {"$tr": "Scripts"}, "items": ["BrowserScript"]}
  ],
  "listInstructionTypes": [
    "AddToList",
    "DeleteOfList",
    "DeleteAllOfList",
    "ShiftList",
    "InsertIntoList",
    "ReplaceItemOfList",
    "ReverseList",
    "SplitIntoList"
  ],
  "dictInstructionTypes": ["SetDictKey", "DeleteDictKey", "ClearDict", "DictFromJson"],
  "strandMark": {"text": {"$tr": "Recording target"}, "color": ""},
  "operators": {
    "GamepadConnected": {
      "prefix": {"$tr": "controller"},
      "suffix": {"$tr": "connected?"},
      "result": "bool",
      "pickArg": {"index": 0, "action": "pickController", "icon": "gamepad-2"}
    },
    "GamepadButtonDown": {
      "prefix": {"$tr": "controller"},
      "infix": {"$tr": "button pressed"},
      "result": "bool",
      "enumArg": {
        "index": 1,
        "options": [
          {"value": "South", "label": "South"},
          {"value": "East", "label": "East"},
          {"value": "North", "label": "North"},
          {"value": "West", "label": "West"},
          {"value": "LeftShoulder", "label": "LeftShoulder"},
          {"value": "RightShoulder", "label": "RightShoulder"},
          {"value": "LeftStick", "label": "LeftStick"},
          {"value": "RightStick", "label": "RightStick"},
          {"value": "Select", "label": "Select"},
          {"value": "Start", "label": "Start"},
          {"value": "Mode", "label": "Mode"},
          {"value": "DPadUp", "label": "DPadUp"},
          {"value": "DPadDown", "label": "DPadDown"},
          {"value": "DPadLeft", "label": "DPadLeft"},
          {"value": "DPadRight", "label": "DPadRight"}
        ]
      },
      "pickArg": {"index": 0, "action": "pickController", "icon": "gamepad-2"}
    },
    "GamepadAxisValue": {
      "prefix": {"$tr": "controller"},
      "infix": {"$tr": "axis"},
      "result": "number",
      "enumArg": {
        "index": 1,
        "options": [
          {"value": "LeftX", "label": "LeftX"},
          {"value": "LeftY", "label": "LeftY"},
          {"value": "RightX", "label": "RightX"},
          {"value": "RightY", "label": "RightY"},
          {"value": "LeftTrigger", "label": "LeftTrigger"},
          {"value": "RightTrigger", "label": "RightTrigger"}
        ]
      },
      "pickArg": {"index": 0, "action": "pickController", "icon": "gamepad-2"}
    },
    "NativeUiExists": {
      "prefix": {"$tr": "native element"},
      "suffix": {"$tr": "exists?"},
      "result": "bool",
      "pickArg": {"index": 0, "action": "pickNativeUi", "icon": "scan"}
    },
    "NativeUiEnabled": {
      "prefix": {"$tr": "native element"},
      "suffix": {"$tr": "enabled?"},
      "result": "bool",
      "pickArg": {"index": 0, "action": "pickNativeUi", "icon": "scan"}
    },
    "NativeUiText": {
      "prefix": {"$tr": "text of native element"},
      "result": "text",
      "pickArg": {"index": 0, "action": "pickNativeUi", "icon": "scan"}
    },
    "NativeUiValue": {
      "prefix": {"$tr": "value of native element"},
      "result": "number",
      "pickArg": {"index": 0, "action": "pickNativeUi", "icon": "scan"}
    },
    "BatteryPercentage": {"prefix": {"$tr": "battery percentage"}, "result": "number"},
    "PluggedIn": {"prefix": {"$tr": "plugged in?"}, "result": "bool"},
    "ClipboardText": {"prefix": {"$tr": "clipboard text"}, "result": "text"},
    "ClipboardHasImage": {"prefix": {"$tr": "clipboard has image"}, "result": "bool"},
    "ClipboardHasFiles": {"prefix": {"$tr": "clipboard has files"}, "result": "bool"},
    "ReadFile": {"prefix": {"$tr": "contents of file"}, "result": "text"},
    "FileExists": {"prefix": {"$tr": "file"}, "suffix": {"$tr": "exists?"}, "result": "bool"},
    "ListDirectory": {"prefix": {"$tr": "files in folder"}, "result": "text"},
    "FileInfo": {
      "infix": {"$tr": "of file"},
      "result": "number",
      "enumArg": {
        "index": 0,
        "options": [{"value": "size", "label": {"$tr": "size in bytes"}}, {"value": "modified", "label": {"$tr": "time changed"}}]
      }
    },
    "HttpGet": {"prefix": {"$tr": "fetch"}, "result": "text"},
    "JsonGet": {"prefix": {"$tr": "get"}, "infix": {"$tr": "from JSON"}, "result": "text"},
    "ShellOutput": {"prefix": {"$tr": "output of command"}, "result": "text"},
    "ShellSucceeded": {"prefix": {"$tr": "command"}, "suffix": {"$tr": "succeeds?"}, "result": "bool"},
    "CommandExitCode": {"prefix": {"$tr": "exit code of command"}, "result": "number"},
    "ActiveWindowTitle": {"prefix": {"$tr": "active window title"}, "result": "text"},
    "ActiveWindowApp": {"prefix": {"$tr": "active app"}, "result": "text"},
    "FormWindowOpen": {"prefix": {"$tr": "form window"}, "suffix": {"$tr": "is open?"}, "result": "bool"},
    "WindowExists": {
      "prefix": {"$tr": "window"},
      "suffix": {"$tr": "exists?"},
      "result": "bool",
      "pickArg": {"index": 0, "action": "pickWindow", "icon": "scan"}
    },
    "WindowList": {"prefix": {"$tr": "window titles"}, "result": "text"},
    "WindowPid": {
      "prefix": {"$tr": "process ID of window"},
      "result": "number",
      "pickArg": {"index": 0, "action": "pickWindow", "icon": "scan"}
    },
    "LastError": {"prefix": {"$tr": "error message"}, "result": "text"},
    "MacroRunning": {"prefix": {"$tr": "macro"}, "suffix": {"$tr": "is running?"}, "result": "bool"},
    "GlobalVariable": {"prefix": {"$tr": "global"}, "result": "text", "enumArg": {"index": 0, "options": {"$options": "globals"}}},
    "PixelColor": {
      "prefix": {"$tr": "color at x"},
      "infix": [{"$tr": "y"}],
      "result": "text",
      "pickOp": {"action": "pickScreenPoint", "icon": "crosshair", "tip": {"$tr": "Click a point on screen"}}
    },
    "AverageColor": {
      "prefix": {"$tr": "average color at x"},
      "infix": [{"$tr": "y"}, {"$tr": "width"}, {"$tr": "height"}],
      "result": "text",
      "pickOp": {"action": "pickScreenRegion", "icon": "square-dashed", "tip": {"$tr": "Drag out a region on screen"}}
    },
    "ColorsMatch": {"infix": [{"$tr": "matches"}, {"$tr": "within"}], "suffix": "%", "result": "bool"},
    "ScreenText": {
      "prefix": {"$tr": "text on screen at x"},
      "infix": [{"$tr": "y"}, {"$tr": "width"}, {"$tr": "height"}],
      "result": "text",
      "pickOp": {"action": "pickScreenRegion", "icon": "square-dashed", "tip": {"$tr": "Drag out a region on screen"}}
    },
    "KeyHeld": {"prefix": {"$tr": "key"}, "suffix": {"$tr": "held?"}, "result": "bool", "keyArg": {"index": 0}},
    "MousePosition": {
      "prefix": {"$tr": "mouse"},
      "result": "number",
      "enumArg": {"index": 0, "options": [{"value": "x", "label": {"$tr": "x"}}, {"value": "y", "label": {"$tr": "y"}}]}
    },
    "ScreenSize": {
      "prefix": {"$tr": "screen"},
      "result": "number",
      "enumArg": {"index": 0, "options": [{"value": "width", "label": {"$tr": "width"}}, {"value": "height", "label": {"$tr": "height"}}]}
    },
    "MonitorCount": {"prefix": {"$tr": "number of monitors"}, "result": "number"},
    "MonitorInfo": {
      "prefix": {"$tr": "monitor"},
      "result": "number",
      "enumArg": {
        "index": 1,
        "options": [
          {"value": "x", "label": {"$tr": "x"}},
          {"value": "y", "label": {"$tr": "y"}},
          {"value": "width", "label": {"$tr": "width"}},
          {"value": "height", "label": {"$tr": "height"}}
        ]
      }
    },
    "WindowInfo": {
      "prefix": {"$tr": "window"},
      "result": "number",
      "pickArg": {"index": 0, "action": "pickWindow", "icon": "scan"},
      "enumArg": {
        "index": 1,
        "options": [
          {"value": "x", "label": {"$tr": "x"}},
          {"value": "y", "label": {"$tr": "y"}},
          {"value": "width", "label": {"$tr": "width"}},
          {"value": "height", "label": {"$tr": "height"}},
          {"value": "center x", "label": {"$tr": "center x"}},
          {"value": "center y", "label": {"$tr": "center y"}}
        ]
      }
    },
    "Detection": {
      "infix": {"$tr": "of detection"},
      "result": "text",
      "enumArg": {
        "index": 0,
        "options": [
          {"value": "center x", "label": {"$tr": "center x"}},
          {"value": "center y", "label": {"$tr": "center y"}},
          {"value": "x", "label": {"$tr": "x"}},
          {"value": "y", "label": {"$tr": "y"}},
          {"value": "width", "label": {"$tr": "width"}},
          {"value": "height", "label": {"$tr": "height"}},
          {"value": "score", "label": {"$tr": "score"}},
          {"value": "label", "label": {"$tr": "label"}},
          {"value": "id", "label": {"$tr": "id"}},
          {"value": "record", "label": {"$tr": "record"}}
        ]
      }
    },
    "DetectionRecords": {"prefix": {"$tr": "detection records from"}, "result": "text"},
    "AppRunning": {
      "prefix": {"$tr": "app"},
      "suffix": {"$tr": "is running?"},
      "result": "bool",
      "pickArg": {"index": 0, "action": "pickRunningApp", "icon": "app-window"}
    },
    "AppPid": {
      "prefix": {"$tr": "process ID of app"},
      "result": "number",
      "pickArg": {"index": 0, "action": "pickRunningApp", "icon": "app-window"}
    },
    "SystemInfo": {
      "prefix": {"$tr": "computer"},
      "result": "text",
      "enumArg": {
        "index": 0,
        "options": [
          {"value": "user name", "label": {"$tr": "user name"}},
          {"value": "computer name", "label": {"$tr": "name"}},
          {"value": "system", "label": {"$tr": "system"}},
          {"value": "system version", "label": {"$tr": "system version"}},
          {"value": "home folder", "label": {"$tr": "home folder"}},
          {"value": "display scale", "label": {"$tr": "display scale"}}
        ]
      }
    },
    "EnvVar": {"prefix": {"$tr": "environment variable"}, "result": "text"},
    "Volume": {"prefix": {"$tr": "volume"}, "result": "number"},
    "Muted": {"prefix": {"$tr": "sound muted?"}, "result": "bool"},
    "IdleSeconds": {"prefix": {"$tr": "seconds idle"}, "result": "number"},
    "ScreenLocked": {"prefix": {"$tr": "screen is locked?"}, "result": "bool"},
    "NetworkConnected": {"prefix": {"$tr": "online?"}, "result": "bool"},
    "UsbConnected": {
      "prefix": {"$tr": "USB device"},
      "suffix": {"$tr": "plugged in?"},
      "result": "bool",
      "pickArg": {"index": 0, "action": "pickUsb", "icon": "list"}
    },
    "Secret": {"prefix": {"$tr": "secret"}, "result": "text", "enumArg": {"index": 0, "options": {"$options": "secrets"}}},
    "TextCheck": {
      "infix": ["", ""],
      "suffix": "?",
      "result": "bool",
      "enumArg": {
        "index": 1,
        "options": [
          {"value": "contains", "label": {"$tr": "contains"}},
          {"value": "starts with", "label": {"$tr": "starts with"}},
          {"value": "ends with", "label": {"$tr": "ends with"}},
          {"value": "matches regex", "label": {"$tr": "matches regex"}}
        ]
      }
    },
    "TextReplace": {"prefix": {"$tr": "replace"}, "infix": [{"$tr": "in"}, {"$tr": "with"}], "result": "text"},
    "RegexReplace": {"prefix": {"$tr": "replace regex"}, "infix": [{"$tr": "in"}, {"$tr": "with"}], "result": "text"},
    "RegexFind": {"prefix": {"$tr": "match of regex"}, "infix": {"$tr": "in"}, "result": "text"},
    "SplitPart": {"prefix": {"$tr": "part"}, "infix": [{"$tr": "of"}, {"$tr": "split by"}], "result": "text"},
    "SplitCount": {"prefix": {"$tr": "number of parts in"}, "infix": {"$tr": "split by"}, "result": "number"},
    "Substring": {"prefix": {"$tr": "letters"}, "infix": [{"$tr": "to"}, {"$tr": "of"}], "result": "text"},
    "Trim": {"prefix": {"$tr": "trim"}, "result": "text"},
    "FormatNumber": {"infix": {"$tr": "with"}, "suffix": {"$tr": "decimals"}, "result": "text"},
    "Timestamp": {"prefix": {"$tr": "timestamp now"}, "result": "number"},
    "FormatDate": {"prefix": {"$tr": "date of"}, "infix": {"$tr": "as"}, "result": "text"},
    "ParseDate": {"prefix": {"$tr": "timestamp of"}, "infix": {"$tr": "in format"}, "result": "number"},
    "DatePart": {
      "infix": {"$tr": "of"},
      "result": "number",
      "enumArg": {
        "index": 0,
        "options": [
          {"value": "year", "label": {"$tr": "year"}},
          {"value": "month", "label": {"$tr": "month"}},
          {"value": "day", "label": {"$tr": "day"}},
          {"value": "hour", "label": {"$tr": "hour"}},
          {"value": "minute", "label": {"$tr": "minute"}},
          {"value": "second", "label": {"$tr": "second"}},
          {"value": "weekday", "label": {"$tr": "weekday"}}
        ]
      }
    },
    "BrowserConnected": {"prefix": {"$tr": "browser connected?"}, "result": "bool"},
    "PageUrl": {"prefix": {"$tr": "page address"}, "result": "text"},
    "PageTitle": {"prefix": {"$tr": "page title"}, "result": "text"},
    "ElementText": {"prefix": {"$tr": "text of element"}, "result": "text"},
    "ElementExists": {"prefix": {"$tr": "element"}, "suffix": {"$tr": "exists?"}, "result": "bool"},
    "ElementCount": {"prefix": {"$tr": "number of elements matching"}, "result": "number"}
  },
  "rows": {
    "WhenNativeUiChanged": {
      "shape": "header",
      "icon": "scan",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN NATIVE ELEMENT"}},
        {
          "kind": "value",
          "field": "NativeUiSelector",
          "key": "selector",
          "pick": {"action": "pickNativeUi", "icon": "scan", "display": {"$display": "nativeUi"}}
        },
        {
          "kind": "dropdown",
          "key": "property",
          "options": [
            {"value": "Exists", "label": {"$tr": "existence"}},
            {"value": "Enabled", "label": {"$tr": "enabled state"}},
            {"value": "Text", "label": {"$tr": "text"}},
            {"value": "Value", "label": {"$tr": "value"}}
          ]
        },
        {"kind": "label", "text": {"$tr": "CHANGES"}}
      ]
    },
    "WhenGamepadButton": {
      "shape": "header",
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN CONTROLLER"}},
        {
          "kind": "value",
          "field": "GamepadController",
          "key": "controller",
          "pick": {"action": "pickController", "icon": "gamepad-2", "display": {"$display": "controller"}}
        },
        {
          "kind": "dropdown",
          "key": "button",
          "options": [
            {"value": "South", "label": "South"},
            {"value": "East", "label": "East"},
            {"value": "North", "label": "North"},
            {"value": "West", "label": "West"},
            {"value": "LeftShoulder", "label": "LeftShoulder"},
            {"value": "RightShoulder", "label": "RightShoulder"},
            {"value": "LeftStick", "label": "LeftStick"},
            {"value": "RightStick", "label": "RightStick"},
            {"value": "Select", "label": "Select"},
            {"value": "Start", "label": "Start"},
            {"value": "Mode", "label": "Mode"},
            {"value": "DPadUp", "label": "DPadUp"},
            {"value": "DPadDown", "label": "DPadDown"},
            {"value": "DPadLeft", "label": "DPadLeft"},
            {"value": "DPadRight", "label": "DPadRight"}
          ]
        },
        {
          "kind": "dropdown",
          "key": "pressed",
          "options": [{"value": "press", "label": {"$tr": "pressed"}}, {"value": "release", "label": {"$tr": "released"}}],
          "encode": {"$codec": ["is", "press"]},
          "decode": {"$codec": ["boolean", "press", "release"]}
        }
      ]
    },
    "WhenGamepadConnection": {
      "shape": "header",
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN CONTROLLER"}},
        {
          "kind": "value",
          "field": "GamepadController",
          "key": "controller",
          "pick": {"action": "pickController", "icon": "gamepad-2", "display": {"$display": "controller"}}
        },
        {
          "kind": "dropdown",
          "key": "connected",
          "options": [{"value": "in", "label": {"$tr": "connects"}}, {"value": "out", "label": {"$tr": "disconnects"}}],
          "encode": {"$codec": ["is", "in"]},
          "decode": {"$codec": ["boolean", "in", "out"]}
        }
      ]
    },
    "WhenGamepadAxis": {
      "shape": "header",
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN CONTROLLER"}},
        {
          "kind": "value",
          "field": "GamepadController",
          "key": "controller",
          "pick": {"action": "pickController", "icon": "gamepad-2", "display": {"$display": "controller"}}
        },
        {
          "kind": "dropdown",
          "key": "axis",
          "options": [
            {"value": "LeftX", "label": "LeftX"},
            {"value": "LeftY", "label": "LeftY"},
            {"value": "RightX", "label": "RightX"},
            {"value": "RightY", "label": "RightY"},
            {"value": "LeftTrigger", "label": "LeftTrigger"},
            {"value": "RightTrigger", "label": "RightTrigger"}
          ]
        },
        {
          "kind": "dropdown",
          "key": "above",
          "options": [{"value": "above", "label": {"$tr": "rises above"}}, {"value": "below", "label": {"$tr": "falls below"}}],
          "encode": {"$codec": ["is", "above"]},
          "decode": {"$codec": ["boolean", "above", "below"]}
        },
        {"kind": "value", "field": "GamepadThreshold", "key": "threshold"}
      ]
    },
    "WhenBatteryDischargedTo": {
      "shape": "header",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN BATTERY DISCHARGED TO"}},
        {"kind": "value", "field": "BatteryDischargeThreshold", "key": "threshold"},
        {"kind": "label", "text": "%"}
      ]
    },
    "WhenBatteryChargedTo": {
      "shape": "header",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN BATTERY CHARGED TO"}},
        {"kind": "value", "field": "BatteryChargeThreshold", "key": "threshold"},
        {"kind": "label", "text": "%"}
      ]
    },
    "WhenPowerPluggedIn": {"shape": "header", "head": [{"kind": "label", "text": {"$tr": "WHEN POWER PLUGGED IN"}}]},
    "WhenPowerUnplugged": {"shape": "header", "head": [{"kind": "label", "text": {"$tr": "WHEN POWER UNPLUGGED"}}]},
    "WhenClipboardChanged": {"shape": "header", "head": [{"kind": "label", "text": {"$tr": "WHEN CLIPBOARD CHANGES"}}]},
    "WhenKey": {
      "shape": "header",
      "components": [
        {
          "key": "block",
          "label": {"$tr": "and block it"},
          "icon": "hand",
          "fresh": true,
          "present": {"field": "block", "eq": true},
          "pieces": [{"kind": "label", "text": {"$tr": "and block it", "uppercase": true}}]
        },
        {
          "key": "extra_keys",
          "label": {"$tr": "even with other keys held"},
          "icon": "keyboard",
          "fresh": true,
          "present": {"field": "extra_keys", "eq": true},
          "pieces": [{"kind": "label", "text": {"$tr": "even with other keys held", "uppercase": true}}]
        },
        {
          "key": "gesture",
          "label": {"$tr": "double or long press"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Double", "ms": {"kind": "Number", "value": 400}}},
          "pieces": [
            {
              "kind": "dropdown",
              "key": "gesture",
              "index": "kind",
              "options": [{"value": "Double", "label": {"$tr": "Twice within"}}, {"value": "Hold", "label": {"$tr": "Held for"}}]
            },
            {"kind": "value", "field": "KeyGestureMs", "key": "gesture", "index": "ms", "unit": {"$tr": "ms"}}
          ]
        },
        {
          "key": "only_when",
          "label": {"$tr": "only when"},
          "icon": "filter",
          "fresh": {"$fresh": {"kind": "Bool"}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "ONLY WHEN"}},
            {"kind": "value", "field": "OnlyWhen", "key": "only_when", "bool": true}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN"}},
        {"kind": "value", "field": "KeyValue", "key": "key", "keyCapture": true},
        {
          "kind": "dropdown",
          "key": "direction",
          "options": [{"value": "Press", "label": {"$tr": "Pressed"}}, {"value": "Release", "label": {"$tr": "Released"}}]
        }
      ]
    },
    "RemapKey": {
      "shape": "header",
      "icon": "arrow-right",
      "components": [
        {
          "key": "only_when",
          "label": {"$tr": "only when"},
          "icon": "filter",
          "fresh": {"$fresh": {"kind": "Bool"}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "ONLY WHEN"}},
            {"kind": "value", "field": "OnlyWhen", "key": "only_when", "bool": true}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "REMAP"}},
        {"kind": "value", "field": "RemapFrom", "key": "from", "keyCapture": true},
        {"kind": "label", "text": {"$tr": "TO"}},
        {"kind": "value", "field": "RemapTo", "key": "to", "keyCapture": true}
      ]
    },
    "WhenSystemStarts": {
      "shape": "header",
      "icon": "monitor",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN SYSTEM STARTS"}},
        {
          "kind": "label",
          "text": {"$tr": "(enable system startup in Settings)"},
          "when": {"not": {"state": "start_at_startup", "truthy": true}}
        }
      ]
    },
    "WhenRan": {"shape": "header", "icon": "play", "head": [{"kind": "label", "text": {"$tr": "WHEN RUN"}}]},
    "WhenAt": {
      "shape": "header",
      "icon": "clock",
      "head": [
        {"kind": "label", "text": {"$tr": "ONCE AT"}},
        {
          "kind": "value",
          "field": "AtTime",
          "key": "at",
          "pick": {
            "action": "pickDateTime",
            "icon": "calendar",
            "display": {"$display": "dateTime"},
            "tip": {"$tr": "Click to pick a date and time, or drop a reporter here"}
          }
        }
      ]
    },
    "WhenSignal": {
      "shape": "header",
      "icon": "corner-down-right",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN I RECEIVE"}},
        {"kind": "value", "field": "SignalName", "key": "name", "pickAction": "pickSignal", "expression": "expression"}
      ]
    },
    "WhenWebhook": {
      "shape": "header",
      "icon": "link",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN WEBHOOK"}},
        {"kind": "value", "field": "WebhookPath", "key": "path"},
        {"kind": "label", "text": {"$tr": "IS CALLED, BODY IN"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "WhenWindow": {
      "shape": "header",
      "icon": "app-window",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN"}},
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Any", "label": {"$tr": "window or app"}},
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ],
          "decode": {"$codec": ["default", "Any"]}
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {"kind": "label", "text": {"$tr": "IS"}},
        {
          "kind": "dropdown",
          "key": "focused",
          "options": [{"value": "focused", "label": {"$tr": "focused"}}, {"value": "unfocused", "label": {"$tr": "unfocused"}}],
          "encode": {"$codec": ["is", "focused"]},
          "decode": {"$codec": ["boolean", "focused", "unfocused"]}
        }
      ]
    },
    "WhenFileChanged": {
      "shape": "header",
      "icon": "file",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN FILE"}},
        {"kind": "value", "field": "WatchedFilePath", "key": "path"},
        {"kind": "label", "text": {"$tr": "CHANGES"}}
      ]
    },
    "WhenTyped": {
      "shape": "header",
      "icon": "type",
      "components": [
        {
          "key": "ignore_case",
          "label": {"$tr": "in any case"},
          "icon": "type",
          "fresh": true,
          "present": {"field": "ignore_case", "eq": true},
          "pieces": [{"kind": "label", "text": {"$tr": "in any case", "uppercase": true}}]
        },
        {
          "key": "word",
          "label": {"$tr": "word position"},
          "icon": "text-select",
          "fresh": "Whole",
          "pieces": [
            {
              "kind": "dropdown",
              "key": "word",
              "options": [{"value": "Start", "label": {"$tr": "At a word's start"}}, {"value": "Whole", "label": {"$tr": "As a whole word"}}]
            }
          ]
        },
        {
          "key": "only_when",
          "label": {"$tr": "only when"},
          "icon": "filter",
          "fresh": {"$fresh": {"kind": "Bool"}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "ONLY WHEN"}},
            {"kind": "value", "field": "OnlyWhen", "key": "only_when", "bool": true}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN I TYPE"}},
        {"kind": "value", "field": "TypedText", "key": "text"},
        {"kind": "label", "text": {"$tr": "THEN"}},
        {
          "kind": "dropdown",
          "key": "erase",
          "options": [{"value": "erase", "label": {"$tr": "erase it"}}, {"value": "keep", "label": {"$tr": "keep it"}}],
          "encode": {"$codec": ["is", "erase"]},
          "decode": {"$codec": ["boolean", "erase", "keep"]}
        }
      ]
    },
    "WhenApp": {
      "shape": "header",
      "icon": "app-window",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN APP"}},
        {
          "kind": "value",
          "field": "AppPattern",
          "key": "pattern",
          "pick": {
            "action": "pickRunningApp",
            "icon": "app-window",
            "display": {"$display": "runningApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {
          "kind": "dropdown",
          "key": "started",
          "options": [{"value": "starts", "label": {"$tr": "starts"}}, {"value": "exits", "label": {"$tr": "exits"}}],
          "encode": {"$codec": ["is", "starts"]},
          "decode": {"$codec": ["boolean", "starts", "exits"]}
        }
      ]
    },
    "WhenTrayItem": {
      "shape": "header",
      "icon": "menu",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN TRAY ITEM"}},
        {"kind": "value", "field": "TrayLabel", "key": "label"},
        {"kind": "label", "text": {"$tr": "IS CLICKED"}}
      ]
    },
    "WhenIdle": {
      "shape": "header",
      "icon": "moon",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN IDLE FOR"}},
        {"kind": "value", "field": "IdleMinutes", "key": "minutes"},
        {"kind": "label", "text": {"$tr": "MINUTES"}}
      ]
    },
    "WhenScreenLock": {
      "shape": "header",
      "icon": "lock",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN SCREEN IS"}},
        {
          "kind": "dropdown",
          "key": "locked",
          "options": [{"value": "locked", "label": {"$tr": "locked"}}, {"value": "unlocked", "label": {"$tr": "unlocked"}}],
          "encode": {"$codec": ["is", "locked"]},
          "decode": {"$codec": ["boolean", "locked", "unlocked"]}
        }
      ]
    },
    "WhenCron": {
      "shape": "header",
      "icon": "calendar-clock",
      "head": [
        {"kind": "label", "text": {"$tr": "ON SCHEDULE"}},
        {
          "kind": "value",
          "field": "CronExpression",
          "key": "expression",
          "pick": {
            "action": "pickSchedule",
            "icon": "calendar-clock",
            "display": {"$display": "schedule"},
            "tip": {"$tr": "Click to choose when it runs, or drop a reporter here"}
          }
        }
      ]
    },
    "WhenTime": {
      "shape": "header",
      "icon": "clock",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN"}},
        {
          "kind": "dropdown",
          "key": "schedule",
          "decode": {"$codec": ["scheduleRead", "kind", "Daily"]},
          "options": [
            {"value": "Daily", "label": {"$tr": "every day"}},
            {"value": "Weekly", "label": {"$tr": "every week on"}},
            {"value": "Monthly", "label": {"$tr": "every month on day"}},
            {"value": "Yearly", "label": {"$tr": "every year on"}}
          ],
          "encode": {"$codec": ["scheduleKind"]}
        },
        {
          "kind": "dropdown",
          "key": "schedule",
          "when": {"field": "schedule.kind", "eq": "Weekly"},
          "decode": {"$codec": ["scheduleRead", "weekday", ""]},
          "options": [
            {"value": "Sunday", "label": {"$tr": "Sunday"}},
            {"value": "Monday", "label": {"$tr": "Monday"}},
            {"value": "Tuesday", "label": {"$tr": "Tuesday"}},
            {"value": "Wednesday", "label": {"$tr": "Wednesday"}},
            {"value": "Thursday", "label": {"$tr": "Thursday"}},
            {"value": "Friday", "label": {"$tr": "Friday"}},
            {"value": "Saturday", "label": {"$tr": "Saturday"}}
          ],
          "encode": {"$codec": ["scheduleWrite", "weekday"]}
        },
        {
          "kind": "dropdown",
          "key": "schedule",
          "when": {"field": "schedule.kind", "eq": "Yearly"},
          "decode": {"$codec": ["scheduleRead", "month", ""]},
          "options": [
            {"value": "1", "label": {"$month": 1}},
            {"value": "2", "label": {"$month": 2}},
            {"value": "3", "label": {"$month": 3}},
            {"value": "4", "label": {"$month": 4}},
            {"value": "5", "label": {"$month": 5}},
            {"value": "6", "label": {"$month": 6}},
            {"value": "7", "label": {"$month": 7}},
            {"value": "8", "label": {"$month": 8}},
            {"value": "9", "label": {"$month": 9}},
            {"value": "10", "label": {"$month": 10}},
            {"value": "11", "label": {"$month": 11}},
            {"value": "12", "label": {"$month": 12}}
          ],
          "encode": {"$codec": ["scheduleWrite", "month"]}
        },
        {
          "kind": "dropdown",
          "key": "schedule",
          "when": {"any": [{"field": "schedule.kind", "eq": "Monthly"}, {"field": "schedule.kind", "eq": "Yearly"}]},
          "decode": {"$codec": ["scheduleRead", "day", ""]},
          "options": [
            {"value": "1", "label": "1"},
            {"value": "2", "label": "2"},
            {"value": "3", "label": "3"},
            {"value": "4", "label": "4"},
            {"value": "5", "label": "5"},
            {"value": "6", "label": "6"},
            {"value": "7", "label": "7"},
            {"value": "8", "label": "8"},
            {"value": "9", "label": "9"},
            {"value": "10", "label": "10"},
            {"value": "11", "label": "11"},
            {"value": "12", "label": "12"},
            {"value": "13", "label": "13"},
            {"value": "14", "label": "14"},
            {"value": "15", "label": "15"},
            {"value": "16", "label": "16"},
            {"value": "17", "label": "17"},
            {"value": "18", "label": "18"},
            {"value": "19", "label": "19"},
            {"value": "20", "label": "20"},
            {"value": "21", "label": "21"},
            {"value": "22", "label": "22"},
            {"value": "23", "label": "23"},
            {"value": "24", "label": "24"},
            {"value": "25", "label": "25"},
            {"value": "26", "label": "26"},
            {"value": "27", "label": "27"},
            {"value": "28", "label": "28"},
            {"value": "29", "label": "29"},
            {"value": "30", "label": "30"},
            {"value": "31", "label": "31"}
          ],
          "encode": {"$codec": ["scheduleWrite", "day"]}
        },
        {"kind": "label", "text": {"$tr": "at"}},
        {
          "kind": "value",
          "field": "ScheduleTime",
          "key": "time",
          "pick": {
            "action": "pickTime",
            "icon": "clock",
            "display": {"$display": "time"},
            "tip": {"$tr": "Click to pick a time, or drop a reporter here"}
          }
        }
      ]
    },
    "WhenNetwork": {
      "shape": "header",
      "icon": "radio",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN NETWORK"}},
        {
          "kind": "dropdown",
          "key": "connected",
          "options": [{"value": "on", "label": {"$tr": "connects"}}, {"value": "off", "label": {"$tr": "disconnects"}}],
          "encode": {"$codec": ["is", "on"]},
          "decode": {"$codec": ["boolean", "on", "off"]}
        }
      ]
    },
    "WhenUsb": {
      "shape": "header",
      "icon": "plug-zap",
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN USB DEVICE"}},
        {"kind": "value", "field": "UsbPattern", "key": "pattern"},
        {"kind": "button", "action": "pickUsb", "icon": "list"},
        {"kind": "label", "text": {"$tr": "IS"}},
        {
          "kind": "dropdown",
          "key": "connected",
          "options": [{"value": "in", "label": {"$tr": "plugged in"}}, {"value": "out", "label": {"$tr": "unplugged"}}],
          "encode": {"$codec": ["is", "in"]},
          "decode": {"$codec": ["boolean", "in", "out"]}
        }
      ]
    },
    "WhenMouseButton": {
      "shape": "header",
      "icon": "mouse",
      "components": [
        {
          "key": "block",
          "label": {"$tr": "and block it"},
          "icon": "hand",
          "fresh": true,
          "present": {"field": "block", "eq": true},
          "pieces": [{"kind": "label", "text": {"$tr": "and block it", "uppercase": true}}]
        },
        {
          "key": "only_when",
          "label": {"$tr": "only when"},
          "icon": "filter",
          "fresh": {"$fresh": {"kind": "Bool"}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "ONLY WHEN"}},
            {"kind": "value", "field": "OnlyWhen", "key": "only_when", "bool": true}
          ]
        },
        {
          "key": "modifiers",
          "label": {"$tr": "with keys"},
          "icon": "keyboard",
          "fresh": {"$fresh": {"kind": "Text", "value": "Control"}},
          "present": {
            "all": [
              {"field": "modifiers", "truthy": true},
              {"any": [{"not": {"field": "modifiers.kind", "eq": "Text"}}, {"field": "modifiers.value", "nonblank": true}]}
            ]
          },
          "pieces": [{"kind": "label", "text": {"$tr": "WITH KEYS"}}, {"kind": "value", "field": "MouseModifiers", "key": "modifiers"}]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "WHEN"}},
        {
          "kind": "dropdown",
          "key": "button",
          "options": [
            {"value": "Left", "label": {"$tr": "left button"}},
            {"value": "Right", "label": {"$tr": "right button"}},
            {"value": "Middle", "label": {"$tr": "middle button"}},
            {"value": "Back", "label": {"$tr": "back button"}},
            {"value": "Forward", "label": {"$tr": "forward button"}},
            {"value": "ScrollUp", "label": {"$tr": "wheel up"}},
            {"value": "ScrollDown", "label": {"$tr": "wheel down"}},
            {"value": "ScrollLeft", "label": {"$tr": "wheel left"}},
            {"value": "ScrollRight", "label": {"$tr": "wheel right"}}
          ]
        },
        {
          "kind": "dropdown",
          "key": "pressed",
          "options": [{"value": "down", "label": {"$tr": "is pressed"}}, {"value": "up", "label": {"$tr": "is released"}}],
          "encode": {"$codec": ["is", "down"]},
          "decode": {"$codec": ["boolean", "down", "up"]}
        }
      ]
    },
    "Text": {
      "head": [{"kind": "label", "text": {"$tr": "Text"}}, {"kind": "value", "field": "TextValue", "key": "text"}],
      "components": [
        {
          "key": "speed",
          "label": {"$tr": "typing speed"},
          "icon": "timer",
          "fresh": {"$fresh": {"mode": "PerCharacter", "value": {"kind": "Number", "value": 50}}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "typing"}},
            {
              "kind": "dropdown",
              "key": "speed",
              "index": "mode",
              "options": [{"value": "PerCharacter", "label": {"$tr": "per character"}}, {"value": "Total", "label": {"$tr": "total time"}}]
            },
            {"kind": "value", "field": "TextSpeed", "key": "speed", "index": "value", "unit": {"$tr": "ms"}}
          ]
        }
      ]
    },
    "GamepadButton": {
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "virtual controller button"}},
        {
          "kind": "dropdown",
          "key": "button",
          "options": [
            {"value": "South", "label": "South"},
            {"value": "East", "label": "East"},
            {"value": "North", "label": "North"},
            {"value": "West", "label": "West"},
            {"value": "LeftShoulder", "label": "LeftShoulder"},
            {"value": "RightShoulder", "label": "RightShoulder"},
            {"value": "LeftStick", "label": "LeftStick"},
            {"value": "RightStick", "label": "RightStick"},
            {"value": "Select", "label": "Select"},
            {"value": "Start", "label": "Start"},
            {"value": "Mode", "label": "Mode"},
            {"value": "DPadUp", "label": "DPadUp"},
            {"value": "DPadDown", "label": "DPadDown"},
            {"value": "DPadLeft", "label": "DPadLeft"},
            {"value": "DPadRight", "label": "DPadRight"}
          ]
        },
        {
          "kind": "dropdown",
          "key": "direction",
          "options": [
            {"value": "Click", "label": {"$tr": "click"}},
            {"value": "Press", "label": {"$tr": "press"}},
            {"value": "Release", "label": {"$tr": "release"}}
          ]
        }
      ]
    },
    "GamepadButtonPulse": {
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "pulse controller button"}},
        {
          "kind": "dropdown",
          "key": "button",
          "options": [
            {"value": "South", "label": "South"},
            {"value": "East", "label": "East"},
            {"value": "North", "label": "North"},
            {"value": "West", "label": "West"},
            {"value": "LeftShoulder", "label": "LeftShoulder"},
            {"value": "RightShoulder", "label": "RightShoulder"},
            {"value": "LeftStick", "label": "LeftStick"},
            {"value": "RightStick", "label": "RightStick"},
            {"value": "Select", "label": "Select"},
            {"value": "Start", "label": "Start"},
            {"value": "Mode", "label": "Mode"},
            {"value": "DPadUp", "label": "DPadUp"},
            {"value": "DPadDown", "label": "DPadDown"},
            {"value": "DPadLeft", "label": "DPadLeft"},
            {"value": "DPadRight", "label": "DPadRight"}
          ]
        },
        {
          "kind": "dropdown",
          "key": "release",
          "options": [{"value": "press", "label": {"$tr": "pressed"}}, {"value": "release", "label": {"$tr": "released"}}],
          "encode": {"$codec": ["is", "release"]},
          "decode": {"$codec": ["boolean", "release", "press"]},
          "when": {"any": [{"field": "mode", "eq": "Together"}, {"field": "mode", "eq": "Urgent"}]}
        },
        {"kind": "label", "text": {"$tr": "for up to"}},
        {"kind": "value", "field": "WaitDuration", "key": "duration"},
        {"kind": "label", "text": {"$tr": "ms"}},
        {
          "kind": "dropdown",
          "key": "mode",
          "options": [
            {"value": "Alone", "label": {"$tr": "on its own"}},
            {"value": "Together", "label": {"$tr": "with other input"}},
            {"value": "Urgent", "label": {"$tr": "over other input"}}
          ],
          "decode": {"$codec": ["default", "Alone"]}
        },
        {
          "kind": "dropdown",
          "key": "guard_observation",
          "options": [{"value": "off", "label": {"$tr": "any window"}}, {"value": "on", "label": {"$tr": "observed window focused"}}],
          "encode": {"$codec": ["is", "on"]},
          "decode": {"$codec": ["boolean", "on", "off"]},
          "when": {"not": {"any": [{"field": "mode", "eq": "Together"}, {"field": "mode", "eq": "Urgent"}]}}
        }
      ]
    },
    "GamepadStick": {
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "virtual controller stick"}},
        {
          "kind": "dropdown",
          "key": "stick",
          "options": [{"value": "Left", "label": {"$tr": "left"}}, {"value": "Right", "label": {"$tr": "right"}}]
        },
        {"kind": "label", "text": "x"},
        {"kind": "value", "field": "GamepadX", "key": "x"},
        {"kind": "label", "text": "y"},
        {"kind": "value", "field": "GamepadY", "key": "y"}
      ]
    },
    "GamepadSteer": {
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "steer observed window"}},
        {
          "kind": "dropdown",
          "key": "sticks",
          "options": [
            {"value": "Both", "label": {"$tr": "both sticks"}},
            {"value": "Left", "label": {"$tr": "left stick"}},
            {"value": "Right", "label": {"$tr": "right stick"}}
          ],
          "decode": {"$codec": ["default", "Both"]}
        },
        {"kind": "label", "text": {"$tr": "left x"}, "when": {"not": {"field": "sticks", "eq": "Right"}}},
        {"kind": "value", "field": "GamepadX", "key": "left_x", "when": {"not": {"field": "sticks", "eq": "Right"}}},
        {"kind": "label", "text": "y", "when": {"not": {"field": "sticks", "eq": "Right"}}},
        {"kind": "value", "field": "GamepadY", "key": "left_y", "when": {"not": {"field": "sticks", "eq": "Right"}}},
        {"kind": "label", "text": {"$tr": "right x"}, "when": {"not": {"field": "sticks", "eq": "Left"}}},
        {"kind": "value", "field": "GamepadRightX", "key": "right_x", "when": {"not": {"field": "sticks", "eq": "Left"}}},
        {"kind": "label", "text": "y", "when": {"not": {"field": "sticks", "eq": "Left"}}},
        {"kind": "value", "field": "GamepadRightY", "key": "right_y", "when": {"not": {"field": "sticks", "eq": "Left"}}}
      ]
    },
    "GamepadStickPulse": {
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "pulse controller stick"}},
        {
          "kind": "dropdown",
          "key": "stick",
          "options": [{"value": "Left", "label": {"$tr": "left"}}, {"value": "Right", "label": {"$tr": "right"}}]
        },
        {"kind": "label", "text": "x"},
        {"kind": "value", "field": "GamepadX", "key": "x"},
        {"kind": "label", "text": "y"},
        {"kind": "value", "field": "GamepadY", "key": "y"},
        {"kind": "label", "text": {"$tr": "for up to"}},
        {"kind": "value", "field": "WaitDuration", "key": "duration"},
        {"kind": "label", "text": {"$tr": "ms"}},
        {
          "kind": "dropdown",
          "key": "mode",
          "options": [
            {"value": "Alone", "label": {"$tr": "on its own"}},
            {"value": "Together", "label": {"$tr": "with other input"}},
            {"value": "Urgent", "label": {"$tr": "over other input"}}
          ],
          "decode": {"$codec": ["default", "Alone"]}
        },
        {
          "kind": "dropdown",
          "key": "guard_observation",
          "options": [{"value": "off", "label": {"$tr": "any window"}}, {"value": "on", "label": {"$tr": "observed window focused"}}],
          "encode": {"$codec": ["is", "on"]},
          "decode": {"$codec": ["boolean", "on", "off"]},
          "when": {"not": {"any": [{"field": "mode", "eq": "Together"}, {"field": "mode", "eq": "Urgent"}]}}
        }
      ]
    },
    "GamepadTrigger": {
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "virtual controller trigger"}},
        {
          "kind": "dropdown",
          "key": "left",
          "options": [{"value": "left", "label": {"$tr": "left"}}, {"value": "right", "label": {"$tr": "right"}}],
          "encode": {"$codec": ["is", "left"]},
          "decode": {"$codec": ["boolean", "left", "right"]}
        },
        {"kind": "value", "field": "GamepadTriggerValue", "key": "amount"}
      ]
    },
    "GamepadTriggerPulse": {
      "icon": "gamepad-2",
      "head": [
        {"kind": "label", "text": {"$tr": "pulse controller trigger"}},
        {
          "kind": "dropdown",
          "key": "left",
          "options": [{"value": "left", "label": {"$tr": "left"}}, {"value": "right", "label": {"$tr": "right"}}],
          "encode": {"$codec": ["is", "left"]},
          "decode": {"$codec": ["boolean", "left", "right"]}
        },
        {"kind": "value", "field": "GamepadTriggerValue", "key": "amount"},
        {"kind": "label", "text": {"$tr": "for up to"}},
        {"kind": "value", "field": "WaitDuration", "key": "duration"},
        {"kind": "label", "text": {"$tr": "ms"}},
        {
          "kind": "dropdown",
          "key": "mode",
          "options": [
            {"value": "Alone", "label": {"$tr": "on its own"}},
            {"value": "Together", "label": {"$tr": "with other input"}},
            {"value": "Urgent", "label": {"$tr": "over other input"}}
          ],
          "decode": {"$codec": ["default", "Alone"]}
        },
        {
          "kind": "dropdown",
          "key": "guard_observation",
          "options": [{"value": "off", "label": {"$tr": "any window"}}, {"value": "on", "label": {"$tr": "observed window focused"}}],
          "encode": {"$codec": ["is", "on"]},
          "decode": {"$codec": ["boolean", "on", "off"]},
          "when": {"not": {"any": [{"field": "mode", "eq": "Together"}, {"field": "mode", "eq": "Urgent"}]}}
        }
      ]
    },
    "ResetGamepad": {"icon": "gamepad-2", "head": [{"kind": "label", "text": {"$tr": "reset virtual controller"}}]},
    "TouchGesture": {
      "icon": "hand",
      "head": [
        {"kind": "label", "text": {"$tr": "touch"}},
        {
          "kind": "dropdown",
          "key": "gesture",
          "options": [
            {"value": "Tap", "label": {"$tr": "tap"}},
            {"value": "LongPress", "label": {"$tr": "long press"}},
            {"value": "Swipe", "label": {"$tr": "swipe"}},
            {"value": "Pinch", "label": {"$tr": "pinch"}},
            {"value": "Rotate", "label": {"$tr": "rotate"}}
          ]
        },
        {
          "kind": "dropdown",
          "key": "fingers",
          "options": [
            {"value": "1", "label": {"$tr": "%1 fingers", "arg": 1}},
            {"value": "2", "label": {"$tr": "%1 fingers", "arg": 2}},
            {"value": "3", "label": {"$tr": "%1 fingers", "arg": 3}},
            {"value": "4", "label": {"$tr": "%1 fingers", "arg": 4}},
            {"value": "5", "label": {"$tr": "%1 fingers", "arg": 5}},
            {"value": "6", "label": {"$tr": "%1 fingers", "arg": 6}},
            {"value": "7", "label": {"$tr": "%1 fingers", "arg": 7}},
            {"value": "8", "label": {"$tr": "%1 fingers", "arg": 8}},
            {"value": "9", "label": {"$tr": "%1 fingers", "arg": 9}},
            {"value": "10", "label": {"$tr": "%1 fingers", "arg": 10}}
          ],
          "encode": {"$codec": ["number"]},
          "decode": {"$codec": ["string"]},
          "when": {"not": {"any": [{"field": "gesture", "eq": "Pinch"}, {"field": "gesture", "eq": "Rotate"}]}}
        },
        {"kind": "label", "text": {"$tr": "at"}},
        {"kind": "value", "field": "TouchX", "key": "x"},
        {"kind": "value", "field": "TouchY", "key": "y"},
        {"kind": "label", "text": {"$tr": "to"}, "when": {"field": "gesture", "eq": "Swipe"}},
        {"kind": "value", "field": "TouchEndX", "key": "end_x", "when": {"field": "gesture", "eq": "Swipe"}},
        {"kind": "value", "field": "TouchEndY", "key": "end_y", "when": {"field": "gesture", "eq": "Swipe"}},
        {"kind": "label", "text": {"$tr": "over"}},
        {"kind": "value", "field": "TouchDuration", "key": "duration"},
        {"kind": "label", "text": {"$tr": "ms"}},
        {
          "kind": "label",
          "text": {"$tr": "spread"},
          "when": {
            "any": [{"field": "fingers", "gt": 1}, {"any": [{"field": "gesture", "eq": "Pinch"}, {"field": "gesture", "eq": "Rotate"}]}]
          }
        },
        {
          "kind": "value",
          "field": "TouchSpan",
          "key": "span",
          "when": {
            "any": [{"field": "fingers", "gt": 1}, {"any": [{"field": "gesture", "eq": "Pinch"}, {"field": "gesture", "eq": "Rotate"}]}]
          }
        },
        {"kind": "label", "text": {"$tr": "scale"}, "when": {"field": "gesture", "eq": "Pinch"}},
        {"kind": "label", "text": {"$tr": "degrees"}, "when": {"field": "gesture", "eq": "Rotate"}},
        {
          "kind": "value",
          "field": "TouchAmount",
          "key": "amount",
          "when": {"any": [{"field": "gesture", "eq": "Pinch"}, {"field": "gesture", "eq": "Rotate"}]}
        },
        {
          "kind": "dropdown",
          "key": "normalized",
          "options": [{"value": "percent", "label": {"$tr": "percent of monitor"}}, {"value": "pixels", "label": {"$tr": "screen pixels"}}],
          "encode": {"$codec": ["is", "percent"]},
          "decode": {"$codec": ["boolean", "percent", "pixels"]}
        },
        {"kind": "label", "text": {"$tr": "monitor"}},
        {
          "kind": "dropdown",
          "key": "monitor",
          "options": [
            {"value": "0", "label": "1"},
            {"value": "1", "label": "2"},
            {"value": "2", "label": "3"},
            {"value": "3", "label": "4"},
            {"value": "4", "label": "5"},
            {"value": "5", "label": "6"},
            {"value": "6", "label": "7"},
            {"value": "7", "label": "8"}
          ],
          "encode": {"$codec": ["number"]},
          "decode": {"$codec": ["string"]}
        }
      ]
    },
    "TouchSequence": {
      "icon": "hand",
      "head": [
        {"kind": "label", "text": {"$tr": "touch paths"}},
        {
          "kind": "value",
          "field": "TouchPaths",
          "key": "sequence",
          "pick": {
            "action": "touchPathsValue",
            "icon": "hand",
            "display": {"$display": "touchPaths"},
            "tip": {"$tr": "Edit finger positions and timing, or drop a reporter here"}
          }
        },
        {
          "kind": "dropdown",
          "key": "normalized",
          "options": [
            {"value": "percent", "label": {"$tr": "normalized monitor coordinates"}},
            {"value": "pixels", "label": {"$tr": "screen pixels"}}
          ],
          "encode": {"$codec": ["is", "percent"]},
          "decode": {"$codec": ["boolean", "percent", "pixels"]}
        },
        {"kind": "label", "text": {"$tr": "monitor"}},
        {
          "kind": "dropdown",
          "key": "monitor",
          "options": [
            {"value": "0", "label": "1"},
            {"value": "1", "label": "2"},
            {"value": "2", "label": "3"},
            {"value": "3", "label": "4"},
            {"value": "4", "label": "5"},
            {"value": "5", "label": "6"},
            {"value": "6", "label": "7"},
            {"value": "7", "label": "8"}
          ],
          "encode": {"$codec": ["number"]},
          "decode": {"$codec": ["string"]}
        }
      ]
    },
    "Key": {
      "head": [
        {"kind": "label", "text": {"$tr": "Key"}},
        {"kind": "value", "field": "KeyValue", "key": "key", "keyCapture": true},
        {
          "kind": "dropdown",
          "key": "direction",
          "options": [
            {"value": "Click", "label": {"$tr": "Click"}},
            {"value": "Press", "label": {"$tr": "Press"}},
            {"value": "Release", "label": {"$tr": "Release"}}
          ]
        }
      ]
    },
    "Button": {
      "head": [
        {"kind": "label", "text": {"$tr": "Mouse button"}},
        {
          "kind": "dropdown",
          "key": "button",
          "options": [
            {"value": "Left", "label": {"$tr": "Left"}},
            {"value": "Right", "label": {"$tr": "Right"}},
            {"value": "Middle", "label": {"$tr": "Middle"}},
            {"value": "Side", "label": {"$tr": "Side"}},
            {"value": "Extra", "label": {"$tr": "Extra"}}
          ]
        },
        {
          "kind": "dropdown",
          "key": "direction",
          "options": [
            {"value": "Click", "label": {"$tr": "Click"}},
            {"value": "Press", "label": {"$tr": "Press"}},
            {"value": "Release", "label": {"$tr": "Release"}}
          ]
        }
      ]
    },
    "MoveMouse": {
      "head": [
        {"kind": "label", "text": {"$tr": "Move mouse"}},
        {
          "kind": "dropdown",
          "key": "coordinate",
          "options": [{"value": "Relative", "label": {"$tr": "Relative"}}, {"value": "Absolute", "label": {"$tr": "Absolute"}}]
        },
        {"kind": "value", "field": "MoveMouseX", "key": "x", "unit": "x"},
        {"kind": "value", "field": "MoveMouseY", "key": "y", "unit": "y"}
      ]
    },
    "Scroll": {
      "head": [
        {"kind": "label", "text": {"$tr": "Scroll"}},
        {"kind": "value", "field": "ScrollAmount", "key": "amount", "unit": {"$tr": "amount"}},
        {
          "kind": "dropdown",
          "key": "axis",
          "options": [{"value": "Vertical", "label": {"$tr": "Vertical"}}, {"value": "Horizontal", "label": {"$tr": "Horizontal"}}]
        }
      ]
    },
    "PasteText": {
      "icon": "clipboard-paste",
      "head": [{"kind": "label", "text": {"$tr": "paste"}}, {"kind": "value", "field": "PasteValue", "key": "text"}]
    },
    "Wait": {
      "head": [
        {"kind": "label", "text": {"$tr": "Wait"}},
        {"kind": "value", "field": "WaitDuration", "key": "duration", "unit": {"$tr": "ms"}}
      ]
    },
    "SendSignal": {
      "icon": "navigation",
      "head": [
        {"kind": "label", "text": {"$tr": "send signal"}},
        {"kind": "value", "field": "SignalName", "key": "name", "pickAction": "pickSignal", "expression": "expression"},
        {
          "kind": "dropdown",
          "key": "wait",
          "options": [{"value": "start", "label": {"$tr": "and continue"}}, {"value": "wait", "label": {"$tr": "and wait"}}],
          "encode": {"$codec": ["is", "wait"]},
          "decode": {"$codec": ["boolean", "wait", "start"]}
        }
      ]
    },
    "WithLock": {
      "icon": "lock",
      "mouths": ["body"],
      "head": [{"kind": "label", "text": {"$tr": "with lock"}}, {"kind": "value", "field": "LockName", "key": "name"}]
    },
    "WithInputBlocked": {"icon": "hand", "mouths": ["body"], "head": [{"kind": "label", "text": {"$tr": "with keyboard and mouse blocked"}}]},
    "ForEachItem": {
      "icon": "list",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "for each item of"}},
        {"kind": "dropdown", "key": "list", "options": "lists"},
        {"kind": "label", "text": {"$tr": "as"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "ForEachKey": {
      "icon": "book-key",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "for each key of"}},
        {"kind": "dropdown", "key": "dict", "options": "dicts"},
        {"kind": "label", "text": {"$tr": "as"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "ForEachPart": {
      "icon": "scissors",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "for each part of"}},
        {"kind": "value", "field": "SplitText", "key": "text"},
        {"kind": "label", "text": {"$tr": "split by"}},
        {"kind": "value", "field": "SplitSeparator", "key": "separator"},
        {"kind": "label", "text": {"$tr": "as"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "ForEachFile": {
      "icon": "folder-open",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "for each file in"}},
        {"kind": "value", "field": "EachFolder", "key": "folder"},
        {"kind": "label", "text": {"$tr": "as"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "TryCatch": {
      "icon": "circle-alert",
      "mouths": ["body", "catch_body"],
      "separators": [{"$tr": "on error"}],
      "head": [{"kind": "label", "text": {"$tr": "try"}}]
    },
    "RunWithin": {
      "icon": "timer",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "run within"}},
        {"kind": "value", "field": "WaitDuration", "key": "duration", "unit": {"$tr": "ms"}}
      ]
    },
    "ThrowError": {
      "shape": "cap",
      "icon": "triangle-alert",
      "head": [{"kind": "label", "text": {"$tr": "throw error"}}, {"kind": "value", "field": "ErrorMessage", "key": "message"}]
    },
    "Stop": {
      "shape": {"$conditional": {"condition": {"field": "scope", "eq": "OtherStrands"}, "yes": "stack", "no": "cap"}},
      "icon": "octagon",
      "head": [
        {"kind": "label", "text": {"$tr": "stop"}},
        {
          "kind": "dropdown",
          "key": "scope",
          "options": [
            {"value": "All", "label": {"$tr": "all"}},
            {"value": "ThisStrand", "label": {"$tr": "this strand"}},
            {"value": "OtherStrands", "label": {"$tr": "other strands in macro"}}
          ]
        }
      ]
    },
    "Retry": {
      "icon": "refresh-cw",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "try up to"}},
        {"kind": "value", "field": "RetryCount", "key": "count"},
        {"kind": "label", "text": {"$tr": "times,"}},
        {"kind": "value", "field": "RetryDelay", "key": "delay"},
        {"kind": "label", "text": {"$tr": "ms apart"}}
      ]
    },
    "RunMacro": {
      "icon": "play",
      "head": [
        {"kind": "label", "text": {"$tr": "run macro"}},
        {"kind": "value", "field": "MacroTarget", "key": "target"},
        {
          "kind": "dropdown",
          "key": "wait",
          "options": [{"value": "start", "label": {"$tr": "and continue"}}, {"value": "wait", "label": {"$tr": "and wait"}}],
          "encode": {"$codec": ["is", "wait"]},
          "decode": {"$codec": ["boolean", "wait", "start"]}
        }
      ]
    },
    "StopMacroNamed": {
      "icon": "square",
      "head": [{"kind": "label", "text": {"$tr": "stop macro"}}, {"kind": "value", "field": "MacroTarget", "key": "target"}]
    },
    "WaitForApp": {
      "icon": "app-window",
      "components": [
        {
          "key": "timeout",
          "label": {"$tr": "or error after"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "or error after"}},
            {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "wait until app"}},
        {
          "kind": "value",
          "field": "AppPattern",
          "key": "pattern",
          "pick": {
            "action": "pickRunningApp",
            "icon": "app-window",
            "display": {"$display": "runningApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {
          "kind": "dropdown",
          "key": "running",
          "options": [{"value": "running", "label": {"$tr": "is running"}}, {"value": "closed", "label": {"$tr": "has closed"}}],
          "encode": {"$codec": ["is", "running"]},
          "decode": {"$codec": ["boolean", "running", "closed"]}
        }
      ]
    },
    "WaitForClipboard": {
      "icon": "clipboard-check",
      "components": [
        {
          "key": "timeout",
          "label": {"$tr": "or error after"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "or error after"}},
            {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        }
      ],
      "head": [{"kind": "label", "text": {"$tr": "wait until the clipboard changes"}}]
    },
    "ReadKeys": {
      "icon": "keyboard",
      "components": [
        {
          "key": "count",
          "label": {"$tr": "or after some characters"},
          "icon": "hash",
          "fresh": {"$fresh": {"kind": "Number", "value": 5}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "or after"}},
            {"kind": "value", "field": "ReadCount", "key": "count"},
            {"kind": "label", "text": {"$tr": "characters"}}
          ]
        },
        {
          "key": "timeout",
          "label": {"$tr": "or after a time"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "or after"}},
            {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "read typing into"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "label", "text": {"$tr": "until key"}},
        {"kind": "value", "field": "EndKeys", "key": "end_keys"}
      ]
    },
    "WaitForKey": {
      "icon": "keyboard",
      "components": [
        {
          "key": "timeout",
          "label": {"$tr": "or error after"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "or error after"}},
            {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "wait until key"}},
        {"kind": "value", "field": "KeyValue", "key": "key", "keyCapture": true},
        {
          "kind": "dropdown",
          "key": "pressed",
          "options": [{"value": "down", "label": {"$tr": "is pressed"}}, {"value": "up", "label": {"$tr": "is released"}}],
          "encode": {"$codec": ["is", "down"]},
          "decode": {"$codec": ["boolean", "down", "up"]}
        }
      ]
    },
    "WaitUntil": {
      "icon": "loader",
      "components": [
        {
          "key": "timeout",
          "conflicts": ["error_timeout"],
          "label": {"$tr": "for up to"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "for up to"}},
            {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        },
        {
          "key": "error_timeout",
          "conflicts": ["timeout"],
          "label": {"$tr": "or error after"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "or error after"}},
            {"kind": "value", "field": "WaitErrorTimeout", "key": "error_timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "wait until"}},
        {"kind": "value", "field": "Condition", "key": "condition", "bool": true}
      ]
    },
    "SetVariable": {
      "head": [
        {"kind": "label", "text": {"$tr": "set"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}},
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "SetVariableValue", "key": "value"}
      ]
    },
    "ChangeVariable": {
      "head": [
        {"kind": "label", "text": {"$tr": "change"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}},
        {"kind": "label", "text": {"$tr": "by"}},
        {"kind": "value", "field": "ChangeVariableValue", "key": "value"}
      ]
    },
    "SplitIntoList": {
      "icon": "scissors",
      "head": [
        {"kind": "label", "text": {"$tr": "split"}},
        {"kind": "value", "field": "SplitText", "key": "text"},
        {"kind": "label", "text": {"$tr": "by"}},
        {"kind": "value", "field": "SplitSeparator", "key": "separator"},
        {"kind": "label", "text": {"$tr": "into"}},
        {"kind": "dropdown", "key": "name", "options": "lists"}
      ]
    },
    "SetDictKey": {
      "icon": "book-key",
      "head": [
        {"kind": "label", "text": {"$tr": "set key"}},
        {"kind": "value", "field": "DictKey", "key": "key"},
        {"kind": "label", "text": {"$tr": "of"}},
        {"kind": "dropdown", "key": "name", "options": "dicts"},
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "DictEntryValue", "key": "value"}
      ]
    },
    "DeleteDictKey": {
      "icon": "eraser",
      "head": [
        {"kind": "label", "text": {"$tr": "delete key"}},
        {"kind": "value", "field": "DictKey", "key": "key"},
        {"kind": "label", "text": {"$tr": "of"}},
        {"kind": "dropdown", "key": "name", "options": "dicts"}
      ]
    },
    "ClearDict": {
      "icon": "trash-2",
      "head": [{"kind": "label", "text": {"$tr": "clear dict"}}, {"kind": "dropdown", "key": "name", "options": "dicts"}]
    },
    "DictFromJson": {
      "icon": "braces",
      "head": [
        {"kind": "label", "text": {"$tr": "fill dict"}},
        {"kind": "dropdown", "key": "name", "options": "dicts"},
        {"kind": "label", "text": {"$tr": "from JSON"}},
        {"kind": "value", "field": "DictJson", "key": "text"}
      ]
    },
    "SetGlobal": {
      "icon": "variable",
      "head": [
        {"kind": "label", "text": {"$tr": "set global"}},
        {
          "kind": "value",
          "field": "GlobalName",
          "key": "name",
          "options": {"$options": "globals"},
          "placeholder": {"$tr": "(no global variable)"}
        },
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "GlobalValue", "key": "value"}
      ]
    },
    "ChangeGlobal": {
      "icon": "variable",
      "head": [
        {"kind": "label", "text": {"$tr": "change global"}},
        {
          "kind": "value",
          "field": "GlobalName",
          "key": "name",
          "options": {"$options": "globals"},
          "placeholder": {"$tr": "(no global variable)"}
        },
        {"kind": "label", "text": {"$tr": "by"}},
        {"kind": "value", "field": "GlobalValue", "key": "by"}
      ]
    },
    "CopyFile": {
      "icon": "copy",
      "head": [
        {
          "kind": "dropdown",
          "key": "move_file",
          "options": [{"value": "copy", "label": {"$tr": "copy"}}, {"value": "move", "label": {"$tr": "move"}}],
          "encode": {"$codec": ["is", "move"]},
          "decode": {"$codec": ["boolean", "move", "copy"]}
        },
        {"kind": "label", "text": {"$tr": "file"}},
        {"kind": "value", "field": "FilePath", "key": "path"},
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "FileTarget", "key": "to"}
      ]
    },
    "DeleteFile": {
      "icon": "trash-2",
      "head": [{"kind": "label", "text": {"$tr": "delete file"}}, {"kind": "value", "field": "FilePath", "key": "path"}]
    },
    "MakeFolder": {
      "icon": "folder-plus",
      "head": [{"kind": "label", "text": {"$tr": "make folder"}}, {"kind": "value", "field": "FilePath", "key": "path"}]
    },
    "AskFile": {
      "icon": "folder-open",
      "head": [
        {"kind": "label", "text": {"$tr": "ask for a"}},
        {
          "kind": "dropdown",
          "key": "folder",
          "options": [{"value": "file", "label": {"$tr": "file"}}, {"value": "folder", "label": {"$tr": "folder"}}],
          "encode": {"$codec": ["is", "folder"]},
          "decode": {"$codec": ["boolean", "folder", "file"]}
        },
        {"kind": "value", "field": "AskPrompt", "key": "prompt"},
        {"kind": "label", "text": {"$tr": "into"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "KillProcess": {
      "icon": "square-x",
      "head": [{"kind": "label", "text": {"$tr": "end process"}}, {"kind": "value", "field": "ProcessId", "key": "pid"}]
    },
    "SetVolume": {
      "icon": "volume-2",
      "head": [{"kind": "label", "text": {"$tr": "set volume to"}}, {"kind": "value", "field": "Volume", "key": "volume", "unit": "%"}]
    },
    "SetMute": {
      "icon": "volume-1",
      "head": [
        {
          "kind": "dropdown",
          "key": "mode",
          "options": [
            {"value": "Mute", "label": {"$tr": "mute sound"}},
            {"value": "Unmute", "label": {"$tr": "unmute sound"}},
            {"value": "Toggle", "label": {"$tr": "toggle mute"}}
          ]
        }
      ]
    },
    "PlaySound": {
      "icon": "music",
      "components": [
        {
          "key": "wait",
          "label": {"$tr": "and wait until done"},
          "icon": "timer",
          "fresh": true,
          "present": {"field": "wait", "eq": true},
          "pieces": [{"kind": "label", "text": {"$tr": "and wait until done", "uppercase": true}}]
        }
      ],
      "head": [{"kind": "label", "text": {"$tr": "play sound"}}, {"kind": "value", "field": "SoundPath", "key": "path"}]
    },
    "Power": {
      "icon": "moon",
      "head": [
        {
          "kind": "dropdown",
          "key": "action",
          "options": [
            {"value": "Lock", "label": {"$tr": "lock the screen"}},
            {"value": "Sleep", "label": {"$tr": "sleep"}},
            {"value": "LogOut", "label": {"$tr": "log out"}},
            {"value": "Restart", "label": {"$tr": "restart"}},
            {"value": "ShutDown", "label": {"$tr": "shut down"}}
          ]
        }
      ]
    },
    "SaveClipboard": {"icon": "save", "head": [{"kind": "label", "text": {"$tr": "save clipboard"}}]},
    "RestoreClipboard": {"icon": "clipboard-paste", "head": [{"kind": "label", "text": {"$tr": "restore saved clipboard"}}]},
    "NativeUiAction": {
      "icon": "scan",
      "head": [
        {"kind": "label", "text": {"$tr": "native element"}},
        {
          "kind": "value",
          "field": "NativeUiSelector",
          "key": "selector",
          "pick": {
            "action": "pickNativeUi",
            "icon": "scan",
            "display": {"$display": "nativeUi"},
            "tip": {"$tr": "Choose a desktop app element"}
          }
        },
        {
          "kind": "dropdown",
          "key": "action",
          "options": [
            {"value": "Invoke", "label": {"$tr": "invoke"}},
            {"value": "SetText", "label": {"$tr": "set text"}},
            {"value": "SetValue", "label": {"$tr": "set value"}},
            {"value": "Focus", "label": {"$tr": "focus"}}
          ]
        },
        {
          "kind": "value",
          "field": "NativeUiValue",
          "key": "value",
          "when": {"any": [{"field": "action", "eq": "SetText"}, {"field": "action", "eq": "SetValue"}]}
        }
      ]
    },
    "InvokeBoundNativeButton": {
      "icon": "scan",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "invoke bound native button"}},
        {"kind": "value", "field": "NativeUiSelector", "key": "selector"},
        {"kind": "label", "text": {"$tr": "within"}},
        {"kind": "value", "field": "WaitDuration", "key": "duration", "unit": "ms"},
        {"kind": "label", "text": {"$tr": "after"}}
      ]
    },
    "CloseApp": {
      "head": [
        {"kind": "label", "text": {"$tr": "Close app"}},
        {
          "kind": "button",
          "action": "pickApp",
          "palette": true,
          "image": "icon",
          "icon": "square-x",
          "text": {"$textIf": {"field": "name", "yes": {"$field": "name"}, "no": {"$tr": "Choose app..."}}}
        }
      ]
    },
    "SetClipboard": {
      "head": [{"kind": "label", "text": {"$tr": "set clipboard to"}}, {"kind": "value", "field": "SetClipboardValue", "key": "value"}]
    },
    "AskText": {
      "icon": "text-cursor-input",
      "head": [
        {"kind": "label", "text": {"$tr": "ask"}},
        {"kind": "value", "field": "AskPrompt", "key": "prompt"},
        {"kind": "label", "text": {"$tr": "default"}},
        {"kind": "value", "field": "AskDefault", "key": "default"},
        {"kind": "label", "text": {"$tr": "into"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "AskYesNo": {
      "icon": "circle-check",
      "head": [
        {"kind": "label", "text": {"$tr": "ask yes or no"}},
        {"kind": "value", "field": "AskPrompt", "key": "prompt"},
        {"kind": "label", "text": {"$tr": "into"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "AskChoice": {
      "icon": "list-checks",
      "head": [
        {"kind": "label", "text": {"$tr": "choose from"}},
        {"kind": "dropdown", "key": "list", "options": "lists"},
        {"kind": "label", "text": {"$tr": "asking"}},
        {"kind": "value", "field": "AskPrompt", "key": "prompt"},
        {"kind": "label", "text": {"$tr": "into"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "ShowMessage": {
      "icon": "message-square",
      "head": [{"kind": "label", "text": {"$tr": "show message"}}, {"kind": "value", "field": "MessageText", "key": "message"}]
    },
    "OpenApp": {
      "icon": "app-window",
      "head": [
        {"kind": "label", "text": {"$tr": "Open app"}},
        {
          "kind": "button",
          "action": "pickApp",
          "palette": true,
          "image": "icon",
          "icon": "app-window",
          "text": {"$textIf": {"field": "name", "yes": {"$field": "name"}, "no": {"$tr": "Choose app..."}}}
        },
        {"kind": "button", "action": "launchOptions", "icon": "settings", "text": {"$textSource": "launchSummary"}}
      ]
    },
    "Command": {
      "icon": "terminal",
      "head": [
        {"kind": "label", "text": {"$tr": "Run command"}},
        {"kind": "text", "key": "command", "placeholder": {"$tr": "command"}, "minWidth": 92, "maxWidth": 480}
      ]
    },
    "CommandWait": {
      "icon": "terminal",
      "head": [
        {"kind": "label", "text": {"$tr": "Run command"}},
        {"kind": "text", "key": "command", "placeholder": {"$tr": "command"}, "minWidth": 92, "maxWidth": 480},
        {"kind": "label", "text": {"$tr": "and wait"}}
      ]
    },
    "WriteFile": {
      "icon": "file-text",
      "head": [
        {
          "kind": "dropdown",
          "key": "append",
          "options": [{"value": "write", "label": {"$tr": "write"}}, {"value": "append", "label": {"$tr": "append"}}],
          "encode": {"$codec": ["is", "append"]},
          "decode": {"$codec": ["boolean", "append", "write"]}
        },
        {"kind": "label", "text": {"$tr": "to file"}},
        {"kind": "value", "field": "WriteFilePath", "key": "path"},
        {"kind": "value", "field": "WriteFileText", "key": "text", "box": true, "boxLabel": {"$tr": "text"}}
      ]
    },
    "HttpRequest": {
      "icon": "cloud",
      "head": [
        {"kind": "label", "text": {"$tr": "set"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "label", "text": {"$tr": "to response of"}},
        {
          "kind": "dropdown",
          "key": "method",
          "options": [
            {"value": "GET", "label": "GET"},
            {"value": "POST", "label": "POST"},
            {"value": "PUT", "label": "PUT"},
            {"value": "PATCH", "label": "PATCH"},
            {"value": "DELETE", "label": "DELETE"}
          ]
        },
        {"kind": "value", "field": "HttpUrl", "key": "url"},
        {
          "kind": "value",
          "field": "HttpBody",
          "key": "body",
          "box": true,
          "boxLabel": {"$tr": "body"},
          "when": {"not": {"field": "method", "eq": "GET"}}
        },
        {"kind": "value", "field": "HttpHeaders", "key": "headers", "box": true, "boxLabel": {"$tr": "headers"}}
      ]
    },
    "Notify": {
      "icon": "message-square",
      "head": [
        {"kind": "label", "text": {"$tr": "notify"}},
        {"kind": "value", "field": "NotifyTitle", "key": "title"},
        {"kind": "value", "field": "NotifyMessage", "key": "message", "box": true, "boxLabel": {"$tr": "saying"}}
      ]
    },
    "Log": {"icon": "list", "head": [{"kind": "label", "text": {"$tr": "log"}}, {"kind": "value", "field": "LogValue", "key": "value"}]},
    "WindowAction": {
      "icon": "app-window",
      "head": [
        {
          "kind": "dropdown",
          "key": "action",
          "options": [
            {"value": "Focus", "label": {"$tr": "focus"}},
            {"value": "Minimize", "label": {"$tr": "minimize"}},
            {"value": "Maximize", "label": {"$tr": "maximize"}},
            {"value": "Restore", "label": {"$tr": "restore"}},
            {"value": "Close", "label": {"$tr": "close"}},
            {"value": "AlwaysOnTop", "label": {"$tr": "keep on top"}},
            {"value": "NotOnTop", "label": {"$tr": "stop keeping on top"}},
            {"value": "Hide", "label": {"$tr": "hide"}},
            {"value": "Show", "label": {"$tr": "show"}}
          ]
        },
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        }
      ]
    },
    "SetWindow": {
      "icon": "app-window",
      "head": [
        {"kind": "label", "text": {"$tr": "set"}},
        {
          "kind": "dropdown",
          "key": "setting",
          "options": [
            {"value": "Opacity", "label": {"$tr": "opacity %"}},
            {"value": "Title", "label": {"$tr": "title"}},
            {"value": "Monitor", "label": {"$tr": "monitor"}}
          ]
        },
        {"kind": "label", "text": {"$tr": "of"}},
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "WindowValue", "key": "value"}
      ]
    },
    "UseCoordinates": {
      "icon": "crosshair",
      "head": [
        {"kind": "label", "text": {"$tr": "use coordinates of"}},
        {
          "kind": "dropdown",
          "key": "window",
          "options": [{"value": "screen", "label": {"$tr": "the screen"}}, {"value": "window", "label": {"$tr": "a window:"}}],
          "encode": {"$codec": ["is", "window"]},
          "decode": {"$codec": ["boolean", "window", "screen"]}
        },
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ],
          "when": {"field": "window", "truthy": true}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"all": [{"field": "window", "truthy": true}, {"not": {"field": "by", "eq": "App"}}]}
        },
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"all": [{"field": "window", "truthy": true}, {"not": {"field": "by", "eq": "App"}}]}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"all": [{"field": "window", "truthy": true}, {"field": "by", "eq": "App"}]},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        }
      ]
    },
    "InWindow": {
      "icon": "app-window",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "in"}},
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {
          "kind": "dropdown",
          "key": "front",
          "options": [
            {"value": "background", "label": {"$tr": "in the background"}},
            {"value": "front", "label": {"$tr": "brought to front"}}
          ],
          "encode": {"$codec": ["is", "front"]},
          "decode": {"$codec": ["boolean", "front", "background"]}
        },
        {
          "kind": "dropdown",
          "key": "or_front",
          "options": [{"value": "stop", "label": {"$tr": "else stop"}}, {"value": "front", "label": {"$tr": "else bring it to front"}}],
          "encode": {"$codec": ["is", "front"]},
          "decode": {"$codec": ["boolean", "front", "stop"]},
          "when": {"all": [{"instruction": true}, {"not": {"field": "front", "truthy": true}}]}
        }
      ]
    },
    "ShowTooltip": {
      "icon": "message-square",
      "head": [
        {"kind": "label", "text": {"$tr": "show tooltip"}},
        {"kind": "value", "field": "TooltipText", "key": "text"},
        {
          "kind": "dropdown",
          "key": "place",
          "options": [
            {"value": "Mouse", "label": {"$tr": "at the mouse"}},
            {"value": "TopLeft", "label": {"$tr": "top left"}},
            {"value": "TopRight", "label": {"$tr": "top right"}},
            {"value": "BottomLeft", "label": {"$tr": "bottom left"}},
            {"value": "BottomRight", "label": {"$tr": "bottom right"}},
            {"value": "Center", "label": {"$tr": "in the middle"}}
          ]
        },
        {"kind": "label", "text": {"$tr": "for"}},
        {"kind": "value", "field": "TooltipDuration", "key": "duration", "unit": {"$tr": "ms"}}
      ]
    },
    "OpenFormWindow": {
      "icon": "app-window",
      "mouths": ["body"],
      "mouthConnectors": ["part"],
      "head": [
        {"kind": "label", "text": {"$tr": "open form window"}},
        {"kind": "value", "field": "FormWindowId", "key": "window"},
        {"kind": "label", "text": {"$tr": "titled"}},
        {"kind": "value", "field": "WindowTitle", "key": "title"},
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormWidth", "key": "width"},
        {"kind": "label", "text": "×"},
        {"kind": "value", "field": "FormHeight", "key": "height"},
        {"kind": "button", "action": "designWindow", "icon": "layout-grid", "text": {"$tr": "Design Window"}}
      ]
    },
    "CloseFormWindow": {
      "icon": "app-window",
      "head": [{"kind": "label", "text": {"$tr": "close form window"}}, {"kind": "value", "field": "FormWindowId", "key": "window"}]
    },
    "WaitForFormWindow": {
      "icon": "app-window",
      "head": [
        {"kind": "label", "text": {"$tr": "wait for form window"}},
        {"kind": "value", "field": "FormWindowId", "key": "window"},
        {"kind": "label", "text": {"$tr": "to close"}}
      ]
    },
    "SetFormWindowTitle": {
      "icon": "app-window",
      "head": [
        {"kind": "label", "text": {"$tr": "set title of form window"}},
        {"kind": "value", "field": "FormWindowId", "key": "window"},
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "WindowTitle", "key": "title"}
      ]
    },
    "ResizeFormWindow": {
      "icon": "app-window",
      "head": [
        {"kind": "label", "text": {"$tr": "resize form window"}},
        {"kind": "value", "field": "FormWindowId", "key": "window"},
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "FormWidth", "key": "width"},
        {"kind": "label", "text": "×"},
        {"kind": "value", "field": "FormHeight", "key": "height"}
      ]
    },
    "SetFormComponent": {
      "icon": "layout-grid",
      "head": [
        {"kind": "label", "text": {"$tr": "set component"}},
        {"kind": "value", "field": "FormComponent", "key": "component"},
        {"kind": "label", "text": {"$tr": "in form window"}},
        {"kind": "value", "field": "FormWindowId", "key": "window"},
        {
          "kind": "dropdown",
          "key": "property",
          "options": [{"value": "visible", "label": {"$tr": "visible"}}, {"value": "enabled", "label": {"$tr": "enabled"}}]
        },
        {"kind": "label", "text": {"$tr": "to"}},
        {"kind": "value", "field": "FormState", "key": "state"}
      ]
    },
    "WindowLayout": {
      "icon": "layout-grid",
      "connector": "part",
      "mouths": ["body"],
      "mouthConnectors": ["part"],
      "head": [
        {
          "kind": "dropdown",
          "key": "layout",
          "options": [
            {"value": "column", "label": {"$tr": "column"}},
            {"value": "row", "label": {"$tr": "row"}},
            {"value": "grid", "label": {"$tr": "grid"}},
            {"value": "scroll", "label": {"$tr": "scroll area"}},
            {"value": "group", "label": {"$tr": "group"}},
            {"value": "spacer", "label": {"$tr": "spacer"}},
            {"value": "tabs", "label": {"$tr": "tabs"}},
            {"value": "split", "label": {"$tr": "split panes"}}
          ]
        },
        {"kind": "value", "field": "WindowLabel", "key": "label"},
        {"kind": "text", "key": "key", "placeholder": {"$tr": "optional ID"}},
        {"kind": "label", "text": {"$tr": "columns"}, "when": {"field": "layout", "eq": "grid"}},
        {"kind": "value", "field": "FormColumns", "key": "columns", "when": {"field": "layout", "eq": "grid"}},
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormSize", "key": "size", "placeholder": {"$tr": "w:fill h:auto"}},
        {
          "kind": "label",
          "text": {"$tr": "icon"},
          "when": {
            "any": [
              {"field": "layout", "eq": "column"},
              {"field": "layout", "eq": "row"},
              {"field": "layout", "eq": "grid"},
              {"field": "layout", "eq": "group"}
            ]
          }
        },
        {
          "kind": "value",
          "field": "FormIcon",
          "key": "icon",
          "when": {
            "any": [
              {"field": "layout", "eq": "column"},
              {"field": "layout", "eq": "row"},
              {"field": "layout", "eq": "grid"},
              {"field": "layout", "eq": "group"}
            ]
          },
          "placeholder": {"$tr": "icon name"}
        },
        {
          "kind": "dropdown",
          "key": "style",
          "options": [
            {"value": "", "label": {"$tr": "plain"}},
            {"value": "card", "label": {"$tr": "card"}},
            {"value": "panel", "label": {"$tr": "panel"}}
          ],
          "when": {
            "any": [
              {"field": "layout", "eq": "column"},
              {"field": "layout", "eq": "row"},
              {"field": "layout", "eq": "grid"},
              {"field": "layout", "eq": "group"}
            ]
          }
        }
      ]
    },
    "WindowDisplay": {
      "icon": "info",
      "connector": "part",
      "head": [
        {
          "kind": "dropdown",
          "key": "display",
          "options": [
            {"value": "heading", "label": {"$tr": "heading"}},
            {"value": "subheading", "label": {"$tr": "subheading"}},
            {"value": "body", "label": {"$tr": "text"}},
            {"value": "caption", "label": {"$tr": "caption"}},
            {"value": "divider", "label": {"$tr": "divider"}},
            {"value": "icon", "label": {"$tr": "icon"}},
            {"value": "table", "label": {"$tr": "table"}},
            {"value": "progress", "label": {"$tr": "progress bar"}},
            {"value": "chart", "label": {"$tr": "bar chart"}},
            {"value": "image", "label": {"$tr": "image"}}
          ]
        },
        {"kind": "value", "field": "WindowLabel", "key": "label"},
        {"kind": "text", "key": "key", "placeholder": {"$tr": "optional ID"}},
        {
          "kind": "label",
          "text": {"$tr": "data"},
          "when": {"not": {"any": [{"field": "display", "eq": "heading"}, {"field": "display", "eq": "divider"}]}}
        },
        {
          "kind": "value",
          "field": "FormData",
          "key": "data",
          "when": {"not": {"any": [{"field": "display", "eq": "heading"}, {"field": "display", "eq": "divider"}]}}
        },
        {
          "kind": "dropdown",
          "key": "tone",
          "options": [
            {"value": "", "label": {"$tr": "default"}},
            {"value": "muted", "label": {"$tr": "muted"}},
            {"value": "accent", "label": {"$tr": "accent"}},
            {"value": "success", "label": {"$tr": "success"}},
            {"value": "warning", "label": {"$tr": "warning"}},
            {"value": "danger", "label": {"$tr": "danger"}}
          ],
          "when": {
            "any": [
              {"field": "display", "eq": "heading"},
              {"field": "display", "eq": "subheading"},
              {"field": "display", "eq": "body"},
              {"field": "display", "eq": "caption"},
              {"field": "display", "eq": "icon"}
            ]
          }
        },
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormSize", "key": "size", "placeholder": {"$tr": "w:fill h:auto"}},
        {
          "kind": "label",
          "text": {"$tr": "icon"},
          "when": {"not": {"any": [{"field": "display", "eq": "divider"}, {"field": "display", "eq": "icon"}]}}
        },
        {
          "kind": "value",
          "field": "FormIcon",
          "key": "icon",
          "when": {"not": {"any": [{"field": "display", "eq": "divider"}, {"field": "display", "eq": "icon"}]}},
          "placeholder": {"$tr": "icon name"}
        }
      ]
    },
    "WindowInput": {
      "icon": "text-cursor-input",
      "connector": "part",
      "head": [
        {
          "kind": "dropdown",
          "key": "input",
          "options": [
            {"value": "slider", "label": {"$tr": "slider"}},
            {"value": "multiline", "label": {"$tr": "multiline text"}},
            {"value": "list", "label": {"$tr": "selectable list"}},
            {"value": "table", "label": {"$tr": "selectable table"}},
            {"value": "file", "label": {"$tr": "file picker"}},
            {"value": "folder", "label": {"$tr": "folder picker"}}
          ]
        },
        {"kind": "value", "field": "WindowLabel", "key": "label"},
        {"kind": "label", "text": {"$tr": "for"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {
          "kind": "label",
          "text": {"$tr": "items"},
          "when": {"any": [{"field": "input", "eq": "list"}, {"field": "input", "eq": "table"}]}
        },
        {
          "kind": "value",
          "field": "FormData",
          "key": "options",
          "when": {"any": [{"field": "input", "eq": "list"}, {"field": "input", "eq": "table"}]}
        },
        {"kind": "text", "key": "key", "placeholder": {"$tr": "optional ID"}},
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormSize", "key": "size", "placeholder": {"$tr": "w:fill h:auto"}},
        {"kind": "label", "text": {"$tr": "icon"}},
        {"kind": "value", "field": "FormIcon", "key": "icon", "placeholder": {"$tr": "icon name"}}
      ]
    },
    "WindowOnChange": {
      "icon": "refresh-cw",
      "connector": "part",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "when this window edits"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "label", "text": {"$tr": "run"}}
      ]
    },
    "ShowWindow": {
      "icon": "app-window",
      "mouths": ["body"],
      "mouthConnectors": ["part"],
      "head": [
        {"kind": "label", "text": {"$tr": "show window"}},
        {"kind": "value", "field": "WindowTitle", "key": "title"},
        {"kind": "button", "action": "designWindow", "icon": "layout-grid", "text": {"$tr": "Design Window"}}
      ]
    },
    "WindowTextBox": {
      "icon": "text-cursor-input",
      "connector": "part",
      "head": [
        {"kind": "label", "text": {"$tr": "text box"}},
        {"kind": "value", "field": "WindowLabel", "key": "label"},
        {"kind": "label", "text": {"$tr": "for"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "text", "key": "key", "placeholder": {"$tr": "optional ID"}},
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormSize", "key": "size", "placeholder": {"$tr": "w:fill h:auto"}}
      ]
    },
    "WindowCheckbox": {
      "icon": "circle-check",
      "connector": "part",
      "head": [
        {"kind": "label", "text": {"$tr": "checkbox"}},
        {"kind": "value", "field": "WindowLabel", "key": "label"},
        {"kind": "label", "text": {"$tr": "for"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "text", "key": "key", "placeholder": {"$tr": "optional ID"}},
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormSize", "key": "size", "placeholder": {"$tr": "w:fill h:auto"}}
      ]
    },
    "WindowChoice": {
      "icon": "chevron-down",
      "connector": "part",
      "head": [
        {"kind": "label", "text": {"$tr": "drop-down"}},
        {"kind": "value", "field": "WindowLabel", "key": "label"},
        {"kind": "label", "text": {"$tr": "of"}},
        {"kind": "dropdown", "key": "list", "options": "lists"},
        {"kind": "label", "text": {"$tr": "for"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "text", "key": "key", "placeholder": {"$tr": "optional ID"}},
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormSize", "key": "size", "placeholder": {"$tr": "w:fill h:auto"}}
      ]
    },
    "WindowButton": {
      "icon": "square-mouse-pointer",
      "connector": "part",
      "mouths": ["body"],
      "head": [
        {"kind": "label", "text": {"$tr": "button"}},
        {"kind": "value", "field": "WindowLabel", "key": "label"},
        {
          "kind": "dropdown",
          "key": "close",
          "options": [{"value": "stay", "label": {"$tr": "that keeps it open"}}, {"value": "close", "label": {"$tr": "that closes it"}}],
          "encode": {"$codec": ["is", "close"]},
          "decode": {"$codec": ["boolean", "close", "stay"]}
        },
        {"kind": "label", "text": {"$tr": "runs on click"}},
        {"kind": "text", "key": "key", "placeholder": {"$tr": "optional ID"}},
        {"kind": "label", "text": {"$tr": "size"}},
        {"kind": "value", "field": "FormSize", "key": "size", "placeholder": {"$tr": "w:fill h:auto"}},
        {"kind": "label", "text": {"$tr": "icon"}},
        {"kind": "value", "field": "FormIcon", "key": "icon", "placeholder": {"$tr": "icon name"}},
        {
          "kind": "dropdown",
          "key": "variant",
          "options": [
            {"value": "", "label": {"$tr": "auto"}},
            {"value": "primary", "label": {"$tr": "primary"}},
            {"value": "quiet", "label": {"$tr": "quiet"}},
            {"value": "danger", "label": {"$tr": "danger"}}
          ]
        }
      ]
    },
    "WindowNote": {
      "icon": "info",
      "connector": "part",
      "head": [{"kind": "label", "text": {"$tr": "label"}}, {"kind": "value", "field": "WindowLabel", "key": "text"}]
    },
    "ShowMenu": {
      "icon": "list",
      "head": [
        {"kind": "label", "text": {"$tr": "menu of"}},
        {"kind": "dropdown", "key": "list", "options": "lists"},
        {"kind": "label", "text": {"$tr": "at the mouse into"}},
        {"kind": "dropdown", "key": "name", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "MoveWindow": {
      "icon": "move",
      "head": [
        {
          "kind": "dropdown",
          "key": "resize",
          "options": [{"value": "move", "label": {"$tr": "move"}}, {"value": "resize", "label": {"$tr": "resize"}}],
          "encode": {"$codec": ["is", "resize"]},
          "decode": {"$codec": ["boolean", "resize", "move"]}
        },
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {"kind": "label", "text": {"$tr": "to x"}, "when": {"not": {"field": "resize", "truthy": true}}},
        {"kind": "label", "text": {"$tr": "to width"}, "when": {"field": "resize", "truthy": true}},
        {"kind": "value", "field": "WindowX", "key": "x"},
        {"kind": "label", "text": {"$tr": "y"}, "when": {"not": {"field": "resize", "truthy": true}}},
        {"kind": "label", "text": {"$tr": "height"}, "when": {"field": "resize", "truthy": true}},
        {"kind": "value", "field": "WindowY", "key": "y"}
      ]
    },
    "FindColor": {
      "icon": "pipette",
      "head": [
        {"kind": "label", "text": {"$tr": "find color"}},
        {"kind": "value", "field": "ColorValue", "key": "color"},
        {"kind": "label", "text": {"$tr": "put x in"}},
        {"kind": "dropdown", "key": "x_variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "label", "text": {"$tr": "y in"}},
        {"kind": "dropdown", "key": "y_variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ],
      "components": [
        {
          "key": "tolerance",
          "label": {"$tr": "within %"},
          "icon": "scan",
          "fresh": {"$fresh": {"kind": "Number", "value": 10}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "within"}},
            {"kind": "value", "field": "ImageTolerance", "key": "tolerance"},
            {"kind": "label", "text": "%"}
          ]
        },
        {
          "key": "region",
          "label": {"$tr": "search region"},
          "icon": "square-dashed",
          "fresh": "",
          "pieces": [
            {
              "kind": "button",
              "action": "pickRegion",
              "icon": "square-dashed",
              "text": {
                "$textIf": {
                  "field": "region",
                  "yes": {"$tr": "in region %1", "arg": {"$field": "region"}},
                  "no": {"$tr": "in a region (pick it)"}
                }
              }
            }
          ]
        }
      ]
    },
    "FindImage": {
      "icon": "search",
      "head": [
        {"kind": "label", "text": {"$tr": "find"}},
        {
          "kind": "button",
          "action": "captureImage",
          "image": "image",
          "icon": "crosshair",
          "text": {"$textIf": {"field": "image", "yes": "", "no": {"$tr": "capture image"}}}
        },
        {"kind": "button", "action": "loadImage", "icon": "folder-open"},
        {"kind": "label", "text": {"$tr": "put x in"}},
        {"kind": "dropdown", "key": "x_variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "label", "text": {"$tr": "y in"}},
        {"kind": "dropdown", "key": "y_variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ],
      "components": [
        {
          "key": "tolerance",
          "label": {"$tr": "within %"},
          "icon": "scan",
          "fresh": {"$fresh": {"kind": "Number", "value": 10}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "within"}},
            {"kind": "value", "field": "ImageTolerance", "key": "tolerance"},
            {"kind": "label", "text": "%"}
          ]
        },
        {
          "key": "pick",
          "label": {"$tr": "which match"},
          "icon": "list-ordered",
          "fresh": {
            "$fresh": {
              "mode": "Nth",
              "index": {"kind": "Number", "value": 1},
              "near_x": {"kind": "Number", "value": 0},
              "near_y": {"kind": "Number", "value": 0}
            }
          },
          "pieces": [
            {
              "kind": "dropdown",
              "key": "pick",
              "index": "mode",
              "options": [
                {"value": "Nth", "label": {"$tr": "match number"}},
                {"value": "NearMouse", "label": {"$tr": "match nearest the mouse"}},
                {"value": "NearPoint", "label": {"$tr": "match nearest"}}
              ]
            },
            {"kind": "value", "field": "ImageIndex", "key": "pick", "index": "index", "when": {"field": "pick.mode", "eq": "Nth"}},
            {"kind": "label", "text": {"$tr": "x"}, "when": {"field": "pick.mode", "eq": "NearPoint"}},
            {
              "kind": "value",
              "field": "ImageNearX",
              "key": "pick",
              "index": "near_x",
              "when": {"field": "pick.mode", "eq": "NearPoint"}
            },
            {"kind": "label", "text": {"$tr": "y"}, "when": {"field": "pick.mode", "eq": "NearPoint"}},
            {
              "kind": "value",
              "field": "ImageNearY",
              "key": "pick",
              "index": "near_y",
              "when": {"field": "pick.mode", "eq": "NearPoint"}
            }
          ]
        },
        {
          "key": "region",
          "label": {"$tr": "search region"},
          "icon": "square-dashed",
          "fresh": "",
          "pieces": [
            {
              "kind": "button",
              "action": "pickRegion",
              "icon": "square-dashed",
              "text": {
                "$textIf": {
                  "field": "region",
                  "yes": {"$tr": "in region %1", "arg": {"$field": "region"}},
                  "no": {"$tr": "in a region (pick it)"}
                }
              }
            }
          ]
        },
        {
          "key": "count_variable",
          "label": {"$tr": "count matches"},
          "icon": "hash",
          "fresh": {"$fresh": {"$default": "firstVariable"}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "count in"}},
            {
              "kind": "dropdown",
              "key": "count_variable",
              "options": {"$options": "variables"},
              "placeholder": {"$tr": "(no variable)"}
            }
          ]
        }
      ]
    },
    "ClickImage": {
      "icon": "mouse-pointer-click",
      "head": [
        {"kind": "label", "text": {"$tr": "click"}},
        {
          "kind": "dropdown",
          "key": "button",
          "options": [
            {"value": "Left", "label": {"$tr": "left"}},
            {"value": "Right", "label": {"$tr": "right"}},
            {"value": "Middle", "label": {"$tr": "middle"}}
          ]
        },
        {"kind": "label", "text": {"$tr": "on"}},
        {
          "kind": "button",
          "action": "captureImage",
          "image": "image",
          "icon": "crosshair",
          "text": {"$textIf": {"field": "image", "yes": "", "no": {"$tr": "capture image"}}}
        },
        {"kind": "button", "action": "loadImage", "icon": "folder-open"}
      ],
      "components": [
        {
          "key": "tolerance",
          "label": {"$tr": "within %"},
          "icon": "scan",
          "fresh": {"$fresh": {"kind": "Number", "value": 10}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "within"}},
            {"kind": "value", "field": "ImageTolerance", "key": "tolerance"},
            {"kind": "label", "text": "%"}
          ]
        },
        {
          "key": "pick",
          "label": {"$tr": "which match"},
          "icon": "list-ordered",
          "fresh": {
            "$fresh": {
              "mode": "Nth",
              "index": {"kind": "Number", "value": 1},
              "near_x": {"kind": "Number", "value": 0},
              "near_y": {"kind": "Number", "value": 0}
            }
          },
          "pieces": [
            {
              "kind": "dropdown",
              "key": "pick",
              "index": "mode",
              "options": [
                {"value": "Nth", "label": {"$tr": "match number"}},
                {"value": "NearMouse", "label": {"$tr": "match nearest the mouse"}},
                {"value": "NearPoint", "label": {"$tr": "match nearest"}}
              ]
            },
            {"kind": "value", "field": "ImageIndex", "key": "pick", "index": "index", "when": {"field": "pick.mode", "eq": "Nth"}},
            {"kind": "label", "text": {"$tr": "x"}, "when": {"field": "pick.mode", "eq": "NearPoint"}},
            {
              "kind": "value",
              "field": "ImageNearX",
              "key": "pick",
              "index": "near_x",
              "when": {"field": "pick.mode", "eq": "NearPoint"}
            },
            {"kind": "label", "text": {"$tr": "y"}, "when": {"field": "pick.mode", "eq": "NearPoint"}},
            {
              "kind": "value",
              "field": "ImageNearY",
              "key": "pick",
              "index": "near_y",
              "when": {"field": "pick.mode", "eq": "NearPoint"}
            }
          ]
        },
        {
          "key": "region",
          "label": {"$tr": "search region"},
          "icon": "square-dashed",
          "fresh": "",
          "pieces": [
            {
              "kind": "button",
              "action": "pickRegion",
              "icon": "square-dashed",
              "text": {
                "$textIf": {
                  "field": "region",
                  "yes": {"$tr": "in region %1", "arg": {"$field": "region"}},
                  "no": {"$tr": "in a region (pick it)"}
                }
              }
            }
          ]
        }
      ]
    },
    "WaitForImage": {
      "icon": "eye",
      "components": [
        {
          "key": "timeout",
          "conflicts": ["error_timeout"],
          "label": {"$tr": "for up to"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "for up to"}},
            {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        },
        {
          "key": "error_timeout",
          "conflicts": ["timeout"],
          "label": {"$tr": "or error after"},
          "icon": "timer",
          "fresh": {"$fresh": {"kind": "Number", "value": 10000}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "or error after"}},
            {"kind": "value", "field": "WaitErrorTimeout", "key": "error_timeout"},
            {"kind": "label", "text": {"$tr": "ms"}}
          ]
        },
        {
          "key": "tolerance",
          "label": {"$tr": "within %"},
          "icon": "scan",
          "fresh": {"$fresh": {"kind": "Number", "value": 10}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "within"}},
            {"kind": "value", "field": "ImageTolerance", "key": "tolerance"},
            {"kind": "label", "text": "%"}
          ]
        },
        {
          "key": "region",
          "label": {"$tr": "search region"},
          "icon": "square-dashed",
          "fresh": "",
          "pieces": [
            {
              "kind": "button",
              "action": "pickRegion",
              "icon": "square-dashed",
              "text": {
                "$textIf": {
                  "field": "region",
                  "yes": {"$tr": "in region %1", "arg": {"$field": "region"}},
                  "no": {"$tr": "in a region (pick it)"}
                }
              }
            }
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "wait until"}},
        {
          "kind": "button",
          "action": "captureImage",
          "image": "image",
          "icon": "crosshair",
          "text": {"$textIf": {"field": "image", "yes": "", "no": {"$tr": "capture image"}}}
        },
        {"kind": "button", "action": "loadImage", "icon": "folder-open"},
        {
          "kind": "dropdown",
          "key": "appear",
          "options": [{"value": "appears", "label": {"$tr": "appears"}}, {"value": "gone", "label": {"$tr": "disappears"}}],
          "encode": {"$codec": ["is", "appears"]},
          "decode": {"$codec": ["boolean", "appears", "gone"]}
        }
      ]
    },
    "DetectObjectsInWindow": {
      "icon": "aperture",
      "head": [
        {"kind": "label", "text": {"$tr": "detect"}},
        {"kind": "value", "field": "DetectLabel", "key": "label"},
        {"kind": "label", "text": {"$tr": "in"}},
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {
          "kind": "button",
          "action": "pickRegion",
          "icon": "square-dashed",
          "text": {
            "$textIf": {"field": "region", "yes": {"$tr": "region %1", "arg": {"$field": "region"}}, "no": {"$tr": "whole window"}}
          }
        },
        {"kind": "button", "action": "clearRegion", "icon": "x", "when": {"field": "region", "truthy": true}},
        {"kind": "label", "text": {"$tr": "with"}},
        {"kind": "value", "field": "DetectorUrl", "key": "detector"},
        {"kind": "button", "action": "pickModel", "icon": "box"},
        {"kind": "label", "text": {"$tr": "at least"}},
        {"kind": "value", "field": "DetectConfidence", "key": "confidence"},
        {"kind": "label", "text": {"$tr": "% into"}},
        {"kind": "dropdown", "key": "results_list", "options": "lists"},
        {
          "kind": "dropdown",
          "key": "sort",
          "options": [
            {"value": "Closest", "label": {"$tr": "closest first"}},
            {"value": "Score", "label": {"$tr": "best first"}},
            {"value": "Largest", "label": {"$tr": "largest first"}}
          ]
        },
        {"kind": "label", "text": {"$tr": "count in"}},
        {
          "kind": "dropdown",
          "key": "count_variable",
          "options": {"$options": "variables"},
          "placeholder": {"$tr": "(no variable)"}
        }
      ]
    },
    "ObserveWindow": {
      "icon": "eye",
      "components": [
        {
          "key": "max_detector_side",
          "label": {"$tr": "detector image size"},
          "icon": "scan",
          "fresh": {"$fresh": {"kind": "Number", "value": 768}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "detector image at most"}},
            {"kind": "value", "field": "ObservationMaxDetectorSide", "key": "max_detector_side"},
            {"kind": "label", "text": {"$tr": "px on its longest side"}}
          ]
        },
        {
          "key": "max_rate",
          "label": {"$tr": "looks per second"},
          "icon": "gauge",
          "fresh": {"$fresh": {"kind": "Number", "value": 30}},
          "pieces": [
            {"kind": "label", "text": {"$tr": "look up to"}},
            {"kind": "value", "field": "ObservationMaxRate", "key": "max_rate"},
            {"kind": "label", "text": {"$tr": "times a second"}}
          ]
        }
      ],
      "head": [
        {"kind": "label", "text": {"$tr": "observe"}},
        {"kind": "value", "field": "DetectLabel", "key": "label"},
        {"kind": "label", "text": {"$tr": "in"}},
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {
          "kind": "button",
          "action": "pickRegion",
          "icon": "square-dashed",
          "text": {
            "$textIf": {"field": "region", "yes": {"$tr": "region %1", "arg": {"$field": "region"}}, "no": {"$tr": "whole window"}}
          }
        },
        {"kind": "button", "action": "clearRegion", "icon": "x", "when": {"field": "region", "truthy": true}},
        {"kind": "label", "text": {"$tr": "with"}},
        {"kind": "value", "field": "DetectorUrl", "key": "detector"},
        {"kind": "button", "action": "pickModel", "icon": "box"},
        {"kind": "label", "text": {"$tr": "at least"}},
        {"kind": "value", "field": "DetectConfidence", "key": "confidence"},
        {"kind": "label", "text": {"$tr": "% within"}},
        {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
        {"kind": "label", "text": {"$tr": "ms, frame age at most"}},
        {"kind": "value", "field": "ObservationMaxAge", "key": "max_age"},
        {"kind": "label", "text": {"$tr": "ms, store in"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}}
      ]
    },
    "WaitForDetection": {
      "icon": "eye",
      "head": [
        {"kind": "label", "text": {"$tr": "wait until"}},
        {"kind": "value", "field": "DetectLabel", "key": "label"},
        {
          "kind": "dropdown",
          "key": "appear",
          "options": [{"value": "appears", "label": {"$tr": "appears"}}, {"value": "gone", "label": {"$tr": "disappears"}}],
          "encode": {"$codec": ["is", "appears"]},
          "decode": {"$codec": ["boolean", "appears", "gone"]}
        },
        {"kind": "label", "text": {"$tr": "in"}},
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {
          "kind": "button",
          "action": "pickRegion",
          "icon": "square-dashed",
          "text": {
            "$textIf": {"field": "region", "yes": {"$tr": "region %1", "arg": {"$field": "region"}}, "no": {"$tr": "whole window"}}
          }
        },
        {"kind": "button", "action": "clearRegion", "icon": "x", "when": {"field": "region", "truthy": true}},
        {"kind": "label", "text": {"$tr": "with"}},
        {"kind": "value", "field": "DetectorUrl", "key": "detector"},
        {"kind": "button", "action": "pickModel", "icon": "box"},
        {"kind": "label", "text": {"$tr": "at least"}},
        {"kind": "value", "field": "DetectConfidence", "key": "confidence"},
        {"kind": "label", "text": {"$tr": "% for up to"}},
        {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
        {"kind": "label", "text": {"$tr": "ms"}}
      ]
    },
    "AimStep": {
      "icon": "crosshair",
      "head": [
        {"kind": "label", "text": {"$tr": "aim from center of"}},
        {
          "kind": "dropdown",
          "key": "by",
          "options": [
            {"value": "Title", "label": {"$tr": "window"}},
            {"value": "App", "label": {"$tr": "app"}},
            {"value": "Exact", "label": {"$tr": "window titled exactly"}},
            {"value": "Regex", "label": {"$tr": "window matching regex"}}
          ]
        },
        {"kind": "value", "field": "WindowPattern", "key": "pattern", "when": {"not": {"field": "by", "eq": "App"}}},
        {
          "kind": "button",
          "action": "pickWindow",
          "icon": "scan",
          "text": {"$tr": "Pick window"},
          "when": {"not": {"field": "by", "eq": "App"}}
        },
        {
          "kind": "value",
          "field": "WindowPattern",
          "key": "pattern",
          "when": {"field": "by", "eq": "App"},
          "pick": {
            "action": "pickWindowApp",
            "icon": "app-window",
            "display": {"$display": "windowApp"},
            "tip": {"$tr": "Click to choose an app, or drop a reporter here"}
          }
        },
        {"kind": "label", "text": {"$tr": "toward x"}},
        {"kind": "value", "field": "AimTargetX", "key": "target_x"},
        {"kind": "label", "text": {"$tr": "y"}},
        {"kind": "value", "field": "AimTargetY", "key": "target_y"},
        {"kind": "label", "text": {"$tr": "gain"}},
        {"kind": "value", "field": "AimGain", "key": "gain"},
        {"kind": "label", "text": {"$tr": "max step"}},
        {"kind": "value", "field": "AimMaxStep", "key": "max_step"},
        {"kind": "label", "text": {"$tr": "deadzone"}},
        {"kind": "value", "field": "AimDeadzone", "key": "deadzone"}
      ]
    },
    "AimAtDetection": {
      "icon": "target",
      "head": [
        {"kind": "label", "text": {"$tr": "aim at item"}},
        {"kind": "value", "field": "AimIndex", "key": "index"},
        {"kind": "label", "text": {"$tr": "of"}},
        {"kind": "dropdown", "key": "results_list", "options": "lists"},
        {"kind": "label", "text": {"$tr": "gain"}},
        {"kind": "value", "field": "AimGain", "key": "gain"},
        {"kind": "label", "text": {"$tr": "max step"}},
        {"kind": "value", "field": "AimMaxStep", "key": "max_step"},
        {"kind": "label", "text": {"$tr": "deadzone"}},
        {"kind": "value", "field": "AimDeadzone", "key": "deadzone"},
        {"kind": "label", "text": {"$tr": "hold"}},
        {"kind": "value", "field": "AimSettle", "key": "settle_ms"},
        {"kind": "label", "text": {"$tr": "ms, up to"}},
        {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
        {"kind": "label", "text": {"$tr": "ms, result in"}},
        {
          "kind": "dropdown",
          "key": "status_variable",
          "options": {"$options": "variables"},
          "placeholder": {"$tr": "(no variable)"}
        }
      ]
    },
    "BrowserOpen": {
      "icon": "external-link",
      "head": [
        {"kind": "label", "text": {"$tr": "open"}},
        {"kind": "value", "field": "BrowserUrl", "key": "url"},
        {
          "kind": "dropdown",
          "key": "new_tab",
          "options": [{"value": "here", "label": {"$tr": "in this tab"}}, {"value": "new", "label": {"$tr": "in a new tab"}}],
          "encode": {"$codec": ["is", "new"]},
          "decode": {"$codec": ["boolean", "new", "here"]}
        }
      ]
    },
    "BrowserClick": {
      "icon": "mouse-pointer-click",
      "head": [{"kind": "label", "text": {"$tr": "click element"}}, {"kind": "value", "field": "BrowserSelector", "key": "selector"}],
      "components": [
        {
          "key": "nth",
          "label": {"$tr": "which match"},
          "icon": "list-ordered",
          "fresh": {"$fresh": {"kind": "Number", "value": 1}},
          "pieces": [{"kind": "label", "text": {"$tr": "match"}}, {"kind": "value", "field": "BrowserNth", "key": "nth"}]
        }
      ]
    },
    "BrowserType": {
      "icon": "text-cursor-input",
      "head": [
        {"kind": "label", "text": {"$tr": "type"}},
        {"kind": "value", "field": "BrowserText", "key": "text"},
        {"kind": "label", "text": {"$tr": "into element"}},
        {"kind": "value", "field": "BrowserSelector", "key": "selector"}
      ],
      "components": [
        {
          "key": "nth",
          "label": {"$tr": "which match"},
          "icon": "list-ordered",
          "fresh": {"$fresh": {"kind": "Number", "value": 1}},
          "pieces": [{"kind": "label", "text": {"$tr": "match"}}, {"kind": "value", "field": "BrowserNth", "key": "nth"}]
        }
      ]
    },
    "BrowserWaitFor": {
      "icon": "eye",
      "head": [
        {"kind": "label", "text": {"$tr": "wait until element"}},
        {"kind": "value", "field": "BrowserSelector", "key": "selector"},
        {
          "kind": "dropdown",
          "key": "appear",
          "options": [{"value": "appears", "label": {"$tr": "appears"}}, {"value": "gone", "label": {"$tr": "disappears"}}],
          "encode": {"$codec": ["is", "appears"]},
          "decode": {"$codec": ["boolean", "appears", "gone"]}
        },
        {"kind": "label", "text": {"$tr": "for up to"}},
        {"kind": "value", "field": "WaitTimeout", "key": "timeout"},
        {"kind": "label", "text": {"$tr": "ms"}}
      ]
    },
    "BrowserScript": {
      "icon": "square-code",
      "head": [
        {"kind": "label", "text": {"$tr": "set"}},
        {"kind": "dropdown", "key": "variable", "options": {"$options": "variables"}, "placeholder": {"$tr": "(no variable)"}},
        {"kind": "label", "text": {"$tr": "to result of JavaScript"}},
        {"kind": "value", "field": "BrowserCode", "key": "code", "box": true, "boxLabel": "", "monospace": true}
      ]
    }
  },
  "icons": {
    "WhenRan": "play",
    "WhenBatteryDischargedTo": "battery-warning",
    "WhenBatteryChargedTo": "battery-charging",
    "WhenTime": "clock",
    "WhenPowerPluggedIn": "plug-zap",
    "WhenPowerUnplugged": "unplug",
    "WhenClipboardChanged": "clipboard-check",
    "WhenKey": "keyboard",
    "Text": "text-cursor",
    "Key": "keyboard",
    "Button": "mouse-pointer-click",
    "MoveMouse": "move",
    "Scroll": "mouse",
    "Command": "terminal",
    "OpenApp": "app-window",
    "CloseApp": "square-x",
    "SetClipboard": "clipboard",
    "Wait": "clock"
  },
  "variableFields": {
    "WhenWebhook": ["variable"],
    "AskText": ["name"],
    "AskYesNo": ["name"],
    "AskChoice": ["name"],
    "HttpRequest": ["variable"],
    "BrowserScript": ["variable"],
    "FindImage": ["x_variable", "y_variable", "count_variable"],
    "FindColor": ["x_variable", "y_variable"],
    "AskFile": ["name"],
    "ReadKeys": ["name"],
    "ShowMenu": ["name"],
    "WindowTextBox": ["name"],
    "WindowCheckbox": ["name"],
    "WindowChoice": ["name"],
    "WindowInput": ["name"],
    "WindowOnChange": ["name"],
    "DetectObjectsInWindow": ["count_variable"],
    "ObserveWindow": ["variable"],
    "AimAtDetection": ["status_variable"],
    "ForEachItem": ["variable"],
    "ForEachKey": ["variable"],
    "ForEachPart": ["variable"],
    "ForEachFile": ["variable"]
  },
  "prefabs": {
    "GamepadButton": {"button": "South", "direction": "Click"},
    "GamepadButtonPulse": {"button": "South", "duration": {"kind": "Number", "value": 100}, "guard_observation": true},
    "GamepadStick": {"stick": "Left", "x": {"kind": "Number", "value": 0}, "y": {"kind": "Number", "value": 0}},
    "GamepadSteer": {
      "left_x": {"kind": "Number", "value": 0},
      "left_y": {"kind": "Number", "value": 0},
      "right_x": {"kind": "Number", "value": 0},
      "right_y": {"kind": "Number", "value": 0}
    },
    "GamepadStickPulse": {
      "stick": "Left",
      "x": {"kind": "Number", "value": 0},
      "y": {"kind": "Number", "value": 0},
      "duration": {"kind": "Number", "value": 100}
    },
    "GamepadTrigger": {"left": true, "amount": {"kind": "Number", "value": 0}},
    "GamepadTriggerPulse": {
      "left": true,
      "amount": {"kind": "Number", "value": 1},
      "duration": {"kind": "Number", "value": 100},
      "guard_observation": true
    },
    "WhenNativeUiChanged": {"selector": {"kind": "Text", "value": "scope=Focused;name=Save;role=push button"}, "property": "Enabled"},
    "WhenGamepadButton": {"controller": {"kind": "Text", "value": ""}, "button": "South", "pressed": true},
    "WhenGamepadConnection": {"controller": {"kind": "Text", "value": ""}, "connected": true},
    "WhenGamepadAxis": {"controller": {"kind": "Text", "value": ""}, "axis": "LeftX", "threshold": {"kind": "Number", "value": 0.5}, "above": true},
    "NativeUiAction": {
      "selector": {"kind": "Text", "value": "scope=Focused;name=Save;role=push button"},
      "action": "Invoke",
      "value": {"kind": "Text", "value": ""}
    },
    "TouchGesture": {
      "gesture": "Swipe",
      "fingers": 1,
      "x": {"kind": "Number", "value": 25},
      "y": {"kind": "Number", "value": 50},
      "end_x": {"kind": "Number", "value": 75},
      "end_y": {"kind": "Number", "value": 50},
      "duration": {"kind": "Number", "value": 500},
      "span": {"kind": "Number", "value": 10},
      "amount": {"kind": "Number", "value": 1.5},
      "normalized": true,
      "monitor": 0
    },
    "TouchSequence": {
      "sequence": {
        "kind": "Text",
        "value": "{\"version\":1,\"frames\":[{\"at_ms\":0,\"contacts\":[{\"id\":0,\"x\":250000,\"y\":500000}]},{\"at_ms\":250,\"contacts\":[{\"id\":0,\"x\":750000,\"y\":500000}]},{\"at_ms\":251,\"contacts\":[]}]}"
      },
      "normalized": true,
      "monitor": 0
    },
    "Command": {"command": ""},
    "WhenBatteryDischargedTo": {"threshold": {"kind": "Number", "value": 20}},
    "WhenBatteryChargedTo": {"threshold": {"kind": "Number", "value": 100}},
    "Wait": {"duration": {"kind": "Number", "value": 1000}},
    "Text": {"text": {"kind": "Text", "value": "text"}},
    "Key": {"key": {"kind": "Text", "value": {"$default": "sidebarKey"}}, "direction": "Click"},
    "WhenKey": {"key": {"kind": "Text", "value": {"$default": "sidebarKey"}}, "direction": "Press"},
    "RemapKey": {"from": {"kind": "Text", "value": "CapsLock"}, "to": {"kind": "Text", "value": "Escape"}},
    "WaitForKey": {"key": {"kind": "Text", "value": {"$default": "sidebarKey"}}, "pressed": true},
    "ReadKeys": {"name": {"$default": "firstVariable"}, "end_keys": {"kind": "Text", "value": "Return"}},
    "WaitForApp": {"pattern": {"kind": "Text", "value": "firefox"}, "running": true},
    "WaitForClipboard": {},
    "CopyFile": {"path": {"kind": "Text", "value": "~/notes.txt"}, "to": {"kind": "Text", "value": "~/Documents"}, "move_file": false},
    "DeleteFile": {"path": {"kind": "Text", "value": "~/old.txt"}},
    "MakeFolder": {"path": {"kind": "Text", "value": "~/new folder"}},
    "AskFile": {"prompt": {"kind": "Text", "value": {"$tr": "Pick a file"}}, "folder": false, "name": {"$default": "firstVariable"}},
    "KillProcess": {"pid": {"kind": "Number", "value": 0}},
    "SetVolume": {"volume": {"kind": "Number", "value": 50}},
    "SetMute": {"mode": "Toggle"},
    "PlaySound": {"path": {"kind": "Text", "value": "~/sound.wav"}},
    "Power": {"action": "Lock"},
    "SetWindow": {
      "setting": "Opacity",
      "pattern": {"kind": "Text", "value": "Firefox"},
      "by": "Title",
      "value": {"kind": "Number", "value": 80}
    },
    "UseCoordinates": {"window": true, "pattern": {"kind": "Text", "value": "Firefox"}, "by": "Title"},
    "InWindow": {"pattern": {"kind": "Text", "value": "Kate"}, "by": "App", "front": false, "or_front": false, "body": []},
    "ShowTooltip": {"text": {"kind": "Text", "value": {"$tr": "Hello!"}}, "place": "Mouse", "duration": {"kind": "Number", "value": 3000}},
    "ShowMenu": {"list": {"$default": "firstList"}, "name": {"$default": "firstVariable"}},
    "OpenFormWindow": {
      "window": {"kind": "Text", "value": "my-window"},
      "title": {"kind": "Text", "value": {"$tr": "My window"}},
      "width": {"kind": "Number", "value": 640},
      "height": {"kind": "Number", "value": 480},
      "body": []
    },
    "CloseFormWindow": {"window": {"kind": "Text", "value": "my-window"}},
    "WaitForFormWindow": {"window": {"kind": "Text", "value": "my-window"}},
    "SetFormWindowTitle": {"window": {"kind": "Text", "value": "my-window"}, "title": {"kind": "Text", "value": {"$tr": "My window"}}},
    "ResizeFormWindow": {
      "window": {"kind": "Text", "value": "my-window"},
      "width": {"kind": "Number", "value": 640},
      "height": {"kind": "Number", "value": 480}
    },
    "SetFormComponent": {
      "window": {"kind": "Text", "value": "my-window"},
      "component": {"kind": "Text", "value": "details"},
      "property": "visible",
      "state": {"kind": "Number", "value": 1}
    },
    "WindowLayout": {
      "layout": "column",
      "label": {"kind": "Text", "value": ""},
      "key": "",
      "columns": {"kind": "Number", "value": 2},
      "body": [],
      "size": {"kind": "Text", "value": ""},
      "icon": {"kind": "Text", "value": ""},
      "style": ""
    },
    "WindowDisplay": {
      "display": "heading",
      "label": {"kind": "Text", "value": {"$tr": "Heading"}},
      "data": {"kind": "Text", "value": ""},
      "key": "",
      "size": {"kind": "Text", "value": ""},
      "tone": "",
      "icon": {"kind": "Text", "value": ""}
    },
    "WindowInput": {
      "input": "slider",
      "label": {"kind": "Text", "value": {"$tr": "Value"}},
      "name": {"$default": "firstVariable"},
      "options": {"kind": "Text", "value": "[\"First\", \"Second\"]"},
      "key": "",
      "size": {"kind": "Text", "value": ""},
      "icon": {"kind": "Text", "value": ""}
    },
    "WindowOnChange": {"name": {"$default": "firstVariable"}, "body": []},
    "ShowWindow": {"title": {"kind": "Text", "value": {"$tr": "My window"}}, "body": []},
    "WindowTextBox": {
      "label": {"kind": "Text", "value": {"$tr": "Name"}},
      "name": {"$default": "firstVariable"},
      "key": "",
      "size": {"kind": "Text", "value": ""}
    },
    "WindowCheckbox": {
      "label": {"kind": "Text", "value": {"$tr": "Turned on"}},
      "name": {"$default": "firstVariable"},
      "key": "",
      "size": {"kind": "Text", "value": ""}
    },
    "WindowChoice": {
      "label": {"kind": "Text", "value": {"$tr": "Pick one"}},
      "list": {"$default": "firstList"},
      "name": {"$default": "firstVariable"},
      "key": "",
      "size": {"kind": "Text", "value": ""}
    },
    "WindowButton": {
      "label": {"kind": "Text", "value": {"$tr": "Go"}},
      "close": false,
      "body": [],
      "key": "",
      "size": {"kind": "Text", "value": ""},
      "icon": {"kind": "Text", "value": ""},
      "variant": ""
    },
    "WindowNote": {"text": {"kind": "Text", "value": ""}},
    "FindColor": {
      "color": {"kind": "Text", "value": "#ff0000"},
      "x_variable": {"$default": "firstVariable"},
      "y_variable": {"$default": "firstVariable"}
    },
    "Button": {"button": "Left", "direction": "Click"},
    "MoveMouse": {"x": {"kind": "Number", "value": 0}, "y": {"kind": "Number", "value": 0}, "coordinate": "Relative"},
    "Scroll": {"amount": {"kind": "Number", "value": 4}, "axis": "Vertical"},
    "OpenApp": {"command": "", "name": "", "icon": null},
    "CloseApp": {"command": "", "name": "", "icon": null},
    "SetClipboard": {"value": {"kind": "Text", "value": "text"}},
    "CommandWait": {"command": ""},
    "WhenAt": {"at": {"kind": "Text", "value": {"$default": "nextHour"}}},
    "WhenSignal": {"name": {"kind": "Text", "value": {"$default": "firstSignal"}}, "expression": false},
    "WhenWebhook": {"path": {"kind": "Text", "value": "hello"}, "variable": {"$default": "firstVariable"}},
    "SendSignal": {"name": {"kind": "Text", "value": {"$default": "firstSignal"}}, "expression": false, "wait": true},
    "AskText": {
      "prompt": {"kind": "Text", "value": {"$tr": "What's your name?"}},
      "default": {"kind": "Text", "value": ""},
      "name": {"$default": "firstVariable"}
    },
    "AskYesNo": {"prompt": {"kind": "Text", "value": {"$tr": "Continue?"}}, "name": {"$default": "firstVariable"}},
    "AskChoice": {
      "prompt": {"kind": "Text", "value": {"$tr": "Pick one"}},
      "list": {"$default": "firstList"},
      "name": {"$default": "firstVariable"}
    },
    "ShowMessage": {"message": {"kind": "Text", "value": {"$tr": "Done!"}}},
    "WhenWindow": {"pattern": {"kind": "Text", "value": "Firefox"}, "by": "Any", "focused": true},
    "WhenFileChanged": {"path": {"kind": "Text", "value": "~/notes.txt"}},
    "WhenTyped": {"text": {"kind": "Text", "value": ";addr"}, "erase": true},
    "WhenApp": {"pattern": {"kind": "Text", "value": "firefox"}, "started": true},
    "WhenIdle": {"minutes": {"kind": "Number", "value": 5}},
    "WhenTrayItem": {"label": {"kind": "Text", "value": {"$tr": "Run my macro"}}},
    "WhenScreenLock": {"locked": true},
    "WhenCron": {"expression": {"kind": "Text", "value": "0 9 * * mon-fri"}},
    "WhenTime": {"schedule": {"kind": "Daily"}, "time": {"kind": "Text", "value": "09:00"}},
    "WhenNetwork": {"connected": true},
    "WhenUsb": {"pattern": {"kind": "Text", "value": ""}, "connected": true},
    "WhenMouseButton": {"button": "Back", "pressed": true},
    "SplitIntoList": {"text": {"kind": "Text", "value": "a,b,c"}, "separator": {"kind": "Text", "value": ","}, "name": {"$default": "firstList"}},
    "SetDictKey": {"name": {"$default": "firstDict"}, "key": {"kind": "Text", "value": "key"}, "value": {"kind": "Text", "value": "value"}},
    "DeleteDictKey": {"name": {"$default": "firstDict"}, "key": {"kind": "Text", "value": "key"}},
    "ClearDict": {"name": {"$default": "firstDict"}},
    "DictFromJson": {"text": {"kind": "Text", "value": "{\"key\": \"value\"}"}, "name": {"$default": "firstDict"}},
    "ForEachItem": {"list": {"$default": "firstList"}, "variable": {"$default": "firstVariable"}, "body": []},
    "ForEachKey": {"dict": {"$default": "firstDict"}, "variable": {"$default": "firstVariable"}, "body": []},
    "ForEachPart": {
      "text": {"kind": "Text", "value": "a,b,c"},
      "separator": {"kind": "Text", "value": ","},
      "variable": {"$default": "firstVariable"},
      "body": []
    },
    "ForEachFile": {"folder": {"kind": "Text", "value": "~"}, "variable": {"$default": "firstVariable"}, "body": []},
    "PasteText": {"text": {"kind": "Text", "value": {"$tr": "Hello!"}}},
    "WithLock": {"name": {"kind": "Text", "value": "keyboard"}, "body": []},
    "WithInputBlocked": {"body": []},
    "WriteFile": {"path": {"kind": "Text", "value": "~/notes.txt"}, "text": {"kind": "Text", "value": "hello"}, "append": true},
    "HttpRequest": {
      "method": "GET",
      "url": {"kind": "Text", "value": "https://example.com"},
      "body": {"kind": "Text", "value": ""},
      "headers": {"kind": "Text", "value": ""},
      "variable": {"$default": "firstVariable"}
    },
    "Notify": {"title": {"kind": "Text", "value": "Blockwork"}, "message": {"kind": "Text", "value": {"$tr": "Done!"}}},
    "Log": {"value": {"kind": "Text", "value": {"$tr": "checkpoint"}}},
    "TryCatch": {"body": [], "catch_body": []},
    "RunWithin": {"duration": {"kind": "Number", "value": 1000}, "body": []},
    "ThrowError": {"message": {"kind": "Text", "value": {"$tr": "something went wrong"}}},
    "Stop": {"scope": "All"},
    "Retry": {"count": {"kind": "Number", "value": 3}, "delay": {"kind": "Number", "value": 1000}, "body": []},
    "WindowAction": {"action": "Focus", "by": "Title", "pattern": {"kind": "Text", "value": "Firefox"}},
    "MoveWindow": {
      "pattern": {"kind": "Text", "value": "Firefox"},
      "by": "Title",
      "resize": false,
      "x": {"kind": "Number", "value": 0},
      "y": {"kind": "Number", "value": 0}
    },
    "RunMacro": {"target": {"kind": "Text", "value": {"$default": "otherMacro"}}, "wait": true},
    "StopMacroNamed": {"target": {"kind": "Text", "value": {"$default": "otherMacro"}}},
    "SetGlobal": {"name": {"kind": "Text", "value": {"$default": "firstGlobal"}}, "value": {"kind": "Number", "value": 0}},
    "ChangeGlobal": {"name": {"kind": "Text", "value": {"$default": "firstGlobal"}}, "by": {"kind": "Number", "value": 1}},
    "WaitUntil": {"condition": {"kind": "Bool"}},
    "FindImage": {"image": "", "x_variable": {"$default": "firstVariable"}, "y_variable": {"$default": "firstVariable"}},
    "ClickImage": {"image": "", "button": "Left"},
    "WaitForImage": {"image": "", "appear": true},
    "DetectObjectsInWindow": {
      "pattern": {"kind": "Text", "value": "Minecraft"},
      "by": "Title",
      "detector": {"kind": "Text", "value": "http://127.0.0.1:8765/detect"},
      "label": {"kind": "Text", "value": "player"},
      "confidence": {"kind": "Number", "value": 50},
      "sort": "Closest",
      "results_list": {"$default": "firstList"},
      "region": "",
      "count_variable": {"$default": "firstVariable"}
    },
    "ObserveWindow": {
      "pattern": {"kind": "Text", "value": ""},
      "by": "Title",
      "detector": {"kind": "Text", "value": "http://127.0.0.1:8765/detect"},
      "label": {"kind": "Text", "value": ""},
      "confidence": {"kind": "Number", "value": 50},
      "timeout": {"kind": "Number", "value": 750},
      "max_age": {"kind": "Number", "value": 250},
      "variable": {"$default": "firstVariable"},
      "region": ""
    },
    "WaitForDetection": {
      "pattern": {"kind": "Text", "value": "Minecraft"},
      "by": "Title",
      "detector": {"kind": "Text", "value": "http://127.0.0.1:8765/detect"},
      "label": {"kind": "Text", "value": "player"},
      "confidence": {"kind": "Number", "value": 50},
      "appear": true,
      "timeout": {"kind": "Number", "value": 10000},
      "region": ""
    },
    "AimStep": {
      "pattern": {"kind": "Text", "value": "Minecraft"},
      "by": "Title",
      "target_x": {"kind": "Number", "value": 0},
      "target_y": {"kind": "Number", "value": 0},
      "gain": {"kind": "Number", "value": 0.5},
      "max_step": {"kind": "Number", "value": 40},
      "deadzone": {"kind": "Number", "value": 6}
    },
    "AimAtDetection": {
      "results_list": {"$default": "firstList"},
      "index": {"kind": "Number", "value": 1},
      "gain": {"kind": "Number", "value": 0.5},
      "max_step": {"kind": "Number", "value": 40},
      "deadzone": {"kind": "Number", "value": 6},
      "settle_ms": {"kind": "Number", "value": 150},
      "timeout": {"kind": "Number", "value": 3000},
      "status_variable": {"$default": "firstVariable"}
    },
    "BrowserOpen": {"url": {"kind": "Text", "value": "https://example.com"}, "new_tab": false},
    "BrowserClick": {"selector": {"kind": "Text", "value": "text=Sign in"}},
    "BrowserType": {"text": {"kind": "Text", "value": {"$tr": "Hello!"}}, "selector": {"kind": "Text", "value": "focused"}},
    "BrowserWaitFor": {"selector": {"kind": "Text", "value": "text=Done"}, "appear": true, "timeout": {"kind": "Number", "value": 10000}},
    "BrowserScript": {"code": {"kind": "Text", "value": "document.title"}, "variable": {"$default": "firstVariable"}}
  },
  "help": {
    "BrowserOpen": {
      "$tr": "Opens a web address in the browser's current tab, or a new one, and waits for it to load. Needs the Blockwork browser extension, paired in Settings > Integrations."
    },
    "BrowserClick": {
      "$tr": "Clicks an element on the page in the browser you used last, waiting up to 5 seconds for it to appear. It clicks the first match; add 'which match' with the + to pick another when several fit: 1 is the first, -1 the last. A selector says which element: CSS like button.save, text=Save for what it reads (or its label), focused for the field with the cursor; join parts with >> to search inside the one before, and add >> near=button for the closest button, or >> nth=2 for the second match. The extension's picker makes one for you."
    },
    "BrowserType": {
      "$tr": "Puts text into a field on the page, replacing what was there, the way typing would. It uses the first match; add 'which match' with the + to pick another. Works on text boxes, rich text editors and lists (pick an option by its text). A selector says which element: CSS like button.save, text=Save for what it reads (or its label), focused for the field with the cursor; join parts with >> to search inside the one before, and add >> near=button for the closest button, or >> nth=2 for the second match. The extension's picker makes one for you."
    },
    "BrowserWaitFor": {
      "$tr": "Pauses until an element appears on the page (or goes away). If that hasn't happened within the time limit it's an error; 0 waits forever. A selector says which element: CSS like button.save, text=Save for what it reads (or its label), focused for the field with the cursor; join parts with >> to search inside the one before, and add >> near=button for the closest button, or >> nth=2 for the second match. The extension's picker makes one for you."
    },
    "BrowserScript": {
      "$tr": "Runs JavaScript in the page and puts its result in the variable. Give an expression like document.title, or statements with a return. In Chrome and Edge it needs \"Allow user scripts\" turned on in the extension's details page. Firefox asks you to allow each new script once."
    },
    "BrowserConnected": {"$tr": "Whether a browser with the Blockwork extension is connected."},
    "PageUrl": {"$tr": "The web address of the tab you're on in the browser."},
    "PageTitle": {"$tr": "The title of the tab you're on in the browser."},
    "ElementText": {
      "$tr": "The text of the first element the selector matches, or what's typed in it for a field. An error if nothing matches. Add >> nth=2 for the second match."
    },
    "ElementExists": {"$tr": "Whether the selector matches anything on the page right now."},
    "ElementCount": {"$tr": "How many elements the selector matches on the page. Handy for checking a selector picks only one."},
    "WhenAt": {
      "$tr": "Runs once, at a date and time like 2026-12-24 18:00 (local time). Click it to pick the day from a calendar, or drop a reporter that gives one. Turn on 'catch up on missed schedules' in Macro settings to still run it if Blockwork was closed or the computer was asleep at that moment."
    },
    "WhenSignal": {
      "$tr": "Runs when a 'send signal' block in this macro sends the same name. It shares that run's variables, so one strand can hand work to others."
    },
    "SendSignal": {
      "$tr": "Starts this macro's 'when I receive' strands with the same name. With 'and wait' this strand pauses until they've all finished: a way to wait for other strands."
    },
    "WhenWebhook": {
      "$tr": "Runs when a web request reaches Blockwork's webhook server at this path. Turn the server on in Settings > Integrations, where its address and token are. The request body goes into the variable."
    },
    "AskText": {
      "$tr": "Shows a dialog asking for text and puts the answer in the variable. Cancel stops the run, unless it's inside a try block, where it's an error you can catch."
    },
    "AskYesNo": {"$tr": "Shows a yes/no question and puts true or false in the variable."},
    "AskChoice": {
      "$tr": "Shows the items of a list and puts the one you pick in the variable. Cancel stops the run, unless it's inside a try block."
    },
    "OpenFormWindow": {
      "$tr": "Opens a named form at the given size and continues the macro. The window stays open until closed or the run stops. Other macros can address it by its ID."
    },
    "FormWindowOpen": {"$tr": "Reports whether a Blockwork form with this ID is open."},
    "CloseFormWindow": {"$tr": "Closes a Blockwork form with this ID."},
    "WaitForFormWindow": {"$tr": "Waits for the current form with this ID to close. If it's already closed, continues immediately."},
    "SetFormWindowTitle": {"$tr": "Changes the title of an open Blockwork form."},
    "ResizeFormWindow": {"$tr": "Changes the width and height of an open Blockwork form, in logical pixels."},
    "SetFormComponent": {"$tr": "Shows, hides, enables or disables the layout with this ID and everything inside it."},
    "WindowLayout": {
      "$tr": "Arranges the window parts inside it. Put groups inside tabs and give each group a label. Grid columns apply to grids. Split panes are resized by dragging their divider. Size hints take \"w:fill\", \"w:30%\", \"w:220\", \"w:2*\" or \"w:auto\", and \"h:\" for height; a weight like \"w:2*\" shares room with other weights. Give a layout an ID to control it while its form is open. Cards and panels add a frame."
    },
    "WindowDisplay": {
      "$tr": "Shows a heading, subheading, text, caption, divider, icon, table, progress bar, chart or image. Progress takes a number from 0 to 100. Tables take a JSON array of arrays with a header row, charts take a JSON array of numbers, and images take a PNG, JPEG or WebP data URL. Drop a variable into a slot to keep it live. Tone colours text and icon leads it with a Lucide icon."
    },
    "WindowInput": {
      "$tr": "Edits a variable immediately. Sliders range from 0 to 100. A selectable list takes a JSON array of strings or objects with label, subtitle, icon and value. A selectable table takes a JSON array of arrays with a header row and writes the picked row to the variable as a JSON object keyed by the headers."
    },
    "WindowOnChange": {"$tr": "Runs its blocks when someone edits this variable through a control in the same window."},
    "ShowWindow": {
      "$tr": "Opens a window made of the text boxes, checkboxes, drop-downs, buttons and text inside it, and waits until it's closed. Controls update their variables as you edit. Drop a variable into a label or display to keep it live. Only window parts fit inside it, and the blocks a button runs go inside that button."
    },
    "WindowTextBox": {"$tr": "Inside show window: a text box. It starts with the variable's value, and what you type goes back into the variable."},
    "WindowCheckbox": {"$tr": "Inside show window: a checkbox that puts true or false in the variable."},
    "WindowChoice": {"$tr": "Inside show window: a drop-down of the list's items. The one picked goes in the variable."},
    "WindowButton": {
      "$tr": "Inside show window: a button that runs the blocks inside it when clicked, after saving the window's values into their variables. If it keeps the window open, its blocks run while the window stays up. If it closes the window, they run before the blocks after show window. The icon and look (primary, quiet, danger) are independent of what it does."
    },
    "WindowNote": {"$tr": "Inside show window: a line of text in the window."},
    "ShowMessage": {"$tr": "Shows a message in a dialog and waits until you close it."},
    "WhenNetwork": {
      "$tr": "Runs when the computer goes online or offline: when a network route to the internet appears or goes away. Checked once a second."
    },
    "WhenUsb": {
      "$tr": "Runs when a USB device is plugged in or unplugged. The text matches the device's name or its vendor:product id (like 046d:c52b); leave it empty for any device. Hubs don't count."
    },
    "WhenMouseButton": {
      "$tr": "Runs when a mouse button is pressed or released, or the wheel scrolls. Put modifier keys in the box (like Control+Shift) to only run while exactly those are held; leave it empty to ignore modifiers. The click still goes through to the app, unless you add 'and block it' with the +. On Windows, clicks in programs running as administrator are only seen when Blockwork runs as administrator too."
    },
    "SplitIntoList": {
      "$tr": "Cuts the text at every separator and puts the pieces in the list, replacing what was there. An empty separator splits it into letters."
    },
    "Secret": {
      "$tr": "The value of a secret saved in Settings > Secrets. It comes from your system keyring, isn't stored in the macro file, and shows as dots in the run log."
    },
    "NetworkConnected": {"$tr": "Whether the computer has a network route to the internet."},
    "UsbConnected": {"$tr": "Whether a USB device whose name or vendor:product id contains the text is plugged in. Empty matches any device."},
    "TextCheck": {"$tr": "Checks text: contains, starts with, ends with, or matches a regular expression. Case matters."},
    "TextReplace": {"$tr": "Replaces every copy of the first text inside the second with the third."},
    "RegexReplace": {"$tr": "Replaces every match of a regular expression. Use $1, $2 in the replacement for groups."},
    "RegexFind": {"$tr": "The first match of a regular expression, or its first group if it has one. Empty when nothing matches."},
    "SplitPart": {"$tr": "Cuts the text at every separator and gives one piece, counting from 1. Negative numbers count from the end."},
    "SplitCount": {"$tr": "How many pieces the text has when cut at every separator."},
    "Substring": {"$tr": "The letters between two positions, counting from 1, both included."},
    "Trim": {"$tr": "The text without spaces or line breaks at its start and end."},
    "FormatNumber": {"$tr": "The number as text with exactly this many digits after the point."},
    "Timestamp": {"$tr": "The current time as a Unix timestamp: seconds since 1970. Add 86400 for a day later."},
    "FormatDate": {
      "$tr": "Writes a timestamp as a date in local time. Codes: %Y year, %m month, %d day, %H hour, %M minute, %S second, %A weekday name, %B month name."
    },
    "ParseDate": {
      "$tr": "The timestamp of a date written as text, in local time. Leave the format empty for dates like 2026-01-31 09:00, or use codes like %d.%m.%Y."
    },
    "DatePart": {"$tr": "One part of a timestamp in local time. Weekday is 1 for Sunday to 7 for Saturday."},
    "WhenTyped": {
      "$tr": "Text expansion: runs when you type the text anywhere, like ;addr. With 'erase it' the typed text is deleted first, so a paste block can replace it. With the + it can match in any case, only at the start of a word or only as a whole word (after a space, Enter or punctuation; with 'erase it' that character is typed again after the expansion), or only while a condition is true. Uses a US keyboard layout for symbols."
    },
    "PasteText": {
      "$tr": "Pastes text with Ctrl+V (Cmd+V on macOS), then puts back the text that was on the clipboard. Faster and more reliable than typing for long text. Terminals that paste with Ctrl+Shift+V need a Key block instead."
    },
    "WhenApp": {"$tr": "Runs when a program whose name contains the text starts or exits. Checked once a second."},
    "WhenTrayItem": {
      "$tr": "Adds an item with this label to the Blockwork icon's menu in the system tray. Clicking it runs the blocks below. The icon shows while a macro with this block is selected or set to Always listen."
    },
    "WhenIdle": {"$tr": "Runs once you haven't touched the keyboard or mouse for this many minutes. Fires again after the next idle stretch."},
    "WhenScreenLock": {"$tr": "Runs when the screen locks or unlocks."},
    "WhenCron": {
      "$tr": "Runs on a schedule, like every 15 minutes on weekdays or 9:00 on the 1st of each month. Click the schedule to choose it. Underneath it's cron (minute hour day month weekday, like '0 9 * * mon-fri'), so you can also type one under Custom or drop a reporter that gives one."
    },
    "WithInputBlocked": {
      "$tr": "Runs its blocks while your keyboard and mouse can't reach any app, so a fast sequence of clicks and keys isn't interrupted. Blocks inside still type and click. Keys already held when it starts still release, and the emergency stop hotkey always works. On Linux touchpads aren't blocked."
    },
    "WithLock": {
      "$tr": "Runs its body while holding a named lock. Only one strand, in any macro, can be inside a lock with the same name at a time; others wait their turn. Use it so two macros don't type over each other."
    },
    "AppRunning": {"$tr": "Whether a program whose name contains the text is running."},
    "IdleSeconds": {"$tr": "How many seconds since the last keyboard or mouse input."},
    "ScreenLocked": {"$tr": "Whether the screen is locked."},
    "WaitUntil": {
      "$tr": "Pauses until the condition is true, checking about 10 times a second. Add 'for up to' to continue after a time limit, or 'or error after' to end the strand with an error (catchable with try). Without a limit, or with 0, it waits forever."
    },
    "FindImage": {
      "$tr": "Looks for the picture on screen and puts the screen position of its middle in the two variables, or -1 if it isn't there. Click the picture area to capture one. It uses the best match. When the picture is on screen more than once, add 'which match' with the + to choose a match number (counting left to right, top to bottom; -1 is the last), the one nearest the mouse, or the one nearest a point, like the x and y of another find block. Add 'search region' to only search part of the screen, and 'count matches' to get how many there are. Tolerance is how different the pixels may be, in percent. On Windows, games in exclusive fullscreen capture as black: switch them to borderless windowed."
    },
    "ClickImage": {
      "$tr": "Finds the picture on screen and clicks its middle. It's an error if the picture isn't there. Click the picture area to capture one. It uses the best match. When the picture is on screen more than once, add 'which match' with the + to choose a match number (counting left to right, top to bottom; -1 is the last), the one nearest the mouse, or the one nearest a point. Add 'search region' to only search part of the screen."
    },
    "WaitForImage": {
      "$tr": "Pauses until the picture appears on screen (or goes away). Use the + to add a search region or 'within %' tolerance (10% by default). Add 'for up to' to continue after a time limit, or 'or error after' to end the strand with an error (catchable with try). Without a limit, or with 0, it waits forever. If both limits are added, the earlier one wins; errors win a tie."
    },
    "DetectObjectsInWindow": {
      "$tr": "Captures the window and finds the objects in it, with a built-in model (the name of a .onnx file in Blockwork's models folder, or a path to one) or a detector running on this computer (a local http:// address). Each one becomes a list item, ordered best, closest to the window's center, or largest first; read them with 'detection of'. Objects keep their id from one run of this block to the next. Click the region button to search only part of the window; the aim still uses the window's center. On Windows, games in exclusive fullscreen capture as black: switch them to borderless windowed. Only use it where automation is allowed, never against other players."
    },
    "ObserveWindow": {
      "$tr": "Takes a fresh observation from the same window each time this strand uses the same settings. Read the record's status before using its detections. Add detector image size to shrink the image sent to the detector. Detection coordinates still refer to the window. It looks about 10 times a second; add looks per second to go faster, which uses more of the computer. A model that gives named answers, such as a position or which screen is showing, puts them in the record's answers field. Each has its own status: ready, or notSure when the model isn't certain enough. The label and percentage only apply to models that find objects."
    },
    "WaitForDetection": {
      "$tr": "Pauses until the detector sees the label in the window (or stops seeing it). If that hasn't happened within the time limit it's an error; 0 waits forever. Only use it where automation is allowed, never against other players."
    },
    "AimStep": {
      "$tr": "Asks once per session before it moves the mouse. Moves the mouse one small step from the window's center toward a screen point. Games that lock the pointer turn the view instead, so repeat it with a fresh detection each time. Gain is mouse movement per pixel off target in a 1000 pixel tall window (it's scaled to the window's height): tune it to your sensitivity; about 0.5 suits Minecraft's default. Only use it where automation is allowed, never against other players."
    },
    "AimAtDetection": {
      "$tr": "Asks once per session before it moves the mouse. Follows one item of a detections list: detects again and again while gliding the mouse toward it like a hand would, until it's held at the window's center for the hold time. Gain works as in the aim step block. Puts hit, timeout or lost in the variable. Fill the list with a detect block first. Only use it where automation is allowed, never against other players."
    },
    "WindowInfo": {"$tr": "The position or size of a window, or its center (where games draw the crosshair), in screen coordinates."},
    "Detection": {
      "$tr": "Read a detection from a detect block's list. Choose a field or select record to get the label, confidence (0-1), screen bounds and tracking id when available."
    },
    "DetectionRecords": {"$tr": "Read all the observations from a detect block's list in order. Choose the list in the List as JSON input."},
    "PixelColor": {"$tr": "The color of the screen at a point, as #rrggbb."},
    "AverageColor": {"$tr": "The average color of a screen region, as #rrggbb."},
    "ColorsMatch": {"$tr": "Whether two colors are within the given percentage of each other (0 = identical, 100 = black vs white)."},
    "ScreenText": {
      "$tr": "Reads the text in a screen region (OCR). Uses Windows or macOS text recognition, or Tesseract on Linux. Windows reads the languages added in its Language settings."
    },
    "MousePosition": {"$tr": "Where the mouse pointer is, in screen coordinates."},
    "ScreenSize": {"$tr": "The size of the whole desktop, across all monitors."},
    "MonitorInfo": {"$tr": "The position or size of a monitor, counting from 1."},
    "MonitorCount": {"$tr": "How many monitors are connected."},
    "RunMacro": {
      "$tr": "Starts another macro by name. With 'and wait' this strand pauses until that run ends; stopping this run stops it too."
    },
    "StopMacroNamed": {"$tr": "Stops every run of the named macro."},
    "SetGlobal": {"$tr": "Sets a global variable. Globals are shared by every macro and kept after Blockwork restarts."},
    "ChangeGlobal": {"$tr": "Adds a number to a global variable. A global that was never set counts as 0."},
    "Retry": {
      "$tr": "Runs its body. If a block in it fails, waits and runs the whole body again, up to the given number of attempts. After the last failure it's an error, like any other."
    },
    "WindowAction": {
      "$tr": "Focuses, minimizes, maximizes, restores, closes, keeps on top, hides or shows the first window whose title (window) or app name (app) contains the text, whose title is exactly the text, or whose title matches a regular expression. Leave the text empty for the active window. On Windows it can only control programs running as administrator when Blockwork runs as administrator too."
    },
    "MoveWindow": {
      "$tr": "Moves a window to a screen position, or resizes it, in pixels. Picks the first window whose title (window) or app name (app) contains the text; leave it empty for the active window. On Hyprland and Sway the window becomes floating; COSMIC doesn't let apps move windows, and GNOME needs the extension from Settings > Access. On Windows it can only move programs running as administrator when Blockwork runs as administrator too."
    },
    "WhenWindow": {
      "$tr": "Runs when a matching window gains or loses focus: by its title or app name, its app (chosen from your installed apps), its exact title, or a regex on the title. Leave the text empty to match any window."
    },
    "WhenFileChanged": {"$tr": "Runs when the file is created, changed or deleted. Checked once a second."},
    "WriteFile": {"$tr": "Writes text to a file, replacing it, or appends to the end. ~ means your home folder."},
    "HttpRequest": {
      "$tr": "Sends a web request and stores the response in a variable. Headers are one 'Name: value' per line. A 4xx or 5xx response is an error."
    },
    "Notify": {"$tr": "Shows a desktop notification."},
    "Log": {"$tr": "Adds a line to the run log."},
    "TryCatch": {
      "$tr": "Runs the first part. If a block in it fails, stops there and runs the 'on error' part, where 'error message' says what went wrong."
    },
    "RunWithin": {
      "$tr": "Sets a wall-clock time limit for this body. Use waits, control flow, variables, Observe Window, controller pulses, and Steer observed window. A timeout exits the body and can be handled outside it."
    },
    "ThrowError": {"$tr": "Fails with this message. Ends the strand unless a try block catches it."},
    "Stop": {
      "$tr": "Stops all of this macro's strands (including ones other triggers started), just this strand, or its other strands. Other macros keep running."
    },
    "TouchGesture": {
      "$tr": "Sends a real touch tap, long press, multi-finger swipe, pinch or rotation. Positions use screen pixels or percentages of the chosen monitor. Pinch and rotation use two fingers; spread is the distance between fingers. Requires native touch support: Linux uinput with one monitor (experimental), or Windows 8 and later. macOS and synchronous embedding hosts are unsupported."
    },
    "TouchSequence": {
      "$tr": "Edits timed contact paths for up to ten fingers. Each frame lists all contacts still down; the final frame must release them. Paths are checked before playback and released on stop, pause, monitor changes or failure. Normalized path coordinates use 0 to 1000000 on each axis."
    },
    "WhenNativeUiChanged": {
      "$tr": "Runs when an accessible element property changes. Change events are coalesced; the first query establishes a baseline. Requires Native UI automation in Settings and permission. Text history is not retained; password elements are excluded. Use existence changes for elements that appear or disappear."
    },
    "InvokeBoundNativeButton": {
      "$tr": "Linux AT-SPI prototype. Selects one button by exact app, window and button names, runs the body, then invokes that same button before the binding expires. Check the app or output afterward."
    },
    "NativeUiAction": {
      "$tr": "Invokes or focuses a desktop app element, sets editable text, or sets a numeric value. Requires Native UI automation in Settings, on Linux or Windows. Selectors resolve fresh; ambiguous matches and password fields are refused."
    },
    "NativeUiExists": {
      "$tr": "Whether a unique native desktop element matches the selector. Requires Native UI automation in Settings, on Linux or Windows. Service errors are reported separately from no match."
    },
    "NativeUiEnabled": {"$tr": "Whether the matching native element is enabled and sensitive."},
    "NativeUiText": {
      "$tr": "Reads the matching native element's text through accessibility, up to 65536 characters. Password elements are excluded."
    },
    "NativeUiValue": {"$tr": "Reads the matching native element's numeric value, such as a slider or spin box."},
    "WhenGamepadButton": {
      "$tr": "Runs when a logical controller button is pressed or released. Requires Controller input in Settings and permission to use input. Already-held buttons establish a baseline; they do not fire on enabling the trigger."
    },
    "WhenGamepadConnection": {
      "$tr": "Runs when the chosen physical controller connects or disconnects. Stable profiles survive reconnects; ambiguous identical profiles are refused."
    },
    "WhenGamepadAxis": {
      "$tr": "Runs when the absolute value of a controller axis crosses a threshold from 0.05 to 1, after the configured deadzone. Hysteresis prevents small fluctuations from firing repeatedly."
    },
    "GamepadButton": {
      "$tr": "Presses, releases or clicks a logical virtual controller button. A click holds it for 50 ms. Requires Virtual controller output in Settings and Linux uinput. One strand owns the controller until it ends; stopping, pausing or an injection failure releases every control. Native output on Windows/macOS and synchronous embedding hosts is unsupported. Inside Run within it needs a fresh Observe window, stays set while you steer, and is let go when Run within ends. A click there doesn't make the macro wait."
    },
    "GamepadButtonPulse": {
      "$tr": "Presses a virtual controller button for up to 1,000 ms, then waits for the backend to acknowledge its release. The minimum duration is 1 ms. Observed window focused requires a fresh Observe Window result for each pulse. On its own, the pulse takes the whole controller: it lets go of everything held inside Run within, and you observe the window again before going on. With other input, it runs beside holds, steering and other pulses and the macro doesn't wait for it. Over other input also wins against those pulses, for a dodge that can't wait. Both need Run within, and give the control back when the time is up. Pulsing the same control again starts its time over. The pulse stops if focus is lost or cannot be verified. Released lets go of a held button for that time."
    },
    "GamepadStick": {
      "$tr": "Sets both axes of a virtual controller stick from -1 to 1. Positive Y points upward. Requires Linux uinput and Virtual controller output in Settings. Inside Run within it needs a fresh Observe window, stays set while you steer, and is let go when Run within ends."
    },
    "GamepadSteer": {
      "$tr": "Moves one or both virtual controller sticks inside Run within, and leaves every other control as it is. Use a fresh Observe window before each update. A steered stick centers if you stop steering it for 250 ms. Steering ends when the scope exits, the window changes or loses focus, or the observation expires."
    },
    "GamepadStickPulse": {
      "$tr": "Moves a virtual controller stick for 1 to 1,000 ms and waits for the backend to acknowledge neutral. Observed window focused requires a fresh Observe window result for each pulse. On its own, the pulse takes the whole controller: it lets go of everything held inside Run within, and you observe the window again before going on. With other input, it runs beside holds, steering and other pulses and the macro doesn't wait for it. Over other input also wins against those pulses, for a dodge that can't wait. Both need Run within, and give the control back when the time is up. Pulsing the same control again starts its time over. The pulse stops if focus is lost or cannot be verified."
    },
    "GamepadTrigger": {
      "$tr": "Sets a virtual controller trigger from 0 (released) to 1 (fully pressed). Requires Linux uinput and Virtual controller output in Settings. Inside Run within it needs a fresh Observe window, stays set while you steer, and is let go when Run within ends."
    },
    "GamepadTriggerPulse": {
      "$tr": "Holds a virtual controller trigger at an amount from 0 to 1 for up to 1,000 ms, then waits for the backend to acknowledge its release. The minimum duration is 1 ms. Observed window focused requires a fresh Observe Window result for each pulse. On its own, the pulse takes the whole controller: it lets go of everything held inside Run within, and you observe the window again before going on. With other input, it runs beside holds, steering and other pulses and the macro doesn't wait for it. Over other input also wins against those pulses, for a dodge that can't wait. Both need Run within, and give the control back when the time is up. Pulsing the same control again starts its time over. The pulse stops if focus is lost or cannot be verified."
    },
    "ResetGamepad": {
      "$tr": "Releases all buttons, centers both sticks and releases both triggers for this strand's virtual controller. It does not reset a controller owned by another strand. Inside Run within it also ends pulses that are still running."
    },
    "GamepadConnected": {
      "$tr": "Whether the selected physical controller is connected. Enable Controller input in Settings. An empty profile selects the only connected controller; identical profiles are refused as ambiguous."
    },
    "GamepadButtonDown": {"$tr": "Whether a logical controller button is held. Requires Controller input in Settings."},
    "GamepadAxisValue": {"$tr": "A controller stick axis from -1 to 1, or trigger from 0 to 1, after the configured deadzone."},
    "WhenSystemStarts": {
      "$tr": "Runs once when Blockwork starts at login. Requires Start at system startup in Settings. Opening Blockwork or restarting the daemon does not fire it. A macro must be selected or set to Always listen."
    },
    "WhenRan": {
      "$tr": "Runs this strand when the macro starts, from the Run button or the macro's hotkey. A macro can have several, and they all run side by side."
    },
    "WhenBatteryDischargedTo": {
      "$tr": "Runs when the battery drops to this percentage or below. It won't run again until the battery charges back above it and drops again."
    },
    "WhenBatteryChargedTo": {
      "$tr": "Runs when the battery charges to this percentage or above. It won't run again until the battery drops back below it and charges again."
    },
    "WhenTime": {
      "$tr": "Runs at a time of day, every day, week, month or year (local time). Click the time to pick it, or drop a reporter there that gives a time like 09:30. A monthly day that a month doesn't have, like the 31st, skips that month."
    },
    "WhenPowerPluggedIn": {"$tr": "Runs when the computer starts charging from external power."},
    "WhenPowerUnplugged": {"$tr": "Runs when the computer goes onto battery power. Never runs on a computer without a battery."},
    "WhenClipboardChanged": {
      "$tr": "Runs whenever the clipboard changes, by you or by another program. Read the new contents with the clipboard text block."
    },
    "WhenKey": {
      "$tr": "Runs when a key or key combo (like Control+Shift+K) is pressed or released, in any app. Click counts as press. Name a side, like RightControl, to only match that key. With the + you can block the key so other apps don't get it, let other keys be held too, wait for a double press or a long press, or only run while a condition is true."
    },
    "RemapKey": {
      "$tr": "Turns one key into another, like CapsLock into Escape, in every app while this macro listens. The first key is blocked and the second is pressed and released in its place; keys held with it, like Shift, still apply. The Copilot key works too: press it in the key field (it shows as Copilot) or type Copilot. Blocks under it run on each press. Add 'only when' with the + to remap only while a condition is true, like a window being focused."
    },
    "SetWindow": {
      "$tr": "Changes a window: how see-through it is (100 is solid), its title, or which monitor it's on (counting from 1). Some desktops don't allow every change; KDE, GNOME and Hyprland don't let apps rename windows, COSMIC allows none of these changes, and macOS only allows moving."
    },
    "InWindow": {
      "$tr": "Runs its blocks aimed at one window. In the background, keys, clicks, typing and scrolling go only to that window, positions count from its top left, and color, text and find blocks look at it even when it's covered, while you keep using your own keyboard and mouse elsewhere. On Linux this needs KDE Plasma with the Blockwork KWin plugin and an app that supports it (most Qt and GTK apps; not Chromium, Electron or XWayland apps). On Windows and macOS it works with most normal apps, but games that read the keyboard and mouse directly ignore it. Brought to front focuses the window first and uses your real keyboard and mouse."
    },
    "UseCoordinates": {
      "$tr": "From here on in this strand, positions count from the top left of a window's content instead of the screen's: moving the mouse, color and text on screen, the mouse position, and where find blocks search and what they find. Switch back with 'the screen'."
    },
    "ShowTooltip": {
      "$tr": "Shows text in a small box near the mouse or in a corner of the screen for a time, and moves on straight away. A new tooltip replaces the last one; empty text hides it."
    },
    "ShowMenu": {
      "$tr": "Opens the list's items as a menu at the mouse and puts the one you click in a variable. Closing the menu stops the run, like cancelling a dialog."
    },
    "WindowList": {"$tr": "The titles of the open windows, one per line. Use 'for each part' split by a new line to go through them."},
    "WindowPid": {"$tr": "The process ID of the program that owns the first window whose title or app contains the text."},
    "ReadKeys": {
      "$tr": "Waits while you type and puts what you typed in a variable, ending at the key you name (like Return, or several split by commas, like Return,Escape). The end key isn't kept. Backspace takes back a letter. With the + it can also end after a number of characters or a time."
    },
    "WaitForApp": {
      "$tr": "Pauses until a program whose name contains the text is running (or has closed). Add 'or error after' with the + to end the strand with an error after a time limit."
    },
    "WaitForClipboard": {
      "$tr": "Pauses until something new is copied: text, an image or files. Add 'or error after' with the + to end the strand with an error after a time limit."
    },
    "SaveClipboard": {
      "$tr": "Keeps a copy of what's on the clipboard (text, an image or files) so 'restore saved clipboard' can put it back later, after the macro has used the clipboard."
    },
    "RestoreClipboard": {"$tr": "Puts back what 'save clipboard' kept in this macro."},
    "CopyFile": {
      "$tr": "Copies or moves a file or folder. When the second path is a folder that exists, it goes inside it under the same name. ~ means your home folder."
    },
    "DeleteFile": {"$tr": "Deletes a file, or a folder and everything in it. It doesn't go to the trash. A path that's already gone is fine."},
    "MakeFolder": {"$tr": "Makes a folder, and any missing folders above it."},
    "AskFile": {
      "$tr": "Opens a file picker and puts the path of the file (or folder) you choose in a variable. Cancelling stops the run, like the other dialogs."
    },
    "KillProcess": {
      "$tr": "Ends the program with this process ID at once, without asking it to save. Get the ID with 'process ID of app'. To close an app politely, use Close app."
    },
    "SetVolume": {"$tr": "Sets the speaker volume, from 0 to 100."},
    "SetMute": {"$tr": "Mutes or unmutes the speakers, or switches between the two."},
    "PlaySound": {
      "$tr": "Plays a sound file and moves on while it plays, or with 'and wait until done' from the +, once it ends. On Windows use a .wav file."
    },
    "Power": {
      "$tr": "Locks the screen, puts the computer to sleep, logs out, restarts or shuts down, straight away and without asking. Save your work first."
    },
    "FindColor": {
      "$tr": "Looks for the first spot on screen with this color, reading rows from the top left, and puts its position in two variables (-1 when it's not there). Add 'within %' with the + to also accept close colors, or pick a region to search a part of the screen."
    },
    "FileInfo": {
      "$tr": "A file's size in bytes (a folder's counts everything in it), or when it was last changed, as a timestamp like the 'timestamp now' reporter's."
    },
    "CommandExitCode": {"$tr": "Runs a shell command, waits for it, and gives its exit code: 0 usually means it worked."},
    "AppPid": {
      "$tr": "The process ID of a running program whose name contains the text, or -1 when none is running. The oldest one wins when there are several."
    },
    "SystemInfo": {
      "$tr": "Something about this computer: your user name, its name, the system (Linux, Windows or macOS) and its version, your home folder, or the display scale (2 on a Retina screen)."
    },
    "EnvVar": {"$tr": "The value of an environment variable, like HOME or PATH. Empty when it isn't set."},
    "Volume": {"$tr": "The speaker volume, from 0 to 100."},
    "Muted": {"$tr": "Whether the speakers are muted."},
    "WaitForKey": {
      "$tr": "Pauses until the key or combo is pressed (or released). Already held counts as pressed. Add 'or error after' with the + to end the strand with an error after a time limit."
    },
    "KeyHeld": {
      "$tr": "Whether the key or combo is held down on the keyboard right now. Name a side, like LeftShift, to only check that key."
    },
    "Wait": {"$tr": "Pauses this strand for the given number of milliseconds (1000 is one second). Other strands keep running."},
    "Text": {
      "$tr": "Types the text as keystrokes into whatever app has focus. Without the typing speed option, typing goes at full speed, with keystrokes spaced about 0.5 ms apart so apps don't drop any. Add the option to wait per character, or give the whole text a total time divided evenly across it. For long text, a paste block is faster and more reliable."
    },
    "Key": {
      "$tr": "Presses, releases or clicks (press then release) a key or key combo like Control+C. Use press and release separately to hold a key down while other blocks run."
    },
    "Button": {
      "$tr": "Presses, releases or clicks a mouse button where the pointer is now. Pair it with a move mouse block to click somewhere specific."
    },
    "MoveMouse": {
      "$tr": "Moves the mouse pointer. Absolute goes to that screen position; relative moves it by that many pixels from where it is."
    },
    "Scroll": {"$tr": "Turns the mouse wheel by this many notches. Positive scrolls up (or right), negative down (or left)."},
    "Command": {
      "$tr": "Starts a shell command (bash) and moves on straight away, while the command keeps running. Use 'run command and wait' to wait for it to finish."
    },
    "CommandWait": {
      "$tr": "Runs a shell command (bash) and waits for it to finish before moving on. Its output is thrown away; use the shell output reporter to read what it prints."
    },
    "OpenApp": {
      "$tr": "Launches an installed app. Click it to choose the app, and click the gear to add arguments, a working folder or environment variables."
    },
    "CloseApp": {"$tr": "Closes a running app. Click it to choose the app."},
    "SetVariable": {"$tr": "Sets a variable to a value, replacing what it held. Variables belong to this run of the macro and start at 0."},
    "ChangeVariable": {"$tr": "Adds a number to a variable (use a negative number to subtract). A variable that isn't a number counts as 0."},
    "SetClipboard": {"$tr": "Replaces the clipboard with this text, as if you'd copied it."},
    "AddToList": {"$tr": "Adds an item to the end of the list."},
    "DeleteOfList": {"$tr": "Removes the item at a position from the list, counting from 1. Later items move up one."},
    "DeleteAllOfList": {"$tr": "Removes every item from the list."},
    "ShiftList": {
      "$tr": "Rotates the list by this many places: positive moves items toward the end, and ones that fall off wrap around to the start."
    },
    "InsertIntoList": {"$tr": "Inserts an item at a position in the list, counting from 1. The item there and those after it move down one."},
    "ReplaceItemOfList": {"$tr": "Replaces the item at a position in the list, counting from 1."},
    "ReverseList": {"$tr": "Reverses the order of the items in the list."},
    "SetDictKey": {"$tr": "Sets a key in the dict to a number or text, adding the key if it isn't there yet."},
    "DeleteDictKey": {"$tr": "Removes a key and its value from the dict. Does nothing if the key isn't there."},
    "ClearDict": {"$tr": "Removes every key from the dict."},
    "DictFromJson": {
      "$tr": "Replaces what the dict holds with the keys and values of a JSON object, like a web reply. The values must be numbers or text."
    },
    "Return": {
      "$tr": "Only inside a custom reporter block's definition: stops it and gives this value back to wherever the block was used."
    },
    "If": {"$tr": "Runs the blocks inside only when the condition is true, then carries on either way."},
    "IfElse": {"$tr": "Runs the first set of blocks when the condition is true, otherwise the second."},
    "Repeat": {"$tr": "Runs the blocks inside this many times, then carries on."},
    "Forever": {"$tr": "Runs the blocks inside over and over until the macro is stopped or an escape loop block leaves it."},
    "While": {
      "$tr": "Checks the condition, and while it's true runs the blocks inside and checks again. Never runs them if it starts false."
    },
    "ForEachItem": {"$tr": "Runs the blocks inside once for each item of the list, in order, with the variable set to that item."},
    "ForEachKey": {
      "$tr": "Runs the blocks inside once for each key of the dict, with the variable set to that key. Use the value reporter to read what it holds."
    },
    "ForEachPart": {"$tr": "Splits the text at the separator and runs the blocks inside once for each part, with the variable set to that part."},
    "ForEachFile": {
      "$tr": "Runs the blocks inside once for each file and folder in a folder, in name order, with the variable set to its full path. A leading ~ means your home folder."
    },
    "EscapeLoop": {"$tr": "Leaves the innermost loop right away and carries on after it. Does nothing outside a loop."},
    "ContinueLoop": {"$tr": "Skips the rest of this pass of the innermost loop and starts the next one. Does nothing outside a loop."},
    "CallBlock": {"$tr": "Runs a custom block defined in this macro. Right-click it to edit the block's definition."},
    "BlockHeader": {"$tr": "The start of a custom block's definition. The blocks under it run whenever the custom block is used."},
    "RunBranch": {"$tr": "Inside a custom block's definition: runs the blocks placed in that slot where the custom block is used."},
    "Add": {"$tr": "Adds two numbers."},
    "Sub": {"$tr": "Subtracts the second number from the first."},
    "Mul": {"$tr": "Multiplies two numbers."},
    "Div": {"$tr": "Divides the first number by the second. Dividing by 0 is an error."},
    "Mod": {
      "$tr": "The remainder after dividing the first number by the second, never negative. 7 mod 3 is 1; handy for 'every Nth time'."
    },
    "Round": {"$tr": "Rounds to the nearest whole number. Halves round away from 0."},
    "Math": {
      "$tr": "Applies a function to a number: abs, floor, ceiling, square root, sin/cos/tan (in degrees), their inverses, ln, log, e^ or 10^."
    },
    "Random": {
      "$tr": "A random number between the two, both included. Whole numbers give a whole number; a decimal in either gives a decimal."
    },
    "Join": {"$tr": "Sticks two texts together with nothing in between."},
    "Join3": {"$tr": "Sticks three texts together with nothing in between."},
    "NewLine": {"$tr": "A line break, for joining into text."},
    "Tab": {"$tr": "A tab character, for joining into text (like separating columns)."},
    "IndexOf": {"$tr": "Where the first text first appears in the second, counting letters from 1. 0 when it isn't there."},
    "LastIndexOf": {"$tr": "Where the first text last appears in the second, counting letters from 1. 0 when it isn't there."},
    "LetterOf": {"$tr": "The letter at a position in the text, counting from 1. A position past the end is an error."},
    "Length": {"$tr": "How many letters the text has."},
    "Case": {"$tr": "The text in all upper case or all lower case."},
    "Eq": {"$tr": "Whether two values are equal. Numbers compare as numbers (1 = 1.0); text compares exactly, so case matters."},
    "Neq": {"$tr": "Whether two values are different. Numbers compare as numbers; text compares exactly."},
    "Gt": {"$tr": "Whether the first number is greater than the second."},
    "Lt": {"$tr": "Whether the first number is less than the second."},
    "Gte": {"$tr": "Whether the first number is greater than or equal to the second."},
    "Lte": {"$tr": "Whether the first number is less than or equal to the second."},
    "And": {"$tr": "True when both sides are true."},
    "Or": {"$tr": "True when either side is true."},
    "Not": {"$tr": "Flips true to false and false to true."},
    "True": {"$tr": "Always true."},
    "False": {"$tr": "Always false."},
    "PluggedIn": {"$tr": "Whether the computer is on external power. Always true on a computer without a battery."},
    "BatteryPercentage": {"$tr": "The battery's charge, 0 to 100. An error on a computer without a battery."},
    "CurrentTime": {"$tr": "One part of the current local date and time: year, month, date, day of week (1 is Sunday), hour, minute or second."},
    "ClipboardText": {"$tr": "The text on the clipboard right now."},
    "ClipboardHasImage": {"$tr": "Whether the clipboard holds an image."},
    "ClipboardHasFiles": {"$tr": "Whether the clipboard holds copied files."},
    "ListItem": {"$tr": "The item at a position in the list, counting from 1. Empty when there's no item there."},
    "ListItemNumber": {"$tr": "The position of the first item equal to this one, counting from 1. 0 when it isn't in the list."},
    "ListAmount": {"$tr": "How many items in the list equal this one."},
    "ListLength": {"$tr": "How many items the list has."},
    "ListContains": {"$tr": "Whether any item in the list equals this one."},
    "ListItemExists": {"$tr": "Whether the list has an item at this position, counting from 1."},
    "ListIsEmpty": {"$tr": "Whether the list has no items."},
    "ListAsJson": {"$tr": "The whole list as a JSON array, like [1,\"two\"]. Handy for sending in a web request."},
    "DictValue": {"$tr": "The value stored under this key in the dict. Empty when the key isn't there."},
    "DictHasKey": {"$tr": "Whether the dict has this key."},
    "DictSize": {"$tr": "How many keys the dict has."},
    "DictKeys": {"$tr": "The dict's keys as a JSON array, like [\"a\",\"b\"]. Use for each key to go through them."},
    "DictAsJson": {"$tr": "The whole dict as a JSON object, like {\"name\":\"Sam\"}. Handy for sending in a web request."},
    "DictIsEmpty": {"$tr": "Whether the dict has no keys."},
    "ReadFile": {"$tr": "The text in a file. ~ means your home folder. An error if the file can't be read."},
    "FileExists": {"$tr": "Whether a file or folder exists at this path. ~ means your home folder."},
    "ListDirectory": {"$tr": "The names of the files and folders inside a folder, sorted, one per line. Split them into a list to loop over them."},
    "HttpGet": {"$tr": "Downloads a web address and gives back the response body as text."},
    "JsonGet": {
      "$tr": "Reads one value out of JSON text by a dotted path like items.0.name (list positions count from 0). Text comes back without quotes; an empty path gives the whole thing."
    },
    "ShellOutput": {"$tr": "Runs a shell command, waits for it, and gives back what it printed, without the final line break."},
    "ShellSucceeded": {"$tr": "Runs a shell command, waits for it, and gives whether it succeeded (exit code 0)."},
    "ActiveWindowTitle": {"$tr": "The title of the window that has focus."},
    "ActiveWindowApp": {"$tr": "The app name of the window that has focus."},
    "WindowExists": {"$tr": "Whether there's an open window whose title or app name contains the text."},
    "LastError": {"$tr": "The message of the error caught by the surrounding try block. Empty when nothing has failed."},
    "MacroRunning": {"$tr": "Whether the macro with this name is running right now."},
    "GlobalVariable": {"$tr": "The value of a global variable. Globals are shared by every macro and kept after Blockwork restarts."},
    "Var": {"$tr": "The current value of a variable. Drag it into any input to use it."},
    "Param": {
      "$tr": "One of a custom block's inputs: the value it was given where the block is used. Only works inside the block's definition."
    },
    "Call": {"$tr": "Runs a custom reporter block defined in this macro and gives back the value it returns."},
    "Number": {"$tr": "A plain number typed into an input."}
  },
  "titles": {
    "Add": {"$tr": "Add"},
    "Sub": {"$tr": "Subtract"},
    "Mul": {"$tr": "Multiply"},
    "Div": {"$tr": "Divide"},
    "Mod": {"$tr": "Modulo"},
    "Eq": {"$tr": "Equals"},
    "Neq": {"$tr": "Not equal"},
    "Gt": {"$tr": "Greater than"},
    "Lt": {"$tr": "Less than"},
    "Gte": {"$tr": "At least"},
    "Lte": {"$tr": "At most"},
    "Join3": {"$tr": "Join three"},
    "Var": {"$tr": "Variable"},
    "Param": {"$tr": "Block input"},
    "Call": {"$tr": "Custom reporter"},
    "CallBlock": {"$tr": "Custom block"},
    "BlockHeader": {"$tr": "Custom block definition"},
    "ListAsJson": {"$tr": "List as JSON"},
    "DictAsJson": {"$tr": "Dict as JSON"},
    "DictFromJson": {"$tr": "Dict from JSON"},
    "JsonGet": {"$tr": "JSON get"},
    "HttpGet": {"$tr": "HTTP get"},
    "HttpRequest": {"$tr": "HTTP request"},
    "Text": {"$tr": "Type text"}
  }
};

// Generated for lupdate by scripts/catalog-translations.py.
function translationSources() {
    qsTranslate("BlockCatalog", "% for up to");
    qsTranslate("BlockCatalog", "% into");
    qsTranslate("BlockCatalog", "% within");
    qsTranslate("BlockCatalog", "%1 fingers");
    qsTranslate("BlockCatalog", "(enable system startup in Settings)");
    qsTranslate("BlockCatalog", "(no global variable)");
    qsTranslate("BlockCatalog", "(no variable)");
    qsTranslate("BlockCatalog", "Absolute");
    qsTranslate("BlockCatalog", "Apps and commands");
    qsTranslate("BlockCatalog", "Apps and windows");
    qsTranslate("BlockCatalog", "As a whole word");
    qsTranslate("BlockCatalog", "At a word's start");
    qsTranslate("BlockCatalog", "Blocking input");
    qsTranslate("BlockCatalog", "CHANGES");
    qsTranslate("BlockCatalog", "Choose a desktop app element");
    qsTranslate("BlockCatalog", "Choose app...");
    qsTranslate("BlockCatalog", "Click");
    qsTranslate("BlockCatalog", "Click a point on screen");
    qsTranslate("BlockCatalog", "Click to choose an app, or drop a reporter here");
    qsTranslate("BlockCatalog", "Click to choose when it runs, or drop a reporter here");
    qsTranslate("BlockCatalog", "Click to pick a date and time, or drop a reporter here");
    qsTranslate("BlockCatalog", "Click to pick a time, or drop a reporter here");
    qsTranslate("BlockCatalog", "Clipboard");
    qsTranslate("BlockCatalog", "Close app");
    qsTranslate("BlockCatalog", "Colors and text");
    qsTranslate("BlockCatalog", "Comparisons and logic");
    qsTranslate("BlockCatalog", "Computer");
    qsTranslate("BlockCatalog", "Conditions");
    qsTranslate("BlockCatalog", "Continue?");
    qsTranslate("BlockCatalog", "Controller input");
    qsTranslate("BlockCatalog", "Controllers");
    qsTranslate("BlockCatalog", "Dates and times");
    qsTranslate("BlockCatalog", "Design Window");
    qsTranslate("BlockCatalog", "Dicts");
    qsTranslate("BlockCatalog", "Done!");
    qsTranslate("BlockCatalog", "Drag out a region on screen");
    qsTranslate("BlockCatalog", "Edit finger positions and timing, or drop a reporter here");
    qsTranslate("BlockCatalog", "Errors");
    qsTranslate("BlockCatalog", "Extra");
    qsTranslate("BlockCatalog", "Files");
    qsTranslate("BlockCatalog", "Files and clipboard");
    qsTranslate("BlockCatalog", "Friday");
    qsTranslate("BlockCatalog", "Global variables");
    qsTranslate("BlockCatalog", "Go");
    qsTranslate("BlockCatalog", "Heading");
    qsTranslate("BlockCatalog", "Held for");
    qsTranslate("BlockCatalog", "Hello!");
    qsTranslate("BlockCatalog", "Horizontal");
    qsTranslate("BlockCatalog", "IS");
    qsTranslate("BlockCatalog", "IS CALLED, BODY IN");
    qsTranslate("BlockCatalog", "IS CLICKED");
    qsTranslate("BlockCatalog", "Images");
    qsTranslate("BlockCatalog", "Key");
    qsTranslate("BlockCatalog", "Keyboard");
    qsTranslate("BlockCatalog", "Keyboard and mouse");
    qsTranslate("BlockCatalog", "Left");
    qsTranslate("BlockCatalog", "Lists");
    qsTranslate("BlockCatalog", "Loops");
    qsTranslate("BlockCatalog", "MINUTES");
    qsTranslate("BlockCatalog", "Make a Global");
    qsTranslate("BlockCatalog", "Manage form windows");
    qsTranslate("BlockCatalog", "Math");
    qsTranslate("BlockCatalog", "Messages and dialogs");
    qsTranslate("BlockCatalog", "Middle");
    qsTranslate("BlockCatalog", "Monday");
    qsTranslate("BlockCatalog", "Monitors");
    qsTranslate("BlockCatalog", "Mouse");
    qsTranslate("BlockCatalog", "Mouse button");
    qsTranslate("BlockCatalog", "Move mouse");
    qsTranslate("BlockCatalog", "My window");
    qsTranslate("BlockCatalog", "Name");
    qsTranslate("BlockCatalog", "Native UI");
    qsTranslate("BlockCatalog", "ON SCHEDULE");
    qsTranslate("BlockCatalog", "ONCE AT");
    qsTranslate("BlockCatalog", "ONLY WHEN");
    qsTranslate("BlockCatalog", "Object detection");
    qsTranslate("BlockCatalog", "Open app");
    qsTranslate("BlockCatalog", "Other macros");
    qsTranslate("BlockCatalog", "Page elements");
    qsTranslate("BlockCatalog", "Pick a file");
    qsTranslate("BlockCatalog", "Pick one");
    qsTranslate("BlockCatalog", "Pick window");
    qsTranslate("BlockCatalog", "Press");
    qsTranslate("BlockCatalog", "Pressed");
    qsTranslate("BlockCatalog", "REMAP");
    qsTranslate("BlockCatalog", "Recording target");
    qsTranslate("BlockCatalog", "Relative");
    qsTranslate("BlockCatalog", "Release");
    qsTranslate("BlockCatalog", "Released");
    qsTranslate("BlockCatalog", "Right");
    qsTranslate("BlockCatalog", "Run command");
    qsTranslate("BlockCatalog", "Run my macro");
    qsTranslate("BlockCatalog", "Saturday");
    qsTranslate("BlockCatalog", "Scripts");
    qsTranslate("BlockCatalog", "Scroll");
    qsTranslate("BlockCatalog", "Secrets");
    qsTranslate("BlockCatalog", "Side");
    qsTranslate("BlockCatalog", "Signals and locks");
    qsTranslate("BlockCatalog", "Sound");
    qsTranslate("BlockCatalog", "Start");
    qsTranslate("BlockCatalog", "Stopping");
    qsTranslate("BlockCatalog", "Sunday");
    qsTranslate("BlockCatalog", "THEN");
    qsTranslate("BlockCatalog", "TO");
    qsTranslate("BlockCatalog", "Tabs");
    qsTranslate("BlockCatalog", "Text");
    qsTranslate("BlockCatalog", "Thursday");
    qsTranslate("BlockCatalog", "Time");
    qsTranslate("BlockCatalog", "Touch");
    qsTranslate("BlockCatalog", "Tuesday");
    qsTranslate("BlockCatalog", "Turned on");
    qsTranslate("BlockCatalog", "Twice within");
    qsTranslate("BlockCatalog", "USB device");
    qsTranslate("BlockCatalog", "Value");
    qsTranslate("BlockCatalog", "Variables");
    qsTranslate("BlockCatalog", "Vertical");
    qsTranslate("BlockCatalog", "WHEN");
    qsTranslate("BlockCatalog", "WHEN APP");
    qsTranslate("BlockCatalog", "WHEN BATTERY CHARGED TO");
    qsTranslate("BlockCatalog", "WHEN BATTERY DISCHARGED TO");
    qsTranslate("BlockCatalog", "WHEN CLIPBOARD CHANGES");
    qsTranslate("BlockCatalog", "WHEN CONTROLLER");
    qsTranslate("BlockCatalog", "WHEN FILE");
    qsTranslate("BlockCatalog", "WHEN I RECEIVE");
    qsTranslate("BlockCatalog", "WHEN I TYPE");
    qsTranslate("BlockCatalog", "WHEN IDLE FOR");
    qsTranslate("BlockCatalog", "WHEN NATIVE ELEMENT");
    qsTranslate("BlockCatalog", "WHEN NETWORK");
    qsTranslate("BlockCatalog", "WHEN POWER PLUGGED IN");
    qsTranslate("BlockCatalog", "WHEN POWER UNPLUGGED");
    qsTranslate("BlockCatalog", "WHEN RUN");
    qsTranslate("BlockCatalog", "WHEN SCREEN IS");
    qsTranslate("BlockCatalog", "WHEN SYSTEM STARTS");
    qsTranslate("BlockCatalog", "WHEN TRAY ITEM");
    qsTranslate("BlockCatalog", "WHEN USB DEVICE");
    qsTranslate("BlockCatalog", "WHEN WEBHOOK");
    qsTranslate("BlockCatalog", "WITH KEYS");
    qsTranslate("BlockCatalog", "Wait");
    qsTranslate("BlockCatalog", "Waiting");
    qsTranslate("BlockCatalog", "Web");
    qsTranslate("BlockCatalog", "Wednesday");
    qsTranslate("BlockCatalog", "What's your name?");
    qsTranslate("BlockCatalog", "Windows");
    qsTranslate("BlockCatalog", "Your own windows");
    qsTranslate("BlockCatalog", "a window:");
    qsTranslate("BlockCatalog", "accent");
    qsTranslate("BlockCatalog", "active app");
    qsTranslate("BlockCatalog", "active window title");
    qsTranslate("BlockCatalog", "after");
    qsTranslate("BlockCatalog", "aim at item");
    qsTranslate("BlockCatalog", "aim from center of");
    qsTranslate("BlockCatalog", "all");
    qsTranslate("BlockCatalog", "amount");
    qsTranslate("BlockCatalog", "and block it");
    qsTranslate("BlockCatalog", "and continue");
    qsTranslate("BlockCatalog", "and wait");
    qsTranslate("BlockCatalog", "and wait until done");
    qsTranslate("BlockCatalog", "any window");
    qsTranslate("BlockCatalog", "app");
    qsTranslate("BlockCatalog", "appears");
    qsTranslate("BlockCatalog", "append");
    qsTranslate("BlockCatalog", "as");
    qsTranslate("BlockCatalog", "ask");
    qsTranslate("BlockCatalog", "ask for a");
    qsTranslate("BlockCatalog", "ask yes or no");
    qsTranslate("BlockCatalog", "asking");
    qsTranslate("BlockCatalog", "at");
    qsTranslate("BlockCatalog", "at least");
    qsTranslate("BlockCatalog", "at the mouse");
    qsTranslate("BlockCatalog", "at the mouse into");
    qsTranslate("BlockCatalog", "auto");
    qsTranslate("BlockCatalog", "average color at x");
    qsTranslate("BlockCatalog", "axis");
    qsTranslate("BlockCatalog", "back button");
    qsTranslate("BlockCatalog", "bar chart");
    qsTranslate("BlockCatalog", "battery percentage");
    qsTranslate("BlockCatalog", "best first");
    qsTranslate("BlockCatalog", "body");
    qsTranslate("BlockCatalog", "both sticks");
    qsTranslate("BlockCatalog", "bottom left");
    qsTranslate("BlockCatalog", "bottom right");
    qsTranslate("BlockCatalog", "brought to front");
    qsTranslate("BlockCatalog", "browser connected?");
    qsTranslate("BlockCatalog", "button");
    qsTranslate("BlockCatalog", "button pressed");
    qsTranslate("BlockCatalog", "by");
    qsTranslate("BlockCatalog", "caption");
    qsTranslate("BlockCatalog", "capture image");
    qsTranslate("BlockCatalog", "card");
    qsTranslate("BlockCatalog", "center x");
    qsTranslate("BlockCatalog", "center y");
    qsTranslate("BlockCatalog", "change");
    qsTranslate("BlockCatalog", "change global");
    qsTranslate("BlockCatalog", "characters");
    qsTranslate("BlockCatalog", "checkbox");
    qsTranslate("BlockCatalog", "checkpoint");
    qsTranslate("BlockCatalog", "choose from");
    qsTranslate("BlockCatalog", "clear dict");
    qsTranslate("BlockCatalog", "click");
    qsTranslate("BlockCatalog", "click element");
    qsTranslate("BlockCatalog", "clipboard has files");
    qsTranslate("BlockCatalog", "clipboard has image");
    qsTranslate("BlockCatalog", "clipboard text");
    qsTranslate("BlockCatalog", "close");
    qsTranslate("BlockCatalog", "close form window");
    qsTranslate("BlockCatalog", "closest first");
    qsTranslate("BlockCatalog", "color at x");
    qsTranslate("BlockCatalog", "column");
    qsTranslate("BlockCatalog", "columns");
    qsTranslate("BlockCatalog", "command");
    qsTranslate("BlockCatalog", "computer");
    qsTranslate("BlockCatalog", "connected?");
    qsTranslate("BlockCatalog", "connects");
    qsTranslate("BlockCatalog", "contains");
    qsTranslate("BlockCatalog", "contents of file");
    qsTranslate("BlockCatalog", "controller");
    qsTranslate("BlockCatalog", "copy");
    qsTranslate("BlockCatalog", "count in");
    qsTranslate("BlockCatalog", "count matches");
    qsTranslate("BlockCatalog", "danger");
    qsTranslate("BlockCatalog", "data");
    qsTranslate("BlockCatalog", "date of");
    qsTranslate("BlockCatalog", "day");
    qsTranslate("BlockCatalog", "deadzone");
    qsTranslate("BlockCatalog", "decimals");
    qsTranslate("BlockCatalog", "default");
    qsTranslate("BlockCatalog", "degrees");
    qsTranslate("BlockCatalog", "delete file");
    qsTranslate("BlockCatalog", "delete key");
    qsTranslate("BlockCatalog", "detect");
    qsTranslate("BlockCatalog", "detection records from");
    qsTranslate("BlockCatalog", "detector image at most");
    qsTranslate("BlockCatalog", "detector image size");
    qsTranslate("BlockCatalog", "disappears");
    qsTranslate("BlockCatalog", "disconnects");
    qsTranslate("BlockCatalog", "display scale");
    qsTranslate("BlockCatalog", "divider");
    qsTranslate("BlockCatalog", "double or long press");
    qsTranslate("BlockCatalog", "drop-down");
    qsTranslate("BlockCatalog", "element");
    qsTranslate("BlockCatalog", "else bring it to front");
    qsTranslate("BlockCatalog", "else stop");
    qsTranslate("BlockCatalog", "enabled");
    qsTranslate("BlockCatalog", "enabled state");
    qsTranslate("BlockCatalog", "enabled?");
    qsTranslate("BlockCatalog", "end process");
    qsTranslate("BlockCatalog", "ends with");
    qsTranslate("BlockCatalog", "environment variable");
    qsTranslate("BlockCatalog", "erase it");
    qsTranslate("BlockCatalog", "error message");
    qsTranslate("BlockCatalog", "even with other keys held");
    qsTranslate("BlockCatalog", "every day");
    qsTranslate("BlockCatalog", "every month on day");
    qsTranslate("BlockCatalog", "every week on");
    qsTranslate("BlockCatalog", "every year on");
    qsTranslate("BlockCatalog", "existence");
    qsTranslate("BlockCatalog", "exists?");
    qsTranslate("BlockCatalog", "exit code of command");
    qsTranslate("BlockCatalog", "exits");
    qsTranslate("BlockCatalog", "falls below");
    qsTranslate("BlockCatalog", "fetch");
    qsTranslate("BlockCatalog", "file");
    qsTranslate("BlockCatalog", "file picker");
    qsTranslate("BlockCatalog", "files in folder");
    qsTranslate("BlockCatalog", "fill dict");
    qsTranslate("BlockCatalog", "find");
    qsTranslate("BlockCatalog", "find color");
    qsTranslate("BlockCatalog", "focus");
    qsTranslate("BlockCatalog", "focused");
    qsTranslate("BlockCatalog", "folder");
    qsTranslate("BlockCatalog", "folder picker");
    qsTranslate("BlockCatalog", "for");
    qsTranslate("BlockCatalog", "for each file in");
    qsTranslate("BlockCatalog", "for each item of");
    qsTranslate("BlockCatalog", "for each key of");
    qsTranslate("BlockCatalog", "for each part of");
    qsTranslate("BlockCatalog", "for up to");
    qsTranslate("BlockCatalog", "form window");
    qsTranslate("BlockCatalog", "forward button");
    qsTranslate("BlockCatalog", "from JSON");
    qsTranslate("BlockCatalog", "gain");
    qsTranslate("BlockCatalog", "get");
    qsTranslate("BlockCatalog", "global");
    qsTranslate("BlockCatalog", "grid");
    qsTranslate("BlockCatalog", "group");
    qsTranslate("BlockCatalog", "has closed");
    qsTranslate("BlockCatalog", "headers");
    qsTranslate("BlockCatalog", "heading");
    qsTranslate("BlockCatalog", "height");
    qsTranslate("BlockCatalog", "held?");
    qsTranslate("BlockCatalog", "hide");
    qsTranslate("BlockCatalog", "hold");
    qsTranslate("BlockCatalog", "home folder");
    qsTranslate("BlockCatalog", "hour");
    qsTranslate("BlockCatalog", "icon");
    qsTranslate("BlockCatalog", "icon name");
    qsTranslate("BlockCatalog", "id");
    qsTranslate("BlockCatalog", "image");
    qsTranslate("BlockCatalog", "in");
    qsTranslate("BlockCatalog", "in a new tab");
    qsTranslate("BlockCatalog", "in a region (pick it)");
    qsTranslate("BlockCatalog", "in any case");
    qsTranslate("BlockCatalog", "in form window");
    qsTranslate("BlockCatalog", "in format");
    qsTranslate("BlockCatalog", "in region %1");
    qsTranslate("BlockCatalog", "in the background");
    qsTranslate("BlockCatalog", "in the middle");
    qsTranslate("BlockCatalog", "in this tab");
    qsTranslate("BlockCatalog", "into");
    qsTranslate("BlockCatalog", "into element");
    qsTranslate("BlockCatalog", "invoke");
    qsTranslate("BlockCatalog", "invoke bound native button");
    qsTranslate("BlockCatalog", "is open?");
    qsTranslate("BlockCatalog", "is pressed");
    qsTranslate("BlockCatalog", "is released");
    qsTranslate("BlockCatalog", "is running");
    qsTranslate("BlockCatalog", "is running?");
    qsTranslate("BlockCatalog", "items");
    qsTranslate("BlockCatalog", "keep it");
    qsTranslate("BlockCatalog", "keep on top");
    qsTranslate("BlockCatalog", "key");
    qsTranslate("BlockCatalog", "label");
    qsTranslate("BlockCatalog", "largest first");
    qsTranslate("BlockCatalog", "left");
    qsTranslate("BlockCatalog", "left button");
    qsTranslate("BlockCatalog", "left stick");
    qsTranslate("BlockCatalog", "left x");
    qsTranslate("BlockCatalog", "letters");
    qsTranslate("BlockCatalog", "lock the screen");
    qsTranslate("BlockCatalog", "locked");
    qsTranslate("BlockCatalog", "log");
    qsTranslate("BlockCatalog", "log out");
    qsTranslate("BlockCatalog", "long press");
    qsTranslate("BlockCatalog", "look up to");
    qsTranslate("BlockCatalog", "looks per second");
    qsTranslate("BlockCatalog", "macro");
    qsTranslate("BlockCatalog", "make folder");
    qsTranslate("BlockCatalog", "match");
    qsTranslate("BlockCatalog", "match nearest");
    qsTranslate("BlockCatalog", "match nearest the mouse");
    qsTranslate("BlockCatalog", "match number");
    qsTranslate("BlockCatalog", "match of regex");
    qsTranslate("BlockCatalog", "matches");
    qsTranslate("BlockCatalog", "matches regex");
    qsTranslate("BlockCatalog", "max step");
    qsTranslate("BlockCatalog", "maximize");
    qsTranslate("BlockCatalog", "menu of");
    qsTranslate("BlockCatalog", "middle");
    qsTranslate("BlockCatalog", "middle button");
    qsTranslate("BlockCatalog", "minimize");
    qsTranslate("BlockCatalog", "minute");
    qsTranslate("BlockCatalog", "monitor");
    qsTranslate("BlockCatalog", "month");
    qsTranslate("BlockCatalog", "mouse");
    qsTranslate("BlockCatalog", "move");
    qsTranslate("BlockCatalog", "ms");
    qsTranslate("BlockCatalog", "ms apart");
    qsTranslate("BlockCatalog", "ms, frame age at most");
    qsTranslate("BlockCatalog", "ms, result in");
    qsTranslate("BlockCatalog", "ms, store in");
    qsTranslate("BlockCatalog", "ms, up to");
    qsTranslate("BlockCatalog", "multiline text");
    qsTranslate("BlockCatalog", "mute sound");
    qsTranslate("BlockCatalog", "muted");
    qsTranslate("BlockCatalog", "name");
    qsTranslate("BlockCatalog", "native element");
    qsTranslate("BlockCatalog", "normalized monitor coordinates");
    qsTranslate("BlockCatalog", "notify");
    qsTranslate("BlockCatalog", "number of elements matching");
    qsTranslate("BlockCatalog", "number of monitors");
    qsTranslate("BlockCatalog", "number of parts in");
    qsTranslate("BlockCatalog", "observe");
    qsTranslate("BlockCatalog", "observed window focused");
    qsTranslate("BlockCatalog", "of");
    qsTranslate("BlockCatalog", "of detection");
    qsTranslate("BlockCatalog", "of file");
    qsTranslate("BlockCatalog", "on");
    qsTranslate("BlockCatalog", "on error");
    qsTranslate("BlockCatalog", "on its own");
    qsTranslate("BlockCatalog", "online?");
    qsTranslate("BlockCatalog", "only when");
    qsTranslate("BlockCatalog", "opacity %");
    qsTranslate("BlockCatalog", "open");
    qsTranslate("BlockCatalog", "open form window");
    qsTranslate("BlockCatalog", "optional ID");
    qsTranslate("BlockCatalog", "or after");
    qsTranslate("BlockCatalog", "or after a time");
    qsTranslate("BlockCatalog", "or after some characters");
    qsTranslate("BlockCatalog", "or error after");
    qsTranslate("BlockCatalog", "other strands in macro");
    qsTranslate("BlockCatalog", "output of command");
    qsTranslate("BlockCatalog", "over");
    qsTranslate("BlockCatalog", "over other input");
    qsTranslate("BlockCatalog", "page address");
    qsTranslate("BlockCatalog", "page title");
    qsTranslate("BlockCatalog", "panel");
    qsTranslate("BlockCatalog", "part");
    qsTranslate("BlockCatalog", "paste");
    qsTranslate("BlockCatalog", "per character");
    qsTranslate("BlockCatalog", "percent of monitor");
    qsTranslate("BlockCatalog", "pinch");
    qsTranslate("BlockCatalog", "plain");
    qsTranslate("BlockCatalog", "play sound");
    qsTranslate("BlockCatalog", "plugged in");
    qsTranslate("BlockCatalog", "plugged in?");
    qsTranslate("BlockCatalog", "press");
    qsTranslate("BlockCatalog", "pressed");
    qsTranslate("BlockCatalog", "primary");
    qsTranslate("BlockCatalog", "process ID of app");
    qsTranslate("BlockCatalog", "process ID of window");
    qsTranslate("BlockCatalog", "progress bar");
    qsTranslate("BlockCatalog", "pulse controller button");
    qsTranslate("BlockCatalog", "pulse controller stick");
    qsTranslate("BlockCatalog", "pulse controller trigger");
    qsTranslate("BlockCatalog", "put x in");
    qsTranslate("BlockCatalog", "px on its longest side");
    qsTranslate("BlockCatalog", "quiet");
    qsTranslate("BlockCatalog", "read typing into");
    qsTranslate("BlockCatalog", "record");
    qsTranslate("BlockCatalog", "region %1");
    qsTranslate("BlockCatalog", "release");
    qsTranslate("BlockCatalog", "released");
    qsTranslate("BlockCatalog", "replace");
    qsTranslate("BlockCatalog", "replace regex");
    qsTranslate("BlockCatalog", "reset virtual controller");
    qsTranslate("BlockCatalog", "resize");
    qsTranslate("BlockCatalog", "resize form window");
    qsTranslate("BlockCatalog", "restart");
    qsTranslate("BlockCatalog", "restore");
    qsTranslate("BlockCatalog", "restore saved clipboard");
    qsTranslate("BlockCatalog", "right");
    qsTranslate("BlockCatalog", "right button");
    qsTranslate("BlockCatalog", "right stick");
    qsTranslate("BlockCatalog", "right x");
    qsTranslate("BlockCatalog", "rises above");
    qsTranslate("BlockCatalog", "rotate");
    qsTranslate("BlockCatalog", "row");
    qsTranslate("BlockCatalog", "run");
    qsTranslate("BlockCatalog", "run macro");
    qsTranslate("BlockCatalog", "run within");
    qsTranslate("BlockCatalog", "runs on click");
    qsTranslate("BlockCatalog", "save clipboard");
    qsTranslate("BlockCatalog", "saying");
    qsTranslate("BlockCatalog", "scale");
    qsTranslate("BlockCatalog", "score");
    qsTranslate("BlockCatalog", "screen");
    qsTranslate("BlockCatalog", "screen is locked?");
    qsTranslate("BlockCatalog", "screen pixels");
    qsTranslate("BlockCatalog", "scroll area");
    qsTranslate("BlockCatalog", "search region");
    qsTranslate("BlockCatalog", "second");
    qsTranslate("BlockCatalog", "seconds idle");
    qsTranslate("BlockCatalog", "secret");
    qsTranslate("BlockCatalog", "selectable list");
    qsTranslate("BlockCatalog", "selectable table");
    qsTranslate("BlockCatalog", "send signal");
    qsTranslate("BlockCatalog", "set");
    qsTranslate("BlockCatalog", "set clipboard to");
    qsTranslate("BlockCatalog", "set component");
    qsTranslate("BlockCatalog", "set global");
    qsTranslate("BlockCatalog", "set key");
    qsTranslate("BlockCatalog", "set text");
    qsTranslate("BlockCatalog", "set title of form window");
    qsTranslate("BlockCatalog", "set value");
    qsTranslate("BlockCatalog", "set volume to");
    qsTranslate("BlockCatalog", "show");
    qsTranslate("BlockCatalog", "show message");
    qsTranslate("BlockCatalog", "show tooltip");
    qsTranslate("BlockCatalog", "show window");
    qsTranslate("BlockCatalog", "shut down");
    qsTranslate("BlockCatalog", "size");
    qsTranslate("BlockCatalog", "size in bytes");
    qsTranslate("BlockCatalog", "sleep");
    qsTranslate("BlockCatalog", "slider");
    qsTranslate("BlockCatalog", "something went wrong");
    qsTranslate("BlockCatalog", "sound muted?");
    qsTranslate("BlockCatalog", "spacer");
    qsTranslate("BlockCatalog", "split");
    qsTranslate("BlockCatalog", "split by");
    qsTranslate("BlockCatalog", "split panes");
    qsTranslate("BlockCatalog", "spread");
    qsTranslate("BlockCatalog", "starts");
    qsTranslate("BlockCatalog", "starts with");
    qsTranslate("BlockCatalog", "steer observed window");
    qsTranslate("BlockCatalog", "stop");
    qsTranslate("BlockCatalog", "stop keeping on top");
    qsTranslate("BlockCatalog", "stop macro");
    qsTranslate("BlockCatalog", "subheading");
    qsTranslate("BlockCatalog", "succeeds?");
    qsTranslate("BlockCatalog", "success");
    qsTranslate("BlockCatalog", "swipe");
    qsTranslate("BlockCatalog", "system");
    qsTranslate("BlockCatalog", "system version");
    qsTranslate("BlockCatalog", "table");
    qsTranslate("BlockCatalog", "tabs");
    qsTranslate("BlockCatalog", "tap");
    qsTranslate("BlockCatalog", "text");
    qsTranslate("BlockCatalog", "text box");
    qsTranslate("BlockCatalog", "text of element");
    qsTranslate("BlockCatalog", "text of native element");
    qsTranslate("BlockCatalog", "text on screen at x");
    qsTranslate("BlockCatalog", "that closes it");
    qsTranslate("BlockCatalog", "that keeps it open");
    qsTranslate("BlockCatalog", "the screen");
    qsTranslate("BlockCatalog", "this strand");
    qsTranslate("BlockCatalog", "throw error");
    qsTranslate("BlockCatalog", "time changed");
    qsTranslate("BlockCatalog", "times a second");
    qsTranslate("BlockCatalog", "times,");
    qsTranslate("BlockCatalog", "timestamp now");
    qsTranslate("BlockCatalog", "timestamp of");
    qsTranslate("BlockCatalog", "title");
    qsTranslate("BlockCatalog", "titled");
    qsTranslate("BlockCatalog", "to");
    qsTranslate("BlockCatalog", "to close");
    qsTranslate("BlockCatalog", "to file");
    qsTranslate("BlockCatalog", "to response of");
    qsTranslate("BlockCatalog", "to result of JavaScript");
    qsTranslate("BlockCatalog", "to width");
    qsTranslate("BlockCatalog", "to x");
    qsTranslate("BlockCatalog", "toggle mute");
    qsTranslate("BlockCatalog", "top left");
    qsTranslate("BlockCatalog", "top right");
    qsTranslate("BlockCatalog", "total time");
    qsTranslate("BlockCatalog", "touch");
    qsTranslate("BlockCatalog", "touch paths");
    qsTranslate("BlockCatalog", "toward x");
    qsTranslate("BlockCatalog", "trim");
    qsTranslate("BlockCatalog", "try");
    qsTranslate("BlockCatalog", "try up to");
    qsTranslate("BlockCatalog", "type");
    qsTranslate("BlockCatalog", "typing");
    qsTranslate("BlockCatalog", "typing speed");
    qsTranslate("BlockCatalog", "unfocused");
    qsTranslate("BlockCatalog", "unlocked");
    qsTranslate("BlockCatalog", "unmute sound");
    qsTranslate("BlockCatalog", "unplugged");
    qsTranslate("BlockCatalog", "until key");
    qsTranslate("BlockCatalog", "use coordinates of");
    qsTranslate("BlockCatalog", "user name");
    qsTranslate("BlockCatalog", "value");
    qsTranslate("BlockCatalog", "value of native element");
    qsTranslate("BlockCatalog", "virtual controller button");
    qsTranslate("BlockCatalog", "virtual controller stick");
    qsTranslate("BlockCatalog", "virtual controller trigger");
    qsTranslate("BlockCatalog", "visible");
    qsTranslate("BlockCatalog", "volume");
    qsTranslate("BlockCatalog", "w:fill h:auto");
    qsTranslate("BlockCatalog", "wait for form window");
    qsTranslate("BlockCatalog", "wait until");
    qsTranslate("BlockCatalog", "wait until app");
    qsTranslate("BlockCatalog", "wait until element");
    qsTranslate("BlockCatalog", "wait until key");
    qsTranslate("BlockCatalog", "wait until the clipboard changes");
    qsTranslate("BlockCatalog", "warning");
    qsTranslate("BlockCatalog", "weekday");
    qsTranslate("BlockCatalog", "wheel down");
    qsTranslate("BlockCatalog", "wheel left");
    qsTranslate("BlockCatalog", "wheel right");
    qsTranslate("BlockCatalog", "wheel up");
    qsTranslate("BlockCatalog", "when this window edits");
    qsTranslate("BlockCatalog", "which match");
    qsTranslate("BlockCatalog", "whole window");
    qsTranslate("BlockCatalog", "width");
    qsTranslate("BlockCatalog", "window");
    qsTranslate("BlockCatalog", "window matching regex");
    qsTranslate("BlockCatalog", "window or app");
    qsTranslate("BlockCatalog", "window titled exactly");
    qsTranslate("BlockCatalog", "window titles");
    qsTranslate("BlockCatalog", "with");
    qsTranslate("BlockCatalog", "with keyboard and mouse blocked");
    qsTranslate("BlockCatalog", "with keys");
    qsTranslate("BlockCatalog", "with lock");
    qsTranslate("BlockCatalog", "with other input");
    qsTranslate("BlockCatalog", "within");
    qsTranslate("BlockCatalog", "within %");
    qsTranslate("BlockCatalog", "word position");
    qsTranslate("BlockCatalog", "write");
    qsTranslate("BlockCatalog", "x");
    qsTranslate("BlockCatalog", "y");
    qsTranslate("BlockCatalog", "y in");
    qsTranslate("BlockCatalog", "year");
    qsTranslate("BlockHelp", "A controller stick axis from -1 to 1, or trigger from 0 to 1, after the configured deadzone.");
    qsTranslate("BlockHelp", "A file's size in bytes (a folder's counts everything in it), or when it was last changed, as a timestamp like the 'timestamp now' reporter's.");
    qsTranslate("BlockHelp", "A line break, for joining into text.");
    qsTranslate("BlockHelp", "A plain number typed into an input.");
    qsTranslate("BlockHelp", "A random number between the two, both included. Whole numbers give a whole number; a decimal in either gives a decimal.");
    qsTranslate("BlockHelp", "A tab character, for joining into text (like separating columns).");
    qsTranslate("BlockHelp", "Add");
    qsTranslate("BlockHelp", "Adds a line to the run log.");
    qsTranslate("BlockHelp", "Adds a number to a global variable. A global that was never set counts as 0.");
    qsTranslate("BlockHelp", "Adds a number to a variable (use a negative number to subtract). A variable that isn't a number counts as 0.");
    qsTranslate("BlockHelp", "Adds an item to the end of the list.");
    qsTranslate("BlockHelp", "Adds an item with this label to the Blockwork icon's menu in the system tray. Clicking it runs the blocks below. The icon shows while a macro with this block is selected or set to Always listen.");
    qsTranslate("BlockHelp", "Adds two numbers.");
    qsTranslate("BlockHelp", "Always false.");
    qsTranslate("BlockHelp", "Always true.");
    qsTranslate("BlockHelp", "Applies a function to a number: abs, floor, ceiling, square root, sin/cos/tan (in degrees), their inverses, ln, log, e^ or 10^.");
    qsTranslate("BlockHelp", "Arranges the window parts inside it. Put groups inside tabs and give each group a label. Grid columns apply to grids. Split panes are resized by dragging their divider. Size hints take \"w:fill\", \"w:30%\", \"w:220\", \"w:2*\" or \"w:auto\", and \"h:\" for height; a weight like \"w:2*\" shares room with other weights. Give a layout an ID to control it while its form is open. Cards and panels add a frame.");
    qsTranslate("BlockHelp", "Asks once per session before it moves the mouse. Follows one item of a detections list: detects again and again while gliding the mouse toward it like a hand would, until it's held at the window's center for the hold time. Gain works as in the aim step block. Puts hit, timeout or lost in the variable. Fill the list with a detect block first. Only use it where automation is allowed, never against other players.");
    qsTranslate("BlockHelp", "Asks once per session before it moves the mouse. Moves the mouse one small step from the window's center toward a screen point. Games that lock the pointer turn the view instead, so repeat it with a fresh detection each time. Gain is mouse movement per pixel off target in a 1000 pixel tall window (it's scaled to the window's height): tune it to your sensitivity; about 0.5 suits Minecraft's default. Only use it where automation is allowed, never against other players.");
    qsTranslate("BlockHelp", "At least");
    qsTranslate("BlockHelp", "At most");
    qsTranslate("BlockHelp", "Block input");
    qsTranslate("BlockHelp", "Captures the window and finds the objects in it, with a built-in model (the name of a .onnx file in Blockwork's models folder, or a path to one) or a detector running on this computer (a local http:// address). Each one becomes a list item, ordered best, closest to the window's center, or largest first; read them with 'detection of'. Objects keep their id from one run of this block to the next. Click the region button to search only part of the window; the aim still uses the window's center. On Windows, games in exclusive fullscreen capture as black: switch them to borderless windowed. Only use it where automation is allowed, never against other players.");
    qsTranslate("BlockHelp", "Changes a window: how see-through it is (100 is solid), its title, or which monitor it's on (counting from 1). Some desktops don't allow every change; KDE, GNOME and Hyprland don't let apps rename windows, COSMIC allows none of these changes, and macOS only allows moving.");
    qsTranslate("BlockHelp", "Changes the title of an open Blockwork form.");
    qsTranslate("BlockHelp", "Changes the width and height of an open Blockwork form, in logical pixels.");
    qsTranslate("BlockHelp", "Checks text: contains, starts with, ends with, or matches a regular expression. Case matters.");
    qsTranslate("BlockHelp", "Checks the condition, and while it's true runs the blocks inside and checks again. Never runs them if it starts false.");
    qsTranslate("BlockHelp", "Clicks an element on the page in the browser you used last, waiting up to 5 seconds for it to appear. It clicks the first match; add 'which match' with the + to pick another when several fit: 1 is the first, -1 the last. A selector says which element: CSS like button.save, text=Save for what it reads (or its label), focused for the field with the cursor; join parts with >> to search inside the one before, and add >> near=button for the closest button, or >> nth=2 for the second match. The extension's picker makes one for you.");
    qsTranslate("BlockHelp", "Closes a Blockwork form with this ID.");
    qsTranslate("BlockHelp", "Closes a running app. Click it to choose the app.");
    qsTranslate("BlockHelp", "Copies or moves a file or folder. When the second path is a folder that exists, it goes inside it under the same name. ~ means your home folder.");
    qsTranslate("BlockHelp", "Custom block");
    qsTranslate("BlockHelp", "Custom block definition");
    qsTranslate("BlockHelp", "Custom reporter");
    qsTranslate("BlockHelp", "Cuts the text at every separator and gives one piece, counting from 1. Negative numbers count from the end.");
    qsTranslate("BlockHelp", "Cuts the text at every separator and puts the pieces in the list, replacing what was there. An empty separator splits it into letters.");
    qsTranslate("BlockHelp", "Deletes a file, or a folder and everything in it. It doesn't go to the trash. A path that's already gone is fine.");
    qsTranslate("BlockHelp", "Dict as JSON");
    qsTranslate("BlockHelp", "Dict from JSON");
    qsTranslate("BlockHelp", "Divide");
    qsTranslate("BlockHelp", "Divides the first number by the second. Dividing by 0 is an error.");
    qsTranslate("BlockHelp", "Downloads a web address and gives back the response body as text.");
    qsTranslate("BlockHelp", "Edits a variable immediately. Sliders range from 0 to 100. A selectable list takes a JSON array of strings or objects with label, subtitle, icon and value. A selectable table takes a JSON array of arrays with a header row and writes the picked row to the variable as a JSON object keyed by the headers.");
    qsTranslate("BlockHelp", "Edits timed contact paths for up to ten fingers. Each frame lists all contacts still down; the final frame must release them. Paths are checked before playback and released on stop, pause, monitor changes or failure. Normalized path coordinates use 0 to 1000000 on each axis.");
    qsTranslate("BlockHelp", "Ends the program with this process ID at once, without asking it to save. Get the ID with 'process ID of app'. To close an app politely, use Close app.");
    qsTranslate("BlockHelp", "Equals");
    qsTranslate("BlockHelp", "Fails with this message. Ends the strand unless a try block catches it.");
    qsTranslate("BlockHelp", "Finds the picture on screen and clicks its middle. It's an error if the picture isn't there. Click the picture area to capture one. It uses the best match. When the picture is on screen more than once, add 'which match' with the + to choose a match number (counting left to right, top to bottom; -1 is the last), the one nearest the mouse, or the one nearest a point. Add 'search region' to only search part of the screen.");
    qsTranslate("BlockHelp", "Flips true to false and false to true.");
    qsTranslate("BlockHelp", "Focuses, minimizes, maximizes, restores, closes, keeps on top, hides or shows the first window whose title (window) or app name (app) contains the text, whose title is exactly the text, or whose title matches a regular expression. Leave the text empty for the active window. On Windows it can only control programs running as administrator when Blockwork runs as administrator too.");
    qsTranslate("BlockHelp", "From here on in this strand, positions count from the top left of a window's content instead of the screen's: moving the mouse, color and text on screen, the mouse position, and where find blocks search and what they find. Switch back with 'the screen'.");
    qsTranslate("BlockHelp", "Greater than");
    qsTranslate("BlockHelp", "HTTP get");
    qsTranslate("BlockHelp", "HTTP request");
    qsTranslate("BlockHelp", "Holds a virtual controller trigger at an amount from 0 to 1 for up to 1,000 ms, then waits for the backend to acknowledge its release. The minimum duration is 1 ms. Observed window focused requires a fresh Observe Window result for each pulse. On its own, the pulse takes the whole controller: it lets go of everything held inside Run within, and you observe the window again before going on. With other input, it runs beside holds, steering and other pulses and the macro doesn't wait for it. Over other input also wins against those pulses, for a dodge that can't wait. Both need Run within, and give the control back when the time is up. Pulsing the same control again starts its time over. The pulse stops if focus is lost or cannot be verified.");
    qsTranslate("BlockHelp", "How many elements the selector matches on the page. Handy for checking a selector picks only one.");
    qsTranslate("BlockHelp", "How many items in the list equal this one.");
    qsTranslate("BlockHelp", "How many items the list has.");
    qsTranslate("BlockHelp", "How many keys the dict has.");
    qsTranslate("BlockHelp", "How many letters the text has.");
    qsTranslate("BlockHelp", "How many monitors are connected.");
    qsTranslate("BlockHelp", "How many pieces the text has when cut at every separator.");
    qsTranslate("BlockHelp", "How many seconds since the last keyboard or mouse input.");
    qsTranslate("BlockHelp", "Inserts an item at a position in the list, counting from 1. The item there and those after it move down one.");
    qsTranslate("BlockHelp", "Inside a custom block's definition: runs the blocks placed in that slot where the custom block is used.");
    qsTranslate("BlockHelp", "Inside show window: a button that runs the blocks inside it when clicked, after saving the window's values into their variables. If it keeps the window open, its blocks run while the window stays up. If it closes the window, they run before the blocks after show window. The icon and look (primary, quiet, danger) are independent of what it does.");
    qsTranslate("BlockHelp", "Inside show window: a checkbox that puts true or false in the variable.");
    qsTranslate("BlockHelp", "Inside show window: a drop-down of the list's items. The one picked goes in the variable.");
    qsTranslate("BlockHelp", "Inside show window: a line of text in the window.");
    qsTranslate("BlockHelp", "Inside show window: a text box. It starts with the variable's value, and what you type goes back into the variable.");
    qsTranslate("BlockHelp", "Invokes or focuses a desktop app element, sets editable text, or sets a numeric value. Requires Native UI automation in Settings, on Linux or Windows. Selectors resolve fresh; ambiguous matches and password fields are refused.");
    qsTranslate("BlockHelp", "JSON get");
    qsTranslate("BlockHelp", "Join three");
    qsTranslate("BlockHelp", "Keeps a copy of what's on the clipboard (text, an image or files) so 'restore saved clipboard' can put it back later, after the macro has used the clipboard.");
    qsTranslate("BlockHelp", "Launches an installed app. Click it to choose the app, and click the gear to add arguments, a working folder or environment variables.");
    qsTranslate("BlockHelp", "Leaves the innermost loop right away and carries on after it. Does nothing outside a loop.");
    qsTranslate("BlockHelp", "Less than");
    qsTranslate("BlockHelp", "Linux AT-SPI prototype. Selects one button by exact app, window and button names, runs the body, then invokes that same button before the binding expires. Check the app or output afterward.");
    qsTranslate("BlockHelp", "List as JSON");
    qsTranslate("BlockHelp", "Locks the screen, puts the computer to sleep, logs out, restarts or shuts down, straight away and without asking. Save your work first.");
    qsTranslate("BlockHelp", "Looks for the first spot on screen with this color, reading rows from the top left, and puts its position in two variables (-1 when it's not there). Add 'within %' with the + to also accept close colors, or pick a region to search a part of the screen.");
    qsTranslate("BlockHelp", "Looks for the picture on screen and puts the screen position of its middle in the two variables, or -1 if it isn't there. Click the picture area to capture one. It uses the best match. When the picture is on screen more than once, add 'which match' with the + to choose a match number (counting left to right, top to bottom; -1 is the last), the one nearest the mouse, or the one nearest a point, like the x and y of another find block. Add 'search region' to only search part of the screen, and 'count matches' to get how many there are. Tolerance is how different the pixels may be, in percent. On Windows, games in exclusive fullscreen capture as black: switch them to borderless windowed.");
    qsTranslate("BlockHelp", "Makes a folder, and any missing folders above it.");
    qsTranslate("BlockHelp", "Modulo");
    qsTranslate("BlockHelp", "Moves a virtual controller stick for 1 to 1,000 ms and waits for the backend to acknowledge neutral. Observed window focused requires a fresh Observe window result for each pulse. On its own, the pulse takes the whole controller: it lets go of everything held inside Run within, and you observe the window again before going on. With other input, it runs beside holds, steering and other pulses and the macro doesn't wait for it. Over other input also wins against those pulses, for a dodge that can't wait. Both need Run within, and give the control back when the time is up. Pulsing the same control again starts its time over. The pulse stops if focus is lost or cannot be verified.");
    qsTranslate("BlockHelp", "Moves a window to a screen position, or resizes it, in pixels. Picks the first window whose title (window) or app name (app) contains the text; leave it empty for the active window. On Hyprland and Sway the window becomes floating; COSMIC doesn't let apps move windows, and GNOME needs the extension from Settings > Access. On Windows it can only move programs running as administrator when Blockwork runs as administrator too.");
    qsTranslate("BlockHelp", "Moves one or both virtual controller sticks inside Run within, and leaves every other control as it is. Use a fresh Observe window before each update. A steered stick centers if you stop steering it for 250 ms. Steering ends when the scope exits, the window changes or loses focus, or the observation expires.");
    qsTranslate("BlockHelp", "Moves the mouse pointer. Absolute goes to that screen position; relative moves it by that many pixels from where it is.");
    qsTranslate("BlockHelp", "Multiplies two numbers.");
    qsTranslate("BlockHelp", "Multiply");
    qsTranslate("BlockHelp", "Mutes or unmutes the speakers, or switches between the two.");
    qsTranslate("BlockHelp", "Not equal");
    qsTranslate("BlockHelp", "One of a custom block's inputs: the value it was given where the block is used. Only works inside the block's definition.");
    qsTranslate("BlockHelp", "One part of a timestamp in local time. Weekday is 1 for Sunday to 7 for Saturday.");
    qsTranslate("BlockHelp", "One part of the current local date and time: year, month, date, day of week (1 is Sunday), hour, minute or second.");
    qsTranslate("BlockHelp", "Only inside a custom reporter block's definition: stops it and gives this value back to wherever the block was used.");
    qsTranslate("BlockHelp", "Opens a file picker and puts the path of the file (or folder) you choose in a variable. Cancelling stops the run, like the other dialogs.");
    qsTranslate("BlockHelp", "Opens a named form at the given size and continues the macro. The window stays open until closed or the run stops. Other macros can address it by its ID.");
    qsTranslate("BlockHelp", "Opens a web address in the browser's current tab, or a new one, and waits for it to load. Needs the Blockwork browser extension, paired in Settings > Integrations.");
    qsTranslate("BlockHelp", "Opens a window made of the text boxes, checkboxes, drop-downs, buttons and text inside it, and waits until it's closed. Controls update their variables as you edit. Drop a variable into a label or display to keep it live. Only window parts fit inside it, and the blocks a button runs go inside that button.");
    qsTranslate("BlockHelp", "Opens the list's items as a menu at the mouse and puts the one you click in a variable. Closing the menu stops the run, like cancelling a dialog.");
    qsTranslate("BlockHelp", "Pastes text with Ctrl+V (Cmd+V on macOS), then puts back the text that was on the clipboard. Faster and more reliable than typing for long text. Terminals that paste with Ctrl+Shift+V need a Key block instead.");
    qsTranslate("BlockHelp", "Pauses this strand for the given number of milliseconds (1000 is one second). Other strands keep running.");
    qsTranslate("BlockHelp", "Pauses until a program whose name contains the text is running (or has closed). Add 'or error after' with the + to end the strand with an error after a time limit.");
    qsTranslate("BlockHelp", "Pauses until an element appears on the page (or goes away). If that hasn't happened within the time limit it's an error; 0 waits forever. A selector says which element: CSS like button.save, text=Save for what it reads (or its label), focused for the field with the cursor; join parts with >> to search inside the one before, and add >> near=button for the closest button, or >> nth=2 for the second match. The extension's picker makes one for you.");
    qsTranslate("BlockHelp", "Pauses until something new is copied: text, an image or files. Add 'or error after' with the + to end the strand with an error after a time limit.");
    qsTranslate("BlockHelp", "Pauses until the condition is true, checking about 10 times a second. Add 'for up to' to continue after a time limit, or 'or error after' to end the strand with an error (catchable with try). Without a limit, or with 0, it waits forever.");
    qsTranslate("BlockHelp", "Pauses until the detector sees the label in the window (or stops seeing it). If that hasn't happened within the time limit it's an error; 0 waits forever. Only use it where automation is allowed, never against other players.");
    qsTranslate("BlockHelp", "Pauses until the key or combo is pressed (or released). Already held counts as pressed. Add 'or error after' with the + to end the strand with an error after a time limit.");
    qsTranslate("BlockHelp", "Pauses until the picture appears on screen (or goes away). Use the + to add a search region or 'within %' tolerance (10% by default). Add 'for up to' to continue after a time limit, or 'or error after' to end the strand with an error (catchable with try). Without a limit, or with 0, it waits forever. If both limits are added, the earlier one wins; errors win a tie.");
    qsTranslate("BlockHelp", "Plays a sound file and moves on while it plays, or with 'and wait until done' from the +, once it ends. On Windows use a .wav file.");
    qsTranslate("BlockHelp", "Presses a virtual controller button for up to 1,000 ms, then waits for the backend to acknowledge its release. The minimum duration is 1 ms. Observed window focused requires a fresh Observe Window result for each pulse. On its own, the pulse takes the whole controller: it lets go of everything held inside Run within, and you observe the window again before going on. With other input, it runs beside holds, steering and other pulses and the macro doesn't wait for it. Over other input also wins against those pulses, for a dodge that can't wait. Both need Run within, and give the control back when the time is up. Pulsing the same control again starts its time over. The pulse stops if focus is lost or cannot be verified. Released lets go of a held button for that time.");
    qsTranslate("BlockHelp", "Presses, releases or clicks (press then release) a key or key combo like Control+C. Use press and release separately to hold a key down while other blocks run.");
    qsTranslate("BlockHelp", "Presses, releases or clicks a logical virtual controller button. A click holds it for 50 ms. Requires Virtual controller output in Settings and Linux uinput. One strand owns the controller until it ends; stopping, pausing or an injection failure releases every control. Native output on Windows/macOS and synchronous embedding hosts is unsupported. Inside Run within it needs a fresh Observe window, stays set while you steer, and is let go when Run within ends. A click there doesn't make the macro wait.");
    qsTranslate("BlockHelp", "Presses, releases or clicks a mouse button where the pointer is now. Pair it with a move mouse block to click somewhere specific.");
    qsTranslate("BlockHelp", "Puts back what 'save clipboard' kept in this macro.");
    qsTranslate("BlockHelp", "Puts text into a field on the page, replacing what was there, the way typing would. It uses the first match; add 'which match' with the + to pick another. Works on text boxes, rich text editors and lists (pick an option by its text). A selector says which element: CSS like button.save, text=Save for what it reads (or its label), focused for the field with the cursor; join parts with >> to search inside the one before, and add >> near=button for the closest button, or >> nth=2 for the second match. The extension's picker makes one for you.");
    qsTranslate("BlockHelp", "Read a detection from a detect block's list. Choose a field or select record to get the label, confidence (0-1), screen bounds and tracking id when available.");
    qsTranslate("BlockHelp", "Read all the observations from a detect block's list in order. Choose the list in the List as JSON input.");
    qsTranslate("BlockHelp", "Reads one value out of JSON text by a dotted path like items.0.name (list positions count from 0). Text comes back without quotes; an empty path gives the whole thing.");
    qsTranslate("BlockHelp", "Reads the matching native element's numeric value, such as a slider or spin box.");
    qsTranslate("BlockHelp", "Reads the matching native element's text through accessibility, up to 65536 characters. Password elements are excluded.");
    qsTranslate("BlockHelp", "Reads the text in a screen region (OCR). Uses Windows or macOS text recognition, or Tesseract on Linux. Windows reads the languages added in its Language settings.");
    qsTranslate("BlockHelp", "Releases all buttons, centers both sticks and releases both triggers for this strand's virtual controller. It does not reset a controller owned by another strand. Inside Run within it also ends pulses that are still running.");
    qsTranslate("BlockHelp", "Removes a key and its value from the dict. Does nothing if the key isn't there.");
    qsTranslate("BlockHelp", "Removes every item from the list.");
    qsTranslate("BlockHelp", "Removes every key from the dict.");
    qsTranslate("BlockHelp", "Removes the item at a position from the list, counting from 1. Later items move up one.");
    qsTranslate("BlockHelp", "Replaces every copy of the first text inside the second with the third.");
    qsTranslate("BlockHelp", "Replaces every match of a regular expression. Use $1, $2 in the replacement for groups.");
    qsTranslate("BlockHelp", "Replaces the clipboard with this text, as if you'd copied it.");
    qsTranslate("BlockHelp", "Replaces the item at a position in the list, counting from 1.");
    qsTranslate("BlockHelp", "Replaces what the dict holds with the keys and values of a JSON object, like a web reply. The values must be numbers or text.");
    qsTranslate("BlockHelp", "Reports whether a Blockwork form with this ID is open.");
    qsTranslate("BlockHelp", "Reverses the order of the items in the list.");
    qsTranslate("BlockHelp", "Rotates the list by this many places: positive moves items toward the end, and ones that fall off wrap around to the start.");
    qsTranslate("BlockHelp", "Rounds to the nearest whole number. Halves round away from 0.");
    qsTranslate("BlockHelp", "Runs JavaScript in the page and puts its result in the variable. Give an expression like document.title, or statements with a return. In Chrome and Edge it needs \"Allow user scripts\" turned on in the extension's details page. Firefox asks you to allow each new script once.");
    qsTranslate("BlockHelp", "Runs a custom block defined in this macro. Right-click it to edit the block's definition.");
    qsTranslate("BlockHelp", "Runs a custom reporter block defined in this macro and gives back the value it returns.");
    qsTranslate("BlockHelp", "Runs a shell command (bash) and waits for it to finish before moving on. Its output is thrown away; use the shell output reporter to read what it prints.");
    qsTranslate("BlockHelp", "Runs a shell command, waits for it, and gives back what it printed, without the final line break.");
    qsTranslate("BlockHelp", "Runs a shell command, waits for it, and gives its exit code: 0 usually means it worked.");
    qsTranslate("BlockHelp", "Runs a shell command, waits for it, and gives whether it succeeded (exit code 0).");
    qsTranslate("BlockHelp", "Runs at a time of day, every day, week, month or year (local time). Click the time to pick it, or drop a reporter there that gives a time like 09:30. A monthly day that a month doesn't have, like the 31st, skips that month.");
    qsTranslate("BlockHelp", "Runs its blocks aimed at one window. In the background, keys, clicks, typing and scrolling go only to that window, positions count from its top left, and color, text and find blocks look at it even when it's covered, while you keep using your own keyboard and mouse elsewhere. On Linux this needs KDE Plasma with the Blockwork KWin plugin and an app that supports it (most Qt and GTK apps; not Chromium, Electron or XWayland apps). On Windows and macOS it works with most normal apps, but games that read the keyboard and mouse directly ignore it. Brought to front focuses the window first and uses your real keyboard and mouse.");
    qsTranslate("BlockHelp", "Runs its blocks when someone edits this variable through a control in the same window.");
    qsTranslate("BlockHelp", "Runs its blocks while your keyboard and mouse can't reach any app, so a fast sequence of clicks and keys isn't interrupted. Blocks inside still type and click. Keys already held when it starts still release, and the emergency stop hotkey always works. On Linux touchpads aren't blocked.");
    qsTranslate("BlockHelp", "Runs its body while holding a named lock. Only one strand, in any macro, can be inside a lock with the same name at a time; others wait their turn. Use it so two macros don't type over each other.");
    qsTranslate("BlockHelp", "Runs its body. If a block in it fails, waits and runs the whole body again, up to the given number of attempts. After the last failure it's an error, like any other.");
    qsTranslate("BlockHelp", "Runs on a schedule, like every 15 minutes on weekdays or 9:00 on the 1st of each month. Click the schedule to choose it. Underneath it's cron (minute hour day month weekday, like '0 9 * * mon-fri'), so you can also type one under Custom or drop a reporter that gives one.");
    qsTranslate("BlockHelp", "Runs once when Blockwork starts at login. Requires Start at system startup in Settings. Opening Blockwork or restarting the daemon does not fire it. A macro must be selected or set to Always listen.");
    qsTranslate("BlockHelp", "Runs once you haven't touched the keyboard or mouse for this many minutes. Fires again after the next idle stretch.");
    qsTranslate("BlockHelp", "Runs once, at a date and time like 2026-12-24 18:00 (local time). Click it to pick the day from a calendar, or drop a reporter that gives one. Turn on 'catch up on missed schedules' in Macro settings to still run it if Blockwork was closed or the computer was asleep at that moment.");
    qsTranslate("BlockHelp", "Runs the blocks inside once for each file and folder in a folder, in name order, with the variable set to its full path. A leading ~ means your home folder.");
    qsTranslate("BlockHelp", "Runs the blocks inside once for each item of the list, in order, with the variable set to that item.");
    qsTranslate("BlockHelp", "Runs the blocks inside once for each key of the dict, with the variable set to that key. Use the value reporter to read what it holds.");
    qsTranslate("BlockHelp", "Runs the blocks inside only when the condition is true, then carries on either way.");
    qsTranslate("BlockHelp", "Runs the blocks inside over and over until the macro is stopped or an escape loop block leaves it.");
    qsTranslate("BlockHelp", "Runs the blocks inside this many times, then carries on.");
    qsTranslate("BlockHelp", "Runs the first part. If a block in it fails, stops there and runs the 'on error' part, where 'error message' says what went wrong.");
    qsTranslate("BlockHelp", "Runs the first set of blocks when the condition is true, otherwise the second.");
    qsTranslate("BlockHelp", "Runs this strand when the macro starts, from the Run button or the macro's hotkey. A macro can have several, and they all run side by side.");
    qsTranslate("BlockHelp", "Runs when a 'send signal' block in this macro sends the same name. It shares that run's variables, so one strand can hand work to others.");
    qsTranslate("BlockHelp", "Runs when a USB device is plugged in or unplugged. The text matches the device's name or its vendor:product id (like 046d:c52b); leave it empty for any device. Hubs don't count.");
    qsTranslate("BlockHelp", "Runs when a key or key combo (like Control+Shift+K) is pressed or released, in any app. Click counts as press. Name a side, like RightControl, to only match that key. With the + you can block the key so other apps don't get it, let other keys be held too, wait for a double press or a long press, or only run while a condition is true.");
    qsTranslate("BlockHelp", "Runs when a logical controller button is pressed or released. Requires Controller input in Settings and permission to use input. Already-held buttons establish a baseline; they do not fire on enabling the trigger.");
    qsTranslate("BlockHelp", "Runs when a matching window gains or loses focus: by its title or app name, its app (chosen from your installed apps), its exact title, or a regex on the title. Leave the text empty to match any window.");
    qsTranslate("BlockHelp", "Runs when a mouse button is pressed or released, or the wheel scrolls. Put modifier keys in the box (like Control+Shift) to only run while exactly those are held; leave it empty to ignore modifiers. The click still goes through to the app, unless you add 'and block it' with the +. On Windows, clicks in programs running as administrator are only seen when Blockwork runs as administrator too.");
    qsTranslate("BlockHelp", "Runs when a program whose name contains the text starts or exits. Checked once a second.");
    qsTranslate("BlockHelp", "Runs when a web request reaches Blockwork's webhook server at this path. Turn the server on in Settings > Integrations, where its address and token are. The request body goes into the variable.");
    qsTranslate("BlockHelp", "Runs when an accessible element property changes. Change events are coalesced; the first query establishes a baseline. Requires Native UI automation in Settings and permission. Text history is not retained; password elements are excluded. Use existence changes for elements that appear or disappear.");
    qsTranslate("BlockHelp", "Runs when the absolute value of a controller axis crosses a threshold from 0.05 to 1, after the configured deadzone. Hysteresis prevents small fluctuations from firing repeatedly.");
    qsTranslate("BlockHelp", "Runs when the battery charges to this percentage or above. It won't run again until the battery drops back below it and charges again.");
    qsTranslate("BlockHelp", "Runs when the battery drops to this percentage or below. It won't run again until the battery charges back above it and drops again.");
    qsTranslate("BlockHelp", "Runs when the chosen physical controller connects or disconnects. Stable profiles survive reconnects; ambiguous identical profiles are refused.");
    qsTranslate("BlockHelp", "Runs when the computer goes online or offline: when a network route to the internet appears or goes away. Checked once a second.");
    qsTranslate("BlockHelp", "Runs when the computer goes onto battery power. Never runs on a computer without a battery.");
    qsTranslate("BlockHelp", "Runs when the computer starts charging from external power.");
    qsTranslate("BlockHelp", "Runs when the file is created, changed or deleted. Checked once a second.");
    qsTranslate("BlockHelp", "Runs when the screen locks or unlocks.");
    qsTranslate("BlockHelp", "Runs whenever the clipboard changes, by you or by another program. Read the new contents with the clipboard text block.");
    qsTranslate("BlockHelp", "Sends a real touch tap, long press, multi-finger swipe, pinch or rotation. Positions use screen pixels or percentages of the chosen monitor. Pinch and rotation use two fingers; spread is the distance between fingers. Requires native touch support: Linux uinput with one monitor (experimental), or Windows 8 and later. macOS and synchronous embedding hosts are unsupported.");
    qsTranslate("BlockHelp", "Sends a web request and stores the response in a variable. Headers are one 'Name: value' per line. A 4xx or 5xx response is an error.");
    qsTranslate("BlockHelp", "Sets a global variable. Globals are shared by every macro and kept after Blockwork restarts.");
    qsTranslate("BlockHelp", "Sets a key in the dict to a number or text, adding the key if it isn't there yet.");
    qsTranslate("BlockHelp", "Sets a variable to a value, replacing what it held. Variables belong to this run of the macro and start at 0.");
    qsTranslate("BlockHelp", "Sets a virtual controller trigger from 0 (released) to 1 (fully pressed). Requires Linux uinput and Virtual controller output in Settings. Inside Run within it needs a fresh Observe window, stays set while you steer, and is let go when Run within ends.");
    qsTranslate("BlockHelp", "Sets a wall-clock time limit for this body. Use waits, control flow, variables, Observe Window, controller pulses, and Steer observed window. A timeout exits the body and can be handled outside it.");
    qsTranslate("BlockHelp", "Sets both axes of a virtual controller stick from -1 to 1. Positive Y points upward. Requires Linux uinput and Virtual controller output in Settings. Inside Run within it needs a fresh Observe window, stays set while you steer, and is let go when Run within ends.");
    qsTranslate("BlockHelp", "Sets the speaker volume, from 0 to 100.");
    qsTranslate("BlockHelp", "Shows a desktop notification.");
    qsTranslate("BlockHelp", "Shows a dialog asking for text and puts the answer in the variable. Cancel stops the run, unless it's inside a try block, where it's an error you can catch.");
    qsTranslate("BlockHelp", "Shows a heading, subheading, text, caption, divider, icon, table, progress bar, chart or image. Progress takes a number from 0 to 100. Tables take a JSON array of arrays with a header row, charts take a JSON array of numbers, and images take a PNG, JPEG or WebP data URL. Drop a variable into a slot to keep it live. Tone colours text and icon leads it with a Lucide icon.");
    qsTranslate("BlockHelp", "Shows a message in a dialog and waits until you close it.");
    qsTranslate("BlockHelp", "Shows a yes/no question and puts true or false in the variable.");
    qsTranslate("BlockHelp", "Shows text in a small box near the mouse or in a corner of the screen for a time, and moves on straight away. A new tooltip replaces the last one; empty text hides it.");
    qsTranslate("BlockHelp", "Shows the items of a list and puts the one you pick in the variable. Cancel stops the run, unless it's inside a try block.");
    qsTranslate("BlockHelp", "Shows, hides, enables or disables the layout with this ID and everything inside it.");
    qsTranslate("BlockHelp", "Skips the rest of this pass of the innermost loop and starts the next one. Does nothing outside a loop.");
    qsTranslate("BlockHelp", "Something about this computer: your user name, its name, the system (Linux, Windows or macOS) and its version, your home folder, or the display scale (2 on a Retina screen).");
    qsTranslate("BlockHelp", "Splits the text at the separator and runs the blocks inside once for each part, with the variable set to that part.");
    qsTranslate("BlockHelp", "Starts a shell command (bash) and moves on straight away, while the command keeps running. Use 'run command and wait' to wait for it to finish.");
    qsTranslate("BlockHelp", "Starts another macro by name. With 'and wait' this strand pauses until that run ends; stopping this run stops it too.");
    qsTranslate("BlockHelp", "Starts this macro's 'when I receive' strands with the same name. With 'and wait' this strand pauses until they've all finished: a way to wait for other strands.");
    qsTranslate("BlockHelp", "Sticks three texts together with nothing in between.");
    qsTranslate("BlockHelp", "Sticks two texts together with nothing in between.");
    qsTranslate("BlockHelp", "Stops all of this macro's strands (including ones other triggers started), just this strand, or its other strands. Other macros keep running.");
    qsTranslate("BlockHelp", "Stops every run of the named macro.");
    qsTranslate("BlockHelp", "Subtract");
    qsTranslate("BlockHelp", "Subtracts the second number from the first.");
    qsTranslate("BlockHelp", "Takes a fresh observation from the same window each time this strand uses the same settings. Read the record's status before using its detections. Add detector image size to shrink the image sent to the detector. Detection coordinates still refer to the window. It looks about 10 times a second; add looks per second to go faster, which uses more of the computer. A model that gives named answers, such as a position or which screen is showing, puts them in the record's answers field. Each has its own status: ready, or notSure when the model isn't certain enough. The label and percentage only apply to models that find objects.");
    qsTranslate("BlockHelp", "Text expansion: runs when you type the text anywhere, like ;addr. With 'erase it' the typed text is deleted first, so a paste block can replace it. With the + it can match in any case, only at the start of a word or only as a whole word (after a space, Enter or punctuation; with 'erase it' that character is typed again after the expansion), or only while a condition is true. Uses a US keyboard layout for symbols.");
    qsTranslate("BlockHelp", "The app name of the window that has focus.");
    qsTranslate("BlockHelp", "The average color of a screen region, as #rrggbb.");
    qsTranslate("BlockHelp", "The battery's charge, 0 to 100. An error on a computer without a battery.");
    qsTranslate("BlockHelp", "The color of the screen at a point, as #rrggbb.");
    qsTranslate("BlockHelp", "The current time as a Unix timestamp: seconds since 1970. Add 86400 for a day later.");
    qsTranslate("BlockHelp", "The current value of a variable. Drag it into any input to use it.");
    qsTranslate("BlockHelp", "The dict's keys as a JSON array, like [\"a\",\"b\"]. Use for each key to go through them.");
    qsTranslate("BlockHelp", "The first match of a regular expression, or its first group if it has one. Empty when nothing matches.");
    qsTranslate("BlockHelp", "The item at a position in the list, counting from 1. Empty when there's no item there.");
    qsTranslate("BlockHelp", "The letter at a position in the text, counting from 1. A position past the end is an error.");
    qsTranslate("BlockHelp", "The letters between two positions, counting from 1, both included.");
    qsTranslate("BlockHelp", "The message of the error caught by the surrounding try block. Empty when nothing has failed.");
    qsTranslate("BlockHelp", "The names of the files and folders inside a folder, sorted, one per line. Split them into a list to loop over them.");
    qsTranslate("BlockHelp", "The number as text with exactly this many digits after the point.");
    qsTranslate("BlockHelp", "The position of the first item equal to this one, counting from 1. 0 when it isn't in the list.");
    qsTranslate("BlockHelp", "The position or size of a monitor, counting from 1.");
    qsTranslate("BlockHelp", "The position or size of a window, or its center (where games draw the crosshair), in screen coordinates.");
    qsTranslate("BlockHelp", "The process ID of a running program whose name contains the text, or -1 when none is running. The oldest one wins when there are several.");
    qsTranslate("BlockHelp", "The process ID of the program that owns the first window whose title or app contains the text.");
    qsTranslate("BlockHelp", "The remainder after dividing the first number by the second, never negative. 7 mod 3 is 1; handy for 'every Nth time'.");
    qsTranslate("BlockHelp", "The size of the whole desktop, across all monitors.");
    qsTranslate("BlockHelp", "The speaker volume, from 0 to 100.");
    qsTranslate("BlockHelp", "The start of a custom block's definition. The blocks under it run whenever the custom block is used.");
    qsTranslate("BlockHelp", "The text in a file. ~ means your home folder. An error if the file can't be read.");
    qsTranslate("BlockHelp", "The text in all upper case or all lower case.");
    qsTranslate("BlockHelp", "The text of the first element the selector matches, or what's typed in it for a field. An error if nothing matches. Add >> nth=2 for the second match.");
    qsTranslate("BlockHelp", "The text on the clipboard right now.");
    qsTranslate("BlockHelp", "The text without spaces or line breaks at its start and end.");
    qsTranslate("BlockHelp", "The timestamp of a date written as text, in local time. Leave the format empty for dates like 2026-01-31 09:00, or use codes like %d.%m.%Y.");
    qsTranslate("BlockHelp", "The title of the tab you're on in the browser.");
    qsTranslate("BlockHelp", "The title of the window that has focus.");
    qsTranslate("BlockHelp", "The titles of the open windows, one per line. Use 'for each part' split by a new line to go through them.");
    qsTranslate("BlockHelp", "The value of a global variable. Globals are shared by every macro and kept after Blockwork restarts.");
    qsTranslate("BlockHelp", "The value of a secret saved in Settings > Secrets. It comes from your system keyring, isn't stored in the macro file, and shows as dots in the run log.");
    qsTranslate("BlockHelp", "The value of an environment variable, like HOME or PATH. Empty when it isn't set.");
    qsTranslate("BlockHelp", "The value stored under this key in the dict. Empty when the key isn't there.");
    qsTranslate("BlockHelp", "The web address of the tab you're on in the browser.");
    qsTranslate("BlockHelp", "The whole dict as a JSON object, like {\"name\":\"Sam\"}. Handy for sending in a web request.");
    qsTranslate("BlockHelp", "The whole list as a JSON array, like [1,\"two\"]. Handy for sending in a web request.");
    qsTranslate("BlockHelp", "True when both sides are true.");
    qsTranslate("BlockHelp", "True when either side is true.");
    qsTranslate("BlockHelp", "Turns one key into another, like CapsLock into Escape, in every app while this macro listens. The first key is blocked and the second is pressed and released in its place; keys held with it, like Shift, still apply. The Copilot key works too: press it in the key field (it shows as Copilot) or type Copilot. Blocks under it run on each press. Add 'only when' with the + to remap only while a condition is true, like a window being focused.");
    qsTranslate("BlockHelp", "Turns the mouse wheel by this many notches. Positive scrolls up (or right), negative down (or left).");
    qsTranslate("BlockHelp", "Type text");
    qsTranslate("BlockHelp", "Types the text as keystrokes into whatever app has focus. Without the typing speed option, typing goes at full speed, with keystrokes spaced about 0.5 ms apart so apps don't drop any. Add the option to wait per character, or give the whole text a total time divided evenly across it. For long text, a paste block is faster and more reliable.");
    qsTranslate("BlockHelp", "Variable");
    qsTranslate("BlockHelp", "Waits for the current form with this ID to close. If it's already closed, continues immediately.");
    qsTranslate("BlockHelp", "Waits while you type and puts what you typed in a variable, ending at the key you name (like Return, or several split by commas, like Return,Escape). The end key isn't kept. Backspace takes back a letter. With the + it can also end after a number of characters or a time.");
    qsTranslate("BlockHelp", "Where the first text first appears in the second, counting letters from 1. 0 when it isn't there.");
    qsTranslate("BlockHelp", "Where the first text last appears in the second, counting letters from 1. 0 when it isn't there.");
    qsTranslate("BlockHelp", "Where the mouse pointer is, in screen coordinates.");
    qsTranslate("BlockHelp", "Whether a USB device whose name or vendor:product id contains the text is plugged in. Empty matches any device.");
    qsTranslate("BlockHelp", "Whether a browser with the Blockwork extension is connected.");
    qsTranslate("BlockHelp", "Whether a file or folder exists at this path. ~ means your home folder.");
    qsTranslate("BlockHelp", "Whether a logical controller button is held. Requires Controller input in Settings.");
    qsTranslate("BlockHelp", "Whether a program whose name contains the text is running.");
    qsTranslate("BlockHelp", "Whether a unique native desktop element matches the selector. Requires Native UI automation in Settings, on Linux or Windows. Service errors are reported separately from no match.");
    qsTranslate("BlockHelp", "Whether any item in the list equals this one.");
    qsTranslate("BlockHelp", "Whether the clipboard holds an image.");
    qsTranslate("BlockHelp", "Whether the clipboard holds copied files.");
    qsTranslate("BlockHelp", "Whether the computer has a network route to the internet.");
    qsTranslate("BlockHelp", "Whether the computer is on external power. Always true on a computer without a battery.");
    qsTranslate("BlockHelp", "Whether the dict has no keys.");
    qsTranslate("BlockHelp", "Whether the dict has this key.");
    qsTranslate("BlockHelp", "Whether the first number is greater than or equal to the second.");
    qsTranslate("BlockHelp", "Whether the first number is greater than the second.");
    qsTranslate("BlockHelp", "Whether the first number is less than or equal to the second.");
    qsTranslate("BlockHelp", "Whether the first number is less than the second.");
    qsTranslate("BlockHelp", "Whether the key or combo is held down on the keyboard right now. Name a side, like LeftShift, to only check that key.");
    qsTranslate("BlockHelp", "Whether the list has an item at this position, counting from 1.");
    qsTranslate("BlockHelp", "Whether the list has no items.");
    qsTranslate("BlockHelp", "Whether the macro with this name is running right now.");
    qsTranslate("BlockHelp", "Whether the matching native element is enabled and sensitive.");
    qsTranslate("BlockHelp", "Whether the screen is locked.");
    qsTranslate("BlockHelp", "Whether the selected physical controller is connected. Enable Controller input in Settings. An empty profile selects the only connected controller; identical profiles are refused as ambiguous.");
    qsTranslate("BlockHelp", "Whether the selector matches anything on the page right now.");
    qsTranslate("BlockHelp", "Whether the speakers are muted.");
    qsTranslate("BlockHelp", "Whether there's an open window whose title or app name contains the text.");
    qsTranslate("BlockHelp", "Whether two colors are within the given percentage of each other (0 = identical, 100 = black vs white).");
    qsTranslate("BlockHelp", "Whether two values are different. Numbers compare as numbers; text compares exactly.");
    qsTranslate("BlockHelp", "Whether two values are equal. Numbers compare as numbers (1 = 1.0); text compares exactly, so case matters.");
    qsTranslate("BlockHelp", "Writes a timestamp as a date in local time. Codes: %Y year, %m month, %d day, %H hour, %M minute, %S second, %A weekday name, %B month name.");
    qsTranslate("BlockHelp", "Writes text to a file, replacing it, or appends to the end. ~ means your home folder.");
}
