/*
 * The GUI, input, storage, HTTP and battery from plain C:
 *   randroid pack --name c_demo --permission internet --run examples/c-demo/main.c
 */
#include <randroid.h>

struct state {
    rd_app *app;
    int taps;
    bool sound;
    float volume;
    char name[64];
    rd_request *request;
    const char *answer;
    rd_gestures *gestures;
    rd_image *icon;
    const char *gesture;
    size_t tab;
    float seconds;
};

/* No libc headers are needed for these two. */
static void number(char *out, const char *label, int value) {
    while (*label)
        *out++ = *label++;
    char digits[12];
    int n = 0;
    do
        digits[n++] = '0' + value % 10;
    while ((value /= 10) > 0);
    while (n)
        *out++ = digits[--n];
    *out = 0;
}

static void controls(rd_ui *ui, void *user) {
    struct state *s = user;
    char line[64];
    number(line, "Tapped from C: ", s->taps);
    rd_heading(ui, line);
    if (rd_button(ui, "Tap me")) {
        s->taps++;
        rd_save(s->app, "taps", &s->taps, sizeof s->taps);
        rd_log("tapped");
    }
    rd_toggle(ui, "Sound", &s->sound);
    rd_slider(ui, &s->volume, 0, 1);
    rd_progress(ui, s->volume);
    rd_text_field(ui, "name", s->name, sizeof s->name, "Your name");
}

static void online(rd_ui *ui, void *user) {
    struct state *s = user;
    rd_battery_state battery;
    char line[64];
    if (rd_battery(s->app, &battery)) {
        number(line, "Battery: ", battery.percent);
        rd_label(ui, line);
    }
    rd_response response;
    if (s->request && rd_poll(s->request, &response)) {
        rd_log(response.status == 200 ? "fetch ok" : (const char *)response.body);
        s->answer = response.status == 200 ? "Fetched example.com" : "Request failed";
        rd_request_free(s->request);
        s->request = NULL;
    }
    if (s->request)
        rd_spinner(ui);
    else if (rd_button_secondary(ui, "Fetch"))
        s->request = rd_http(s->app, "GET", "https://example.com", NULL, NULL, 0);
    rd_label(ui, s->answer);
}

static void input(rd_ui *ui, void *user) {
    struct state *s = user;
    rd_event events[64];
    size_t count = 0;
    while (count < 64 && rd_ui_event(ui, count, &events[count]))
        count++;
    rd_metrics metrics;
    rd_get_metrics(s->app, &metrics);
    s->seconds += 1.0f / 60; /* close enough for a demo */
    rd_gesture found[8];
    size_t n = rd_gestures_update(s->gestures, events, count, s->seconds, metrics.density, found, 8);
    static const char *const names[] = {"Tap", "Long press", "Swipe", "Pinch"};
    if (n > 0) {
        s->gesture = names[found[n - 1].kind];
        rd_log(s->gesture);
    }
    char line[64];
    number(line, "Fingers down: ", (int)rd_fingers(s->app, NULL, 0));
    rd_heading(ui, "Input");
    rd_label(ui, line);
    rd_label(ui, s->gesture);
    rd_show_image(ui, s->icon);
}

/* Calls that need no permission, logged once, to show they work. */
static void check(rd_app *app) {
    char path[256], value[32];
    rd_data_dir(app, path, sizeof path);
    rd_log(path);
    rd_store *store = rd_store_open(app, "check");
    rd_store_set(store, "greeting", "hello from the store");
    rd_store_get(store, "greeting", value, sizeof value);
    rd_log(value);
    rd_store_free(store);
    uint32_t width, height;
    rd_text_size(app, "\xd7\xa9\xd7\x9c\xd7\x95\xd7\x9d", 32, 0, false, &width, &height);
    rd_bitmap bitmap;
    bool drawn = rd_render_text(app, "text", 32, 0, false, RD_RGB(255, 0, 0), &bitmap);
    rd_log(width > 0 && height > 0 && drawn ? "text ok" : "text failed");
    if (drawn)
        rd_bitmap_free(&bitmap);
}

static void build(rd_ui *ui, void *user) {
    static const char *const tabs[] = {"Controls", "Input"};
    struct state *s = user;
    rd_set_motion(ui, RD_MOTION_SMOOTH);
    rd_title(ui, "C demo");
    rd_tabs(ui, &s->tab, tabs, 2);
    if (s->tab == 1) {
        rd_card(ui, input, user);
        return;
    }
    rd_card(ui, controls, user);
    rd_card(ui, online, user);
}

void randroid_main(rd_app *app) {
    static struct state s;
    s.app = app;
    s.volume = 0.5f;
    s.answer = "";
    if (rd_load(app, "taps", &s.taps, sizeof s.taps) != sizeof s.taps)
        s.taps = 0;
    check(app);
    s.gestures = rd_gestures_new();
    s.gesture = "Tap, swipe, hold or pinch";
    static uint32_t pixels[64 * 64];
    for (int i = 0; i < 64 * 64; i++)
        pixels[i] = rd_hsla((float)(i % 64) * 5, 0.8f, 0.6f, 1);
    s.icon = rd_image_from_rgba(64, 64, pixels);
    rd_run_ui(app, build, &s);
    rd_image_free(s.icon);
    rd_gestures_free(s.gestures);
}
