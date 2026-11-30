// This observer runs on the private KWin session bus.
workspace.windowActivated.connect(function (window) {
    if (window) {
        callDBus("org.blockwork.ExportFixture", "/ExportFixture", "org.blockwork.ExportFixture",
            "Focus", window.internalId.toString(), String(window.resourceClass), window.caption,
            String(Date.now()), String(window.pid));
    }
});
