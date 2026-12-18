// SPDX-License-Identifier: GPL-3.0-or-later
// Run on a quiet KWin display with the plugin loaded. No input is sent.
#include <assert.h>
#include <string.h>
#include <wayland-client.h>

struct devices {
    unsigned events;
    unsigned caps;
};

static struct wl_seat *primary, *lane;

static void capabilities(void *data, struct wl_seat *seat, uint32_t caps)
{
    struct devices *devices = data;
    (void)seat;
    devices->caps = caps;
    devices->events++;
}

static void name(void *data, struct wl_seat *seat, const char *value)
{
    (void)data;
    if (strcmp(value, "seat0") == 0) {
        primary = seat;
    } else if (strcmp(value, "blockwork-0") == 0) {
        lane = seat;
    }
}

static const struct wl_seat_listener listener = {capabilities, name};
static struct devices seats[32];
static unsigned count;

static void global(void *data, struct wl_registry *registry, uint32_t id, const char *type, uint32_t version)
{
    (void)data;
    if (strcmp(type, "wl_seat") == 0 && version >= 5) {
        assert(count < 32);
        struct wl_seat *seat = wl_registry_bind(registry, id, &wl_seat_interface, 5);
        wl_seat_add_listener(seat, &listener, &seats[count++]);
    }
}

static void removed(void *data, struct wl_registry *registry, uint32_t id)
{
    (void)data;
    (void)registry;
    (void)id;
}

static const struct wl_registry_listener registry_listener = {global, removed};

static void settle(struct wl_display *display)
{
    for (int i = 0; i < 4; i++) {
        assert(wl_display_roundtrip(display) >= 0);
    }
}

int main(void)
{
    struct wl_display *display = wl_display_connect(NULL);
    assert(display);
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &registry_listener, NULL);
    settle(display);
    assert(primary && lane);
    struct devices *real = wl_seat_get_user_data(primary);
    unsigned initial = real->events;
    unsigned caps = real->caps;
    assert(caps & WL_SEAT_CAPABILITY_KEYBOARD);

    // A multi-seat client retains both sets of devices.
    struct wl_keyboard *keyboard = wl_seat_get_keyboard(primary);
    struct wl_pointer *pointer = caps & WL_SEAT_CAPABILITY_POINTER ? wl_seat_get_pointer(primary) : NULL;
    wl_seat_get_keyboard(lane);
    wl_seat_get_pointer(lane);
    settle(display);
    assert(real->events == initial);

    // GPUI drops the main devices. Expect exactly one offer to restore them.
    wl_keyboard_release(keyboard);
    if (pointer) {
        wl_pointer_release(pointer);
    }
    settle(display);
    assert(real->events == initial + 1 && real->caps == caps);

    // A client declining the replacement must not trigger a retry loop.
    wl_keyboard_release(wl_seat_get_keyboard(primary));
    settle(display);
    assert(real->events == initial + 1);
    wl_display_disconnect(display);
}
