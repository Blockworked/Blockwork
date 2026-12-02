import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import com.blockworked.Blockstitch 1.0

AppDialog {
    id: root
    objectName: "communityMacrosDialog"
    required property var daemonCall
    title: qsTr("Community macros")
    width: Math.min(620, parent.width - 32)
    showClose: !downloading
    closePolicy: downloading ? Popup.NoAutoClose : Popup.CloseOnEscape

    property var items: []
    property var selected: null
    property var versions: []
    property string error: ""
    property bool busy: false
    property bool downloading: false
    property int serial: 0
    property int pageNumber: 1
    property int nextPage: 0
    property string search: ""

    function openBrowser() {
        query.text = "";
        search = "";
        open();
        list(1);
    }

    function request(command, args, done) {
        const requestSerial = ++serial;
        error = "";
        busy = true;
        daemonCall(command, args, result => {
            if (requestSerial !== serial) return;
            busy = false;
            done(result);
        }, message => {
            if (requestSerial !== serial) return;
            busy = false;
            downloading = false;
            error = message;
        });
    }

    function list(page) {
        selected = null;
        versions = [];
        items = [];
        nextPage = 0;
        pageNumber = page;
        request("community_macros", { query: search, page: page }, result => {
            items = result.items;
            nextPage = result.next_page || 0;
        });
    }

    function preview(item) {
        selected = item;
        versions = [item.version];
        request("community_macro_detail", { slug: item.slug }, result => {
            versions = result.versions;
        });
    }

    function blockLabel(block) {
        switch (block.kind) {
        case "when_ran": return qsTr("WHEN RUN");
        case "wait": return qsTr("Wait %1 ms").arg(block.milliseconds);
        case "log": return qsTr("Log %1").arg(block.message);
        default: return "";
        }
    }

    onClosed: {
        ++serial;
        busy = false;
        downloading = false;
    }

    contentItem: ColumnLayout {
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            visible: !root.selected
            StitchTextField {
                id: query
                Layout.fillWidth: true
                placeholderText: qsTr("Search macros")
                onAccepted: searchButton.clicked()
            }
            StitchButton {
                id: searchButton
                text: qsTr("Search")
                onClicked: { root.search = query.text.trim(); root.list(1); }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: root.busy || !!root.error
            textFormat: Text.PlainText
            text: root.error || (root.downloading ? qsTr("Verifying download…") : qsTr("Loading…"))
            color: root.error ? Theme.danger : Theme.textDim
            wrapMode: Text.WordWrap
            font.pixelSize: 13
        }

        StitchScrollView {
            id: view
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(420, Math.max(160, root.parent.height - 220))
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

            Column {
                width: view.availableWidth
                spacing: 8

                Text {
                    visible: !root.selected && !root.busy && !root.error && !root.items.length
                    text: qsTr("No macros found.")
                    color: Theme.textDim
                    font.pixelSize: 13
                }
                Repeater {
                    model: root.selected ? [] : root.items
                    delegate: Column {
                        required property var modelData
                        width: view.availableWidth
                        spacing: 4
                        StitchButton {
                            width: parent.width
                            text: modelData.metadata.name
                            Accessible.name: qsTr("Preview %1").arg(modelData.metadata.name)
                            onClicked: root.preview(modelData)
                        }
                        Text {
                            width: parent.width
                            textFormat: Text.PlainText
                            text: qsTr("%1 · %2").arg(modelData.publisher.name).arg(modelData.version)
                            color: Theme.textDim
                            font.pixelSize: 12
                        }
                        Rectangle { width: parent.width; height: 1; color: Theme.borderSoft }
                    }
                }

                Column {
                    visible: !!root.selected
                    width: parent.width
                    spacing: 8

                    Text {
                        width: parent.width
                        text: root.selected?.metadata.name || ""
                        textFormat: Text.PlainText
                        color: Theme.text
                        font.bold: true
                        font.pixelSize: 16
                        wrapMode: Text.Wrap
                    }
                    Text {
                        width: parent.width
                        text: root.selected?.metadata.description || ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Theme.textDim
                    }
                    Text {
                        width: parent.width
                        text: root.selected ? qsTr("By %1 · Version %2").arg(root.selected.publisher.name).arg(root.selected.version) : ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Theme.textDim
                    }
                    Flow {
                        width: parent.width
                        spacing: 6
                        visible: root.versions.length > 1
                        Repeater {
                            model: root.versions
                            delegate: StitchButton {
                                required property string modelData
                                text: modelData
                                enabled: !root.busy && root.selected?.version !== modelData
                                onClicked: root.request("community_macro_version",
                                    { slug: root.selected.slug, version: modelData }, result => { root.selected = result; })
                            }
                        }
                    }
                    Text {
                        text: qsTr("Trigger")
                        color: Theme.text
                        font.bold: true
                    }
                    Text {
                        width: parent.width
                        text: qsTr("Runs when you choose Run in Blockwork.")
                        wrapMode: Text.Wrap
                        color: Theme.textDim
                    }
                    Text {
                        text: qsTr("Block preview")
                        color: Theme.text
                        font.bold: true
                    }
                    Repeater {
                        model: root.selected?.metadata.preview || []
                        delegate: Column {
                            id: stack
                            required property var modelData
                            width: parent.width
                            spacing: 3
                            Repeater {
                                model: stack.modelData
                                delegate: Text {
                                    required property var modelData
                                    width: parent.width
                                    text: root.blockLabel(modelData)
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    color: Theme.text
                                    font.pixelSize: 13
                                }
                            }
                        }
                    }
                    Text {
                        text: qsTr("Permissions and setup")
                        color: Theme.text
                        font.bold: true
                    }
                    Text {
                        width: parent.width
                        text: qsTr("No guarded permissions or external setup required.")
                        wrapMode: Text.Wrap
                        color: Theme.textDim
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            StitchButton {
                visible: !!root.selected
                text: qsTr("Back to macros")
                enabled: !root.downloading
                onClicked: { ++root.serial; root.selected = null; root.busy = false; root.error = ""; }
            }
            StitchButton {
                visible: !root.selected && root.pageNumber > 1
                text: qsTr("Previous")
                enabled: !root.busy
                onClicked: root.list(root.pageNumber - 1)
            }
            Item { Layout.fillWidth: true }
            StitchButton {
                visible: !root.selected && root.nextPage > 0
                text: qsTr("Next")
                enabled: !root.busy
                onClicked: root.list(root.nextPage)
            }
            StitchButton {
                objectName: "reviewCommunityMacro"
                visible: !!root.selected
                enabled: !root.busy
                primary: true
                text: qsTr("Review import")
                onClicked: {
                    root.downloading = true;
                    root.request("community_macro_review", { release: root.selected }, () => root.close());
                }
            }
        }
    }
}
