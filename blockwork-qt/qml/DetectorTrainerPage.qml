import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import com.blockworked.Blockstitch 1.0
import com.blockworked.Blockwork 1.0

// Collects screenshots of a window, labels them in a review queue, then
// exports a dataset and tests trained models on the held-out split.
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
    property int labelIndex: 0
    property string errorText: ""
    property string notice: ""
    property var installedModels: null
    property string model: ""
    property var replay: null
    readonly property var replayResult: replay?.samples.find(row => row.id === sampleId) || null
    property string request: ""
    property var pendingReview: null
    property int loadedRevision: -1
    property bool ready: false
    readonly property int revision: trainer.revision ?? 0

    // The project list shown when no project is open.
    property var projectEntries: []
    property string projectsFolder: ""
    property bool projectsLoaded: false
    property bool projectsPending: false
    property var projectMenuTarget: null

    // Review history, cleared when another project opens.
    property var training: null
    readonly property bool trainingRunning: !!(training && training.job && training.job.running)
    property bool trainingPolling: false
    property string trainModelNotice: ""
    property string trainModelError: ""
    property var undoStack: []
    property var redoStack: []
    property var pendingRestore: null
    property string revealId: ""
    readonly property bool canUndo: !request && undoStack.length > 0
    readonly property bool canRedo: !request && redoStack.length > 0

    // "queued", "reviewed" or "discarded"
    property string filter: "queued"
    readonly property var allSamples: project?.samples || []
    property int reviewOrder: 0
    readonly property var shown: {
        const rows = allSamples.filter(row => row.review === filter);
        if (reviewOrder === 0) return rows;
        const negativeFirst = reviewOrder === 2;
        return rows.sort((a, b) => Number(b.intended_negative === negativeFirst)
            - Number(a.intended_negative === negativeFirst));
    }
    readonly property int shownIndex: shown.findIndex(row => row.id === sampleId)
    function count(review) { return allSamples.filter(row => row.review === review).length; }

    function nextStepText() {
        const queued = root.count("queued");
        if (queued === 1) return qsTr("1 example left to review. Approve it with the object boxed, or discard it.");
        if (queued > 1) return qsTr("%1 examples left to review. Approve the ones with the object boxed, discard the rest.").arg(queued);
        if (!root.count("reviewed")) return qsTr("Approve examples with a box around each object, or negatives without boxes, to build the dataset.");
        const reviewed = root.count("reviewed");
        if (reviewed < 3) return qsTr("Approve at least three examples so the dataset can have training, validation and test images. You have %1.").arg(reviewed);
        return qsTr("Train a detector from your approved examples. Blockwork tests it before installing it.");
    }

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

    function loadProjects() {
        if (!ready || request) {
            projectsPending = true;
            return;
        }
        projectsPending = false;
        call("detector_projects");
    }

    function openProject(row) {
        if (request || !row || row.error) return;
        call("detector_open_project", { path: row.path });
    }

    function openProjectsFolder() {
        if (request || !projectsFolder) return;
        call("detector_open_projects_folder");
    }

    function projectTitle(row) {
        return row.title || row.name || qsTr("Detector project");
    }

    function projectStatus(row) {
        if (row.error) return row.error;
        if (!row.samples) return qsTr("No examples yet");
        return row.samples === 1 ? qsTr("1 example, %1 approved").arg(row.reviewed)
            : qsTr("%1 examples, %2 approved").arg(row.samples).arg(row.reviewed);
    }

    function projectWhen(row) {
        return row.modified ? qsTr("Edited %1").arg(Qt.formatDateTime(new Date(row.modified), Locale.ShortFormat)) : "";
    }

    function projectWhere(row) {
        if (!row.path) return "";
        return root.projectsFolder && row.path.startsWith(root.projectsFolder + "/")
            && row.path !== root.projectsFolder + "/" + row.name ? row.path : "";
    }

    function projectMeta(row) {
        return [root.projectWhen(row), root.projectWhere(row)].filter(part => part).join("   ");
    }

    function selectSample(row) {
        sampleId = row?.id || "";
        boxes = row?.boxes.slice() || [];
        selectedBox = -1;
    }

    function setReviewOrder(order) {
        reviewOrder = order;
        selectSample(shown[0]);
    }

    function step(delta) {
        if (!shown.length) return;
        const at = shownIndex < 0 ? 0 : Math.max(0, Math.min(shown.length - 1, shownIndex + delta));
        selectSample(shown[at]);
    }

    function showFilter(review) {
        filter = review;
        if (!sample || sample.review !== review) selectSample(shown[0]);
    }

    function shortcut(type) {
        return (appState.hotkey_bindings || []).find(binding => binding.action.type === type)?.combo_display || "";
    }

    function isBinding(type) {
        return appState.combo_capture?.action?.type === type;
    }

    function windowLabel(window) {
        const title = window.title || qsTr("Untitled");
        return window.app && window.app !== title ? qsTr("%1 - %2").arg(title).arg(window.app) : title;
    }

    function localPath(url) {
        const path = decodeURIComponent(url.toString());
        return Qt.platform.os === "windows" ? path.replace(/^file:\/\/\//, "") : path.replace(/^file:\/\//, "");
    }

    function imageUrl(path) {
        return (path.startsWith("/") ? "file://" : "file:///")
            + encodeURI(path.replace(/\\/g, "/")).replace(/#/g, "%23").replace(/\?/g, "%3F");
    }

    function sampleStatus(row) {
        return row.review === "reviewed" ? qsTr("Reviewed") : row.review === "discarded"
            ? qsTr("Discarded") : row.intended_negative ? qsTr("Queued negative") : qsTr("Queued example");
    }

    function sampleTitle(row) {
        const kind = row.intended_negative ? qsTr("Negative") : row.boxes.length
            ? (row.boxes.length === 1 ? qsTr("1 box") : qsTr("%1 boxes").arg(row.boxes.length)) : qsTr("Example");
        const time = row.captured_at ? Qt.formatTime(new Date(row.captured_at), Locale.ShortFormat) : "";
        return time ? qsTr("%1, %2").arg(kind).arg(time) : kind;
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

    readonly property bool canApprove: !request && !!sample && picture.status === Image.Ready

    function review(status) {
        if (request || !sample) return;
        if (status === "reviewed" && !sample.intended_negative && !boxes.length) {
            errorText = qsTr("Draw a box around the object before approving this example.");
            return;
        }
        const entry = {
            id: sampleId,
            before: { review: sample.review, boxes: sample.boxes.slice() },
            after: { review: status, boxes: boxes.slice() }
        };
        undoStack = undoStack.concat([entry]);
        redoStack = [];
        pendingReview = { id: sampleId, status: status };
        call("detector_review_sample", { sampleId: sampleId, review: status, boxes: boxes });
    }

    function restoreReview(entry, state, direction) {
        if (request) return;
        pendingRestore = { entry: entry, direction: direction };
        filter = state.review;
        call("detector_review_sample", { sampleId: entry.id, review: state.review, boxes: state.boxes });
    }

    function undoReview() {
        if (!canUndo) return;
        const entry = undoStack[undoStack.length - 1];
        restoreReview(entry, entry.before, "undo");
    }

    function redoReview() {
        if (!canRedo) return;
        const entry = redoStack[redoStack.length - 1];
        restoreReview(entry, entry.after, "redo");
    }

    function askRename(row) {
        if (!row) return;
        renameProject.project = row;
        renameProject.open();
    }

    function openTraining() {
        trainModel.open();
    }

    function pollTraining() {
        if (trainingPolling) return;
        trainingPolling = true;
        appBridge.callCommand("trainer-training-status", "detector_training_status", "{}");
    }

    function formatBytes(bytes) {
        const value = Number(bytes) || 0;
        if (!value) return "";
        const units = ["B", "KB", "MB", "GB"];
        let size = value;
        let unit = 0;
        while (size >= 1024 && unit < units.length - 1) {
            size /= 1024;
            unit += 1;
        }
        return (size >= 100 ? size.toFixed(0) : size.toFixed(1)) + " " + units[unit];
    }

    function showDatasetFolder() {
        if (request) return;
        call("detector_show_dataset_folder");
    }

    function askDelete(row) {
        if (!row) return;
        deleteProject.project = row;
        deleteProject.open();
    }

    function removeSelectedBox() {
        if (selectedBox < 0) return;
        boxes = boxes.filter((_, i) => i !== selectedBox);
        selectedBox = -1;
    }

    function addBox(x1, y1, x2, y2) {
        const label = project?.labels[labelIndex];
        if (!sample || !label || picture.status !== Image.Ready) return;
        const scaleX = sample.width / imageArea.width;
        const scaleY = sample.height / imageArea.height;
        const left = Math.max(0, Math.floor(Math.min(x1, x2) * scaleX));
        const top = Math.max(0, Math.floor(Math.min(y1, y2) * scaleY));
        const right = Math.min(sample.width, Math.ceil(Math.max(x1, x2) * scaleX));
        const bottom = Math.min(sample.height, Math.ceil(Math.max(y1, y2) * scaleY));
        if (right <= left || bottom <= top) return;
        errorText = "";
        boxes = boxes.concat([{ label: label, x: left, y: top, width: right - left, height: bottom - top }]);
        selectedBox = boxes.length - 1;
    }

    function openModelTest() {
        if (!installedModels) call("list_models");
        modelTest.open();
    }

    function showReplayExamples() {
        const rows = replay?.samples || [];
        const first = rows.find(row => row.misses.length || row.false_detections.length) || rows[0];
        filter = "reviewed";
        const row = allSamples.find(sample => sample.id === first?.id);
        if (row) selectSample(row);
    }

    Component.onCompleted: {
        ready = true;
        Qt.callLater(loadProject);
        Qt.callLater(pollTraining);
    }
    onRevisionChanged: loadProject()

    Connections {
        target: root.appBridge
        function onReplySerialChanged() {
            if (root.appBridge.replyKey === "trainer-training-status") {
                root.trainingPolling = false;
                if (root.appBridge.replyError) {
                    root.trainModelError = root.appBridge.replyError;
                    return;
                }
                const status = JSON.parse(root.appBridge.replyJson || "null");
                const installed = status?.job?.installed_model;
                if (installed && root.installedModels && !root.installedModels.includes(installed)) {
                    root.installedModels = root.installedModels.concat([installed]).sort();
                }
                root.training = status;
                return;
            }
            const command = root.request;
            if (!command || root.appBridge.replyKey !== "trainer-" + command) return;
            root.request = "";
            const error = root.appBridge.replyError;
            if (error) {
                if (root.pendingReview) root.undoStack = root.undoStack.slice(0, -1);
                root.pendingReview = null;
                root.pendingRestore = null;
                root.errorText = error;
                if (command.startsWith("detector_training_") || command === "detector_train_model"
                        || command === "detector_show_dataset_folder") {
                    root.trainModelError = error;
                }
                return;
            }
            const reply = JSON.parse(root.appBridge.replyJson || "null");
            if (command === "detector_project") {
                const before = root.project?.path;
                if (before !== reply?.path) {
                    root.replay = null;
                    trainModel.configuring = false;
                    root.undoStack = [];
                    root.redoStack = [];
                }
                root.project = reply;
                if (root.labelIndex >= (reply?.labels.length || 0)) root.labelIndex = 0;
                if (before !== reply?.path) {
                    const queued = root.count("queued");
                    root.filter = queued || !root.allSamples.length ? "queued"
                        : root.count("reviewed") ? "reviewed" : "discarded";
                    root.selectSample(root.shown[0]);
                } else if (!root.sample && root.shown.length) {
                    root.selectSample(root.shown[0]);
                }
                if (root.revealId) {
                    const row = root.allSamples.find(sample => sample.id === root.revealId);
                    if (row) {
                        root.filter = row.review;
                        root.selectSample(row);
                    }
                    root.revealId = "";
                }
                if (reply && before !== reply.path) Qt.callLater(() => root.call("detector_windows"));
                root.loadProjects();
            } else if (command === "detector_projects") {
                root.projectsFolder = reply?.folder || "";
                root.projectEntries = reply?.projects || [];
                root.projectsLoaded = true;
            } else if (command === "detector_review_sample") {
                if (root.pendingRestore) {
                    const restore = root.pendingRestore;
                    root.pendingRestore = null;
                    if (restore.direction === "undo") {
                        root.undoStack = root.undoStack.slice(0, -1);
                        root.redoStack = root.redoStack.concat([restore.entry]);
                        root.filter = restore.entry.before.review;
                    } else {
                        root.redoStack = root.redoStack.slice(0, -1);
                        root.undoStack = root.undoStack.concat([restore.entry]);
                        root.filter = restore.entry.after.review;
                    }
                    root.revealId = restore.entry.id;
                } else {
                    const review = root.pendingReview;
                    root.pendingReview = null;
                    if (review && review.id === root.sampleId && review.status !== root.filter) {
                        // The refreshed list may already have dropped the reviewed
                        // example, so find its place in whatever list is current.
                        const at = root.shown.findIndex(row => row.id === review.id);
                        const rest = root.shown.filter(row => row.id !== review.id);
                        if (rest.length) {
                            root.selectSample(rest[Math.min(Math.max(at, 0), rest.length - 1)]);
                        } else {
                            root.selectSample(null);
                        }
                    }
                }
            } else if (command === "detector_export_dataset") {
                root.notice = qsTr("Exported %1 training, %2 validation and %3 test images to %4.")
                    .arg(reply.images[0]).arg(reply.images[1]).arg(reply.images[2]).arg(reply.folder);
            } else if (command === "list_models") {
                root.installedModels = reply.filter(row => row.installed).map(row => row.id);
            } else if (command === "detector_replay") {
                root.replay = reply;
            } else if (command === "detector_install_model") {
                root.notice = qsTr("Installed as %1. Pick it in the Observe window block's model list.").arg(reply);
                root.installedModels = (root.installedModels || []).concat([reply]).sort();
            } else if (command === "detector_rename_label") {
                root.revealId = root.sampleId;
            } else if (command === "detector_rename_project" || command === "detector_delete_project") {
                root.loadProjects();
            } else if (command === "detector_training_remove") {
                root.trainModelNotice = reply && reply > 0
                    ? qsTr("Removed the training files and freed %1.").arg(root.formatBytes(reply))
                    : qsTr("Training files were already removed.");
            } else if (command === "detector_preview_window") {
                regionDialog.openFor(reply);
            } else if (command === "detector_windows") {
                root.windows = reply;
                windowPicker.currentIndex = reply.length ? 0 : -1;
                if (!reply.length) root.errorText = qsTr("No other windows are open. Open the app you want to capture, then refresh.");
            }
            const trainingCommand = command === "detector_training_setup"
                || command === "detector_training_cancel"
                || command === "detector_train_model"
                || command === "detector_training_remove";
            if (trainingCommand) {
                root.trainModelError = "";
                root.pollTraining();
            }
            if (command !== "detector_project") root.loadProject();
            if (root.projectsPending) root.loadProjects();
        }
    }

    readonly property bool typing: Window.activeFocusItem && Window.activeFocusItem.hasOwnProperty("cursorPosition")
    // Review keys, off while typing in a field or while a dialog is open.
    readonly property bool keysEnabled: visible && !!sample && !newProject.visible && !modelTest.visible && !trainModel.visible && !root.typing
    Shortcut {
        sequences: [StandardKey.Undo]
        enabled: root.visible && !root.typing && !renameProject.opened && !deleteProject.opened && root.canUndo
        onActivated: root.undoReview()
    }
    Shortcut {
        sequences: [StandardKey.Redo]
        enabled: root.visible && !root.typing && !renameProject.opened && !deleteProject.opened && root.canRedo
        onActivated: root.redoReview()
    }
    Shortcut { sequences: ["Return", "Enter", "A"]; enabled: root.keysEnabled && root.canApprove; onActivated: root.review("reviewed") }
    Shortcut { sequences: ["X", "Delete"]; enabled: root.keysEnabled && !root.request; onActivated: root.review("discarded") }
    Shortcut { sequence: "Backspace"; enabled: root.keysEnabled; onActivated: root.removeSelectedBox() }
    Shortcut { sequences: ["Right", "D"]; enabled: root.keysEnabled; onActivated: root.step(1) }
    Shortcut { sequences: ["Left", "S"]; enabled: root.keysEnabled; onActivated: root.step(-1) }
    Repeater {
        model: Math.min(9, root.project?.labels.length || 0)
        delegate: Item {
            required property int index
            Shortcut { sequence: String(index + 1); enabled: root.keysEnabled; onActivated: root.labelIndex = index }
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
        onAccepted: {
            if (labels) newProject.close();
            root.call("detector_open_project", { path: root.localPath(selectedFolder), labels: labels });
        }
    }

    StitchMenu {
        id: projectActions
        implicitWidth: 220
        StitchMenuItem {
            objectName: "trainerProjectRename"
            iconName: "pencil"
            text: qsTr("Rename...")
            onTriggered: root.askRename(root.projectMenuTarget)
        }
        StitchMenuItem {
            objectName: "trainerProjectReveal"
            iconName: "folder"
            text: qsTr("Open file location")
            onTriggered: if (root.projectMenuTarget) root.call("detector_show_project_folder", { path: root.projectMenuTarget.path })
        }
        MenuSeparator {}
        StitchMenuItem {
            objectName: "trainerProjectDelete"
            iconName: "trash"
            text: qsTr("Delete...")
            onTriggered: root.askDelete(root.projectMenuTarget)
        }
    }

    AppDialog {
        id: regionDialog
        objectName: "trainerRegionDialog"
        title: qsTr("Capture region")
        preferredWidth: 688
        standardButtons: Dialog.Ok | Dialog.Cancel
        acceptText: qsTr("Use region")

        property var preview: null
        property rect selection: Qt.rect(0, 0, 0, 0)
        readonly property bool canSave: selection.width >= 1 && selection.height >= 1

        function openFor(frame) {
            preview = frame;
            const current = root.project?.capture_region;
            selection = current ? Qt.rect(current.x, current.y, current.width, current.height)
                : Qt.rect(0, 0, 0, 0);
            if (selection.x + selection.width > frame.width || selection.y + selection.height > frame.height)
                selection = Qt.rect(0, 0, 0, 0);
            open();
        }

        onOpened: standardButton(Dialog.Ok).enabled = Qt.binding(() => regionDialog.canSave)
        onAccepted: {
            if (!canSave) return;
            const r = selection;
            root.call("detector_set_capture_region", { region: { x: r.x, y: r.y, width: r.width, height: r.height } });
        }
        onClosed: preview = null

        contentItem: ColumnLayout {
            spacing: 10
            Text {
                Layout.fillWidth: true
                text: qsTr("Drag around the part of the window where the object appears.")
                color: Theme.textDim
                wrapMode: Text.WordWrap
                font.pixelSize: 13
            }
            Image {
                id: regionPreview
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(80, Math.min(360, root.height - 180))
                source: regionDialog.preview?.image ?? ""
                fillMode: Image.PreserveAspectFit
                cache: false
                Item {
                    id: regionImageArea
                    anchors.centerIn: parent
                    width: regionPreview.paintedWidth
                    height: regionPreview.paintedHeight
                    visible: regionPreview.status === Image.Ready
                    readonly property real scaleX: width / (regionDialog.preview?.width || 1)
                    readonly property real scaleY: height / (regionDialog.preview?.height || 1)
                    Rectangle {
                        visible: regionDialog.canSave
                        x: regionDialog.selection.x * regionImageArea.scaleX
                        y: regionDialog.selection.y * regionImageArea.scaleY
                        width: regionDialog.selection.width * regionImageArea.scaleX
                        height: regionDialog.selection.height * regionImageArea.scaleY
                        color: "transparent"
                        border.width: 2
                        border.color: Theme.accent
                    }
                    MouseArea {
                        objectName: "trainerRegionImage"
                        anchors.fill: parent
                        cursorShape: Qt.CrossCursor
                        property point start: Qt.point(0, 0)
                        function select(px, py) {
                            const frame = regionDialog.preview;
                            const x = Math.min(frame.width, Math.max(0, px / regionImageArea.scaleX));
                            const y = Math.min(frame.height, Math.max(0, py / regionImageArea.scaleY));
                            const left = Math.floor(Math.min(start.x, x));
                            const top = Math.floor(Math.min(start.y, y));
                            const right = Math.min(frame.width, Math.ceil(Math.max(start.x, x)));
                            const bottom = Math.min(frame.height, Math.ceil(Math.max(start.y, y)));
                            regionDialog.selection = Qt.rect(left, top, right - left, bottom - top);
                        }
                        onPressed: mouse => {
                            start = Qt.point(mouse.x / regionImageArea.scaleX, mouse.y / regionImageArea.scaleY);
                            regionDialog.selection = Qt.rect(0, 0, 0, 0);
                        }
                        onPositionChanged: mouse => { if (pressed) select(mouse.x, mouse.y); }
                        onReleased: mouse => {
                            if (Math.abs(mouse.x - start.x * regionImageArea.scaleX) >= 3
                                    && Math.abs(mouse.y - start.y * regionImageArea.scaleY) >= 3)
                                select(mouse.x, mouse.y);
                            else
                                regionDialog.selection = Qt.rect(0, 0, 0, 0);
                        }
                    }
                }
            }
        }
    }

    AppDialog {
        id: renameProject
        objectName: "trainerRenameProject"
        property var project: null
        title: qsTr("Rename detector project")
        acceptText: qsTr("Rename")
        standardButtons: Dialog.Ok | Dialog.Cancel
        preferredWidth: 424
        contentItem: Column {
            spacing: 8
            Text {
                width: parent.width
                text: qsTr("Pick a short name so the project is easy to spot in the list.")
                color: Theme.textDim
                font.pixelSize: 13
                wrapMode: Text.WordWrap
            }
            StitchTextField {
                id: renameField
                objectName: "trainerRenameField"
                width: parent.width
                placeholderText: qsTr("Exit signs")
                onAccepted: if (text.trim()) renameProject.accept()
            }
        }
        onOpened: {
            renameField.text = renameProject.project ? root.projectTitle(renameProject.project) : "";
            standardButton(Dialog.Ok).enabled = Qt.binding(() => renameField.text.trim().length > 0);
            renameField.forceActiveFocus();
        }
        onAccepted: if (project) root.call("detector_rename_project", { path: project.path, name: renameField.text.trim() })
    }

    AppDialog {
        id: labelRename
        objectName: "trainerRenameLabelDialog"
        property string from: ""
        readonly property string target: labelField.text.trim()
        readonly property bool valid: target.length > 0 && target !== from
            && !(root.project?.labels || []).some(label => label !== from && label === target)
        title: qsTr("Rename label")
        acceptText: qsTr("Rename")
        standardButtons: Dialog.Ok | Dialog.Cancel
        preferredWidth: 424
        contentItem: Column {
            spacing: 8
            Text {
                width: parent.width
                text: qsTr("Boxes using this label change too. The project keeps its examples.")
                color: Theme.textDim
                font.pixelSize: 13
                wrapMode: Text.WordWrap
            }
            StitchComboBox {
                id: labelPicker
                objectName: "trainerRenameLabelPicker"
                width: parent.width
                model: root.project?.labels || []
                enabled: (root.project?.labels || []).length > 1
                onActivated: {
                    labelRename.from = currentText;
                    labelField.text = currentText;
                }
            }
            StitchTextField {
                id: labelField
                objectName: "trainerRenameLabelField"
                width: parent.width
                placeholderText: qsTr("Door")
                onAccepted: if (labelRename.valid) labelRename.accept()
            }
        }
        function openFor(label) {
            const labels = root.project?.labels || [];
            const index = Math.max(0, labels.indexOf(label));
            from = labels[index] || "";
            labelPicker.currentIndex = labels.length ? index : -1;
            labelField.text = from;
            open();
        }
        onOpened: {
            standardButton(Dialog.Ok).enabled = Qt.binding(() => labelRename.valid);
            labelField.forceActiveFocus();
            labelField.selectAll();
        }
        onAccepted: root.call("detector_rename_label", { from: from, to: target })
    }

    AppDialog {
        id: deleteProject
        objectName: "trainerDeleteProject"
        property var project: null
        title: qsTr("Delete detector project?")
        acceptText: qsTr("Delete")
        standardButtons: Dialog.Ok | Dialog.Cancel
        preferredWidth: 424
        contentItem: Text {
            color: Theme.text
            font.pixelSize: 14
            wrapMode: Text.WordWrap
            text: deleteProject.project
                ? qsTr("Delete %1 and its examples? This cannot be undone, but other files in the folder stay.").arg(root.projectTitle(deleteProject.project))
                : ""
        }
        onAccepted: if (project) root.call("detector_delete_project", { path: project.path })
    }

    AppDialog {
        id: trainModel
        objectName: "trainerTrainModel"
        readonly property var job: root.training?.job
        readonly property bool busy: !!job?.running
        readonly property bool ready: !!root.training?.ready
        readonly property bool installed: !!root.training?.installed
        readonly property bool awaitingStatus: !root.training && !root.trainModelError
        readonly property bool sameProject: !job?.project || job.project === root.project?.path
        property bool configuring: false
        readonly property bool finished: sameProject && !!job?.done && !!job?.model && !configuring
        readonly property bool stopped: sameProject && !!job?.cancelled && !busy && !configuring
        readonly property bool failed: sameProject && !busy && !!job?.error && !job?.cancelled && !configuring
        readonly property bool working: busy || awaitingStatus
            || root.request === "detector_train_model" || root.request === "detector_training_setup"
        readonly property real progress: job?.progress ?? -1
        readonly property string stage: job?.stage || ""
        readonly property string installedName: job?.installed_model || ""
        readonly property var report: finished ? job.report : null

        title: working ? qsTr("Detector training")
            : finished ? qsTr("Training results")
            : ready ? qsTr("Train a detector model") : qsTr("Set up detector training")
        preferredWidth: 520
        onOpened: {
            root.trainModelNotice = "";
            root.trainModelError = "";
            root.pollTraining();
        }

        contentItem: Flickable {
            implicitHeight: Math.min(trainingBody.implicitHeight, Math.max(120, (trainModel.parent?.height || 620) - 146))
            contentWidth: width
            contentHeight: trainingBody.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            onContentHeightChanged: contentY = 0
            ScrollBar.vertical: ScrollBar {}

            ColumnLayout {
                id: trainingBody
                width: parent.width
                spacing: 12

                Text {
                    Layout.fillWidth: true
                    visible: !trainModel.busy && (trainModel.stopped || trainModel.failed || !!root.trainModelError)
                    color: trainModel.stopped && !root.trainModelError ? Theme.textDim : Theme.danger
                    font.pixelSize: 13
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    text: root.trainModelError || (trainModel.stopped ? qsTr("Training stopped.") : trainModel.job?.error || "")
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    visible: !trainModel.working && !trainModel.ready && !trainModel.finished
                    spacing: 8

                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Blockwork needs Python 3 to train detectors on this computer.")
                        color: Theme.text
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Setup downloads about 1 GB, including PyTorch and Ultralytics, into Blockwork’s own Python environment. The first run with each base model also downloads its weights.")
                        color: Theme.textDim
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    visible: !trainModel.working && trainModel.ready && !trainModel.finished
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Text {
                            Layout.fillWidth: true
                            readonly property int approved: root.count("reviewed")
                            text: approved === 1 ? qsTr("1 approved example") : qsTr("%1 approved examples").arg(approved)
                            color: Theme.text
                            font.pixelSize: 13
                            wrapMode: Text.WordWrap
                        }
                        StitchButton {
                            objectName: "trainerShowDataset"
                            flat: true
                            iconName: "folder-open"
                            text: qsTr("Show dataset folder")
                            implicitHeight: 32
                            enabled: !root.request && !root.trainingPolling
                            onClicked: root.showDatasetFolder()
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Text { text: qsTr("Base model"); color: Theme.text; font.pixelSize: 13 }
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("YOLOv8 starts from pretrained weights and learns your project’s labels. Larger models can be more accurate and take longer to train and run.")
                                color: Theme.textDim
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                            }
                        }
                        StitchComboBox {
                            id: trainBase
                            objectName: "trainerTrainBase"
                            Accessible.name: qsTr("Base model")
                            Layout.preferredWidth: 154
                            textRole: "label"
                            valueRole: "file"
                            model: [
                                { label: qsTr("Nano (fastest)"), file: "yolov8n.pt" },
                                { label: qsTr("Small"), file: "yolov8s.pt" },
                                { label: qsTr("Medium"), file: "yolov8m.pt" }
                            ]
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Text { text: qsTr("Epochs"); color: Theme.text; font.pixelSize: 13 }
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("One epoch is one pass through all training images. Start with 50. Too many passes can make the model worse on new images.")
                                color: Theme.textDim
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                            }
                        }
                        StitchTextField {
                            id: epochsField
                            objectName: "trainerTrainEpochs"
                            Accessible.name: qsTr("Epochs")
                            Layout.preferredWidth: 90
                            text: "50"
                            validator: IntValidator { bottom: 1; top: 500 }
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Text { text: qsTr("Image size"); color: Theme.text; font.pixelSize: 13 }
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("Larger images preserve more detail for small objects and take longer to process.")
                                color: Theme.textDim
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                            }
                        }
                        StitchComboBox {
                            id: trainSize
                            objectName: "trainerTrainSize"
                            Accessible.name: qsTr("Image size")
                            Layout.preferredWidth: 90
                            textRole: "label"
                            valueRole: "pixels"
                            model: [320, 480, 640].map(size => ({ label: qsTr("%1 px").arg(size), pixels: size }))
                        }
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.count("reviewed") < 3
                            ? qsTr("Approve at least three examples to start training.")
                            : qsTr("Blockwork installs the trained model and shows how it performed on held-out examples.")
                        color: Theme.textDim
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    visible: trainModel.working
                    spacing: 8

                    Text {
                        Layout.fillWidth: true
                        text: trainModel.job?.running ? trainModel.job.message : qsTr("Checking training status…")
                        textFormat: Text.PlainText
                        color: Theme.text
                        font.pixelSize: 13
                        wrapMode: Text.Wrap
                    }
                    Item {
                        id: progressTrack
                        Layout.fillWidth: true
                        implicitHeight: 6
                        clip: true
                        Rectangle { anchors.fill: parent; radius: 3; color: Theme.field }
                        Rectangle {
                            id: progressFill
                            width: progressTrack.width * (trainModel.progress < 0 ? 0.28 : Math.min(trainModel.progress, 1))
                            height: progressTrack.height
                            radius: 3
                            color: Theme.accent
                            NumberAnimation on x {
                                running: trainModel.visible && trainModel.working && trainModel.progress < 0 && Motion.enabled
                                loops: Animation.Infinite
                                from: -progressFill.width
                                to: progressTrack.width
                                duration: 1300
                                onRunningChanged: if (!running) progressFill.x = 0
                            }
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: text.length > 0
                        text: trainModel.job?.running ? trainModel.job.detail || "" : ""
                        color: Theme.textDim
                        font.pixelSize: 12
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                }

                ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 118
                    visible: (trainModel.busy || trainModel.failed) && trainingLog.length > 0
                    clip: true
                    background: Rectangle { color: Theme.field; border.color: Theme.borderSoft; radius: Theme.radius }
                    TextArea {
                        id: trainingLog
                        objectName: "trainerTrainingLog"
                        readOnly: true
                        selectByMouse: true
                        wrapMode: TextEdit.WrapAnywhere
                        color: Theme.text
                        font.family: "monospace"
                        font.pixelSize: 11
                        background: null
                        textFormat: TextEdit.PlainText
                        text: (trainModel.job?.log || []).join("\n")
                        onTextChanged: if (trainModel.busy) cursorPosition = length
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    visible: trainModel.finished
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        LucideIcon {
                            visible: !!trainModel.installedName
                            name: "check"
                            color: Theme.running
                            width: 16
                            height: 16
                        }
                        Text {
                            Layout.fillWidth: true
                            text: trainModel.installedName
                                ? qsTr("Installed %1").arg(trainModel.installedName)
                                : qsTr("Model exported")
                            color: Theme.text
                            font.pixelSize: 14
                            font.weight: Font.DemiBold
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        text: trainModel.installedName
                            ? qsTr("Choose %1 in the Observe window block’s model list.").arg(trainModel.installedName)
                            : qsTr("Blockwork couldn’t install the exported model. %1").arg(trainModel.job?.completion_error || "")
                        color: Theme.textDim
                        font.pixelSize: 13
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: !!trainModel.job?.test_error
                        text: qsTr("The test couldn’t finish. %1").arg(trainModel.job?.test_error || "")
                        color: Theme.textDim
                        font.pixelSize: 13
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft; visible: !!trainModel.report }
                    Text {
                        objectName: "trainerTrainingResult"
                        Layout.fillWidth: true
                        visible: !!trainModel.report
                        text: trainModel.report ? root.replaySummary(trainModel.report) : ""
                        color: Theme.text
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        StitchButton {
                            objectName: "trainerTrainTest"
                            text: qsTr("Test again")
                            onClicked: {
                                root.model = trainModel.job.model;
                                root.replay = null;
                                trainModel.close();
                                root.openModelTest();
                            }
                        }
                        StitchButton {
                            objectName: "trainerTrainingExamples"
                            visible: !!trainModel.report
                            text: qsTr("Review test examples")
                            onClicked: {
                                root.replay = trainModel.report;
                                root.showReplayExamples();
                                trainModel.close();
                            }
                        }
                        StitchButton {
                            objectName: "trainerTrainAgain"
                            visible: trainModel.ready
                            flat: true
                            text: qsTr("Train another")
                            onClicked: trainModel.configuring = true
                        }
                    }
                }

                StitchButton {
                    objectName: "trainerTrainLast"
                    visible: trainModel.configuring && trainModel.sameProject && !!trainModel.job?.model && !trainModel.working
                    flat: true
                    text: qsTr("Last training result")
                    implicitHeight: 32
                    onClicked: trainModel.configuring = false
                }

                StitchButton {
                    objectName: "trainerTrainingRemove"
                    visible: trainModel.installed && !trainModel.working && !trainModel.finished
                    enabled: !root.request && !root.trainingPolling
                    flat: true
                    text: qsTr("Remove training files…")
                    implicitHeight: 32
                    onClicked: trainRemove.open()
                }

                Text {
                    Layout.fillWidth: true
                    visible: !!root.trainModelNotice
                    text: root.trainModelNotice
                    color: Theme.textDim
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
            }
        }

        footer: Item {
            implicitHeight: 54
            RowLayout {
                anchors.right: parent.right
                anchors.rightMargin: trainModel.rightPadding
                anchors.top: parent.top
                anchors.topMargin: 8
                spacing: 8
                StitchButton {
                    objectName: "trainerTrainingStop"
                    visible: trainModel.busy && trainModel.stage !== "install"
                    enabled: !root.request && !trainModel.job?.cancelled
                    danger: true
                    text: qsTr("Stop")
                    onClicked: root.call("detector_training_cancel")
                }
                StitchButton {
                    text: trainModel.finished ? qsTr("Done")
                        : trainModel.busy ? qsTr("Run in background") : qsTr("Close")
                    objectName: "trainerTrainingClose"
                    primary: trainModel.finished
                    onClicked: {
                        if (trainModel.finished) trainModel.configuring = true;
                        trainModel.close();
                    }
                }
                StitchButton {
                    objectName: "trainerTrainingSetup"
                    visible: !trainModel.ready && !trainModel.working && !trainModel.finished
                    enabled: !root.request && !root.trainingPolling
                    primary: true
                    text: qsTr("Set up training")
                    onClicked: {
                        trainModel.configuring = false;
                        root.trainModelError = "";
                        root.call("detector_training_setup");
                    }
                }
                StitchButton {
                    objectName: "trainerTrainStart"
                    visible: trainModel.ready && !trainModel.working && !trainModel.finished
                    enabled: root.count("reviewed") >= 3 && epochsField.acceptableInput
                        && !root.request && !root.trainingPolling
                    primary: true
                    text: qsTr("Start training")
                    onClicked: {
                        trainModel.configuring = false;
                        root.trainModelError = "";
                        root.call("detector_train_model", {
                            base: trainBase.currentValue,
                            epochs: Number(epochsField.text),
                            imageSize: trainSize.currentValue
                        });
                    }
                }
            }
        }
    }

    AppDialog {
        id: trainRemove
        objectName: "trainerRemoveTraining"
        title: qsTr("Remove training files?")
        acceptText: qsTr("Remove")
        standardButtons: Dialog.Ok | Dialog.Cancel
        contentItem: Text {
            color: Theme.text
            font.pixelSize: 13
            wrapMode: Text.WordWrap
            text: qsTr("This removes the Python packages Blockwork downloaded for training. You can set up training again when you need it.")
        }
        onOpened: {
            const button = standardButton(Dialog.Ok);
            button.primary = false;
            button.danger = true;
        }
        onAccepted: {
            root.trainModelNotice = "";
            root.call("detector_training_remove");
        }
    }

    Timer {
        id: trainingPoll
        interval: 350
        repeat: true
        running: root.trainingRunning || (trainModel.visible && trainModel.awaitingStatus)
        onTriggered: root.pollTraining()
    }

    AppDialog {
        id: newProject
        objectName: "trainerNewProject"
        readonly property var labels: labelsField.text.split(",").map(label => label.trim()).filter(label => label.length)
        title: qsTr("New detector project")
        acceptText: qsTr("Create project")
        standardButtons: Dialog.Ok | Dialog.Cancel
        preferredWidth: 424
        contentItem: Column {
            spacing: 8
            Text {
                width: parent.width
                text: qsTr("What should the detector find? Name each kind of object, separated by commas.")
                color: Theme.textDim; font.pixelSize: 13; wrapMode: Text.WordWrap
            }
            StitchTextField {
                id: labelsField
                objectName: "trainerProjectLabels"
                width: parent.width
                placeholderText: qsTr("Exit sign, door")
                onAccepted: if (newProject.labels.length) newProject.accept()
            }
            RowLayout {
                width: parent.width
                Text {
                    Layout.fillWidth: true
                    text: root.projectsFolder
                        ? qsTr("Saved in %1").arg(root.projectsFolder)
                        : qsTr("Saved in Blockwork’s detector projects folder.")
                    color: Theme.textDim; font.pixelSize: 12; wrapMode: Text.WordWrap
                }
                StitchButton {
                    iconName: "folder-open"
                    text: qsTr("Choose folder...")
                    enabled: newProject.labels.length > 0
                    onClicked: {
                        folderPicker.labels = newProject.labels;
                        folderPicker.open();
                    }
                }
            }
        }
        onOpened: {
            labelsField.text = "";
            standardButton(Dialog.Ok).enabled = Qt.binding(() => labels.length > 0);
            labelsField.forceActiveFocus();
        }
        onAccepted: if (labels.length) root.call("detector_open_project", { labels: labels })
    }

    AppDialog {
        id: modelTest
        title: qsTr("Test a model")
        standardButtons: Dialog.Close
        preferredWidth: 520
        contentItem: Column {
            spacing: 10
            Text {
                width: parent.width
                text: qsTr("Runs a model over the approved examples in the test split and counts what it finds, misses and gets wrong.")
                color: Theme.textDim; font.pixelSize: 13; wrapMode: Text.WordWrap
            }
            RowLayout {
                width: parent.width
                StitchComboBox {
                    objectName: "trainerModelPicker"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 100
                    enabled: !root.request && !root.trainer.busy && (root.installedModels || []).length > 0
                    model: root.installedModels || []
                    displayText: root.model ? root.model.split(/[\\/]/).pop() : qsTr("Choose a model")
                    onActivated: index => root.model = root.installedModels[index]
                }
                StitchButton {
                    iconName: "folder-open"
                    text: qsTr("File...")
                    enabled: !root.request && !root.trainer.busy
                    onClicked: modelFile.open()
                }
            }
            RowLayout {
                width: parent.width
                Text { text: qsTr("Minimum score"); color: Theme.text; font.pixelSize: 13 }
                StitchTextField {
                    id: minScore
                    objectName: "trainerMinScore"
                    Layout.preferredWidth: 72
                    text: "0.25"
                    validator: DoubleValidator { bottom: 0; top: 1; decimals: 2; notation: DoubleValidator.StandardNotation }
                }
                Item { Layout.fillWidth: true }
                StitchButton {
                    objectName: "trainerReplay"
                    iconName: "play"
                    primary: true
                    text: root.trainer.busy && root.request === "detector_replay" ? qsTr("Testing...") : qsTr("Run test")
                    enabled: !!root.model && minScore.acceptableInput && !root.request && !root.trainer.busy
                    onClicked: root.call("detector_replay", { model: root.model, minScore: Number(minScore.text) })
                }
            }
            Text {
                objectName: "trainerReplaySummary"
                width: parent.width
                visible: !!root.replay
                text: root.replay ? root.replaySummary(root.replay) : ""
                color: Theme.text; textFormat: Text.PlainText; wrapMode: Text.WordWrap; font.pixelSize: 13
            }
            RowLayout {
                width: parent.width
                visible: !!root.replay
                StitchTextField {
                    id: modelName
                    objectName: "trainerModelName"
                    Layout.fillWidth: true
                    placeholderText: qsTr("Model name")
                }
                StitchButton {
                    objectName: "trainerInstall"
                    iconName: "download"
                    text: qsTr("Install model")
                    enabled: modelName.text.trim().length > 0 && !root.request && !root.trainer.busy
                    onClicked: root.call("detector_install_model", { name: modelName.text.trim() })
                }
            }
            StitchButton {
                visible: !!root.replay
                iconName: "eye"
                text: qsTr("Show results on the examples")
                onClicked: {
                    root.showReplayExamples();
                    modelTest.close();
                }
            }
            Text {
                width: parent.width
                visible: modelTest.opened && (!!root.errorText || !!root.notice)
                text: root.errorText || root.notice
                color: root.errorText ? Theme.danger : Theme.running
                textFormat: Text.PlainText; wrapMode: Text.WordWrap; font.pixelSize: 13
            }
        }
    }

    Rectangle { anchors.fill: parent; color: Theme.window }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        PageHeader {
            Layout.fillWidth: true
            interactiveItems: [backButton, projectMenuButton, testButton, exportButton]
            StitchButton {
                id: backButton
                iconName: "arrow-left"
                text: qsTr("Back")
                onClicked: root.invoke("close_detector_trainer")
            }
            Text { text: qsTr("Detector trainer"); color: Theme.text; font.pixelSize: 17; font.weight: Font.Bold }
            Item { Layout.fillWidth: true }
            StitchButton {
                id: testButton
                visible: !!root.project
                iconName: "target"
                text: qsTr("Test a model")
                enabled: !root.trainer.busy
                onClicked: root.openModelTest()
            }
            StitchButton {
                id: exportButton
                objectName: "trainerExport"
                visible: !!root.project
                iconName: "package"
                text: qsTr("Export dataset")
                enabled: !root.request && !root.trainer.busy && !root.trainingRunning
                    && root.count("reviewed") >= 3
                onClicked: root.call("detector_export_dataset", {})
            }
            StitchButton {
                id: projectMenuButton
                visible: !!root.project
                iconName: "ellipsis"
                Accessible.name: qsTr("Project")
                enabled: !root.armed && !root.request
                onClicked: projectMenu.popup(projectMenuButton, 0, projectMenuButton.height + 4)
                StitchMenu {
                    id: projectMenu
                    implicitWidth: 200
                    StitchMenuItem { iconName: "layout-grid"; text: qsTr("All projects"); onTriggered: root.call("detector_close_project") }
                    StitchMenuItem { iconName: "folder"; text: qsTr("Show projects folder"); onTriggered: root.openProjectsFolder() }
                    StitchMenuItem { iconName: "tag"; text: qsTr("Rename label..."); onTriggered: labelRename.openFor(root.project?.labels[root.labelIndex] || "") }
                    MenuSeparator {}
                    StitchMenuItem { iconName: "plus"; text: qsTr("New project..."); onTriggered: newProject.open() }
                    StitchMenuItem { iconName: "folder-open"; text: qsTr("Open project..."); onTriggered: { folderPicker.labels = null; folderPicker.open(); } }
                }
            }
        }

        // The project dashboard, shown while no project is open.
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !root.project
            ColumnLayout {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.topMargin: 24
                anchors.bottomMargin: 20
                width: Math.min(640, parent.width - 48)
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 3
                        Text {
                            text: qsTr("Detector projects")
                            color: Theme.text; font.pixelSize: 20; font.weight: Font.DemiBold
                        }
                        Text {
                            Layout.fillWidth: true
                            text: qsTr("Open a project to keep reviewing, or start one to teach Blockwork to spot something on screen.")
                            color: Theme.textDim; font.pixelSize: 13; wrapMode: Text.WordWrap
                        }
                    }
                    StitchButton {
                        iconName: "folder-open"
                        text: qsTr("Open project...")
                        enabled: !root.request
                        onClicked: { folderPicker.labels = null; folderPicker.open(); }
                    }
                    StitchButton {
                        objectName: "trainerNewProjectButton"
                        primary: true
                        iconName: "plus"
                        text: qsTr("New project")
                        enabled: !root.request
                        onClicked: newProject.open()
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: folderRow.implicitHeight + 18
                    color: Theme.panel
                    radius: Theme.radius
                    border.color: Theme.borderSoft
                    RowLayout {
                        id: folderRow
                        anchors.fill: parent
                        anchors.margins: 9
                        spacing: 10
                        Text {
                            text: qsTr("Projects folder")
                            color: Theme.textDim; font.pixelSize: 12
                        }
                        Text {
                            objectName: "trainerProjectsFolder"
                            Layout.fillWidth: true
                            text: root.projectsFolder || qsTr("Loading...")
                            color: Theme.text; font.pixelSize: 12
                            textFormat: Text.PlainText
                            elide: Text.ElideMiddle
                            HoverHandler { id: folderHover }
                            ToolTip.visible: folderHover.hovered && !!root.projectsFolder
                            ToolTip.text: root.projectsFolder
                        }
                        StitchButton {
                            implicitWidth: 32
                            iconName: "folder-open"
                            Accessible.name: qsTr("Open projects folder")
                            enabled: !!root.projectsFolder && !root.request
                            ToolTip.visible: hovered
                            ToolTip.text: qsTr("Open the projects folder")
                            onClicked: root.openProjectsFolder()
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: !!root.errorText
                    text: root.errorText
                    color: Theme.danger
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    font.pixelSize: 12
                }

                StitchListView {
                    id: projectList
                    objectName: "trainerProjects"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 96
                    clip: true
                    spacing: 4
                    model: root.projectEntries
                    delegate: Rectangle {
                        id: projectRow
                        required property var modelData
                        width: ListView.view.width
                        implicitHeight: rowContent.implicitHeight + 24
                        radius: 8
                        color: projectHover.hovered && !modelData.error ? Theme.hover : Theme.panelRaised
                        border.color: projectHover.hovered && !modelData.error ? Theme.border : Theme.borderSoft
                        RowLayout {
                            id: rowContent
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: 12
                            spacing: 10
                            Column {
                                Layout.fillWidth: true
                                spacing: 3
                                Text {
                                    width: parent.width
                                    text: root.projectTitle(projectRow.modelData)
                                    color: projectRow.modelData.error ? Theme.danger : Theme.text
                                    font.pixelSize: 15; font.weight: Font.DemiBold
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                }
                                Text {
                                    width: parent.width
                                    text: root.projectStatus(projectRow.modelData)
                                    color: Theme.textDim; font.pixelSize: 12
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                }
                                Text {
                                    width: parent.width
                                    visible: text.length > 0
                                    text: root.projectMeta(projectRow.modelData)
                                    color: Theme.textDim; font.pixelSize: 11
                                    textFormat: Text.PlainText
                                    elide: Text.ElideMiddle
                                }
                            }
                            StitchButton {
                                objectName: "trainerProjectOpen"
                                text: qsTr("Open")
                                Layout.alignment: Qt.AlignVCenter
                                enabled: !projectRow.modelData.error && !root.request
                                onClicked: root.openProject(projectRow.modelData)
                            }
                            StitchButton {
                                id: rowMenuButton
                                objectName: "trainerProjectMenu"
                                implicitWidth: 32
                                iconName: "ellipsis"
                                Accessible.name: qsTr("Project actions")
                                Layout.alignment: Qt.AlignVCenter
                                enabled: !root.request
                                onClicked: {
                                    root.projectMenuTarget = projectRow.modelData;
                                    projectActions.popup(rowMenuButton, 0, rowMenuButton.height + 4);
                                }
                            }
                        }
                        HoverHandler {
                            id: projectHover
                            cursorShape: projectRow.modelData.error ? Qt.ArrowCursor : Qt.PointingHandCursor
                        }
                        TapHandler {
                            enabled: !projectRow.modelData.error && !root.request
                            onTapped: root.openProject(projectRow.modelData)
                        }
                    }
                    Column {
                        anchors.centerIn: parent
                        width: parent.width - 32
                        spacing: 6
                        visible: projectList.count === 0
                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: root.projectsLoaded ? qsTr("No saved projects yet.")
                                : qsTr("Looking for saved projects...")
                            color: Theme.text; font.pixelSize: 14; font.weight: Font.DemiBold
                        }
                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: qsTr("A new project collects screenshots here. Draw a box around the object in each one, approve it, then export the dataset to train a model.")
                            color: Theme.textDim; font.pixelSize: 12; wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }

        // Project
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !!root.project
            spacing: 0

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: nextStepRow.implicitHeight + 20
                color: Theme.panel
                border.color: Theme.borderSoft
                RowLayout {
                    id: nextStepRow
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 10
                    Text {
                        Layout.fillWidth: true
                        text: root.nextStepText()
                        color: Theme.text
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                    StitchButton {
                        visible: root.count("queued") > 0
                        iconName: "list-checks"
                        text: qsTr("Review")
                        enabled: !root.request
                        onClicked: { root.showFilter("queued"); root.selectSample(root.shown[0]); }
                    }
                    StitchButton {
                        visible: root.count("queued") === 0 && root.count("reviewed") > 0
                        iconName: "package"
                        text: qsTr("Export dataset")
                        enabled: !root.request && !root.trainer.busy && !root.trainingRunning
                            && root.count("reviewed") >= 3
                        onClicked: root.call("detector_export_dataset", {})
                    }
                    StitchButton {
                        objectName: "trainerOpenTraining"
                        visible: trainModel.finished || (trainModel.sameProject && root.trainingRunning)
                            || (root.count("queued") === 0 && root.count("reviewed") > 0)
                        primary: true
                        iconName: "play"
                        text: trainModel.finished ? qsTr("Training results")
                            : trainModel.sameProject && root.trainingRunning ? qsTr("View training")
                            : qsTr("Train model")
                        enabled: !root.request && !root.trainer.busy
                        onClicked: root.openTraining()
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 0

            // Sidebar: capture setup and the example list
            Rectangle {
                Layout.preferredWidth: 300
                Layout.fillHeight: true
                color: Theme.panel
                border.color: Theme.borderSoft
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8

                    Text { text: qsTr("Capture"); color: Theme.text; font.pixelSize: 14; font.weight: Font.DemiBold }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        StitchComboBox {
                            id: windowPicker
                            objectName: "trainerWindowPicker"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 80
                            enabled: !root.armed && root.windows.length > 0 && !root.request
                            model: root.windows.map(window => root.windowLabel(window))
                            displayText: root.armed ? root.windowLabel(root.armed)
                                : currentIndex >= 0 ? currentText : qsTr("Choose a window")
                        }
                        StitchButton {
                            iconName: "refresh-cw"
                            Accessible.name: qsTr("Refresh windows")
                            ToolTip.visible: hovered; ToolTip.text: qsTr("Refresh windows")
                            enabled: !root.armed && !root.request
                            onClicked: root.call("detector_windows")
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        visible: !root.allSamples.length || !!root.project?.capture_region
                        Text {
                            Layout.fillWidth: true
                            text: root.project?.capture_region
                                ? qsTr("Region · %1 × %2").arg(Math.round(root.project.capture_region.width))
                                    .arg(Math.round(root.project.capture_region.height))
                                : qsTr("Whole window")
                            color: Theme.textDim
                            font.pixelSize: 12
                        }
                        StitchButton {
                            objectName: "trainerPickRegion"
                            visible: !root.allSamples.length
                            text: root.project?.capture_region ? qsTr("Edit region") : qsTr("Pick region")
                            iconName: "square-dashed"
                            implicitHeight: 30
                            enabled: !root.armed && !root.request && !root.trainer.busy && windowPicker.currentIndex >= 0
                            onClicked: root.call("detector_preview_window", { windowId: root.windows[windowPicker.currentIndex].id })
                        }
                        StitchButton {
                            visible: !!root.project?.capture_region && !root.allSamples.length
                            iconName: "x"
                            implicitHeight: 30
                            Accessible.name: qsTr("Capture the whole window")
                            ToolTip.visible: hovered; ToolTip.text: Accessible.name
                            enabled: !root.armed && !root.request && !root.trainer.busy
                            onClicked: root.call("detector_set_capture_region", { region: null })
                        }
                    }
                    Repeater {
                        model: [
                            { type: "CaptureExample", title: qsTr("Capture example") },
                            { type: "CaptureNegative", title: qsTr("Capture negative") }
                        ]
                        delegate: RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            Text { Layout.fillWidth: true; text: modelData.title; color: Theme.text; font.pixelSize: 13 }
                            StitchButton {
                                implicitHeight: 30
                                iconName: root.shortcut(modelData.type) ? "" : "keyboard"
                                text: root.isBinding(modelData.type) ? qsTr("Press keys...")
                                    : root.shortcut(modelData.type) || qsTr("Set shortcut")
                                ToolTip.visible: hovered; ToolTip.text: qsTr("Change shortcut")
                                enabled: !root.armed && !root.request
                                onClicked: root.invoke("start_combo_capture", { action: { type: modelData.type } })
                            }
                        }
                    }
                    StitchButton {
                        objectName: "trainerArm"
                        Layout.fillWidth: true
                        iconName: root.armed ? "square" : "circle-dot"
                        text: root.armed ? qsTr("Stop capturing") : qsTr("Start capturing")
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
                    Text {
                        Layout.fillWidth: true
                        visible: text.length > 0
                        text: root.trainer.pending ? qsTr("Capturing...")
                            : root.trainer.feedback?.message || (root.armed
                                ? qsTr("Switch to %1 and press %2 when the object is on screen.")
                                    .arg(root.armed.title || root.armed.app).arg(root.shortcut("CaptureExample"))
                                : !root.shortcut("CaptureExample") ? qsTr("Set a Capture example shortcut to start.") : "")
                        color: root.trainer.feedback?.ok === false ? Theme.danger : Theme.textDim
                        textFormat: Text.PlainText; wrapMode: Text.WordWrap; font.pixelSize: 12
                    }

                    Rectangle { Layout.fillWidth: true; Layout.topMargin: 4; height: 1; color: Theme.borderSoft }

                    // Which examples the list shows
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        Repeater {
                            model: [
                                { review: "queued", title: qsTr("To review") },
                                { review: "reviewed", title: qsTr("Approved") },
                                { review: "discarded", title: qsTr("Discarded") }
                            ]
                            delegate: Item {
                                id: tab
                                required property var modelData
                                readonly property bool current: root.filter === modelData.review
                                objectName: "trainerFilter_" + modelData.review
                                Layout.fillWidth: true
                                implicitHeight: 34
                                Text {
                                    anchors.centerIn: parent
                                    text: qsTr("%1 %2").arg(tab.modelData.title).arg(root.count(tab.modelData.review))
                                    color: tab.current ? Theme.text : Theme.textDim
                                    font.pixelSize: 13
                                    font.weight: tab.current ? Font.DemiBold : Font.Normal
                                }
                                Rectangle {
                                    anchors.bottom: parent.bottom
                                    width: parent.width; height: 2
                                    color: tab.current ? Theme.accent : Theme.borderSoft
                                }
                                TapHandler { onTapped: root.showFilter(tab.modelData.review) }
                                HoverHandler { cursorShape: Qt.PointingHandCursor }
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        StitchComboBox {
                            objectName: "trainerReviewOrder"
                            Layout.fillWidth: true
                            Accessible.name: qsTr("Review order")
                            model: [qsTr("Newest first"), qsTr("Examples first"), qsTr("Negatives first")]
                            currentIndex: root.reviewOrder
                            enabled: !root.request
                            onActivated: index => root.setReviewOrder(index)
                        }
                        StitchButton {
                            objectName: "trainerUndo"
                            implicitWidth: 32
                            implicitHeight: 32
                            iconName: "undo-2"
                            Accessible.name: qsTr("Undo review")
                            enabled: root.canUndo
                            ToolTip.visible: hovered
                            ToolTip.text: qsTr("Undo the last review")
                            onClicked: root.undoReview()
                        }
                        StitchButton {
                            objectName: "trainerRedo"
                            implicitWidth: 32
                            implicitHeight: 32
                            iconName: "redo-2"
                            Accessible.name: qsTr("Redo review")
                            enabled: root.canRedo
                            ToolTip.visible: hovered
                            ToolTip.text: qsTr("Redo the last review")
                            onClicked: root.redoReview()
                        }
                    }

                    StitchListView {
                        id: examples
                        objectName: "trainerExamples"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        spacing: 2
                        model: root.shown
                        currentIndex: root.shownIndex
                        delegate: Rectangle {
                            id: row
                            required property var modelData
                            width: ListView.view.width
                            height: 60
                            radius: Theme.radius
                            color: modelData.id === root.sampleId ? Theme.selection : rowHover.hovered ? Theme.hover : "transparent"
                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 6
                                spacing: 10
                                Rectangle {
                                    Layout.preferredWidth: 76
                                    Layout.fillHeight: true
                                    color: Theme.canvas
                                    radius: 3
                                    clip: true
                                    Image {
                                        anchors.fill: parent
                                        fillMode: Image.PreserveAspectCrop
                                        asynchronous: true
                                        sourceSize.width: 152
                                        source: root.imageUrl(row.modelData.image_path)
                                    }
                                }
                                Column {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Text {
                                        width: parent.width
                                        text: root.sampleTitle(row.modelData)
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        color: Theme.text
                                        font.pixelSize: 13
                                    }
                                    Text {
                                        width: parent.width
                                        text: root.sampleStatus(row.modelData)
                                        elide: Text.ElideRight
                                        color: Theme.textDim
                                        font.pixelSize: 12
                                    }
                                }
                            }
                            HoverHandler { id: rowHover }
                            TapHandler { onTapped: root.selectSample(row.modelData) }
                        }
                        Text {
                            anchors.centerIn: parent
                            width: parent.width - 24
                            horizontalAlignment: Text.AlignHCenter
                            visible: examples.count === 0
                            text: root.filter === "queued"
                                ? (root.allSamples.length ? qsTr("All caught up. Export the dataset to train a model.") : qsTr("No captures yet. Start capturing, then press your shortcut."))
                                : root.filter === "reviewed" ? qsTr("Nothing approved yet.") : qsTr("Nothing discarded.")
                            color: Theme.textDim
                            wrapMode: Text.WordWrap
                            font.pixelSize: 13
                        }
                    }
                }
            }

            // The selected example
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.margins: 12
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Text {
                        Layout.fillWidth: true
                        text: root.sample ? qsTr("%1 of %2").arg(root.shownIndex + 1).arg(root.shown.length) : ""
                        color: Theme.textDim; font.pixelSize: 13
                    }
                    StitchButton {
                        iconName: "chevron-left"
                        Accessible.name: qsTr("Previous")
                        enabled: root.shownIndex > 0
                        onClicked: root.step(-1)
                    }
                    StitchButton {
                        iconName: "chevron-right"
                        Accessible.name: qsTr("Next")
                        enabled: root.shownIndex >= 0 && root.shownIndex < root.shown.length - 1
                        onClicked: root.step(1)
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: text.length > 0 && !modelTest.opened
                    text: root.errorText || root.notice
                    color: root.errorText ? Theme.danger : Theme.textDim
                    textFormat: Text.PlainText; wrapMode: Text.WordWrap; font.pixelSize: 13
                }

                Item {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    Rectangle { anchors.fill: parent; color: Theme.canvas; border.color: Theme.borderSoft; radius: Theme.radius }
                    Text {
                        anchors.centerIn: parent
                        visible: !root.sample
                        text: qsTr("Pick an example from the list.")
                        color: Theme.textDim; font.pixelSize: 13
                    }
                    Image {
                        id: picture
                        objectName: "trainerPicture"
                        anchors.fill: parent
                        anchors.margins: 2
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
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
                                color: index === root.selectedBox ? Qt.alpha(Theme.accent, 0.15) : "transparent"
                                border.color: index === root.selectedBox ? Theme.accent : "white"
                                border.width: 2
                                Rectangle {
                                    anchors.left: parent.left
                                    anchors.bottom: parent.top
                                    width: boxLabel.implicitWidth + 8
                                    height: boxLabel.implicitHeight + 2
                                    color: box.index === root.selectedBox ? Theme.accent : "#c0000000"
                                    Text {
                                        id: boxLabel
                                        anchors.centerIn: parent
                                        color: "white"
                                        font.pixelSize: 12
                                        textFormat: Text.PlainText
                                        text: box.modelData.label
                                    }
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
                            onPressed: mouse => { root.forceActiveFocus(); startX = mouse.x; startY = mouse.y; }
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
                                border.width: 2
                            }
                        }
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

                // Labels: pick one, then drag over the object.
                Flow {
                    Layout.fillWidth: true
                    visible: !!root.sample && !root.sample.intended_negative
                    spacing: 6
                    Repeater {
                        model: root.project?.labels || []
                        delegate: StitchButton {
                            required property int index
                            required property string modelData
                            objectName: "trainerLabel_" + index
                            implicitHeight: 30
                            primary: index === root.labelIndex
                            text: index < 9 ? qsTr("%1  %2").arg(index + 1).arg(modelData) : modelData
                            onClicked: root.labelIndex = index
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: !!root.sample
                    spacing: 8
                    Text {
                        Layout.fillWidth: true
                        text: root.sample?.intended_negative
                            ? qsTr("Negative example: approve it if the object isn't anywhere in the picture.")
                            : !root.boxes.length ? qsTr("Draw a box around each object to approve this example.")
                            : root.selectedBox >= 0 ? qsTr("Backspace removes the selected box.")
                            : qsTr("Enter approves, X discards, arrow keys move between examples.")
                        color: Theme.textDim
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                    }
                    StitchButton {
                        iconName: "trash"
                        text: qsTr("Remove box")
                        visible: root.selectedBox >= 0
                        enabled: root.request !== "detector_review_sample"
                        onClicked: root.removeSelectedBox()
                    }
                    StitchButton {
                        objectName: "trainerDiscard"
                        iconName: "x"
                        text: qsTr("Discard")
                        enabled: !root.request && root.sample?.review !== "discarded"
                        onClicked: root.review("discarded")
                    }
                    StitchButton {
                        objectName: "trainerApprove"
                        iconName: "check"
                        text: root.sample?.review === "reviewed" ? qsTr("Save") : qsTr("Approve")
                        primary: true
                        enabled: root.canApprove
                        onClicked: root.review("reviewed")
                    }
                }
            }
        }
        }
    }
}
