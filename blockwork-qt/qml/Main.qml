import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import com.blockworked.Blockstitch 1.0
import com.blockworked.Blockwork 1.0
import com.blockworked.Blockstitch 1.0 as Stitch
import com.blockworked.Blockwork 1.0 as Bw

ApplicationWindow {
    id: root
    objectName: "blockworkMainWindow"
    // Linux draws its shadow inside transparent surface margins.
    readonly property real shadowPadding: customChrome ? 18 : 0
    readonly property real shadowMargin: visibility === Window.Windowed ? shadowPadding : 0
    readonly property rect frameInputRect: shadowMargin > 0
        ? Qt.rect(shadowMargin, shadowMargin, width - 2 * shadowMargin, height - 2 * shadowMargin)
        : Qt.rect(0, 0, 0, 0)
    width: 1220 + 2 * shadowPadding
    height: 850 + 2 * shadowPadding
    minimumWidth: 600 + 2 * shadowPadding
    minimumHeight: 640 + 2 * shadowPadding
    visible: windowChrome !== null && windowChrome.ready
    title: "Blockwork"
    // Linux needs client-side corners and shadow; Windows and macOS use the native frame.
    readonly property bool customChrome: Qt.platform.os === "linux"
    readonly property var windowChrome: chromeLoader.item
    Loader {
        id: chromeLoader
        source: "qrc:/window/WindowChrome.qml"
        onLoaded: {
            item.dark = Qt.binding(() => Theme.dark);
            item.attach(root);
        }
        onStatusChanged: if (status === Loader.Error) {
            console.error("Could not load QWindowKit window integration");
            Qt.quit();
        }
    }
    readonly property real cornerRadius: customChrome && visibility === Window.Windowed ? 10 : 0
    flags: Qt.Window | Qt.WindowMinMaxButtonsHint | Qt.WindowCloseButtonHint | Qt.WindowSystemMenuHint
    color: customChrome ? "transparent" : Theme.window
    property real sidebarWidth: 348
    property bool sidebarCollapsed: false
    property bool initialStateReceived: false
    readonly property bool uiReady: bridge.connected && initialStateReceived
    property bool startupNoticeVisible: false
    property bool startupComplete: false

    Timer {
        interval: 500
        running: !root.uiReady
        onTriggered: root.startupNoticeVisible = true
    }

    // Keep every control on the app theme instead of the system light/dark palette.
    palette {
        window: Theme.panel; windowText: Theme.text; base: Theme.field; text: Theme.text
        button: Theme.panelRaised; buttonText: Theme.text; highlight: Theme.accent; highlightedText: "white"
        placeholderText: Theme.textDim; toolTipBase: Theme.panelRaised; toolTipText: Theme.text
        mid: Theme.border; dark: Theme.borderSoft; light: Theme.panelRaised; shadow: "#000000"
    }

    property var appState: ({
        color_scheme: blockworkAppearance,
        macro_names: [], macro_selected: null, current_macro: null, macros_data: [],
        global_speed_multiplier: 1, is_looping: false,
        recording_phase: { phase: "Idle", countdown: null }, recording_countdown_secs: 3, page: "Main",
        can_undo: false, can_redo: false, hotkey_bindings: [], named_hotkey_defaults: [],
        ipc_active_port: null, ipc_auto_start: false, ipc_port_text: "47821",
        close_to_tray: false, start_at_startup: false, onboarding_done: true, record_mouse_relative: true, record_mouse_movement: false,
        key_capture: null, standalone_key: null, combo_capture: null,
        absolute_mouse_position_available: true, update_check_state: { state: "Idle" }
    })

    // The UI language from Settings; empty follows the system. The saved one
    // is already applied at startup, so this only handles changes.
    readonly property string uiLanguage: appState.language || ""
    onUiLanguageChanged: sharedTranslator.setLanguage(uiLanguage)
    Translator { id: sharedTranslator }

    // Every animation's duration scales with the Animation speed setting; 0 turns them off.
    Binding { target: Motion; property: "durationScale"; value: root.appState.animation_speed ?? 1 }
    Binding { target: Theme; property: "mode"; value: root.appState.color_scheme || "" }
    Binding { target: Schedules; property: "clockFormat"; value: root.appState.clock_format || "" }

    function invoke(command, args) {
        bridge.invokeCommand(command, JSON.stringify(args || {}));
    }

    function webCode(event) {
        if (event.key >= Qt.Key_A && event.key <= Qt.Key_Z)
            return "Key" + String.fromCharCode(65 + event.key - Qt.Key_A);
        if (event.key >= Qt.Key_0 && event.key <= Qt.Key_9)
            return "Digit" + String.fromCharCode(48 + event.key - Qt.Key_0);
        if (event.key >= Qt.Key_F1 && event.key <= Qt.Key_F24)
            return "F" + String(event.key - Qt.Key_F1 + 1);
        const codes = ({});
        codes[Qt.Key_Space]="Space"; codes[Qt.Key_Return]="Enter"; codes[Qt.Key_Enter]="NumpadEnter";
        codes[Qt.Key_Escape]="Escape"; codes[Qt.Key_Tab]="Tab"; codes[Qt.Key_Backspace]="Backspace";
        codes[Qt.Key_Delete]="Delete"; codes[Qt.Key_Insert]="Insert"; codes[Qt.Key_Home]="Home"; codes[Qt.Key_End]="End";
        codes[Qt.Key_PageUp]="PageUp"; codes[Qt.Key_PageDown]="PageDown"; codes[Qt.Key_Left]="ArrowLeft";
        codes[Qt.Key_Right]="ArrowRight"; codes[Qt.Key_Up]="ArrowUp"; codes[Qt.Key_Down]="ArrowDown";
        codes[Qt.Key_Minus]="Minus"; codes[Qt.Key_Equal]="Equal"; codes[Qt.Key_BracketLeft]="BracketLeft";
        codes[Qt.Key_BracketRight]="BracketRight"; codes[Qt.Key_Backslash]="Backslash"; codes[Qt.Key_Semicolon]="Semicolon";
        codes[Qt.Key_Apostrophe]="Quote"; codes[Qt.Key_Comma]="Comma"; codes[Qt.Key_Period]="Period"; codes[Qt.Key_Slash]="Slash";
        return codes[event.key] || "";
    }
    // Keys seen during a key capture, in press order, and the codes still
    // held; sent together when one is released - except a Copilot chord,
    // whose F23 taps out while Shift and Meta stay held, so its capture
    // waits until the whole gesture is released and a key pressed after
    // Copilot (Copilot+A) still joins it.
    property var heldCaptureKeys: []
    property var heldCaptureCodes: []
    function captureCode(event) {
        if (event.key === Qt.Key_Control) return "Control";
        if (event.key === Qt.Key_Shift) return "Shift";
        if (event.key === Qt.Key_Alt) return "Alt";
        if (event.key === Qt.Key_Meta) return "Meta";
        return root.webCode(event);
    }
    // One captured key as the preview pill shows it: Ctrl for Control,
    // letters in capitals.
    function previewName(pair) {
        const code = pair[0], key = pair[1];
        if (code === "Control") return "Ctrl";
        if (code === "Meta") return Qt.platform.os === "windows" ? "Windows" : "Super";
        if (code === "Shift" || code === "Alt") return code;
        return key.length === 1 ? key.toUpperCase() : key;
    }
    // The combo being captured, live: keys seen so far joined with " + ",
    // a Copilot chord collapsed to the one key, and a trailing " +" while
    // keys are still held ("Ctrl +" with only Ctrl down).
    function capturePreview() {
        const names = root.heldCaptureKeys.map(pair => root.previewName(pair));
        const codes = root.heldCaptureKeys.map(pair => pair[0]);
        const chord = [codes.indexOf("Shift"), codes.indexOf("Meta"), codes.indexOf("F23")];
        let parts = names;
        if (chord.every(i => i >= 0)) {
            parts = names.filter((_, i) => chord.indexOf(i) < 0);
            parts.splice(Math.min.apply(null, chord), 0, "Copilot");
        }
        let text = parts.join(" + ");
        if (root.heldCaptureCodes.length > 0) text += " +";
        return text;
    }
    // Ctrl turns event.text into a control character, so letters come from the key code.
    function captureChar(event) {
        if (event.key >= Qt.Key_A && event.key <= Qt.Key_Z) return String.fromCharCode(97 + event.key - Qt.Key_A);
        return event.text && event.text.length === 1 && event.text >= " " ? event.text : "";
    }
    function captureKey(event) {
        if (root.appState.key_capture !== null && root.appState.key_capture !== undefined) {
            event.accepted = true;
            if (event.isAutoRepeat) return;
            const code = root.captureCode(event), key = root.captureChar(event) || code;
            if (!code.length && !key.length) return;
            if (!root.heldCaptureKeys.some(k => k[0] === code && k[1] === key))
                root.heldCaptureKeys = root.heldCaptureKeys.concat([[code, key]]);
            if (root.heldCaptureCodes.indexOf(code) < 0)
                root.heldCaptureCodes = root.heldCaptureCodes.concat([code]);
            return;
        }
        if (root.appState.combo_capture !== null && root.appState.combo_capture !== undefined) {
            if (event.isAutoRepeat) { event.accepted = true; return; }
            if (event.key === Qt.Key_Escape) {
                root.invoke("cancel_combo_capture");
                root.heldCaptureKeys = []; root.heldCaptureCodes = [];
            } else if ([Qt.Key_Control,Qt.Key_Shift,Qt.Key_Alt,Qt.Key_Meta].indexOf(event.key) >= 0) {
                // Track held modifiers so the preview can show the combo
                // building ("Ctrl +") before its key lands.
                const name = root.captureCode(event);
                if (!root.heldCaptureKeys.some(k => k[0] === name))
                    root.heldCaptureKeys = root.heldCaptureKeys.concat([[name, name]]);
                if (root.heldCaptureCodes.indexOf(name) < 0)
                    root.heldCaptureCodes = root.heldCaptureCodes.concat([name]);
            } else {
                const code = root.webCode(event);
                if (code.length) {
                    const modifiers = ((event.modifiers & Qt.ControlModifier)?1:0) | ((event.modifiers & Qt.ShiftModifier)?2:0)
                            | ((event.modifiers & Qt.AltModifier)?4:0) | ((event.modifiers & Qt.MetaModifier)?8:0);
                    root.invoke("combo_capture_event", { code: code, modifiers: modifiers });
                    root.heldCaptureKeys = []; root.heldCaptureCodes = [];
                }
            }
            event.accepted = true;
        }
    }

    AppBridge {
        id: bridge
        onStateJsonChanged: {
            try {
                root.appState = JSON.parse(stateJson);
                if (!root.initialStateReceived) kwinPlugin.checkAtStartup();
                root.initialStateReceived = true;
            }
            catch (error) { console.warn("Invalid Blockwork state", error); }
            if ((root.appState.key_capture === null || root.appState.key_capture === undefined)
                    && (root.appState.combo_capture === null || root.appState.combo_capture === undefined)) { root.heldCaptureKeys = []; root.heldCaptureCodes = []; }
            if (root.appState.key_capture !== null || root.appState.combo_capture !== null) contentRoot.forceActiveFocus();
        }
        onShouldQuitChanged: if (shouldQuit) Qt.quit()
        onFocusSerialChanged: { root.show(); root.raise(); root.requestActivate(); }
    }
    Component.onCompleted: {
        // Before any page draws: icons resolve once, so the shared set needs Blockwork's first.
        Stitch.Icons.add(Bw.Icons.paths);
        // The capturing key field shows the combo building ("Ctrl +").
        BlockRegistry.capturePreview = Qt.binding(() => root.capturePreview());
        bridge.start();
        bridge.setWindowFrameMargin(shadowMargin);
        if (customChrome) bridge.setWindowInputRegion(frameInputRect);
    }
    // Offers a plugin update after Blockwork or Plasma updates.
    KwinPluginDialog { id: kwinPlugin; appBridge: bridge }
    // Compositor treats the shadow as outside the window, so it can reach the screen edges.
    onShadowMarginChanged: bridge.setWindowFrameMargin(shadowMargin)
    onFrameInputRectChanged: if (customChrome) bridge.setWindowInputRegion(frameInputRect)
    onActiveChanged: if (!active && appState.combo_capture) invoke("cancel_combo_capture")

    // Pre-baked 9-slice shadow: scaling a bitmap is far cheaper per resize frame than a live blur.
    BorderImage {
        visible: root.shadowMargin > 0
        anchors.fill: parent
        source: "qrc:/icons/window-shadow.png"
        border { left: 40; right: 40; top: 40; bottom: 40 }
    }
    // Keep the content clipped during moves and resizes, matching the outline.
    Item {
        id: frame
        anchors.fill: parent; anchors.margins: root.shadowMargin
        layer.enabled: root.cornerRadius > 0
        layer.smooth: true
        layer.effect: MultiEffect { maskEnabled: true; maskSource: frameMask; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
        Rectangle { anchors.fill: parent; color: Theme.window }
    Item {
        id:contentRoot;anchors.fill:parent;focus:true
        enabled: root.startupComplete
        Keys.priority:Keys.BeforeItem
        Keys.onPressed:event=>root.captureKey(event)
        Keys.onReleased:event=>{
            if (event.isAutoRepeat || root.heldCaptureKeys.length === 0) return;
            if (root.appState.key_capture !== null && root.appState.key_capture !== undefined) {
                const code = root.captureCode(event);
                root.heldCaptureCodes = root.heldCaptureCodes.filter(c => c !== code);
                // A Copilot chord's F23 release must not end the capture
                // while its Shift and Meta are still held: a key pressed
                // after Copilot joins the combo instead.
                if (root.heldCaptureCodes.length > 0 && root.heldCaptureKeys.some(k => k[0] === "F23")) return;
                const keys = root.heldCaptureKeys;
                root.heldCaptureKeys = [];
                root.heldCaptureCodes = [];
                root.invoke("key_capture_event", { keys: keys });
                event.accepted = true;
            } else if (root.appState.combo_capture !== null && root.appState.combo_capture !== undefined) {
                // Combo previews track held modifiers only; nothing commits
                // on a modifier release.
                const code = root.captureCode(event);
                root.heldCaptureCodes = root.heldCaptureCodes.filter(c => c !== code);
                root.heldCaptureKeys = root.heldCaptureKeys.filter(k => k[0] !== code);
                event.accepted = true;
            }
        }
        Loader {
            id: pageLoader
            anchors.fill: parent
            active: root.uiReady
            sourceComponent: root.appState.onboarding_done === false ? onboardingComponent
                : root.appState.page === "Settings" ? settingsComponent
                : root.appState.page === "DetectorTrainer" ? trainerComponent : editorComponent
            // Reveal the first page under the startup cover; fade later page changes.
            onLoaded: {
                if (!root.startupComplete) startupReveal.restart();
                else if (Motion.enabled) pageFade.restart();
            }
            NumberAnimation { id: pageFade; target: pageLoader.item; property: "opacity"; from: 0; to: 1; duration: Motion.normal; easing.type: Easing.OutCubic }
        }
    }
    Rectangle {
        id: startupCover
        visible: !root.startupComplete
        anchors.fill: parent
        color: Theme.window
        z: 100
        Column {
            id: startupMessage
            visible: root.startupNoticeVisible || bridge.lastError.length > 0
            anchors.centerIn: parent; spacing: 12
            width: Math.min(400, parent.width - 48)
            BusyIndicator { anchors.horizontalCenter: parent.horizontalCenter; running: bridge.lastError.length === 0 }
            Text {
                width: parent.width
                text: bridge.lastError.length ? bridge.lastError : qsTr("Starting Blockwork...")
                color: bridge.lastError.length ? Theme.danger : Theme.text
                font.pixelSize: 16
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
            }
        }
    }
    SequentialAnimation {
        id: startupReveal
        NumberAnimation {
            target: startupMessage; property: "opacity"; to: 0
            duration: startupMessage.visible ? Motion.quick : 0
            easing.type: Easing.OutCubic
        }
        NumberAnimation {
            target: startupCover; property: "opacity"; to: 0
            duration: Motion.slow
            easing.type: Easing.InOutCubic
        }
        ScriptAction { script: root.startupComplete = true }
    }

    Rectangle {
        id: errorNotice
        objectName: "appErrorNotice"
        visible: bridge.lastError.length > 0 && root.uiReady && root.startupComplete
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.topMargin: 64
        anchors.rightMargin: 16
        width: 388
        height: Math.max(28, errorScroll.height + 2) + 20
        radius: Theme.radius
        color: Theme.dangerBackground
        border.color: Theme.dangerBorder
        z: 110

        MouseArea { anchors.fill: parent }
        LucideIcon {
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.leftMargin: 12
            anchors.topMargin: 16
            name: "circle-alert"
            color: Theme.danger
            width: 16
            height: 16
        }
        StitchScrollView {
            id: errorScroll
            anchors.left: parent.left
            anchors.right: dismissError.left
            anchors.top: parent.top
            anchors.leftMargin: 38
            anchors.rightMargin: 8
            anchors.topMargin: 13
            height: Math.min(errorText.implicitHeight, 128)
            contentWidth: availableWidth

            Text {
                id: errorText
                width: errorScroll.availableWidth
                text: bridge.lastError
                textFormat: Text.PlainText
                color: Theme.text
                font.pixelSize: 13
                wrapMode: Text.Wrap
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
        }
        StitchButton {
            id: dismissError
            objectName: "dismissAppError"
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.rightMargin: 8
            anchors.topMargin: 10
            implicitWidth: 28
            implicitHeight: 28
            iconName: "x"
            flat: true
            ToolTip.text: qsTr("Dismiss error")
            ToolTip.visible: hovered
            onClicked: bridge.lastError = ""
        }
    }
    }
    Item {
        id: frameMask
        anchors.fill: frame; visible: false
        layer.enabled: root.cornerRadius > 0; layer.smooth: true
        Rectangle { anchors.fill: parent; radius: root.cornerRadius; color: "black"; antialiasing: true }
    }
    Component {
        id: editorComponent
        EditorPage {
            appState: root.appState; invoke: root.invoke; appBridge: bridge; macroFiles: sharedMacroFiles; blockLibrary: sharedBlockLibrary
            sidebarWidth: root.sidebarWidth
            onSidebarWidthChanged: root.sidebarWidth = sidebarWidth
            sidebarCollapsed: root.sidebarCollapsed
            onSidebarCollapsedChanged: root.sidebarCollapsed = sidebarCollapsed
        }
    }
    Component { id: onboardingComponent; OnboardingPage { appState: root.appState; invoke: root.invoke } }
    // Distinct IDs avoid resolving a page's injected property to itself.
    Component { id: settingsComponent; SettingsPage { appState: root.appState; invoke: root.invoke; appBridge: bridge; translator: sharedTranslator; kwinPluginDialog: kwinPlugin; capturePreview: root.capturePreview() } }
    Component {
        id: trainerComponent
        DetectorTrainerPage { appState: root.appState; appBridge: bridge; invoke: root.invoke }
    }
    MacroFiles { id: sharedMacroFiles; appState: root.appState; invoke: root.invoke; appBridge: bridge }
    BlockLibrary { id: sharedBlockLibrary; appState: root.appState; invoke: root.invoke; appBridge: bridge; macroFiles: sharedMacroFiles }

    // Frameless window: hairline outline and edge/corner resize grips.
    Rectangle {
        visible: root.customChrome && root.visibility !== Window.Maximized
        anchors.fill: parent; anchors.margins: root.shadowMargin
        color: "transparent"; radius: root.cornerRadius; border.color: Theme.border; z: 150
    }
    // The top edge belongs to the title bar between the corner grips.
    Repeater {
        model: root.customChrome && root.visibility === Window.Windowed ? [
            { e: Qt.BottomEdge, c: Qt.SizeVerCursor },
            { e: Qt.LeftEdge, c: Qt.SizeHorCursor }, { e: Qt.RightEdge, c: Qt.SizeHorCursor },
            { e: Qt.TopEdge | Qt.LeftEdge, c: Qt.SizeFDiagCursor }, { e: Qt.BottomEdge | Qt.RightEdge, c: Qt.SizeFDiagCursor },
            { e: Qt.TopEdge | Qt.RightEdge, c: Qt.SizeBDiagCursor }, { e: Qt.BottomEdge | Qt.LeftEdge, c: Qt.SizeBDiagCursor }
        ] : []
        delegate: MouseArea {
            required property var modelData
            readonly property int grip: 7
            readonly property bool edgeL: (modelData.e & Qt.LeftEdge) !== 0
            readonly property bool edgeR: (modelData.e & Qt.RightEdge) !== 0
            readonly property bool edgeT: (modelData.e & Qt.TopEdge) !== 0
            readonly property bool edgeB: (modelData.e & Qt.BottomEdge) !== 0
            readonly property bool corner: (edgeL || edgeR) && (edgeT || edgeB)
            z: 200; cursorShape: modelData.c
            x: edgeR ? root.width - root.shadowMargin - width : root.shadowMargin
            y: edgeB ? root.height - root.shadowMargin - height : root.shadowMargin
            width: (edgeL || edgeR) ? (corner && edgeB ? grip * 2 : grip) : root.width - 2 * root.shadowMargin
            height: (edgeT || edgeB) ? (corner ? grip * 2 : grip) : root.height - 2 * root.shadowMargin
            onPressed: root.startSystemResize(modelData.e)
        }
    }

}
