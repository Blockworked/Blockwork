import QtQuick
import QtTest
import com.blockworked.Blockwork 1.0

Item {
    id: scene
    width: 1280
    height: 900
    property var state: ({ current_macro: null, key_capture: null })
    property var preview: null

    MockBridge { id: bridge; silent: true }
    EditorPage {
        id: editor
        anchors.fill: parent
        invoke: () => {}
        appBridge: bridge
        appState: scene.state
        completedTrace: scene.preview
    }

    TestCase {
        name: "ActivityTracePreview"
        when: windowShown
        property var fixture

        function initTestCase() {
            const request = new XMLHttpRequest();
            request.open("GET", Qt.resolvedUrl("fixture.json"), false);
            request.send();
            verify(request.responseText.length > 0, "saved runner fixture");
            fixture = JSON.parse(request.responseText);
        }

        function canvasOf(item) {
            if (item.isBlockCanvas)
                return item;
            for (const child of item.children) {
                const found = canvasOf(child);
                if (found) return found;
            }
            return null;
        }

        function test_completedTraceLinks() {
            scene.state = fixture.state;
            const list = findChild(editor, "activityList");
            let activity = list.parent;
            while (activity && activity.blockRequested === undefined)
                activity = activity.parent;
            verify(activity);
            activity.expanded = true;
            const tab = findChild(editor, "activityTraceTab");
            verify(tab);
            verify(!tab.visible);
            tryVerify(() => list.visible);

            scene.preview = fixture.trace;
            tryCompare(activity, "height", activity.panelHeight);
            tryVerify(() => tab.visible && tab.width > 0 && tab.height > 0);
            mouseClick(tab);
            tryCompare(activity, "showingTrace", true);
            compare(activity.statusText(), "Completed manual run");
            const traceList = findChild(editor, "activityTraceList");
            tryVerify(() => traceList.visible && traceList.itemAtIndex(0));
            tryVerify(() => traceList.mapToItem(activity, 0, 0).y >= activity.stripHeight);
            compare(traceList.count, 1);

            const macro = fixture.state.current_macro;
            const canvas = canvasOf(editor);
            compare(canvas.documentId, macro.id);
            const ids = fixture.callerIds.concat([fixture.failureId]);
            const labels = ["Caller 1 - Validate order", "Caller 2 - Check address", "Failed block - Throw Error"];
            for (let i = 0; i < ids.length; ++i) {
                const id = ids[i];
                const button = findChild(traceList.itemAtIndex(0), "traceBlock-" + id);
                verify(button);
                compare(button.text.toLowerCase(), labels[i].toLowerCase());
                verify(button.enabled);
                mouseClick(button);
                tryCompare(canvas.canvasState, "flashId", id);
                tryVerify(() => {
                    const block = canvas.findBlockItem(canvas.workspaceItem, id);
                    if (!block) return false;
                    const point = block.mapToItem(canvas, 10, 10);
                    return block.visible && point.x >= 0 && point.x < canvas.width
                        && point.y >= 0 && point.y < canvas.height;
                });
            }

            const shortened = Object.assign({}, macro, {
                strands: macro.strands.map(strand => Object.assign({}, strand, {
                    instructions: strand.instructions.filter(instruction => instruction.id !== fixture.failureId)
                }))
            });
            scene.state = Object.assign({}, fixture.state, { current_macro: shortened });
            const missing = findChild(traceList.itemAtIndex(0), "traceBlock-" + fixture.failureId);
            tryCompare(missing, "enabled", false);
            compare(missing.text, "Failed block - Block removed");

            scene.state = Object.assign({}, fixture.state, {
                current_macro: Object.assign({}, macro, { id: "other-document" })
            });
            tryVerify(() => !tab.visible && !traceList.visible);
            tryVerify(() => list.visible);

            scene.state = fixture.state;
            scene.preview = { documentId: macro.id, failures: [] };
            tryVerify(() => tab.visible);
            mouseClick(tab);
            tryVerify(() => traceList.visible);
            compare(traceList.count, 0);

            scene.preview = null;
            tryVerify(() => !tab.visible && !traceList.visible && list.visible);
        }
    }
}
