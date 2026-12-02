import QtQuick
import QtQuick.Layouts
import com.blockworked.Blockstitch 1.0

// The app's title bar. Page controls go in the default property; the logo,
// drag area and window buttons stay the same on every screen.
Item {
    id: root
    implicitHeight: 52
    property bool logoVisible: true
    property var interactiveItems: []
    default property alias content: row.data

    Rectangle {
        anchors.fill: parent
        color: Theme.field
        border.color: Theme.borderSoft
        TitleBarDrag {
            anchors.fill: parent
            nativeButtons: macButtons
            interactiveItems: root.interactiveItems
            windowButtons: windowButtons
        }
    }

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: 12
        anchors.rightMargin: 12 + (windowButtons.visible ? windowButtons.width + 8 : 0)
        spacing: 8
        Item {
            id: macButtons
            visible: Qt.platform.os === "osx"
            Layout.preferredWidth: 72
            Layout.preferredHeight: 34
        }
        Image {
            objectName: "pageHeaderLogo"
            visible: Qt.platform.os !== "osx" && root.logoVisible
            source: "qrc:/icons/blockwork.png"; sourceSize: Qt.size(40, 40)
            Layout.preferredWidth: 20; Layout.preferredHeight: 20; Layout.rightMargin: 2
            fillMode: Image.PreserveAspectFit; smooth: true; mipmap: true
        }
    }

    // Outside the row so page content can never push it or replace it.
    WindowControls {
        id: windowButtons
        visible: Qt.platform.os !== "osx"
        anchors.right: parent.right
        anchors.rightMargin: 12
        anchors.verticalCenter: parent.verticalCenter
    }
}
