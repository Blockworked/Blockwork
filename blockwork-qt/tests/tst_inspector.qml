import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import com.blockworked.Blockwork 1.0

Item {
    id: scene
    width: 400; height: 300
    property var calls: []
    property var answer: null
    readonly property var full: ({x: 640, y: 360, color: "#336699", notes: [],
        window: {title: "Notes", app: "editor", pid: 42, x: 600, y: 300, width: 800, height: 600, mouse_x: 40, mouse_y: 60},
        element: {app: "editor", window: "Notes", name: "Save", role: "button", enabled: true, x: 630, y: 350, width: 40, height: 20, window_only: false}})
    property string failure: ""
    property bool deferAnswer: false
    property var reply: null
    InspectorWindow {
        id: inspector
        call: (command, args, done) => {
            scene.calls = scene.calls.concat([{command: command, args: args}]);
            if (command === "window_at") done(scene.full.window, "");
            else if (scene.deferAnswer) scene.reply = done;
            else done(scene.answer, scene.failure);
        }
    }

    TestCase {
        name: "Inspector"
        when: windowShown
        function init() {
            scene.answer = scene.full;
            scene.calls = [];
            scene.failure = "";
            scene.deferAnswer = false;
            scene.reply = null;
            inspector.reading = null;
            inspector.errorText = "";
            inspector.show();
        }
        function cleanup() {
            if (inspector.picker.active) inspector.picker.cancel();
            inspector.hide();
        }
        function pick(x, y) {
            inspector.startPick();
            verify(inspector.picker.active);
            inspector.picker.pickAt({x: x, y: y});
            tryVerify(() => !inspector.picker.active);
            verify(inspector.visible);
        }
        function value(label) {
            const row = inspector.rows.find(r => r[0] === label);
            return row ? row[1] : null;
        }
        function test_reading_stays_at_clicked_point() {
            const button = findChild(inspector.contentItem, "inspectorPick");
            mouseClick(button);
            verify(inspector.picker.active);
            verify(!inspector.visible);
            const picker = inspector.picker;
            picker.lookAt({x: 640, y: 360});
            compare(scene.calls[0].command, "window_at");
            compare(picker.hover.title, "Notes");
            picker.pickAt({x: 640, y: 360});
            verify(picker.clearing);
            picker.lookAt({x: 500, y: 80});
            tryVerify(() => inspector.visible);
            compare(scene.calls[1].command, "inspect_at");
            compare(scene.calls[1].args, {x: 640, y: 360, ignore: picker.overlayTitle});
            compare(value("Mouse on screen"), "640, 360");
            compare(value("Mouse in window"), "40, 60");
            compare(value("Process ID"), "42");
            compare(value("Color"), "#336699");
            compare(value("Element"), "Save");
            scene.answer = {x: 1, y: 2, color: null, window: null, element: null, notes: []};
            wait(350);
            compare(scene.calls.length, 2);
            compare(value("Window"), "Notes");
            compare(button.text, "Pick again");
            pick(1, 2);
            compare(value("Mouse on screen"), "1, 2");
            compare(value("Color"), null);
            compare(value("Window"), "None");
        }
        function test_cancel_and_failed_pick_keep_previous_reading() {
            inspector.reading = scene.full;
            inspector.startPick();
            inspector.picker.cancel();
            verify(inspector.visible);
            compare(scene.calls.length, 0);
            compare(value("Window"), "Notes");
            scene.answer = null;
            scene.failure = "Pick again.";
            pick(1, 2);
            compare(inspector.errorText, scene.failure);
            compare(value("Window"), "Notes");
        }
        function test_canceled_reply_cannot_replace_new_pick() {
            scene.deferAnswer = true;
            inspector.startPick();
            inspector.picker.pickAt({x: 1, y: 2});
            tryVerify(() => !!scene.reply);
            inspector.picker.cancel();
            scene.deferAnswer = false;
            pick(640, 360);
            scene.reply({x: 1, y: 2}, "");
            compare(value("Window"), "Notes");
        }
        function test_missing_parts_say_why() {
            scene.answer = {x: 1, y: 2, color: null, window: null, element: null, notes: [["window", "listing windows isn't supported"]]};
            pick(1, 2);
            compare(value("Window"), "listing windows isn't supported");
            compare(value("App"), null);
        }
    }
}
