import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import com.blockworked.Blockstitch 1.0
import com.blockworked.Blockwork 1.0

Item {
    id: root
    required property var appState
    required property var appBridge
    required property var invoke

    readonly property var trainer: appState.detector_trainer || ({})
    readonly property var armed: trainer.armed || null
    property var project: null
    property var windows: []
    property string sampleId: ""
    readonly property var sample: project?.samples.find(row => row.id === sampleId) || null
    property var boxes: []
    property int selectedBox: -1
    property string errorText: ""
    property string notice: ""
    property var installedModels: null
    property string model: ""
    property var replay: null
    readonly property var replayResult: replay?.samples.find(row => row.id === sampleId) || null
    property string request: ""
    property int loadedRevision: -1
    property bool ready: false
    readonly property int revision: trainer.revision ?? 0

    function call(command, args) {
        if (request) return;
        errorText = "";
        notice = "";
        request = command;
        appBridge.callCommand("trainer-" + command, command, JSON.stringify(args || {}));
    }

    function loadProject() {
        if (!ready || request || revision === loadedRevision) return;
        loadedRevision = revision;
        call("detector_project");
    }

    function selectSample(row) {
        sampleId = row?.id || "";
        boxes = row?.boxes.slice() || [];
        selectedBox = -1;
    }

    function shortcut(type) {
        return (appState.hotkey_bindings || []).find(binding => binding.action.type === type)?.combo_display || "";
    }

    function isBinding(type) {
        return appState.combo_capture?.action?.type === type;
    }

    function windowLabel(window) {
        return qsTr("%1 (%2) at %3, %4").arg(window.title || qsTr("Untitled")).arg(window.app)
            .arg(Math.round(window.x)).arg(Math.round(window.y));
    }

    function localPath(url) {
        const path = decodeURIComponent(url.toString());
        return Qt.platform.os === "windows" ? path.replace(/^file:\/\/\//, "") : path.replace(/^file:\/\//, "");
    }

    function imageUrl(path) {
        return (path.startsWith("/") ? "file://" : "file:///")
            + encodeURI(path.replace(/\\/g, "/")).replace(/#/g, "%23").replace(/\?/g, "%3F");
    }

    function splitName(split) {
        return split === "train" ? qsTr("training split") : split === "val" ? qsTr("validation split")
            : split === "test" ? qsTr("test split") : "";
    }

    function sampleStatus(row) {
        const status = row.review === "reviewed" ? qsTr("Reviewed") : row.review === "discarded"
            ? qsTr("Discarded") : row.intended_negative ? qsTr("Queued negative") : qsTr("Queued example");
        const split = row.review === "reviewed" ? splitName(project?.splits?.[row.session.id]) : "";
        return split ? qsTr("%1, %2").arg(status).arg(split) : status;
    }

    function percent(share) {
        return share === null || share === undefined ? qsTr("none") : qsTr("%1%").arg(Math.round(share * 100));
    }

    function replaySummary(report) {
        return qsTr("%1 hits, %2 misses and %3 false detections on %4 test examples. Recall %5, precision %6. Median %7 ms, slowest %8 ms.")
            .arg(report.hits).arg(report.misses).arg(report.false_detections).arg(report.samples.length)
            .arg(percent(report.recall)).arg(percent(report.precision))
            .arg(Math.round(report.median_ms)).arg(Math.round(report.slowest_ms));
    }

    function review(status) {
        call("detector_review_sample", { sampleId: sampleId, review: status, boxes: boxes });
    }

    function addBox(x1, y1, x2, y2) {
        if (!sample || !project?.labels[labelPicker.currentIndex] || picture.status !== Image.Ready) return;
        const scaleX = sample.width / imageArea.width;
        const scaleY = sample.height / imageArea.height;
        const left = Math.max(0, Math.floor(Math.min(x1, x2) * scaleX));
        const top = Math.max(0, Math.floor(Math.min(y1, y2) * scaleY));
        const right = Math.min(sample.width, Math.ceil(Math.max(x1, x2) * scaleX));
        const bottom = Math.min(sample.height, Math.ceil(Math.max(y1, y2) * scaleY));
        if (right <= left || bottom <= top) return;
        boxes = boxes.concat([{
            label: project.labels[labelPicker.currentIndex],
            x: left, y: top, width: right - left, height: bottom - top
        }]);
        selectedBox = boxes.length - 1;
    }

    Component.onCompleted: {
        ready = true;
        Qt.callLater(loadProject);
    }
    onRevisionChanged: loadProject()

    Connections {
        target: root.appBridge
        function onReplySerialChanged() {
            const command = root.request;
            if (!command || root.appBridge.replyKey !== "trainer-" + command) return;
            root.request = "";
            const error = root.appBridge.replyError;
            if (error) {
                root.errorText = error;
                return;
            }
            const reply = JSON.parse(root.appBridge.replyJson || "null");
            if (command === "detector_project") {
                const before = root.project?.path;
                if (before !== reply?.path) root.replay = null;
                root.project = reply;
                const rows = reply?.samples || [];
                if (before !== reply?.path || !root.sample)
                    root.selectSample(rows[0]);
            } else if (command === "detector_export_dataset") {
                root.notice = qsTr("Exported %1 training, %2 validation and %3 test images to %4.")
                    .arg(reply.images[0]).arg(reply.images[1]).arg(reply.images[2]).arg(reply.folder);
            } else if (command === "list_models") {
                root.installedModels = reply.filter(row => row.installed).map(row => row.id);
            } else if (command === "detector_replay") {
                root.replay = reply;
                const first = reply.samples.find(row => row.misses.length || row.false_detections.length) || reply.samples[0];
                const row = root.project?.samples.find(sample => sample.id === first?.id);
                if (row) root.selectSample(row);
            } else if (command === "detector_install_model") {
                root.notice = qsTr("Installed as %1. Pick it in the Observe window block's model list.").arg(reply);
                root.installedModels = (root.installedModels || []).concat([reply]).sort();
            } else if (command === "detector_windows") {
                root.windows = reply;
                windowPicker.currentIndex = reply.length ? 0 : -1;
                if (!reply.length) root.errorText = qsTr("No windows available. Open the target app and refresh.");
            }
            if (root.project && !root.installedModels && !root.request)
                root.call("list_models");
            root.loadProject();
        }
    }

    FileDialog {
        id: modelFile
        title: qsTr("Choose a detection model")
        nameFilters: [qsTr("ONNX models (*.onnx)")]
        onAccepted: root.model = root.localPath(selectedFile)
    }

    FolderDialog {
        id: folderPicker
        property var labels: null
        title: labels ? qsTr("Choose where to create the detector project") : qsTr("Open detector project folder")
        onAccepted: root.call("detector_open_project", { path: root.localPath(selectedFolder), labels: labels })
    }

    FolderDialog {
        id: exportPicker
        title: qsTr("Choose an empty folder for the dataset")
        onAccepted: root.call("detector_export_dataset", { path: root.localPath(selectedFolder) })
    }

    AppDialog {
        id: newProject
        title: qsTr("New detector project")
        standardButtons: Dialog.Ok | Dialog.Cancel
        ColumnLayout {
            width: 360
            Text { text: qsTr("Labels, separated by commas"); color: Theme.text }
            StitchTextField {
                id: labelsField
                Layout.fillWidth: true
                placeholderText: qsTr("Exit sign, door")
            }
        }
        onOpened: labelsField.forceActiveFocus()
        onAccepted: {
            folderPicker.labels = labelsField.text.split(",").map(label => label.trim()).filter(label => label.length);
            folderPicker.open();
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 52
            color: Theme.field
            border.color: Theme.borderSoft
            TitleBarDrag {
                anchors.fill: parent
                nativeButtons: macButtons
                interactiveItems: [backButton]
                windowButtons: titleButtons
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                Item { id: macButtons; visible: Qt.platform.os === "osx"; Layout.preferredWidth: 72 }
                StitchButton {
                    id: backButton
                    iconName: "arrow-left"
                    text: qsTr("Back")
                    onClicked: root.invoke("close_detector_trainer")
                }
                Text { text: qsTr("Detector trainer"); color: Theme.text; font.pixelSize: 17; font.weight: Font.Bold }
                Item { Layout.fillWidth: true }
                WindowControls { id: titleButtons; visible: Qt.platform.os !== "osx" }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 12
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                StitchButton {
                    text: qsTr("New project")
                    enabled: !root.armed && !root.request
                    onClicked: newProject.open()
                }
                StitchButton {
                    text: qsTr("Open project")
                    enabled: !root.armed && !root.request
                    onClicked: { folderPicker.labels = null; folderPicker.open(); }
                }
                StitchButton {
                    objectName: "trainerExport"
                    visible: !!root.project
                    iconName: "package"
                    text: qsTr("Export dataset")
                    enabled: !root.request && !root.trainer.busy
                    onClicked: exportPicker.open()
                }
                Text {
                    Layout.fillWidth: true
                    text: root.project?.path || ""
                    textFormat: Text.PlainText
                    elide: Text.ElideLeft
                    color: Theme.textDim
                    font.pixelSize: 13
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: !!root.project
                Repeater {
                    model: [
                        { type: "CaptureExample", title: qsTr("Capture example") },
                        { type: "CaptureNegative", title: qsTr("Capture negative") }
                    ]
                    delegate: StitchButton {
                        required property var modelData
                        Layout.fillWidth: true
                        enabled: !root.armed && !root.request
                        text: qsTr("%1 (%2)").arg(modelData.title).arg(root.isBinding(modelData.type)
                            ? qsTr("Press shortcut…") : root.shortcut(modelData.type) || qsTr("Set shortcut"))
                        onClicked: root.invoke("start_combo_capture", { action: { type: modelData.type } })
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: !!root.project
                StitchComboBox {
                    id: windowPicker
                    objectName: "trainerWindowPicker"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 100
                    enabled: !root.armed && root.windows.length > 0 && !root.request
                    model: root.windows.map(window => root.windowLabel(window))
                    displayText: root.armed
                        ? root.windowLabel(root.armed)
                        : currentIndex >= 0 ? currentText : qsTr("Choose a window")
                }
                StitchButton {
                    text: qsTr("Refresh windows")
                    enabled: !root.armed && !root.request
                    onClicked: root.call("detector_windows")
                }
                StitchButton {
                    objectName: "trainerArm"
                    text: root.armed ? qsTr("Disarm") : qsTr("Arm capture")
                    primary: !root.armed
                    enabled: !!root.armed || (!root.request && windowPicker.currentIndex >= 0
                        && !!root.shortcut("CaptureExample") && !root.appState.triggers_paused)
                    onClicked: {
                        if (root.armed)
                            root.invoke("detector_disarm");
                        else
                            root.call("detector_arm", { windowId: root.windows[windowPicker.currentIndex].id });
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: !!root.project
                StitchComboBox {
                    objectName: "trainerModelPicker"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 100
                    enabled: !root.request && !root.trainer.busy && (root.installedModels || []).length > 0
                    model: root.installedModels || []
                    displayText: root.model ? root.model.split(/[\\/]/).pop() : qsTr("Choose a model to test")
                    onActivated: index => root.model = root.installedModels[index]
                }
                StitchButton {
                    text: qsTr("Choose file")
                    enabled: !root.request && !root.trainer.busy
                    onClicked: modelFile.open()
                }
                Text { text: qsTr("Minimum score"); color: Theme.textDim; font.pixelSize: 13 }
                StitchTextField {
                    id: minScore
                    objectName: "trainerMinScore"
                    Layout.preferredWidth: 64
                    text: "0.25"
                    validator: DoubleValidator { bottom: 0; top: 1; decimals: 2; notation: DoubleValidator.StandardNotation }
                }
                StitchButton {
                    objectName: "trainerReplay"
                    iconName: "play"
                    text: root.trainer.busy && root.request === "detector_replay" ? qsTr("Replaying…") : qsTr("Replay test split")
                    enabled: !!root.model && minScore.acceptableInput && !root.request && !root.trainer.busy
                    onClicked: root.call("detector_replay", { model: root.model, minScore: Number(minScore.text) })
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: !!root.replay
                spacing: 4
                Text {
                    objectName: "trainerReplaySummary"
                    Layout.fillWidth: true
                    text: root.replay ? root.replaySummary(root.replay) : ""
                    color: Theme.text
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    font.pixelSize: 13
                }
                RowLayout {
                    Layout.fillWidth: true
                    Text {
                        Layout.fillWidth: true
                        text: root.replay?.passed
                            ? qsTr("Passes: at least 80% recall and precision on the test split.")
                            : qsTr("Doesn't pass yet: it needs at least 80% recall and precision on the test split to be installed.")
                        color: root.replay?.passed ? Theme.running : Theme.textDim
                        wrapMode: Text.WordWrap
                        font.pixelSize: 13
                    }
                    StitchTextField {
                        id: modelName
                        objectName: "trainerModelName"
                        visible: !!root.replay?.passed
                        Layout.preferredWidth: 180
                        placeholderText: qsTr("Model name")
                    }
                    StitchButton {
                        objectName: "trainerInstall"
                        visible: !!root.replay?.passed
                        iconName: "download"
                        text: qsTr("Install model")
                        enabled: modelName.text.trim().length > 0 && !root.request && !root.trainer.busy
                        onClicked: root.call("detector_install_model", { name: modelName.text.trim() })
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                visible: text.length > 0
                text: root.errorText || root.notice || (root.trainer.pending ? qsTr("Capturing…")
                    : root.trainer.feedback?.message || (root.armed
                        ? qsTr("Focus the armed window, then press a capture shortcut.")
                        : !root.project ? qsTr("Create or open a local project to collect and review examples.") : ""))
                color: root.errorText || root.trainer.feedback?.ok === false ? Theme.danger : Theme.textDim
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                font.pixelSize: 13
            }

            RowLayout {
                visible: !!root.project
                Layout.fillHeight: true
                Layout.fillWidth: true
                spacing: 8
                ListView {
                    id: examples
                    objectName: "trainerExamples"
                    Layout.preferredWidth: 190
                    Layout.fillHeight: true
                    clip: true
                    spacing: 4
                    model: root.project?.samples || []
                    ScrollBar.vertical: ScrollBar {}
                    delegate: ItemDelegate {
                        required property var modelData
                        width: ListView.view.width
                        highlighted: modelData.id === root.sampleId
                        contentItem: Column {
                            Text {
                                width: parent.width
                                text: modelData.session.window.title || modelData.session.window.app
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Theme.text
                            }
                            Text {
                                width: parent.width
                                text: root.sampleStatus(modelData)
                                elide: Text.ElideRight
                                color: Theme.textDim
                                font.pixelSize: 12
                            }
                        }
                        onClicked: root.selectSample(modelData)
                    }
                    Text {
                        visible: examples.count === 0
                        text: qsTr("No captured examples")
                        color: Theme.textDim
                        font.pixelSize: 13
                    }
                }

                ColumnLayout {
                    visible: !!root.sample
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Item {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        Rectangle { anchors.fill: parent; color: Theme.canvas; border.color: Theme.borderSoft }
                        Image {
                            id: picture
                            objectName: "trainerPicture"
                            anchors.fill: parent
                            anchors.margins: 2
                            fillMode: Image.PreserveAspectFit
                            asynchronous: true
                            cache: false
                            source: root.sample ? root.imageUrl(root.sample.image_path) : ""
                        }
                        Text {
                            anchors.centerIn: parent
                            visible: picture.status === Image.Error
                            text: qsTr("The example image could not be opened.")
                            color: Theme.danger
                        }
                        Item {
                            id: imageArea
                            anchors.centerIn: picture
                            width: picture.paintedWidth
                            height: picture.paintedHeight
                            visible: picture.status === Image.Ready && !!root.sample
                            Repeater {
                                model: imageArea.visible ? root.boxes : []
                                delegate: Rectangle {
                                    id: box
                                    required property int index
                                    required property var modelData
                                    x: modelData.x * imageArea.width / root.sample.width
                                    y: modelData.y * imageArea.height / root.sample.height
                                    width: modelData.width * imageArea.width / root.sample.width
                                    height: modelData.height * imageArea.height / root.sample.height
                                    color: "transparent"
                                    border.color: index === root.selectedBox ? Theme.accent : Theme.text
                                    border.width: 2
                                    Text {
                                        anchors.left: parent.left
                                        anchors.bottom: parent.top
                                        color: Theme.text
                                        style: Text.Outline
                                        styleColor: Theme.window
                                        textFormat: Text.PlainText
                                        text: box.modelData.label
                                    }
                                }
                            }
                            Repeater {
                                model: imageArea.visible && root.replayResult ? [].concat(
                                    root.replayResult.hits.map(box => ({ box, color: Theme.running })),
                                    root.replayResult.false_detections.map(box => ({ box, color: Theme.danger })),
                                    root.replayResult.misses.map(box => ({ box, color: Theme.warning }))) : []
                                delegate: Rectangle {
                                    required property var modelData
                                    x: modelData.box.x * imageArea.width / root.sample.width
                                    y: modelData.box.y * imageArea.height / root.sample.height
                                    width: modelData.box.width * imageArea.width / root.sample.width
                                    height: modelData.box.height * imageArea.height / root.sample.height
                                    color: "transparent"
                                    border.color: modelData.color
                                    border.width: 1
                                }
                            }
                            MouseArea {
                                id: draw
                                objectName: "trainerDrawBoxes"
                                enabled: root.request !== "detector_review_sample"
                                anchors.fill: parent
                                cursorShape: Qt.CrossCursor
                                property real startX
                                property real startY
                                onPressed: mouse => { startX = mouse.x; startY = mouse.y; }
                                onReleased: mouse => {
                                    if (Math.abs(mouse.x - startX) >= 3 && Math.abs(mouse.y - startY) >= 3) {
                                        root.addBox(startX, startY, mouse.x, mouse.y);
                                    } else {
                                        const x = mouse.x * root.sample.width / width;
                                        const y = mouse.y * root.sample.height / height;
                                        root.selectedBox = -1;
                                        for (let i = root.boxes.length - 1; i >= 0; --i) {
                                            const box = root.boxes[i];
                                            if (x >= box.x && x < box.x + box.width && y >= box.y && y < box.y + box.height) {
                                                root.selectedBox = i;
                                                break;
                                            }
                                        }
                                    }
                                }
                                Rectangle {
                                    visible: draw.pressed
                                    x: Math.max(0, Math.min(draw.startX, draw.mouseX))
                                    y: Math.max(0, Math.min(draw.startY, draw.mouseY))
                                    width: Math.min(draw.width, Math.max(draw.startX, draw.mouseX)) - x
                                    height: Math.min(draw.height, Math.max(draw.startY, draw.mouseY)) - y
                                    color: "transparent"
                                    border.color: Theme.accent
                                }
                            }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        StitchComboBox {
                            id: labelPicker
                            Layout.fillWidth: true
                            Layout.minimumWidth: 50
                            model: root.project?.labels || []
                        }
                        StitchButton {
                            text: qsTr("Remove box")
                            enabled: root.selectedBox >= 0 && root.request !== "detector_review_sample"
                            onClicked: {
                                root.boxes = root.boxes.filter((_, i) => i !== root.selectedBox);
                                root.selectedBox = -1;
                            }
                        }
                        StitchButton { text: qsTr("Discard"); enabled: !root.request; onClicked: root.review("discarded") }
                        StitchButton {
                            objectName: "trainerApprove"
                            text: qsTr("Approve")
                            primary: true
                            enabled: !root.request && picture.status === Image.Ready
                                && (!!root.sample?.intended_negative || root.boxes.length > 0)
                            onClicked: root.review("reviewed")
                        }
                    }
                    Text {
                        objectName: "trainerSampleReplay"
                        Layout.fillWidth: true
                        visible: !!root.replayResult
                        text: root.replayResult ? qsTr("Replay: %1 hits (green), %2 misses (yellow), %3 false detections (red), %4 ms.")
                            .arg(root.replayResult.hits.length).arg(root.replayResult.misses.length)
                            .arg(root.replayResult.false_detections.length).arg(Math.round(root.replayResult.latency_ms)) : ""
                        color: Theme.textDim
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                    }
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Choose a label, then drag over the object. Click a box to select it.")
                        color: Theme.textDim
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                    }
                }
            }
        }
    }
}
