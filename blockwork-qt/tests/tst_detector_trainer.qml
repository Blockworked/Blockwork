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
            detector_export_dataset: { folder: "/fixtures/dataset", images: [6, 2, 2], sessions: [3, 1, 1], negatives: 4, boxes: 6 }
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
            verify(!findChild(page, "trainerApprove").enabled);

            page.call("detector_windows");
            const arm = findChild(page, "trainerArm");
            verify(arm.enabled);
            arm.clicked();
            compare(bridge.calls[bridge.calls.length - 1], { command: "detector_arm", args: { windowId: "fixture" } });

            page.appState = { detector_trainer: { armed: scene.windowData, revision: 1 }, hotkey_bindings: [] };
            compare(arm.text, "Disarm");
            arm.clicked();
            compare(scene.actions[scene.actions.length - 1].command, "detector_disarm");

            const image = findChild(page, "trainerPicture");
            tryCompare(image, "status", Image.Ready);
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
            const approve = findChild(page, "trainerApprove");
            verify(approve.enabled);
            approve.clicked();
            compare(bridge.calls[bridge.calls.length - 1], {
                command: "detector_review_sample",
                args: { sampleId: "sample", review: "reviewed", boxes: page.boxes }
            });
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
    }
}
