/*
 * The GUI, storage, HTTP and battery from plain C:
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

static void build(rd_ui *ui, void *user) {
    rd_set_motion(ui, RD_MOTION_SMOOTH);
    rd_title(ui, "C demo");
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
    rd_run_ui(app, build, &s);
}
