// Small Wayland frame-pacing probe for the Essential blur hardware test.
// Creates a tiny overlay layer surface, animates it, and reports frame
// intervals from wp_presentation timestamps (or frame callbacks when the
// compositor does not support presentation-time).
#define _GNU_SOURCE
#include <errno.h>
#include <math.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>

#include "presentation-time-client-protocol.h"
#include "wlr-layer-shell-unstable-v1-client-protocol.h"

#define PROBE_W 32
#define PROBE_H 32
#define MAX_SAMPLES 200000

struct probe_state {
    struct wl_display *display;
    struct wl_compositor *compositor;
    struct wl_shm *shm;
    struct wp_presentation *presentation;
    struct zwlr_layer_shell_v1 *layer_shell;
    struct wl_surface *surface;
    struct zwlr_layer_surface_v1 *layer_surface;
    struct wl_buffer *buffers[2];
    uint32_t *pixels[2];
    size_t buffer_bytes;
    struct wl_callback *frame_cb;
    int configured;
    int running;
    uint32_t frame_count;
    uint32_t discarded;
    uint64_t start_ns;
    double duration_s;
    uint64_t cb_times[MAX_SAMPLES];
    size_t cb_count;
    uint64_t pres_times[MAX_SAMPLES];
    size_t pres_count;
};

static struct probe_state g;

struct feedback_data {
    struct wp_presentation_feedback *fb;
};

