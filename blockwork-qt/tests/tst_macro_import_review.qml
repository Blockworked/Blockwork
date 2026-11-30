import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockwork 1.0

Item {
    id: scene
    width: 800; height: 700

    Component {
        id: filesComponent
        MacroFiles {
            property var calls: []
            appState: ({})
            appBridge: null
            invoke: function(command, args) { calls.push({ command, args }); }
        }
    }

    TestCase {
        name: "MacroImportReview"
        when: windowShown

        function openReview(files) {
            files.appState = { import_review: {
                name: "Relay dock",
                capabilities: [
                    { kind: "screen", guarded: true, risky: false },
                    { kind: "commands", guarded: true, risky: true }
                ],
                custom_settings: [],
                macros: ["Relay dock"],
                notes: []
            } };
            const dialog = findChild(files, "macroImportReview");
            tryCompare(dialog, "opened", true);
            return dialog;
        }

        function test_guarded_permissions_require_explicit_grants() {
            const files = createTemporaryObject(filesComponent, scene);
            const dialog = openReview(files);
            const screen = findChild(dialog.contentItem, "importPermission_screen");
            const commands = findChild(dialog.contentItem, "importPermission_commands");
            verify(!screen.checked);
            verify(!commands.checked);
            mouseClick(dialog.standardButton(Dialog.Ok));
            compare(files.calls[0], { command: "confirm_import_macro", args: { keepSettings: {}, allow: [] } });

            files.appState = {};
            openReview(files);
            mouseClick(findChild(dialog.contentItem, "importPermission_screen"));
            mouseClick(dialog.standardButton(Dialog.Ok));
            compare(files.calls[1], { command: "confirm_import_macro", args: { keepSettings: {}, allow: ["screen"] } });

            files.appState = {};
            openReview(files);
            verify(!findChild(dialog.contentItem, "importPermission_screen").checked);
            mouseClick(dialog.standardButton(Dialog.Cancel));
            compare(files.calls[2].command, "cancel_import_macro");
        }
    }
}
