/* Test fixture: an evdev-mapped keyboard and optional pointer for isolated Wayland.
 * Wire APIs: virtual-keyboard-unstable-v1.xml and wlr-virtual-pointer-unstable-v1.xml. */
#define _GNU_SOURCE
#include <linux/input-event-codes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include <xkbcommon/xkbcommon.h>

static const struct wl_message requests[] = {
    {"keymap", "uhu", NULL}, {"key", "uuu", NULL},
    {"modifiers", "uuuu", NULL}, {"destroy", "", NULL},
};
static const struct wl_interface keyboard_interface = {
    "zwp_virtual_keyboard_v1", 1, 4, requests, 0, NULL,
};
static const struct wl_interface *create_types[] = {&wl_seat_interface, &keyboard_interface};
static const struct wl_message create = {"create_virtual_keyboard", "on", create_types};
static const struct wl_interface manager_interface = {
    "zwp_virtual_keyboard_manager_v1", 1, 1, &create, 0, NULL,
};
/* Version 1 of the wlroots virtual pointer protocol. */
static const struct wl_message pointer_requests[] = {
    {"motion", "uff", NULL}, {"motion_absolute", "uuuuu", NULL},
    {"button", "uuu", NULL}, {"axis", "uuf", NULL},
    {"frame", "", NULL}, {"axis_source", "u", NULL},
    {"axis_stop", "uu", NULL}, {"axis_discrete", "uufi", NULL},
    {"destroy", "", NULL},
};
static const struct wl_interface pointer_interface = {
    "zwlr_virtual_pointer_v1", 1, 9, pointer_requests, 0, NULL,
};
static const struct wl_interface *pointer_types[] = {&wl_seat_interface, &pointer_interface};
static const struct wl_message pointer_manager_requests[] = {
    {"create_virtual_pointer", "?on", pointer_types}, {"destroy", "", NULL},
};
static const struct wl_interface pointer_manager_interface = {
    "zwlr_virtual_pointer_manager_v1", 1, 2, pointer_manager_requests, 0, NULL,
};
static struct wl_proxy *pointer_manager;
static struct wl_seat *seat;
static struct wl_proxy *manager;

static void global(void *data, struct wl_registry *registry, uint32_t name,
                   const char *interface, uint32_t version) {
    (void)data;
    (void)version;
    if (!seat && !strcmp(interface, wl_seat_interface.name))
        seat = wl_registry_bind(registry, name, &wl_seat_interface, 1);
    if (!manager && !strcmp(interface, manager_interface.name))
        manager = wl_registry_bind(registry, name, &manager_interface, 1);
    if (!pointer_manager && !strcmp(interface, pointer_manager_interface.name))
        pointer_manager = wl_registry_bind(registry, name, &pointer_manager_interface, 1);
}
static void remove_global(void *data, struct wl_registry *registry, uint32_t name) {
    (void)data;
    (void)registry;
    (void)name;
}
static const struct wl_registry_listener listener = {global, remove_global};

static int make_keymap(struct wl_proxy *keyboard) {
    const struct xkb_rule_names rules = {"evdev", "pc105", "us", NULL, NULL};
    struct xkb_context *context = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    if (!context) return -1;
    struct xkb_keymap *keymap = xkb_keymap_new_from_names(context, &rules, XKB_KEYMAP_COMPILE_NO_FLAGS);
    xkb_context_unref(context);
    if (!keymap) return -1;
    char *encoded = xkb_keymap_get_as_string(keymap, XKB_KEYMAP_FORMAT_TEXT_V1);
    xkb_keymap_unref(keymap);
    if (!encoded) return -1;
    size_t size = strlen(encoded) + 1;
    FILE *map = tmpfile();
    int result = -1;
    if (map && fwrite(encoded, 1, size, map) == size && !fflush(map)) {
        wl_proxy_marshal(keyboard, 0, WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1,
                         fileno(map), (uint32_t)size);
        result = 0;
    }
    if (map) fclose(map);
    free(encoded);
    return result;
}

static uint32_t now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint32_t)(t.tv_sec * 1000u + t.tv_nsec / 1000000);
}

static void key(struct wl_proxy *keyboard, uint32_t code, uint32_t state) {
    wl_proxy_marshal(keyboard, 1, now_ms(), code, state);
}