static uint64_t now_ns(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static void feedback_sync_output(void *data, struct wp_presentation_feedback *fb,
                                 struct wl_output *output)
{
    (void)data;
    (void)fb;
    (void)output;
}

static void feedback_presented(void *data, struct wp_presentation_feedback *fb,
                               uint32_t tv_sec_hi, uint32_t tv_sec_lo,
                               uint32_t tv_nsec, uint32_t refresh,
                               uint32_t seq_hi, uint32_t seq_lo, uint32_t flags)
{
    struct feedback_data *fd = data;
    (void)refresh;
    (void)seq_hi;
    (void)seq_lo;
    (void)flags;
    if (g.pres_count < MAX_SAMPLES) {
        uint64_t sec = ((uint64_t)tv_sec_hi << 32) | (uint64_t)tv_sec_lo;
        g.pres_times[g.pres_count++] = sec * 1000000000ull + (uint64_t)tv_nsec;
    }
    wp_presentation_feedback_destroy(fb);
    free(fd);
}

static void feedback_discarded(void *data, struct wp_presentation_feedback *fb)
{
    struct feedback_data *fd = data;
    g.discarded++;
    wp_presentation_feedback_destroy(fb);
    free(fd);
}

static const struct wp_presentation_feedback_listener feedback_listener = {
    .sync_output = feedback_sync_output,
    .presented = feedback_presented,
    .discarded = feedback_discarded,
};

static void frame_done(void *data, struct wl_callback *cb, uint32_t time);

static const struct wl_callback_listener frame_listener = {
    .done = frame_done,
};

static void draw_frame(void)
{
    unsigned idx = g.frame_count % 2;
    uint32_t gray = (g.frame_count * 17u) % 256u;
    uint32_t color = 0xff000000u | (gray << 16) | ((255u - gray) << 8) | gray;
    for (int i = 0; i < PROBE_W * PROBE_H; i++) {
        g.pixels[idx][i] = color;
    }
    wl_surface_attach(g.surface, g.buffers[idx], 0, 0);
    wl_surface_damage_buffer(g.surface, 0, 0, PROBE_W, PROBE_H);
    if (g.presentation) {
        struct feedback_data *fd = calloc(1, sizeof(*fd));
        if (fd) {
            fd->fb = wp_presentation_feedback(g.presentation, g.surface);
            wp_presentation_feedback_add_listener(fd->fb, &feedback_listener, fd);
        }
    }
    g.frame_cb = wl_surface_frame(g.surface);
    wl_callback_add_listener(g.frame_cb, &frame_listener, NULL);
    wl_surface_commit(g.surface);
    g.frame_count++;
}

static void frame_done(void *data, struct wl_callback *cb, uint32_t time)
{
    (void)data;
    (void)time;
    wl_callback_destroy(cb);
    g.frame_cb = NULL;
    uint64_t t = now_ns();
    if (g.start_ns == 0) {
        g.start_ns = t;
    }
    if (g.cb_count < MAX_SAMPLES) {
        g.cb_times[g.cb_count++] = t;
    }
    double elapsed = (double)(t - g.start_ns) / 1e9;
    if (elapsed >= g.duration_s) {
        g.running = 0;
        return;
    }
    draw_frame();
}

static void layer_configure(void *data, struct zwlr_layer_surface_v1 *surface,
                            uint32_t serial, uint32_t width, uint32_t height)
{
    (void)data;
    (void)width;
    (void)height;
    zwlr_layer_surface_v1_ack_configure(surface, serial);
    if (!g.configured) {
        g.configured = 1;
        g.start_ns = now_ns();
        draw_frame();
    }
}

static void layer_closed(void *data, struct zwlr_layer_surface_v1 *surface)
{
    (void)data;
    (void)surface;
    g.running = 0;
}

static const struct zwlr_layer_surface_v1_listener layer_listener = {
    .configure = layer_configure,
    .closed = layer_closed,
};

static void registry_global(void *data, struct wl_registry *registry,
                            uint32_t name, const char *interface, uint32_t version)
{
    (void)data;
    if (strcmp(interface, wl_compositor_interface.name) == 0) {
        g.compositor = wl_registry_bind(registry, name, &wl_compositor_interface,
                                        version < 4 ? version : 4);
    } else if (strcmp(interface, wl_shm_interface.name) == 0) {
        g.shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
    } else if (strcmp(interface, wp_presentation_interface.name) == 0) {
        g.presentation = wl_registry_bind(registry, name, &wp_presentation_interface, 1);
    } else if (strcmp(interface, zwlr_layer_shell_v1_interface.name) == 0) {
        g.layer_shell = wl_registry_bind(registry, name, &zwlr_layer_shell_v1_interface,
                                         version < 4 ? version : 4);
    }
}

static void registry_remove(void *data, struct wl_registry *registry, uint32_t name)
{
    (void)data;
    (void)registry;
    (void)name;
}

static const struct wl_registry_listener registry_listener = {
    .global = registry_global,
    .global_remove = registry_remove,
};

static int create_buffer(unsigned idx)
{
    int fd = memfd_create("essential-frame-probe", MFD_CLOEXEC);
    if (fd < 0) {
        perror("memfd_create");
        return -1;
    }
    g.buffer_bytes = (size_t)PROBE_W * PROBE_H * 4;
    if (ftruncate(fd, (off_t)g.buffer_bytes) < 0) {
        perror("ftruncate");
        close(fd);
        return -1;
    }
    g.pixels[idx] = mmap(NULL, g.buffer_bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (g.pixels[idx] == MAP_FAILED) {
        perror("mmap");
        close(fd);
        return -1;
    }
    struct wl_shm_pool *pool = wl_shm_create_pool(g.shm, fd, (int32_t)g.buffer_bytes);
    g.buffers[idx] = wl_shm_pool_create_buffer(pool, 0, PROBE_W, PROBE_H, PROBE_W * 4,
                                               WL_SHM_FORMAT_ARGB8888);
    wl_shm_pool_destroy(pool);
    close(fd);
    return 0;
}

static int cmp_u64(const void *a, const void *b)
{
    uint64_t va = *(const uint64_t *)a;
    uint64_t vb = *(const uint64_t *)b;
    return (va > vb) - (va < vb);
}

static double percentile(const uint64_t *sorted, size_t n, double p)
{
    if (n == 0) return 0.0;
    double pos = p / 100.0 * (double)(n - 1);
    size_t idx = (size_t)llround(pos);
    if (idx >= n) idx = n - 1;
    return (double)sorted[idx];
}

static void print_stats(void)
{
    const uint64_t *src = g.pres_times;
    size_t n = g.pres_count;
    const char *source = "presentation";
    if (n < 20) {
        src = g.cb_times;
        n = g.cb_count;
        source = "frame_callback";
    }
    size_t intervals_n = n > 6 ? n - 6 : 0;
    uint64_t *intervals = calloc(intervals_n ? intervals_n : 1, sizeof(*intervals));
    size_t count = 0;
    for (size_t i = 6; i + 1 < n; i++) {
        uint64_t a = src[i];
        uint64_t b = src[i + 1];
        if (b > a) intervals[count++] = b - a;
    }
    double elapsed = count > 0 ? (double)(src[n - 1] - src[6]) / 1e9 : 0.0;
    double avg_ms = 0.0, p50 = 0, p95 = 0, p99 = 0, max_ms = 0, fps = 0;
    if (count > 0) {
        uint64_t sum = 0;
        for (size_t i = 0; i < count; i++) sum += intervals[i];
        avg_ms = (double)sum / (double)count / 1e6;
        qsort(intervals, count, sizeof(*intervals), cmp_u64);
        p50 = percentile(intervals, count, 50.0) / 1e6;
        p95 = percentile(intervals, count, 95.0) / 1e6;
        p99 = percentile(intervals, count, 99.0) / 1e6;
        max_ms = (double)intervals[count - 1] / 1e6;
        fps = avg_ms > 0.0 ? 1000.0 / avg_ms : 0.0;
    }
    printf("{\"frames\":%u,\"samples\":%zu,\"sample_source\":\"%s\","
           "\"duration_s\":%.3f,\"fps\":%.2f,\"avg_interval_ms\":%.3f,"
           "\"p50_interval_ms\":%.3f,\"p95_interval_ms\":%.3f,"
           "\"p99_interval_ms\":%.3f,\"max_interval_ms\":%.3f,"
           "\"discarded\":%u,\"requested_duration_s\":%.2f}\n",
           g.frame_count, count, source, elapsed, fps, avg_ms, p50, p95, p99,
           max_ms, g.discarded, g.duration_s);
    free(intervals);
}

int main(int argc, char **argv)
{
    g.duration_s = 8.0;
    if (argc >= 2) {
        char *end = NULL;
        double value = strtod(argv[1], &end);
        if (end == argv[1] || value < 1.0 || value > 120.0) {
            fprintf(stderr, "usage: %s [duration_seconds 1..120]\n", argv[0]);
            return 2;
        }
        g.duration_s = value;
    }
    g.display = wl_display_connect(NULL);
    if (!g.display) {
        fprintf(stderr, "frame-probe: could not connect to Wayland display\n");
        return 1;
    }
    struct wl_registry *registry = wl_display_get_registry(g.display);
    wl_registry_add_listener(registry, &registry_listener, NULL);
    wl_display_roundtrip(g.display);
    if (!g.compositor || !g.shm || !g.layer_shell) {
        fprintf(stderr, "frame-probe: missing wl_compositor, wl_shm or zwlr_layer_shell_v1\n");
        wl_display_disconnect(g.display);
        return 1;
    }
    if (create_buffer(0) < 0 || create_buffer(1) < 0) {
        wl_display_disconnect(g.display);
        return 1;
    }
    g.surface = wl_compositor_create_surface(g.compositor);
    g.layer_surface = zwlr_layer_shell_v1_get_layer_surface(
        g.layer_shell, g.surface, NULL, ZWLR_LAYER_SHELL_V1_LAYER_OVERLAY,
        "essential-frame-probe");
    zwlr_layer_surface_v1_add_listener(g.layer_surface, &layer_listener, NULL);
    zwlr_layer_surface_v1_set_size(g.layer_surface, PROBE_W, PROBE_H);
    zwlr_layer_surface_v1_set_anchor(g.layer_surface,
        ZWLR_LAYER_SURFACE_V1_ANCHOR_BOTTOM | ZWLR_LAYER_SURFACE_V1_ANCHOR_RIGHT);
    zwlr_layer_surface_v1_set_margin(g.layer_surface, 8, 8, 8, 8);
    zwlr_layer_surface_v1_set_exclusive_zone(g.layer_surface, 0);
    zwlr_layer_surface_v1_set_keyboard_interactivity(
        g.layer_surface, ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_NONE);
    wl_surface_commit(g.surface);
    wl_display_roundtrip(g.display);

    g.running = 1;
    uint64_t hard_deadline = 0;
    while (g.running) {
        if (g.start_ns != 0) {
            if (hard_deadline == 0) {
                hard_deadline = g.start_ns + (uint64_t)((g.duration_s + 3.0) * 1e9);
            }
            if (now_ns() > hard_deadline) {
                break;
            }
        }
        struct pollfd pfd = { .fd = wl_display_get_fd(g.display), .events = POLLIN };
        int ret = poll(&pfd, 1, 100);
        if (ret > 0 && (pfd.revents & POLLIN)) {
            if (wl_display_dispatch(g.display) < 0) {
                fprintf(stderr, "frame-probe: Wayland dispatch failed\n");
                g.running = 0;
                break;
            }
        } else {
            wl_display_flush(g.display);
        }
    }
    print_stats();
    wl_display_flush(g.display);
    wl_display_disconnect(g.display);
    return 0;
}
