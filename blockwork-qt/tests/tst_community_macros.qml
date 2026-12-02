import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockwork 1.0

Item {
    id: scene
    width: 800
    height: 700

    Component {
        id: filesComponent
        MacroFiles {
            property var bridge: MockBridge {}
            appState: ({})
            appBridge: bridge
            invoke: function(command, args) {}
        }
    }

    TestCase {
        name: "CommunityMacros"
        when: windowShown

        function test_preview_requests_a_review_of_the_selected_revision() {
            const files = createTemporaryObject(filesComponent, scene);
            const listing = {
                kind: "macro", slug: "first-run", version: "1.1.0",
                publisher: { name: "Fixture staff" },
                metadata: {
                    name: "First run", description: "Write to the run log.",
                    preview: [[{ kind: "when_ran" }, { kind: "wait", milliseconds: 250 }]]
                }
            };
            const original = Object.assign({}, listing, { version: "1.0.0", sha256: "fixture-sha" });
            files.bridge.answers = {
                community_macros: { items: [listing], next_page: null },
                community_macro_detail: { latest: listing, versions: ["1.1.0", "1.0.0"] },
                community_macro_version: original,
                community_macro_review: null
            };
            files.browseCommunity();
            const browser = findChild(files, "communityMacrosDialog");
            tryCompare(browser, "opened", true);
            compare(browser.items.length, 1);
            browser.preview(browser.items[0]);
            compare(browser.versions, ["1.1.0", "1.0.0"]);
            browser.request("community_macro_version", { slug: "first-run", version: "1.0.0" },
                result => { browser.selected = result; });
            compare(browser.blockLabel(browser.selected.metadata.preview[0][1]), "Wait 250 ms");
            const review = findChild(browser.contentItem, "reviewCommunityMacro");
            tryCompare(review, "enabled", true);
            mouseClick(review);
            compare(files.bridge.calls.length, 4);
            compare(files.bridge.calls[3], { command: "community_macro_review", args: { release: original } });
            tryCompare(browser, "opened", false);
        }
    }
}