int main(int argc, char **argv) {
    int with_pointer = argc == 3 && !strcmp(argv[2], "--pointer");
    if ((!with_pointer && argc != 2) || argv[1][0] != '/') return 2;
    struct wl_display *display = wl_display_connect(argv[1]);
    if (!display) return 2;
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !seat || !manager) return 2;
    struct wl_proxy *keyboard = wl_proxy_marshal_constructor(manager, 0, &keyboard_interface, seat, NULL);
    if (!keyboard || make_keymap(keyboard) || wl_display_roundtrip(display) < 0) return 2;
    struct wl_proxy *pointer = NULL;
    if (with_pointer) {
        if (!pointer_manager) return 2;
        pointer = wl_proxy_marshal_constructor(pointer_manager, 0, &pointer_interface, seat, NULL);
        if (!pointer || wl_display_roundtrip(display) < 0) return 2;
    }
    for (int command; (command = getchar()) != EOF;) {
        switch (command) {
        case 'w': key(keyboard, KEY_W, 1); break;
        case 'j': key(keyboard, KEY_J, 1); break;
        case 'J': key(keyboard, KEY_J, 0); break;
        case 'i': key(keyboard, KEY_I, 1); break;
        case 'I': key(keyboard, KEY_I, 0); break;
        case 'k': key(keyboard, KEY_K, 1); break;
        case 'K': key(keyboard, KEY_K, 0); break;
        case 'f': key(keyboard, KEY_F, 1); key(keyboard, KEY_F, 0); break;
        case 'g': key(keyboard, KEY_G, 1); key(keyboard, KEY_G, 0); break;
        case '1': key(keyboard, KEY_1, 1); key(keyboard, KEY_1, 0); break;
        case '2': key(keyboard, KEY_2, 1); key(keyboard, KEY_2, 0); break;
        case '3': key(keyboard, KEY_3, 1); key(keyboard, KEY_3, 0); break;
        case '4': key(keyboard, KEY_4, 1); key(keyboard, KEY_4, 0); break;
        case '5': key(keyboard, KEY_5, 1); key(keyboard, KEY_5, 0); break;
        case 'b': key(keyboard, KEY_S, 1); break;
        case 'B': key(keyboard, KEY_S, 0); break;
        case 'W': key(keyboard, KEY_W, 0); break;
        case 'd': key(keyboard, KEY_D, 1); break;
        case 'D': key(keyboard, KEY_D, 0); break;
        case 's': key(keyboard, KEY_F5, 1); key(keyboard, KEY_F5, 0); break;
        case 'h': key(keyboard, KEY_SPACE, 1); break;
        case 'H': key(keyboard, KEY_SPACE, 0); break;
        case '6': key(keyboard, KEY_F6, 1); key(keyboard, KEY_F6, 0); break;
        case '7': key(keyboard, KEY_F7, 1); key(keyboard, KEY_F7, 0); break;
        case '8': key(keyboard, KEY_F8, 1); key(keyboard, KEY_F8, 0); break;
        case 'e': key(keyboard, KEY_ESC, 1); key(keyboard, KEY_ESC, 0); break;
        case 'r': key(keyboard, KEY_ENTER, 1); key(keyboard, KEY_ENTER, 0); break;
        case 'm':
            if (!pointer) return 2;
            wl_proxy_marshal(pointer, 1, now_ms(), 1u, 1u, 2u, 2u);
            wl_proxy_marshal(pointer, 4);
            break;
        case 'c':
        case 'p': {
            if (!pointer) return 2;
            uint32_t button = command == 'c' ? BTN_LEFT : BTN_RIGHT;
            wl_proxy_marshal(pointer, 2, now_ms(), button, 1u);
            wl_proxy_marshal(pointer, 4);
            if (wl_display_roundtrip(display) < 0) return 2;
            const struct timespec hold = { .tv_nsec = 20000000 };
            nanosleep(&hold, NULL);
            wl_proxy_marshal(pointer, 2, now_ms(), button, 0u);
            wl_proxy_marshal(pointer, 4);
            break;
        }
        default: return 2;
        }
        if (wl_display_roundtrip(display) < 0) return 2;
    }
    if (pointer) {
        wl_proxy_marshal(pointer, 8);
        wl_proxy_destroy(pointer);
    }
    if (pointer_manager) {
        wl_proxy_marshal(pointer_manager, 1);
        wl_proxy_destroy(pointer_manager);
    }
    wl_proxy_marshal(keyboard, 3);
    wl_proxy_destroy(keyboard);
    wl_proxy_destroy(manager);
    wl_seat_destroy(seat);
    wl_registry_destroy(registry);
    wl_display_flush(display);
    wl_display_disconnect(display);
    return 0;
}
