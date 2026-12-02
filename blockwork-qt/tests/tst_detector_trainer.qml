import QtQuick
import QtTest
import com.blockworked.Blockwork 1.0

Item {
    id: scene
    width: 820
    height: 620
    property var actions: []
    property var windowData: { return { id: "fixture", title: "Test target", app: "Fixture", x: 10, y: 20 }; }
    property var example: ({
        id: "sample", session: { id: "first", window: scene.windowData }, review: "queued",
        intended_negative: false, boxes: [], width: 512, height: 512,
        image_path: decodeURIComponent(Qt.resolvedUrl("../../res/icons/blockwork.png").toString().replace(/^file:\/\//, ""))
    })

    MockBridge {
        id: bridge
        answers: ({
            detector_project: { path: "/fixtures/trainer", labels: ["target"], splits: {}, samples: [scene.example] },
            detector_windows: [scene.windowData],
            detector_export_dataset: { folder: "/fixtures/dataset", images: [6, 2, 2], sessions: [3, 1, 1], negatives: 4, boxes: 6 },
            list_models: [
                { id: "mc-player-320-v1", installed: false },
                { id: "doors", installed: true }
            ],
            detector_replay: {
                hits: 1, misses: 1, false_detections: 0, recall: 0.5, precision: 1, median_ms: 12.4, slowest_ms: 30.2,
                passed: true,
                samples: [{
                    id: "sample", latency_ms: 12.4, false_detections: [],
                    hits: [{ label: "target", x: 10, y: 10, width: 100, height: 100, score: 0.9 }],
                    misses: [{ label: "target", x: 300, y: 300, width: 50, height: 50 }]
                }]
            },
            detector_install_model: "Front doors"
        })
    }

    Component {
        id: component
        DetectorTrainerPage {
            anchors.fill: parent
            appBridge: bridge
            appState: ({
                hotkey_bindings: [{ action: { type: "CaptureExample" }, combo_display: "F8" }],
                detector_trainer: { revision: 1 }
            })
            invoke: (command, args) => scene.actions.push({ command, args })
        }
    }

    TestCase {
        name: "DetectorTrainer"
        when: windowShown

        function test_open_reopen_review_and_disarm() {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            const image = findChild(page, "trainerPicture");
            tryCompare(image, "status", Image.Ready);
            const approve = findChild(page, "trainerApprove");
            verify(approve.enabled);
            approve.clicked();
            compare(page.sampleId, "sample");
            compare(page.errorText, "Draw a box around the object before approving this example.");

            page.call("detector_windows");
            const arm = findChild(page, "trainerArm");
            verify(arm.enabled);
            arm.clicked();
            compare(bridge.calls[bridge.calls.length - 1], { command: "detector_arm", args: { windowId: "fixture" } });

            page.appState = { detector_trainer: { armed: scene.windowData, revision: 1 }, hotkey_bindings: [] };
            compare(arm.text, "Stop capturing");
            arm.clicked();
            compare(scene.actions[scene.actions.length - 1].command, "detector_disarm");

            const draw = findChild(page, "trainerDrawBoxes");
            tryVerify(() => draw.width >= 256 && draw.height >= 256);
            waitForRendering(image);
            mouseDrag(draw, draw.width / 4, draw.height / 4, draw.width / 2, draw.height / 2);
            compare(page.boxes.length, 1);
            compare(page.boxes[0].label, "target");
            verify(Math.abs(page.boxes[0].x - 128) <= 2, JSON.stringify({ box: page.boxes[0], width: draw.width, height: draw.height }));
            verify(Math.abs(page.boxes[0].y - 128) <= 2);
            verify(Math.abs(page.boxes[0].width - 256) <= 3);
            verify(Math.abs(page.boxes[0].height - 256) <= 3);
            verify(approve.enabled);
            const drawn = page.boxes;
            bridge.failure = "Could not save the example.";
            try {
                approve.clicked();
                compare(page.errorText, bridge.failure);
                compare(page.sampleId, "sample");
                compare(page.boxes, drawn);
            } finally {
                bridge.failure = "";
            }
            approve.clicked();
            compare(bridge.calls[bridge.calls.length - 1], {
                command: "detector_review_sample",
                args: { sampleId: "sample", review: "reviewed", boxes: drawn }
            });
            // The queue moves on; with nothing left it shows the empty state.
            compare(page.sampleId, "");
        }

        function test_default_folder_and_review_order() {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            const dialog = findChild(page, "trainerNewProject");
            dialog.open();
            findChild(dialog, "trainerProjectLabels").text = "door, sign";
            dialog.accept();
            compare(bridge.calls[bridge.calls.length - 1], {
                command: "detector_open_project", args: { labels: ["door", "sign"] }
            });

            page.project = Object.assign({}, page.project, {
                samples: [Object.assign({}, scene.example, { id: "negative", intended_negative: true }), scene.example]
            });
            const order = findChild(page, "trainerReviewOrder");
            order.activated(1);
            compare(page.sampleId, "sample");
            order.activated(2);
            compare(page.sampleId, "negative");
            order.activated(0);
            compare(page.shown.map(row => row.id), ["negative", "sample"]);
        }

        function test_export_reports_split_counts() {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            const exportButton = findChild(page, "trainerExport");
            verify(exportButton.visible && exportButton.enabled);
            page.call("detector_export_dataset", { path: "/fixtures/dataset" });
            compare(bridge.calls[bridge.calls.length - 1].command, "detector_export_dataset");
            compare(page.notice, "Exported 6 training, 2 validation and 2 test images to /fixtures/dataset.");
            page.project = Object.assign({}, page.project, {
                splits: { first: "test" },
                samples: [Object.assign({}, scene.example, { review: "reviewed" })]
            });
            compare(page.sampleStatus(page.project.samples[0]), "Reviewed, test split");
            page.appState = { detector_trainer: { busy: true, revision: 1 }, hotkey_bindings: [] };
            verify(!exportButton.enabled);
        }

        function test_replay_shows_results_and_installs_a_passing_model() {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            tryCompare(page, "request", "");
            page.openModelTest();
            tryVerify(() => !!page.installedModels);
            compare(page.installedModels, ["doors"]);
            const replay = findChild(page, "trainerReplay");
            verify(!replay.enabled);
            const picker = findChild(page, "trainerModelPicker");
            picker.activated(0);
            compare(page.model, "doors");
            const minScore = findChild(page, "trainerMinScore");
            minScore.text = "2";
            verify(!replay.enabled);
            minScore.text = "0.4";
            verify(replay.enabled);
            replay.clicked();
            compare(bridge.calls[bridge.calls.length - 1], { command: "detector_replay", args: { model: "doors", minScore: 0.4 } });
            compare(findChild(page, "trainerReplaySummary").text,
                "1 hits, 1 misses and 0 false detections on 1 test examples. Recall 50%, precision 100%. Median 12 ms, slowest 30 ms.");
            compare(page.replayResult.misses.length, 1);
            verify(findChild(page, "trainerSampleReplay").text.startsWith("Replay: 1 hits (green), 1 misses (yellow)"));

            const install = findChild(page, "trainerInstall");
            verify(install.visible && !install.enabled);
            findChild(page, "trainerModelName").text = " Front doors ";
            verify(install.enabled);
            install.clicked();
            compare(bridge.calls[bridge.calls.length - 1], { command: "detector_install_model", args: { name: "Front doors" } });
            compare(page.installedModels, ["Front doors", "doors"]);
            verify(page.notice.startsWith("Installed as Front doors."));
        }

        function test_project_dashboard_lists_and_opens() {
            const saved = bridge.answers;
            bridge.answers = Object.assign({}, saved, {
                detector_project: null,
                detector_projects: {
                    folder: "/home/fixture/.config/Blockwork/detector-projects",
                    projects: [{
                        path: "/fixtures/saved-project", name: "saved-project", labels: ["door", "exit sign"],
                        samples: 4, reviewed: 2, modified: 1700000000000, error: null
                    }]
                }
            });
            try {
                const page = createTemporaryObject(component, scene);
                tryCompare(page, "projectsLoaded", true);
                compare(page.project, null);
                compare(page.projectsFolder, "/home/fixture/.config/Blockwork/detector-projects");
                const list = findChild(page, "trainerProjects");
                tryCompare(list, "count", 1);
                verify(findChild(page, "trainerProjectsFolder").text.indexOf("detector-projects") >= 0);
                findChild(list, "trainerProjectOpen").clicked();
                compare(bridge.calls[bridge.calls.length - 1], {
                    command: "detector_open_project", args: { path: "/fixtures/saved-project" }
                });
            } finally {
                bridge.answers = saved;
            }
        }

        function test_project_actions_rename_and_delete() {
            const saved = bridge.answers;
            bridge.answers = Object.assign({}, saved, {
                detector_project: null,
                detector_projects: {
                    folder: "/home/fixture/.config/Blockwork/detector-projects",
                    projects: [{
                        path: "/fixtures/saved-project", name: "project-1234", title: "Exit signs",
                        labels: ["exit sign"], samples: 3, reviewed: 1, modified: 1700000000000, error: null
                    }]
                }
            });
            try {
                const page = createTemporaryObject(component, scene);
                tryCompare(page, "projectsLoaded", true);
                const rename = findChild(page, "trainerRenameProject");
                rename.project = page.projectEntries[0];
                rename.open();
                const field = findChild(rename, "trainerRenameField");
                tryCompare(field, "text", "Exit signs");
                field.text = "Doors";
                rename.accept();
                const renamed = bridge.calls.filter(call => call.command === "detector_rename_project").pop();
                compare(renamed.args.name, "Doors");
                compare(renamed.args.path, "/fixtures/saved-project");
                const remove = findChild(page, "trainerDeleteProject");
                remove.project = page.projectEntries[0];
                remove.open();
                remove.accept();
                const removed = bridge.calls.filter(call => call.command === "detector_delete_project").pop();
                compare(removed.args.path, "/fixtures/saved-project");
            } finally {
                bridge.answers = saved;
            }
        }

        function test_undo_and_redo_reviews() {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            findChild(page, "trainerDiscard").clicked();
            compare(bridge.calls[bridge.calls.length - 1].args.review, "discarded");
            tryCompare(page, "canUndo", true);
            findChild(page, "trainerUndo").clicked();
            compare(bridge.calls[bridge.calls.length - 1], {
                command: "detector_review_sample",
                args: { sampleId: "sample", review: "queued", boxes: [] }
            });
            tryCompare(page, "canRedo", true);
            tryCompare(page, "canUndo", false);
            findChild(page, "trainerRedo").clicked();
            compare(bridge.calls[bridge.calls.length - 1], {
                command: "detector_review_sample",
                args: { sampleId: "sample", review: "discarded", boxes: [] }
            });
            tryCompare(page, "canUndo", true);
            tryCompare(page, "canRedo", false);
        }

        function test_rename_label_updates_the_project() {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            const dialog = findChild(page, "trainerRenameLabelDialog");
            dialog.openFor("target");
            const field = findChild(dialog, "trainerRenameLabelField");
            tryCompare(field, "text", "target");
            field.text = "door";
            dialog.accept();
            const rename = bridge.calls.filter(call => call.command === "detector_rename_label").pop();
            compare(rename.args, { from: "target", to: "door" });
        }

        function test_native_training_dialog() {
            const saved = bridge.answers;
            try {
                bridge.answers = Object.assign({}, saved, {
                    detector_training_status: { ready: false, venv: "/fixtures/venv", job: null }
                });
                const page = createTemporaryObject(component, scene);
                tryCompare(page, "sampleId", "sample");
                page.openTraining();
                const dialog = findChild(page, "trainerTrainModel");
                tryCompare(dialog, "opened", true);
                const setup = findChild(dialog, "trainerTrainingSetup");
                tryCompare(setup, "visible", true);
                setup.clicked();
                verify(!!bridge.calls.find(call => call.command === "detector_training_setup"));
                dialog.close();

                bridge.answers = Object.assign({}, saved, {
                    detector_training_status: { ready: true, venv: "/fixtures/venv", job: null }
                });
                page.openTraining();
                tryCompare(dialog, "opened", true);
                tryVerify(() => !!page.training && page.training.ready);
                page.trainDataset = "/fixtures/dataset";
                findChild(dialog, "trainerTrainEpochs").text = "10";
                const start = findChild(dialog, "trainerTrainStart");
                tryVerify(() => start.enabled);
                start.clicked();
                const train = bridge.calls.filter(call => call.command === "detector_train_model").pop();
                compare(train.args, {
                    dataset: "/fixtures/dataset", base: "yolov8n.pt", epochs: 10, imageSize: 320
                });
            } finally {
                bridge.answers = saved;
            }
        }
    }
}
