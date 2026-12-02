import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import com.blockworked.Blockstitch 1.0

// Browses one Community catalog section: macros (imported through the
// import review) or detection models (installed into the models folder).
AppDialog {
    id: root
    objectName: kind === "model" ? "communityModelsDialog" : "communityMacrosDialog"
    required property var daemonCall
    // "macro" or "model"
    property string kind: "macro"
    readonly property bool models: kind === "model"
    readonly property string commandBase: models ? "community_model" : "community_macro"
    signal installed(string id)

    title: models ? qsTr("Community models") : qsTr("Community macros")
    width: Math.min(680, parent ? parent.width - 32 : 680)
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
    property bool loaded: false

    function openBrowser() {
        query.text = "";
        search = "";
        selected = null;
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
        loaded = false;
        request(commandBase + "s", { query: search, page: page }, result => {
            items = result.items;
            nextPage = result.next_page || 0;
            loaded = true;
        });
    }

    function preview(item) {
        selected = item;
        versions = [item.version];
        request(commandBase + "_detail", { slug: item.slug }, result => {
            versions = result.versions;
        });
    }

    function pickVersion(version) {
        if (!selected || selected.version === version) return;
        request(commandBase + "_version", { slug: selected.slug, version: version }, result => { selected = result; });
    }

    function act() {
        downloading = true;
        if (models) {
            request("community_model_install", { release: selected }, id => {
                downloading = false;
                close();
                installed(id);
            });
        } else {
            request("community_macro_review", { release: selected }, () => close());
        }
    }

    function blockLabel(block) {
        switch (block.kind) {
        case "when_ran": return qsTr("WHEN RUN");
        case "wait": return qsTr("Wait %1 ms").arg(block.milliseconds);
        case "log": return qsTr("Log %1").arg(block.message);
        default: return "";
        }
    }

    function size(bytes) {
        return bytes >= 1024 * 1024 ? qsTr("%1 MB").arg((bytes / (1024 * 1024)).toFixed(1))
            : qsTr("%1 KB").arg(Math.max(1, Math.round(bytes / 1024)));
    }

    function byline(item) {
        return qsTr("By %1, version %2").arg(item.publisher.name).arg(item.version);
    }

    onClosed: {
        ++serial;
        busy = false;
        downloading = false;
    }

    component SectionTitle: Text {
        color: Theme.text
        font.pixelSize: 14
        font.weight: Font.DemiBold
        topPadding: 6
    }
    component Body: Text {
        color: Theme.textDim
        font.pixelSize: 13
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }

    contentItem: ColumnLayout {
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            visible: !root.selected
            spacing: 8
            StitchTextField {
                id: query
                Layout.fillWidth: true
                placeholderText: root.models ? qsTr("Search models and what they find") : qsTr("Search macros")
                onAccepted: searchButton.clicked()
            }
            StitchButton {
                id: searchButton
                iconName: "search"
                text: qsTr("Search")
                onClicked: { root.search = query.text.trim(); root.list(1); }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: !!root.selected
            StitchButton {
                iconName: "arrow-left"
                text: root.models ? qsTr("All models") : qsTr("All macros")
                enabled: !root.downloading
                onClicked: { ++root.serial; root.selected = null; root.busy = false; root.error = ""; }
            }
            Item { Layout.fillWidth: true }
        }

        Text {
            Layout.fillWidth: true
            visible: root.busy || !!root.error
            textFormat: Text.PlainText
            text: root.error || (root.downloading
                ? (root.models ? qsTr("Downloading and checking the model...") : qsTr("Verifying download..."))
                : qsTr("Loading..."))
            color: root.error ? Theme.danger : Theme.textDim
            wrapMode: Text.WordWrap
            font.pixelSize: 13
        }

        StitchScrollView {
            id: view
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(460, Math.max(200, (root.parent ? root.parent.height : 600) - 240))
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

            Column {
                width: view.availableWidth
                spacing: 8

                Body {
                    width: parent.width
                    visible: !root.selected && root.loaded && !root.items.length
                    topPadding: 24
                    horizontalAlignment: Text.AlignHCenter
                    text: root.search ? qsTr("Nothing matches \"%1\".").arg(root.search)
                        : root.models ? qsTr("No models have been shared yet.") : qsTr("No macros have been shared yet.")
                }

                // The list
                Repeater {
                    model: root.selected ? [] : root.items
                    delegate: Rectangle {
                        id: card
                        required property var modelData
                        width: view.availableWidth
                        height: cardText.implicitHeight + 24
                        radius: Theme.radius
                        color: cardHover.hovered ? Theme.hover : Theme.panelRaised
                        border.color: Theme.borderSoft
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Preview %1").arg(modelData.metadata.name)
                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 10
                            Column {
                                id: cardText
                                Layout.fillWidth: true
                                spacing: 3
                                Text {
                                    width: parent.width
                                    text: card.modelData.metadata.name
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    color: Theme.text
                                    font.pixelSize: 14
                                    font.weight: Font.DemiBold
                                }
                                Body {
                                    width: parent.width
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    wrapMode: Text.NoWrap
                                    text: root.models
                                        ? qsTr("%1. Finds %2, %3").arg(root.byline(card.modelData))
                                            .arg(card.modelData.metadata.labels.join(", ")).arg(root.size(card.modelData.byte_length))
                                        : root.byline(card.modelData)
                                }
                                Text {
                                    width: parent.width
                                    visible: text.length > 0
                                    text: card.modelData.metadata.description
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    maximumLineCount: 2
                                    elide: Text.ElideRight
                                    color: Theme.text
                                    font.pixelSize: 13
                                }
                            }
                            LucideIcon { name: "chevron-right"; color: Theme.textDim; Layout.preferredWidth: 16; Layout.preferredHeight: 16 }
                        }
                        HoverHandler { id: cardHover; cursorShape: Qt.PointingHandCursor }
                        TapHandler { onTapped: root.preview(card.modelData) }
                    }
                }

                // One listing
                Column {
                    visible: !!root.selected
                    width: parent.width
                    spacing: 6

                    Text {
                        width: parent.width
                        text: root.selected?.metadata.name || ""
                        textFormat: Text.PlainText
                        color: Theme.text
                        font.weight: Font.DemiBold
                        font.pixelSize: 18
                        wrapMode: Text.Wrap
                    }
                    RowLayout {
                        width: parent.width
                        spacing: 8
                        Body {
                            Layout.fillWidth: true
                            text: root.selected ? qsTr("By %1").arg(root.selected.publisher.name) : ""
                        }
                        Body { text: qsTr("Version") }
                        StitchComboBox {
                            objectName: "communityVersion"
                            Layout.preferredWidth: 120
                            model: root.versions
                            enabled: !root.busy && root.versions.length > 1
                            currentIndex: root.selected ? Math.max(0, root.versions.indexOf(root.selected.version)) : 0
                            onActivated: index => root.pickVersion(root.versions[index])
                        }
                    }
                    Text {
                        width: parent.width
                        visible: text.length > 0
                        text: root.selected?.metadata.description || ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Theme.text
                        font.pixelSize: 13
                    }

                    // Macro details
                    SectionTitle { visible: !root.models; text: qsTr("Trigger") }
                    Body { visible: !root.models; width: parent.width; text: qsTr("Runs when you choose Run in Blockwork.") }
                    SectionTitle { visible: !root.models; text: qsTr("Blocks") }
                    Repeater {
                        model: !root.models && root.selected ? root.selected.metadata.preview || [] : []
                        delegate: Column {
                            id: stack
                            required property var modelData
                            spacing: 2
                            Repeater {
                                model: stack.modelData
                                delegate: Rectangle {
                                    required property var modelData
                                    required property int index
                                    width: blockText.implicitWidth + 20
                                    height: 28
                                    radius: index === 0 && modelData.kind === "when_ran" ? 10 : 4
                                    color: Theme.block
                                    border.color: Theme.border
                                    Text {
                                        id: blockText
                                        anchors.verticalCenter: parent.verticalCenter
                                        x: 10
                                        text: root.blockLabel(parent.modelData)
                                        textFormat: Text.PlainText
                                        color: Theme.text
                                        font.pixelSize: Theme.blockText
                                    }
                                }
                            }
                        }
                    }
                    SectionTitle { visible: !root.models; text: qsTr("Permissions and setup") }
                    Body {
                        visible: !root.models
                        width: parent.width
                        text: qsTr("No guarded permissions or external setup required.")
                    }

                    // Model details
                    SectionTitle { visible: root.models; text: qsTr("What it finds") }
                    Body {
                        visible: root.models
                        width: parent.width
                        color: Theme.text
                        text: root.models && root.selected ? root.selected.metadata.labels.join(", ") : ""
                    }
                    SectionTitle { visible: root.models; text: qsTr("Details") }
                    Body {
                        visible: root.models
                        width: parent.width
                        text: root.models && root.selected
                            ? qsTr("%1 px input, %2 download. Installs as \"%3\" in Blockwork's models folder.")
                                .arg(root.selected.metadata.input_size).arg(root.size(root.selected.byte_length)).arg(root.selected.slug)
                            : ""
                    }
                    Body {
                        width: parent.width
                        font.pixelSize: 11
                        text: root.selected?.sha256 ? qsTr("SHA-256 %1").arg(root.selected.sha256) : ""
                        visible: text.length > 0
                        wrapMode: Text.WrapAnywhere
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            StitchButton {
                visible: !root.selected && root.pageNumber > 1
                iconName: "chevron-left"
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
                objectName: root.models ? "installCommunityModel" : "reviewCommunityMacro"
                visible: !!root.selected
                enabled: !root.busy
                primary: true
                iconName: "download"
                text: root.models ? qsTr("Install and use") : qsTr("Review import")
                onClicked: root.act()
            }
        }
    }
}
