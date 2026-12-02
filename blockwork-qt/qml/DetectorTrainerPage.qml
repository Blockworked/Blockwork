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
    readonly property string datasetFolder: project ? (project.dataset_folder || "") : ""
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
    property bool exported: false
    property string exportFolder: ""
    property var training: null
    readonly property bool trainingRunning: !!(training && training.job && training.job.running)
    property bool trainingPolling: false
    property string trainModelNotice: ""
    property string trainModelError: ""
    // "" while idle, "export" or "start" while training prepares itself.
    property string trainPhase: ""
    property string trainBase: "yolov8n.pt"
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
        if (!root.exported) return qsTr("Every example is reviewed. Train a detector and Blockwork exports the dataset for you, then test the model here.");
        return qsTr("Dataset exported. Train and export an ONNX model, then test it here before installing.");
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
        trainingPolling = false;
        pollTraining();
    }

    function pollTraining() {
        if (trainingPolling || request) return;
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

    // Training exports first, so the dataset always matches the review queue.
    function startTraining() {
        if (trainPhase.length || request) return;
        const epochs = parseInt(epochsField.text);
        if (!(epochs >= 1 && epochs <= 500)) return;
        trainModel.configuring = false;
        trainModel.sawRunning = true;
        trainPhase = "export";
        call("detector_export_dataset", {});
    }

    function startTrainingNow(folder) {
        const epochs = parseInt(epochsField.text);
        const imageSize = parseInt(trainSize.currentText);
        if (!folder || !(epochs >= 1 && epochs <= 500)) {
            trainPhase = "";
            return;
        }
        call("detector_train_model", {
            dataset: folder,
            base: root.trainBase,
            epochs: epochs,
            imageSize: imageSize
        });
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

    Component.onCompleted: {
        ready = true;
        Qt.callLater(loadProject);
    }
    onRevisionChanged: loadProject()

    Connections {
        target: root.appBridge
        function onReplySerialChanged() {
            if (root.appBridge.replyKey === "trainer-training-status") {
                root.trainingPolling = false;
                if (root.appBridge.replyError) return;
                const status = JSON.parse(root.appBridge.replyJson || "null");
                if (status) {
                    root.training = status;
                    if (status.job && status.job.running) {
                        trainModel.configuring = false;
                        trainModel.sawRunning = true;
                    } else if (status.job && status.job.done && trainModel.sawRunning) {
                        trainModel.configuring = false;
                    }
                }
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
                        || (command === "detector_export_dataset" && root.trainPhase.length)) {
                    root.trainModelError = error;
                }
                if (root.trainPhase.length
                        && (command === "detector_export_dataset" || command === "detector_train_model")) {
                    root.trainPhase = "";
                    trainModel.configuring = true;
                }
                return;
            }
            const reply = JSON.parse(root.appBridge.replyJson || "null");
            if (command === "detector_project") {
                const before = root.project?.path;
                if (before !== reply?.path) {
                    root.replay = null;
                    root.exported = false;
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
                root.exported = true;
                root.exportFolder = reply.folder;
                root.notice = qsTr("Exported %1 training, %2 validation and %3 test images to %4.")
                    .arg(reply.images[0]).arg(reply.images[1]).arg(reply.images[2]).arg(reply.folder);
                if (root.trainPhase === "export") {
                    root.trainPhase = "start";
                    root.startTrainingNow(reply.folder);
                }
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
                root.training = { ready: false, installed: false, venv: root.training ? root.training.venv : "", job: null };
                root.trainModelNotice = reply && reply > 0
                    ? qsTr("Removed the training files and freed %1.").arg(root.formatBytes(reply))
                    : qsTr("Training files were already removed.");
                root.trainingPolling = false;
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
                if (command === "detector_train_model" || command === "detector_training_cancel") {
                    root.trainPhase = "";
                }
                // Poll now; a project load here would keep the poll from running
                // and the loading screen would never appear.
                root.pollTraining();
            } else {
                root.loadProject();
            }
            if (root.projectsPending) root.loadProjects();
        }
    }

    readonly property bool typing: Window.activeFocusItem && Window.activeFocusItem.hasOwnProperty("cursorPosition")
    // Review keys, off while typing in a field or while a dialog is open.
    readonly property bool keysEnabled: visible && !!sample && !newProject.opened && !modelTest.opened && !root.typing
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
        id: renameProject
        objectName: "trainerRenameProject"
        property var project: null
        title: qsTr("Rename detector project")
        acceptText: qsTr("Rename")
        standardButtons: Dialog.Ok | Dialog.Cancel
        Column {
            width: 380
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
        Column {
            width: 380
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
        Text {
            width: 380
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
        readonly property var job: root.training ? root.training.job : null
        readonly property bool busy: !!job && job.running
        readonly property bool ready: !!root.training && !!root.training.ready
        readonly property bool installed: !!root.training && !!root.training.installed
        property bool configuring: false
        property bool sawRunning: false
        readonly property bool finished: !!job && job.done && !job.error && !!job.model && !configuring
        readonly property bool stopped: !!job && !!job.cancelled && !job.running
        readonly property bool failed: !!job && !job.running && !!job.error && !job.cancelled
        readonly property bool preparing: root.trainPhase.length > 0
        readonly property bool working: busy || preparing
        readonly property real progress: preparing
            ? -1
            : job && job.progress !== null && job.progress !== undefined ? job.progress : -1
        readonly property string stage: job ? (job.stage || "") : ""
        readonly property string busyHeading: {
            if (preparing) return root.trainPhase === "start"
                ? qsTr("Starting training") : qsTr("Exporting the dataset");
            if (stage === "venv") return qsTr("Creating the Python environment");
            if (stage === "pip" || stage === "packages") return qsTr("Installing dependencies");
            if (stage === "train") return qsTr("Training the model");
            if (stage === "export") return qsTr("Exporting the model");
            return qsTr("Working");
        }
        readonly property string busyMessage: preparing
            ? (root.trainPhase === "start"
                ? qsTr("Opening the training environment...")
                : qsTr("Writing the reviewed examples and labels for the trainer."))
            : (job ? (job.message || "") : "")

        title: qsTr("Train a detector model")
        acceptText: qsTr("Close")
        standardButtons: Dialog.Close
        contentWidth: 600
        onOpened: {
            root.trainModelNotice = "";
            root.trainModelError = "";
            root.trainingPolling = false;
            // Opening the screen starts on the settings, not an old result.
            configuring = true;
            sawRunning = false;
            root.pollTraining();
        }
        onClosed: root.trainingPolling = false

        ColumnLayout {
            width: 600
            spacing: 16

            Text {
                Layout.fillWidth: true
                visible: !trainModel.working && !trainModel.finished && !trainModel.failed
                text: trainModel.ready
                    ? qsTr("Run training on this computer with Ultralytics YOLO. Choose a dataset and how long to train for.")
                    : qsTr("Training runs Ultralytics YOLO in a Python environment Blockwork keeps to itself. The first setup downloads PyTorch and Ultralytics, about 1 GB.")
                color: Theme.textDim
                font.pixelSize: 13
                wrapMode: Text.WordWrap
            }

            // A cancelled job is a normal stop, not a failure.
            Rectangle {
                Layout.fillWidth: true
                visible: trainModel.stopped
                implicitHeight: stoppedRow.implicitHeight + 20
                radius: 10
                color: Theme.warningBackground
                border.color: Theme.warningBorder
                RowLayout {
                    id: stoppedRow
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    LucideIcon {
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 1
                        width: 16
                        height: 16
                        name: "circle-alert"
                        color: Theme.warning
                    }
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Training stopped. Your projects and datasets are unchanged.")
                        color: Theme.text
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                }
            }

            // Errors stay visible in a banner while the form below stays usable.
            Rectangle {
                Layout.fillWidth: true
                visible: trainModel.failed || root.trainModelError.length > 0
                implicitHeight: failedRow.implicitHeight + 20
                radius: 10
                color: Theme.dangerBackground
                border.color: Theme.dangerBorder
                RowLayout {
                    id: failedRow
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    LucideIcon {
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 1
                        width: 16
                        height: 16
                        name: "circle-alert"
                        color: Theme.danger
                    }
                    Text {
                        Layout.fillWidth: true
                        text: root.trainModelError.length > 0
                            ? root.trainModelError
                            : trainModel.job ? (trainModel.job.error || trainModel.job.message) : ""
                        color: Theme.text
                        font.pixelSize: 13
                        textFormat: Text.PlainText
                        wrapMode: Text.WordWrap
                    }
                }
            }

            // Live progress while setup, training or export runs.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 6
                visible: trainModel.working

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    LucideIcon {
                        width: 16
                        height: 16
                        name: "loader-circle"
                        color: Theme.accent
                        RotationAnimator on rotation {
                            running: trainModel.working
                            loops: Animation.Infinite
                            from: 0
                            to: 360
                            duration: 1400
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        text: trainModel.busyHeading
                        color: Theme.text
                        font.pixelSize: 14
                        font.weight: Font.DemiBold
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: trainModel.busyMessage.length > 0
                    text: trainModel.busyMessage
                    color: Theme.textDim
                    font.pixelSize: 12
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                }

                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: 2
                    spacing: 10
                    Item {
                        Layout.fillWidth: true
                        implicitHeight: 6
                        Rectangle {
                            anchors.fill: parent
                            radius: 3
                            color: Theme.field
                        }
                        Rectangle {
                            visible: trainModel.progress >= 0
                            width: parent.width * Math.max(0, trainModel.progress)
                            height: parent.height
                            radius: 3
                            color: Theme.accent
                            Behavior on width { enabled: Motion.enabled; NumberAnimation { duration: Motion.quick } }
                        }
                        Rectangle {
                            id: progressStripe
                            visible: trainModel.progress < 0
                            width: parent.width * 0.28
                            height: parent.height
                            radius: 3
                            color: Theme.accent
                            NumberAnimation on x {
                                running: progressStripe.visible && trainModel.working
                                loops: Animation.Infinite
                                from: -progressStripe.width
                                to: progressStripe.parent ? progressStripe.parent.width : 0
                                duration: 1300
                            }
                        }
                    }
                    Text {
                        visible: !trainModel.preparing && trainModel.progress >= 0
                        width: 36
                        text: Math.round(Math.max(0, trainModel.progress) * 100) + "%"
                        color: Theme.textDim
                        font.pixelSize: 12
                        horizontalAlignment: Text.AlignRight
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: !trainModel.preparing && !!trainModel.job && !!trainModel.job.detail
                    text: !trainModel.preparing && trainModel.job ? (trainModel.job.detail || "") : ""
                    color: Theme.textDim
                    font.pixelSize: 12
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                }
            }

            // What the one-time setup installs.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 10
                visible: !trainModel.ready && !trainModel.working

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: setupContent.implicitHeight + 32
                    radius: 10
                    color: Theme.panelRaised
                    border.color: Theme.borderSoft
                    ColumnLayout {
                        id: setupContent
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: 16
                        spacing: 12

                        Text {
                            text: qsTr("What Blockwork installs")
                            color: Theme.text
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            LucideIcon {
                                Layout.alignment: Qt.AlignTop
                                Layout.topMargin: 1
                                width: 16
                                height: 16
                                name: "terminal"
                                color: Theme.textDim
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Text { text: qsTr("A private Python environment"); color: Theme.text; font.pixelSize: 13 }
                                Text {
                                    Layout.fillWidth: true
                                    text: qsTr("Created in Blockwork's config folder, not in your own Python install.")
                                    color: Theme.textDim; font.pixelSize: 12; wrapMode: Text.WordWrap
                                }
                            }
                        }
                        Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            LucideIcon {
                                Layout.alignment: Qt.AlignTop
                                Layout.topMargin: 1
                                width: 16
                                height: 16
                                name: "download"
                                color: Theme.textDim
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Text { text: qsTr("PyTorch and Ultralytics"); color: Theme.text; font.pixelSize: 13 }
                                Text {
                                    Layout.fillWidth: true
                                    text: qsTr("Downloaded once on first setup, about 1 GB. Needs a network connection.")
                                    color: Theme.textDim; font.pixelSize: 12; wrapMode: Text.WordWrap
                                }
                            }
                        }
                        Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            LucideIcon {
                                Layout.alignment: Qt.AlignTop
                                Layout.topMargin: 1
                                width: 16
                                height: 16
                                name: "shield-check"
                                color: Theme.textDim
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Text { text: qsTr("Nothing installed system-wide"); color: Theme.text; font.pixelSize: 13 }
                                Text {
                                    Layout.fillWidth: true
                                    text: qsTr("Training and export run offline after setup.")
                                    color: Theme.textDim; font.pixelSize: 12; wrapMode: Text.WordWrap
                                }
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    StitchButton {
                        objectName: "trainerTrainingSetup"
                        primary: true
                        iconName: "download"
                        text: qsTr("Set up training")
                        enabled: !root.request && !root.trainingPolling
                        onClicked: root.call("detector_training_setup")
                    }
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Python 3 is required. Blockwork finds it automatically.")
                        color: Theme.textDim
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }
            }

            // Activity log while a job runs.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 8
                visible: trainModel.busy
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 190
                    radius: 10
                    color: Theme.field
                    border.color: Theme.borderSoft
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 8
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("Log")
                                color: Theme.textDim
                                font.pixelSize: 12
                                font.weight: Font.DemiBold
                            }
                            StitchButton {
                                objectName: "trainerTrainingStop"
                                danger: true
                                iconName: "square"
                                text: qsTr("Stop")
                                implicitHeight: 30
                                onClicked: root.call("detector_training_cancel")
                            }
                        }
                        ScrollView {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            clip: true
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
                                padding: 0
                                text: trainModel.job ? (trainModel.job.log || []).join("\n") : ""
                                onTextChanged: if (trainModel.busy) cursorPosition = length
                            }
                        }
                    }
                }
                Text {
                    Layout.fillWidth: true
                    text: qsTr("You can close this window. Training keeps running in the background.")
                    color: Theme.textDim
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
            }

            // Training settings, one hairline row each.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 10
                visible: trainModel.ready && !trainModel.working && !trainModel.finished

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: settingsContent.implicitHeight + 32
                    radius: 10
                    color: Theme.panelRaised
                    border.color: Theme.borderSoft
                    ColumnLayout {
                        id: settingsContent
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: 16
                        spacing: 12

                        Text {
                            text: qsTr("Training")
                            color: Theme.text
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Text { text: qsTr("Dataset"); color: Theme.text; font.pixelSize: 13 }
                                Text {
                                    Layout.fillWidth: true
                                    text: root.datasetFolder || qsTr("Blockwork picks a folder for the dataset")
                                    color: Theme.textDim
                                    font.pixelSize: 12
                                    textFormat: Text.PlainText
                                    elide: Text.ElideMiddle
                                }
                            }
                            StitchButton {
                                objectName: "trainerShowDataset"
                                iconName: "folder-open"
                                text: qsTr("Show folder")
                                implicitHeight: 32
                                enabled: !root.request && !root.trainingPolling
                                onClicked: root.showDatasetFolder()
                            }
                        }
                        Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("Base model")
                                color: Theme.text
                                font.pixelSize: 13
                            }
                            StitchComboBox {
                                objectName: "trainerTrainBase"
                                implicitWidth: 140
                                model: ["yolov8n.pt", "yolov8s.pt", "yolov8m.pt"]
                                currentIndex: 0
                                onActivated: root.trainBase = currentText
                            }
                        }
                        Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("Epochs")
                                color: Theme.text
                                font.pixelSize: 13
                            }
                            StitchTextField {
                                id: epochsField
                                objectName: "trainerTrainEpochs"
                                implicitWidth: 90
                                text: "50"
                                validator: IntValidator { bottom: 1; top: 500 }
                            }
                        }
                        Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("Image size")
                                color: Theme.text
                                font.pixelSize: 13
                            }
                            StitchComboBox {
                                id: trainSize
                                objectName: "trainerTrainSize"
                                implicitWidth: 90
                                model: ["320", "480", "640"]
                                currentIndex: 0
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    StitchButton {
                        objectName: "trainerTrainStart"
                        primary: true
                        iconName: "play"
                        text: qsTr("Start training")
                        enabled: root.count("reviewed") >= 3 && epochsField.acceptableInput
                            && !root.request && !root.trainingPolling && !trainModel.working
                        onClicked: root.startTraining()
                    }
                    Text {
                        Layout.fillWidth: true
                        text: root.count("reviewed") < 3
                            ? qsTr("Approve at least three examples before training.")
                            : qsTr("Blockwork exports the reviewed examples for you. 320 px and 50 epochs is a good first run.")
                        color: Theme.textDim
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    visible: !!trainModel.job && trainModel.job.done && !!trainModel.job.model
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Last model: %1").arg(trainModel.job ? trainModel.job.model : "")
                        color: Theme.textDim
                        font.pixelSize: 12
                        textFormat: Text.PlainText
                        elide: Text.ElideMiddle
                    }
                    StitchButton {
                        objectName: "trainerTrainLast"
                        iconName: "target"
                        text: qsTr("Test last model")
                        implicitHeight: 32
                        onClicked: {
                            root.model = trainModel.job.model;
                            trainModel.close();
                            root.openModelTest();
                        }
                    }
                }
            }

            // Finished: the exported model and what to do next.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 10
                visible: trainModel.finished

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: doneBanner.implicitHeight + 20
                    radius: 10
                    color: Theme.successBackground
                    border.color: Theme.successBorder
                    RowLayout {
                        id: doneBanner
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 8
                        LucideIcon {
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 1
                            width: 16
                            height: 16
                            name: "circle-check"
                            color: Theme.running
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Text {
                                text: qsTr("Model ready")
                                color: Theme.text
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                            }
                            Text {
                                Layout.fillWidth: true
                                text: qsTr("Test it on the test split, then install it for the Observe window block.")
                                color: Theme.textDim
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: modelPath.implicitHeight + 16
                    radius: 6
                    color: Theme.field
                    border.color: Theme.border
                    Text {
                        id: modelPath
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 8
                        text: trainModel.job ? trainModel.job.model : ""
                        color: Theme.text
                        font.family: "monospace"
                        font.pixelSize: 12
                        textFormat: Text.PlainText
                        elide: Text.ElideMiddle
                    }
                }

                RowLayout {
                    spacing: 8
                    StitchButton {
                        objectName: "trainerTrainTest"
                        primary: true
                        iconName: "target"
                        text: qsTr("Test this model")
                        onClicked: {
                            root.model = trainModel.job.model;
                            trainModel.close();
                            root.openModelTest();
                        }
                    }
                    StitchButton {
                        objectName: "trainerTrainAgain"
                        iconName: "rotate-cw"
                        text: qsTr("Train another")
                        enabled: !root.request && !root.trainingPolling && !trainModel.working
                        onClicked: {
                            trainModel.configuring = true;
                            trainModel.sawRunning = false;
                        }
                    }
                }
            }

            // Remove the downloaded environment; projects and models stay.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 10
                visible: trainModel.installed && !trainModel.working
                Rectangle { Layout.fillWidth: true; height: 1; color: Theme.borderSoft }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    StitchButton {
                        objectName: "trainerTrainingRemove"
                        flat: true
                        danger: true
                        iconName: "trash-2"
                        text: qsTr("Remove training files")
                        onClicked: trainRemove.open()
                    }
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Frees the private environment. Your projects and models are kept.")
                        color: Theme.textDim
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                visible: root.trainModelNotice.length > 0
                text: root.trainModelNotice
                color: Theme.textDim
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }
    }

    AppDialog {
        id: trainRemove
        objectName: "trainerRemoveTraining"
        title: qsTr("Remove training files?")
        acceptText: qsTr("Remove")
        standardButtons: Dialog.Ok | Dialog.Cancel
        Text {
            width: 420
            color: Theme.text
            font.pixelSize: 13
            wrapMode: Text.WordWrap
            text: qsTr("This deletes Blockwork's private Python environment, including PyTorch and Ultralytics. Your detector projects, exported datasets and trained models stay. You can set it up again later.")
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
        running: trainModel.opened && trainModel.busy
        onTriggered: root.pollTraining()
    }

    AppDialog {
        id: newProject
        objectName: "trainerNewProject"
        readonly property var labels: labelsField.text.split(",").map(label => label.trim()).filter(label => label.length)
        title: qsTr("New detector project")
        acceptText: qsTr("Create project")
        standardButtons: Dialog.Ok | Dialog.Cancel
        Column {
            width: 380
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
        Column {
            width: 520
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
            Text {
                width: parent.width
                visible: !!root.replay
                text: root.replay?.passed
                    ? qsTr("Passes: at least 80% recall and precision on the test split.")
                    : qsTr("Doesn't pass yet: it needs at least 80% recall and precision on the test split to be installed.")
                color: root.replay?.passed ? Theme.running : Theme.textDim
                wrapMode: Text.WordWrap; font.pixelSize: 13
            }
            RowLayout {
                width: parent.width
                visible: !!root.replay?.passed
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
                    const first = root.replay.samples.find(row => row.misses.length || row.false_detections.length) || root.replay.samples[0];
                    root.filter = "reviewed";
                    const row = root.allSamples.find(s => s.id === first?.id);
                    if (row) root.selectSample(row);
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

        // Title bar
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 52
            color: Theme.field
            border.color: Theme.borderSoft
            TitleBarDrag {
                anchors.fill: parent
                nativeButtons: macButtons
                interactiveItems: [backButton, projectMenuButton, testButton, exportButton]
                windowButtons: titleButtons
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8
                Item { id: macButtons; visible: Qt.platform.os === "osx"; Layout.preferredWidth: 72 }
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
                    enabled: !root.request && !root.trainer.busy
                    onClicked: exportPicker.open()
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
                WindowControls { id: titleButtons; visible: Qt.platform.os !== "osx" }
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
                        primary: !root.exported
                        iconName: "package"
                        text: qsTr("Export dataset")
                        enabled: !root.request && !root.trainer.busy && !root.trainingRunning
                            && root.count("reviewed") >= 3
                        onClicked: root.call("detector_export_dataset", {})
                    }
                    StitchButton {
                        objectName: "trainerOpenTraining"
                        visible: root.count("queued") === 0 && root.count("reviewed") > 0
                        primary: root.exported
                        iconName: "sparkles"
                        text: qsTr("Train model")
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
