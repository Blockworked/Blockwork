import QtQuick
import QtQuick.Controls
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
            detector_preview_window: {
                image: Qt.resolvedUrl("../../res/icons/blockwork.png").toString(),
                width: 512, height: 512
            },
            detector_export_dataset: { folder: "/fixtures/dataset", images: [6, 2, 2], sessions: [3, 1, 1], negatives: 4, boxes: 6 },
            list_models: [
                { id: "mc-player-320-v1", installed: false },
                { id: "doors", installed: true }
            ],
            detector_replay: {
                hits: 1, misses: 1, false_detections: 0, recall: 0.5, precision: 1, median_ms: 12.4, slowest_ms: 30.2,
                passed: false,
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

        function test_pick_capture_region_from_preview() {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            const pick = findChild(page, "trainerPickRegion");
            verify(!pick.visible);
            page.project = Object.assign({}, page.project, { samples: [] });
            page.call("detector_windows");
            verify(pick.visible && pick.enabled);
            pick.clicked();

            const dialog = findChild(page, "trainerRegionDialog");
            tryCompare(dialog, "opened", true);
            const draw = findChild(dialog, "trainerRegionImage");
            tryVerify(() => draw.visible && draw.width > 10);
            const accept = dialog.standardButton(Dialog.Ok);
            verify(!accept.enabled);
            mouseDrag(draw, draw.width / 4, draw.height / 4, draw.width / 2, draw.height / 2);
            verify(accept.enabled);
            accept.clicked();
            const saved = bridge.calls[bridge.calls.length - 1];
            compare(saved.command, "detector_set_capture_region");
            verify(Math.abs(saved.args.region.x - 128) <= 2);
            verify(Math.abs(saved.args.region.y - 128) <= 2);
            verify(Math.abs(saved.args.region.width - 256) <= 3);
            verify(Math.abs(saved.args.region.height - 256) <= 3);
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
            page.project = Object.assign({}, page.project, {
                samples: ["a", "b", "c"].map(id => Object.assign({}, scene.example, { id: id, review: "reviewed" }))
            });
            const exportButton = findChild(page, "trainerExport");
            verify(exportButton.visible && exportButton.enabled);
            page.call("detector_export_dataset", { path: "/fixtures/dataset" });
            compare(bridge.calls[bridge.calls.length - 1].command, "detector_export_dataset");
            compare(page.notice, "Exported 6 training, 2 validation and 2 test images to /fixtures/dataset.");
            compare(page.sampleStatus(page.project.samples[0]), "Reviewed");
            page.appState = { detector_trainer: { busy: true, revision: 1 }, hotkey_bindings: [] };
            verify(!exportButton.enabled);
        }

        function test_replay_shows_results_and_installs_with_low_recall() {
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

        function test_header_shows_logo() {
            const page = createTemporaryObject(component, scene);
            const logo = findChild(page, "pageHeaderLogo");
            verify(logo);
            compare(logo.visible, Qt.platform.os !== "osx");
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
                    detector_training_status: { ready: false, installed: false, venv: "/fixtures/venv", job: null }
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

                page.project = Object.assign({}, page.project, {
                    samples: ["a", "b", "c"].map(id => Object.assign({}, scene.example, { id: id, review: "reviewed" }))
                });
                bridge.answers = Object.assign({}, saved, {
                    detector_training_status: { ready: true, installed: true, venv: "/fixtures/venv", job: null },
                    detector_training_remove: 123456789
                });
                page.openTraining();
                tryCompare(dialog, "opened", true);
                tryVerify(() => !!page.training && page.training.ready);
                const showDataset = findChild(dialog, "trainerShowDataset");
                tryVerify(() => showDataset.enabled);
                showDataset.clicked();
                verify(!!bridge.calls.find(call => call.command === "detector_show_dataset_folder"));
                findChild(dialog, "trainerTrainEpochs").text = "10";
                const start = findChild(dialog, "trainerTrainStart");
                tryVerify(() => start.enabled);
                bridge.answers = Object.assign({}, bridge.answers, {
                    detector_training_status: {
                        ready: true, installed: true, venv: "/fixtures/venv",
                        job: {
                            stage: "train", message: "Training...", detail: "Epoch 1 of 10",
                            progress: 0.1, running: true, done: false, cancelled: false,
                            error: null, model: null, log: []
                        }
                    }
                });
                start.clicked();
                tryVerify(() => page.trainingRunning);
                const train = bridge.calls.filter(call => call.command === "detector_train_model").pop();
                compare(train.args, {
                    base: "yolov8n.pt", epochs: 10, imageSize: 320
                });
            } finally {
                bridge.answers = saved;
            }
        }

        function test_training_progress_and_remove_dependencies() {
            const saved = bridge.answers;
            try {
                const running = {
                    stage: "packages", message: "Downloading torch-2.8.0-cp311",
                    detail: "300.5M of 800.0M, 12.3MB/s", progress: 0.45,
                    running: true, done: false, cancelled: false, error: null, model: null,
                    log: ["Collecting torch", "Downloading torch-2.8.0-cp311.whl (779.9 MB)"]
                };
                bridge.answers = Object.assign({}, saved, {
                    detector_training_status: {
                        ready: true, installed: true, venv: "/fixtures/venv", job: running
                    }
                });
                const page = createTemporaryObject(component, scene);
                tryCompare(page, "sampleId", "sample");
                page.openTraining();
                const dialog = findChild(page, "trainerTrainModel");
                tryCompare(dialog, "opened", true);
                tryVerify(() => !!page.training && !!page.training.job);
                compare(page.training.job.progress, 0.45);
                const log = findChild(dialog, "trainerTrainingLog");
                tryVerify(() => log.text.indexOf("Downloading torch") >= 0);
                tryCompare(findChild(dialog, "trainerTrainingRemove"), "visible", false);

                // The poll refreshes the log and progress while the job runs.
                const advanced = Object.assign({}, running, {
                    progress: 0.62, detail: "500.0M of 800.0M, 18.1MB/s",
                    log: running.log.concat(["500.0M of 800.0M, 18.1MB/s"])
                });
                bridge.answers = Object.assign({}, bridge.answers, {
                    detector_training_status: {
                        ready: true, installed: true, venv: "/fixtures/venv", job: advanced
                    }
                });
                tryVerify(() => page.training.job.progress === 0.62, 4000);
                tryVerify(() => log.text.indexOf("500.0M of 800.0M") >= 0, 4000);

                findChild(dialog, "trainerTrainingStop").clicked();
                verify(!!bridge.calls.find(call => call.command === "detector_training_cancel"));
                dialog.close();

                // Idle again: removing the environment asks first, then deletes it.
                bridge.answers = Object.assign({}, saved, {
                    detector_training_status: { ready: true, installed: true, venv: "/fixtures/venv", job: null },
                    detector_training_remove: 123456789
                });
                page.openTraining();
                tryVerify(() => !!page.training && page.training.installed);
                const remove = findChild(dialog, "trainerTrainingRemove");
                tryCompare(remove, "visible", true);
                remove.clicked();
                const confirm = findChild(page, "trainerRemoveTraining");
                tryCompare(confirm, "opened", true);
                compare(confirm.width, 444);
                compare(confirm.contentItem.width, confirm.availableWidth);
                bridge.answers = Object.assign({}, bridge.answers, {
                    detector_training_status: { ready: false, installed: false, venv: "/fixtures/venv", job: null }
                });
                confirm.accept();
                verify(!!bridge.calls.find(call => call.command === "detector_training_remove"));
                tryVerify(() => !page.training.installed);
                verify(page.trainModelNotice.indexOf("freed") >= 0 && page.trainModelNotice.indexOf("MB") >= 0, page.trainModelNotice);
            } finally {
                bridge.answers = saved;
            }
        }

        function test_approving_top_moves_to_next_top() {
            const saved = bridge.answers;
            try {
            const page = createTemporaryObject(component, scene);
            tryCompare(page, "sampleId", "sample");
            const samples = ["a", "b", "c", "d"].map(id => Object.assign({}, scene.example, {
                id: id, review: "queued", intended_negative: true, boxes: []
            }));
            page.project = Object.assign({}, page.project, { samples: samples });
            page.filter = "queued";
            page.selectSample(samples[0]);
            compare(page.shownIndex, 0);
            page.review("reviewed");
            compare(page.sampleId, "b");

            // The project can refresh before the reply lands. The reviewed
            // example is already gone from shown, so pick the new top.
            const base = page.project;
            const next = ["b", "c", "d"].map(id => Object.assign({}, scene.example, {
                id: id, review: "queued", intended_negative: true, boxes: []
            }));
            page.project = Object.assign({}, base, { samples: next });
            bridge.answers = Object.assign({}, bridge.answers, {
                detector_project: Object.assign({}, base, { samples: next })
            });
            page.selectSample(next[0]);
            bridge.silent = true;
            try {
                page.review("reviewed");
                page.project = Object.assign({}, base, { samples: next.slice(1) });
                bridge.answers = Object.assign({}, bridge.answers, {
                    detector_project: Object.assign({}, base, { samples: next.slice(1) })
                });
            } finally {
                bridge.silent = false;
            }
            bridge.replyKey = "trainer-detector_review_sample";
            bridge.replyJson = "null";
            bridge.replyError = "";
            bridge.replySerial++;
            compare(page.sampleId, "c");
            } finally {
                bridge.answers = saved;
                bridge.silent = false;
            }
        }

        function test_finished_training_can_restart() {
            const saved = bridge.answers;
            try {
                const runningJob = {
                    project: "/fixtures/trainer", stage: "test", message: "Testing the model",
                    running: true, done: false, progress: null, log: []
                };
                const doneJob = Object.assign({}, runningJob, {
                    stage: "done", running: false, done: true, model: "/fixtures/best.onnx",
                    installed_model: "Front doors", report: saved.detector_replay
                });
                bridge.answers = Object.assign({}, saved, {
                    detector_training_status: { ready: true, installed: true, job: runningJob }
                });
                const page = createTemporaryObject(component, scene);
                tryCompare(page, "sampleId", "sample");
                page.project = Object.assign({}, page.project, {
                    samples: ["sample", "b", "c"].map(id => Object.assign({}, scene.example, { id: id, review: "reviewed" }))
                });
                page.openTraining();
                const dialog = findChild(page, "trainerTrainModel");
                tryCompare(dialog, "opened", true);
                tryVerify(() => page.trainingRunning);

                const close = findChild(dialog, "trainerTrainingClose");
                compare(close.text, "Run in background");
                close.clicked();
                tryCompare(dialog, "visible", false);
                bridge.answers = Object.assign({}, bridge.answers, {
                    detector_training_status: { ready: true, installed: true, job: doneJob }
                });
                tryVerify(() => !page.trainingRunning);
                page.openTraining();
                tryCompare(dialog, "opened", true);
                compare(dialog.installedName, "Front doors");
                compare(dialog.finished, true);
                verify(findChild(dialog, "trainerTrainingResult").visible);
                verify(findChild(dialog, "trainerTrainTest").visible);

                close.clicked();
                page.openTraining();
                tryCompare(dialog, "opened", true);
                tryCompare(findChild(dialog, "trainerTrainStart"), "visible", true);
                findChild(dialog, "trainerTrainLast").clicked();
                compare(dialog.finished, true);

                const trains = bridge.calls.filter(call => call.command === "detector_train_model").length;
                findChild(dialog, "trainerTrainAgain").clicked();
                compare(dialog.finished, false);
                tryCompare(findChild(dialog, "trainerTrainStart"), "visible", true);
                compare(bridge.calls.filter(call => call.command === "detector_train_model").length, trains);
            } finally {
                bridge.answers = saved;
            }
        }
    }
}
