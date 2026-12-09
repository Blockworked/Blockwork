#if defined(_WIN32)
#  define NOMINMAX
#  define WIN32_LEAN_AND_MEAN
#  include <windows.h>
#endif

#include "window_frame.h"

#include <QtCore/QAbstractNativeEventFilter>
#include <QtCore/QMargins>
#include <QtGui/QRegion>
#include <QtGui/QWindow>

#if defined(__linux__) && __has_include(<QtGui/qpa/qplatformwindow_p.h>)
#include <QtGui/qpa/qplatformwindow_p.h>
#endif

void blockwork_set_window_frame_margin(int margin)
{
#if defined(__linux__) && __has_include(<QtGui/qpa/qplatformwindow_p.h>) && QT_CONFIG(wayland)
    const QMargins margins(margin, margin, margin, margin);
    for (QWindow *window : QGuiApplication::topLevelWindows()) {
        if (!(window->flags() & Qt::FramelessWindowHint)) {
            continue;
        }
        window->create();
        if (auto *wl = window->nativeInterface<QNativeInterface::Private::QWaylandWindow>()) {
            wl->setCustomMargins(margins);
        }
    }
#else
    (void)margin;
#endif
}

#if defined(Q_OS_WIN)
namespace {

// QWindowKit returns non-client hit tests for the registered system buttons
// (HTREDUCE/HTZOOM/HTCLOSE, plus HTHELP/HTSYSMENU for the other chrome
// buttons) so Windows 11 Snap Layout works. DefWindowProc answers
// WM_SETCURSOR for those with the arrow cursor, overwriting the pointing
// hand Qt Quick set when the hover started; Qt only reapplies its cursor
// when the hovered handler changes, so the hand flashed for the first
// mouse-move frame and then stayed an arrow. While the window's own cursor
// is the pointing hand, put it back and swallow the message instead.
class SystemButtonCursorFilter : public QAbstractNativeEventFilter {
public:
    bool nativeEventFilter(const QByteArray &eventType, void *message, qintptr *result) override
    {
        if (eventType != QByteArrayLiteral("windows_generic_MSG"))
            return false;
        const auto *msg = static_cast<const MSG *>(message);
        if (msg->message != WM_SETCURSOR)
            return false;
        switch (LOWORD(msg->lParam)) {
        case HTREDUCE:
        case HTZOOM:
        case HTCLOSE:
        case HTHELP:
        case HTSYSMENU:
            break;
        default:
            return false;
        }
        // QWindow::fromWinId would hand back a fresh wrapper with a default
        // cursor, so match the real top-level window by its native handle.
        const auto *window = static_cast<const QWindow *>(nullptr);
        for (const QWindow *candidate : QGuiApplication::topLevelWindows()) {
            if (candidate->handle() && candidate->winId() == reinterpret_cast<WId>(msg->wParam)) {
                window = candidate;
                break;
            }
        }
        if (!window || window->cursor().shape() != Qt::PointingHandCursor)
            return false;
        static const HCURSOR handCursor = LoadCursor(nullptr, IDC_HAND);
        SetCursor(handCursor);
        *result = TRUE;
        return true;
    }
};

} // namespace
#endif // Q_OS_WIN

void blockwork_install_system_button_cursor_filter(QGuiApplication &app)
{
#if defined(Q_OS_WIN)
    // The filter lives for the application's lifetime, like the
    // QAbstractNativeEventFilter base (not a QObject in Qt 6). Install it
    // once: a second install would only run the same check twice.
    static auto *filter = new SystemButtonCursorFilter;
    static bool installed = false;
    if (!installed) {
        installed = true;
        app.installNativeEventFilter(filter);
    }
#else
    (void)app;
#endif
}

void blockwork_set_window_input_region(const QRect &frame)
{
    // Wayland uses the mask for input; X11 uses it to clip the shadow too.
    if (!QGuiApplication::platformName().startsWith(QLatin1String("wayland"))) {
        return;
    }
    for (QWindow *window : QGuiApplication::topLevelWindows()) {
        if (window->objectName() == QLatin1String("blockworkMainWindow")) {
            window->setMask(QRegion(frame));
            return;
        }
    }
}
