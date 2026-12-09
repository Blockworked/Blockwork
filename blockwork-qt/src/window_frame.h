#pragma once

#include <QtCore/QRect>
#include <QtGui/QGuiApplication>

// Tells the compositor how much of each frameless top-level window is
// transparent shadow, so moves/snapping/screen clamping use the visible frame.
// A no-op on other platforms.
void blockwork_set_window_frame_margin(int margin);

void blockwork_set_window_input_region(const QRect &frame);

// On Windows, keeps the pointing-hand cursor over the custom window buttons:
// QWindowKit hit-tests them as non-client caption buttons (for Snap Layout),
// so DefWindowProc answers WM_SETCURSOR with the arrow and overwrites the
// cursor Qt Quick set on hover. Installing this once per application makes
// those messages re-apply the window cursor while it is a pointing hand.
// A no-op on other platforms.
void blockwork_install_system_button_cursor_filter(QGuiApplication &app);
