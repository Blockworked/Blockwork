import QtQuick

// Register toolbar space and interactive controls with the window agent.
Item {
    id: root
    readonly property var win: Window.window
    readonly property var chrome: win && win.windowChrome ? win.windowChrome : null
    property var interactiveItems: []
    property var windowButtons: null
    property var nativeButtons: null
    function registerChrome() {
        if (chrome && chrome.ready && visible && windowButtons)
            chrome.registerTitleBar(dragArea, interactiveItems, windowButtons, nativeButtons);
    }
    onChromeChanged: Qt.callLater(registerChrome)
    onVisibleChanged: Qt.callLater(registerChrome)
    Component.onCompleted: Qt.callLater(registerChrome)
    Connections {
        target: root.chrome
        function onReadyChanged() { root.registerChrome(); }
    }
    // Leave room for the side resize grips while the Linux window is restored.
    Item {
        id: dragArea
        objectName: "windowDragArea"
        readonly property int sideInset: Qt.platform.os === "linux" && root.win
            && root.win.visibility === Window.Windowed ? 7 : 0
        anchors.fill: parent
        anchors.leftMargin: sideInset; anchors.rightMargin: sideInset
    }
}
