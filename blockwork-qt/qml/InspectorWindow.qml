import QtQuick
import QtQuick.Controls
import QtQuick.Window
import com.blockworked.Blockstitch 1.0

// Keep one reading until the next successful pick.
Window {
    id: root
    objectName: "inspectorWindow"
    title: "Blockwork inspector"
    width: 380; height: content.implicitHeight + 32
    minimumWidth: 320
    flags: Qt.Window | Qt.WindowStaysOnTopHint
    color: Theme.panel

    // daemonCall(command, args, done(result, error)).
    property var call: null
    property var reading: null
    property string errorText: ""
    readonly property alias picker: picker

    function startPick() {
        if (!call || picker.active) return;
        hide();
        picker.begin();
    }
    function restore() {
        show();
        raise();
        requestActivate();
    }
    ElementPickerOverlay {
        id: picker
        inspectMode: true
        call: root.call
        onPicked: result => {
            root.reading = result;
            root.errorText = "";
            root.restore();
        }
        onInspectionFailed: message => {
            root.errorText = message;
            root.restore();
        }
        onCanceled: root.restore()
    }

    function rounded(n) { return Math.round(n || 0); }
    function note(part) {
        const notes = reading ? reading.notes || [] : [];
        const hit = notes.find(n => n[0] === part);
        return hit ? hit[1] : "";
    }
    readonly property var rows: {
        const r = reading;
        if (!r) return [];
        const w = r.window, e = r.element;
        const out = [
            [qsTr("Mouse on screen"), rounded(r.x) + ", " + rounded(r.y)],
            [qsTr("Window"), w ? w.title : note("window") || qsTr("None")],
            [qsTr("App"), w ? w.app : ""],
            [qsTr("Process ID"), w && w.pid ? String(w.pid) : ""],
            [qsTr("Mouse in window"), w ? rounded(w.mouse_x) + ", " + rounded(w.mouse_y) : ""],
            [qsTr("Window position"), w ? rounded(w.x) + ", " + rounded(w.y) : ""],
            [qsTr("Window size"), w ? rounded(w.width) + " × " + rounded(w.height) : ""],
            [qsTr("Color"), r.color || note("color")],
            [qsTr("Element"), e && !e.window_only ? (e.name || qsTr("Unnamed %1").arg(e.role)) : note("element")],
            [qsTr("Element role"), e && !e.window_only ? e.role : ""]
        ];
        return out.filter(row => row[1] !== "");
    }

    TextEdit { id: clipboardHelper; visible: false }
    function copy(text) { clipboardHelper.text = text; clipboardHelper.selectAll(); clipboardHelper.copy(); clipboardHelper.text = ""; }

    Column {
        id: content
        x: 16; y: 16; width: parent.width - 32
        spacing: 8
        Row {
            width: parent.width
            spacing: 10
            StitchButton {
                id: pickButton
                objectName: "inspectorPick"
                iconName: "crosshair"
                text: root.reading ? qsTr("Pick again") : qsTr("Pick")
                primary: true
                onClicked: root.startPick()
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - pickButton.width - parent.spacing
                wrapMode: Text.WordWrap; color: Theme.textDim; font.pixelSize: 12
                text: root.reading ? qsTr("Pinned") : qsTr("Select a point on screen to inspect.")
            }
        }
        Text { visible: root.errorText.length > 0; width: parent.width; wrapMode: Text.WordWrap; color: Theme.danger; text: root.errorText }
        Repeater {
            model: root.rows
            delegate: Row {
                required property var modelData
                required property int index
                width: content.width
                spacing: 8
                Text { width: 120; text: modelData[0]; color: Theme.textDim; font.pixelSize: 12; anchors.verticalCenter: parent.verticalCenter }
                Rectangle {
                    visible: modelData[0] === qsTr("Color") && /^#/.test(modelData[1])
                    width: visible ? 14 : 0; height: 14; radius: 3; color: visible ? modelData[1] : "transparent"
                    border.color: Theme.border; anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                    objectName: "inspectorValue_" + index
                    width: parent.width - 120 - 16 - 30 - (modelData[0] === qsTr("Color") ? 22 : 0)
                    text: modelData[1]; color: Theme.text; font.pixelSize: 12; elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                }
                StitchButton {
                    width: 30; implicitHeight: 26; iconName: "copy"
                    Accessible.name: qsTr("Copy %1").arg(modelData[0])
                    onClicked: root.copy(modelData[1])
                }
            }
        }
    }
}
