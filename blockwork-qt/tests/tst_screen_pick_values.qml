import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import com.blockworked.Blockwork 1.0

Item {
    id: scene
    width: 1200; height: 800
    property var calls: []
    function invoke(command, args) { calls.push({command: command, args: args}); }
    MockBridge { id: bridge; silent: true }
    Component {
        id: editorComponent
        EditorPage {
            width: scene.width; height: scene.height
            invoke: scene.invoke
            appBridge: bridge
            appState: ({
                current_macro: {id:"macro", name:"Test", speed_multiplier:1, settings:{always_listen:false}, signals:[], variables:[], lists:[], comments:[],
                    floating_values:[], block_defs:[], strands:[{id:"strand",x:40,y:40,instructions:[{id:"run",type:"WhenRan"}]}]},
                recording_phase:{phase:"Idle"}, key_capture:null, can_undo:false, can_redo:false,
                record_mouse_movement:false, record_mouse_relative:false, absolute_mouse_position_available:true
            })
        }
    }
    TestCase {
        name: "ScreenPickValues"
        when: windowShown
        function all(object) {
            let found = [object];
            const list = object.data || object.children || [];
            for (let k = 0; k < list.length; ++k) found = found.concat(all(list[k]));
            return found;
        }
        function test_number_values() {
            const page = createTemporaryObject(editorComponent, scene);
            compare(page.numberValue(7), { kind: "Number", value: 7 });
        }
        function test_a_point_pick_fills_the_reporter() {
            const page = createTemporaryObject(editorComponent, scene);
            const picker = all(page).find(o => typeof o.setValueRegion === "function");
            verify(!!picker);
            scene.calls = [];
            const location = { strandId: "strand", path: [{ index: 0 }] };
            picker.setValueRegion({ point: true, location: location, value: { kind: "Op", op: "ScreenPoint", args: [] } }, 10.4, 20.6, 0, 0);
            const put = scene.calls.find(c => c.command === "put_value");
            verify(!!put);
            compare(put.args.value.args, [{ kind: "Number", value: 10 }, { kind: "Number", value: 21 }]);
            scene.calls = [];
            picker.setValueRegion({ location: location, value: { kind: "Op", op: "ScreenRegion", args: [] } }, 1, 2, 30.2, 40.7);
            compare(scene.calls[0].args.value.args.map(v => v.value), [1, 2, 30, 41]);
        }
    }
}
