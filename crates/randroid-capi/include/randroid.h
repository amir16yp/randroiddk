/*
 * C interface to randroid. Define randroid_main; `randroid pack` does the rest.
 *
 * Strings are UTF-8 and NUL terminated. Call everything from the thread that
 * runs randroid_main (which includes the callbacks given to it).
 */
#ifndef RANDROID_H
#define RANDROID_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct rd_app rd_app;
typedef struct rd_ui rd_ui;
typedef struct rd_frame rd_frame;
typedef struct rd_request rd_request;

/* Your entry point. Return once rd_running is false. */
void randroid_main(rd_app *app);

bool rd_running(rd_app *app);
void rd_log(const char *message);

/* ---- software drawing and touch ---------------------------------------- */

#define RD_RGB(r, g, b) \
    (0xff000000u | (uint32_t)(b) << 16 | (uint32_t)(g) << 8 | (uint32_t)(r))

/* Draws one frame, paced by the display. False while nothing is visible. */
bool rd_draw(rd_app *app, void (*paint)(rd_frame *frame, void *user), void *user);
int rd_width(const rd_frame *frame);
int rd_height(const rd_frame *frame);
void rd_clear(rd_frame *frame, uint32_t color);
void rd_fill_rect(rd_frame *frame, int x, int y, int w, int h, uint32_t color);

enum { RD_DOWN, RD_MOVE, RD_UP, RD_CANCEL };
typedef struct {
    int kind, id;
    float x, y; /* window pixels */
} rd_touch;
bool rd_next_touch(rd_app *app, rd_touch *out);

/* ---- GUI ---------------------------------------------------------------- */

/* Calls build every frame until the app closes. */
void rd_run_ui(rd_app *app, void (*build)(rd_ui *ui, void *user), void *user);

typedef void (*rd_content)(rd_ui *ui, void *user);

enum { RD_MOTION_OFF, RD_MOTION_SMOOTH, RD_MOTION_SNAPPY, RD_MOTION_BOUNCY, RD_MOTION_GENTLE };

void rd_set_motion(rd_ui *ui, int motion);
void rd_top_bar(rd_ui *ui, const char *title);
void rd_sidebar(rd_ui *ui, const char *id, float width, rd_content content, void *user);
void rd_card(rd_ui *ui, rd_content content, void *user);
void rd_title(rd_ui *ui, const char *text);
void rd_heading(rd_ui *ui, const char *text);
void rd_label(rd_ui *ui, const char *text);
bool rd_button(rd_ui *ui, const char *text);
bool rd_button_secondary(rd_ui *ui, const char *text);
bool rd_list_item(rd_ui *ui, const char *text, bool selected);
bool rd_toggle(rd_ui *ui, const char *text, bool *on);
bool rd_checkbox(rd_ui *ui, const char *text, bool *on);
bool rd_slider(rd_ui *ui, float *value, float min, float max);
void rd_progress(rd_ui *ui, float fraction);
void rd_divider(rd_ui *ui);
void rd_spinner(rd_ui *ui);
void rd_toast(rd_ui *ui, const char *text);
/* Edits the NUL terminated text in buffer. True when Enter is pressed. */
bool rd_text_field(rd_ui *ui, const char *id, char *buffer, size_t size, const char *placeholder);

/* ---- device ------------------------------------------------------------- */

/* See `randroid pack --permission`. */
bool rd_has_permission(rd_app *app, const char *name);
void rd_request_permission(rd_app *app, const char *name);

void rd_vibrate(rd_app *app, uint32_t milliseconds);
typedef struct {
    int percent;
    bool charging, saver;
} rd_battery_state;
bool rd_battery(rd_app *app, rd_battery_state *out);
bool rd_open_url(rd_app *app, const char *url);
void rd_share(rd_app *app, const char *text);

/* ---- storage ------------------------------------------------------------ */

bool rd_save(rd_app *app, const char *name, const void *data, size_t length);
/* Copies up to size bytes and returns the file's full length, or -1. */
long rd_load(rd_app *app, const char *name, void *buffer, size_t size);

/* ---- HTTP (needs --permission internet) --------------------------------- */

/* Starts at once. body may be NULL; content_type is used only with a body. */
rd_request *rd_http(rd_app *app, const char *method, const char *url,
                    const char *content_type, const void *body, size_t length);

typedef struct {
    int status;        /* 0 if the request failed */
    const void *body;  /* NUL terminated; the error message if it failed */
    size_t length;
} rd_response;

/* False while still waiting. The response lasts until rd_request_free. */
bool rd_poll(rd_request *request, rd_response *out);
void rd_request_free(rd_request *request);

#ifdef __cplusplus
}
#endif
#endif
