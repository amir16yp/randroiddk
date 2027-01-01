/*
 * C interface to randroid. Define randroid_main; `randroid pack` does the rest.
 *
 * Strings are UTF-8 and NUL terminated. Call everything from the thread that
 * runs randroid_main (which includes the callbacks given to it), except where
 * rd_spawn says otherwise.
 *
 * Functions that hand back a string or data copy at most size bytes into your
 * buffer and return the full length, or -1 if there is nothing. Strings are
 * always NUL terminated when size is not 0.
 *
 * Colours are RD_RGB or RD_RGBA values.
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
typedef struct rd_gestures rd_gestures;
typedef struct rd_controls rd_controls;
typedef struct rd_gl rd_gl;
typedef struct rd_task rd_task;
typedef struct rd_store rd_store;
typedef struct rd_http_builder rd_http_builder;
typedef struct rd_bluetooth rd_bluetooth;
typedef struct rd_image rd_image;

/* Your entry point. Return once rd_running is false. */
void randroid_main(rd_app *app);

bool rd_running(rd_app *app);
void rd_log(const char *message);

/* ---- software drawing and touch ---------------------------------------- */

#define RD_RGBA(r, g, b, a) \
    ((uint32_t)(a) << 24 | (uint32_t)(b) << 16 | (uint32_t)(g) << 8 | (uint32_t)(r))
#define RD_RGB(r, g, b) RD_RGBA(r, g, b, 255)
/* Hue in degrees; saturation, lightness and alpha in 0..1. */
uint32_t rd_hsla(float hue, float saturation, float lightness, float alpha);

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

/* ---- all input ---------------------------------------------------------- */

/* Letters and digits are their ASCII value: 'a', '0'. */
enum {
    RD_KEY_UP = 256, RD_KEY_DOWN, RD_KEY_LEFT, RD_KEY_RIGHT, RD_KEY_ENTER,
    RD_KEY_SPACE, RD_KEY_ESCAPE, RD_KEY_TAB, RD_KEY_BACKSPACE, RD_KEY_SHIFT,
    RD_KEY_CTRL, RD_KEY_ALT, RD_KEY_BACK, RD_KEY_PAD_A, RD_KEY_PAD_B,
    RD_KEY_PAD_X, RD_KEY_PAD_Y, RD_KEY_PAD_L1, RD_KEY_PAD_R1, RD_KEY_PAD_L2,
    RD_KEY_PAD_R2, RD_KEY_PAD_THUMB_LEFT, RD_KEY_PAD_THUMB_RIGHT,
    RD_KEY_PAD_START, RD_KEY_PAD_SELECT
};

enum { RD_EVENT_TOUCH, RD_EVENT_KEY, RD_EVENT_HOVER, RD_EVENT_SCROLL };
typedef struct {
    int type;
    int kind, id;      /* touch: RD_DOWN..RD_CANCEL and the finger */
    float x, y;        /* touch, hover, scroll: window pixels */
    float dx, dy;      /* scroll */
    int key;           /* key */
    bool down, repeat; /* key */
} rd_event;
/* Shares one queue with rd_next_touch. Under rd_run_ui use rd_ui_event. */
bool rd_next_event(rd_app *app, rd_event *out);

bool rd_key_down(rd_app *app, int key);
/* Went down or up since the previous frame began; true for that whole frame. */
bool rd_key_pressed(rd_app *app, int key);
bool rd_key_released(rd_app *app, int key);
typedef struct {
    float left_x, left_y, right_x, right_y;
    float left_trigger, right_trigger;
    float dpad_x, dpad_y;
} rd_gamepad_state;
void rd_gamepad(rd_app *app, rd_gamepad_state *out);
/* Applies the stick dead zone to your own values. */
void rd_dead_zone(float *x, float *y);

typedef struct {
    int id;
    float x, y, pressure;
} rd_finger;
/* Writes up to max fingers that are down; returns how many there are. */
size_t rd_fingers(rd_app *app, rd_finger *out, size_t max);

enum { RD_TAP, RD_LONG_PRESS, RD_SWIPE, RD_PINCH };
typedef struct {
    int kind;
    float x, y;   /* tap, long press, pinch */
    float dx, dy; /* swipe */
    float scale;  /* pinch */
} rd_gesture;
rd_gestures *rd_gestures_new(void);
void rd_gestures_free(rd_gestures *gestures);
/* Call every frame with that frame's events. seconds counts from any fixed
 * start. Returns how many gestures were written, at most max. */
size_t rd_gestures_update(rd_gestures *gestures, const rd_event *events, size_t count,
                          float seconds, float density, rd_gesture *out, size_t max);

void rd_capture_back(rd_app *app, bool capture);
void rd_use_motion_sensors(rd_app *app, bool on);
/* False if there is no reading. xyz receives three values. */
bool rd_acceleration(rd_app *app, float *xyz);
bool rd_rotation_rate(rd_app *app, float *xyz);

/* ---- screen, text and images -------------------------------------------- */

typedef struct {
    float density; /* pixels per dp */
    int inset_left, inset_top, inset_right, inset_bottom;
    bool dark, rtl;
} rd_metrics;
void rd_get_metrics(rd_app *app, rd_metrics *out);
void rd_set_light_system_bars(rd_app *app, bool light);

enum { RD_INPUT_TEXT, RD_INPUT_PASSWORD, RD_INPUT_NUMBER, RD_INPUT_EMAIL };
/* The on-screen keyboard. Cursors and indexes count bytes of UTF-8. */
void rd_start_text_input(rd_app *app, const char *text, size_t cursor, int kind);
void rd_set_input_text(rd_app *app, const char *text);
void rd_set_input_cursor(rd_app *app, const char *text, size_t cursor);
/* Call once a frame while editing. cursor and submitted may be NULL. */
long rd_text_input(rd_app *app, char *buffer, size_t size, size_t *cursor, bool *submitted);
void rd_stop_text_input(rd_app *app);

/* width 0 keeps the text on one line. */
void rd_text_size(rd_app *app, const char *text, uint32_t size, uint32_t width, bool rtl,
                  uint32_t *out_width, uint32_t *out_height);
typedef struct {
    size_t width, height;
    uint8_t *rgba;
} rd_bitmap;
bool rd_render_text(rd_app *app, const char *text, uint32_t size, uint32_t width, bool rtl,
                    uint32_t color, rd_bitmap *out);
/* PNG, JPEG, WebP and so on. */
bool rd_decode_image(rd_app *app, const void *data, size_t length, rd_bitmap *out);
void rd_bitmap_free(rd_bitmap *bitmap);
float rd_caret_x(rd_app *app, const char *text, uint32_t size, size_t index);
size_t rd_index_at(rd_app *app, const char *text, uint32_t size, float x);

/* ---- on-screen game controls ------------------------------------------- */

enum { RD_TOP_LEFT, RD_TOP_RIGHT, RD_BOTTOM_LEFT, RD_BOTTOM_RIGHT };

rd_controls *rd_controls_new(void);
void rd_controls_free(rd_controls *controls);
/* Each returns the control's id. Sizes are in dp: x and y go from the corner to
 * the centre. A floating stick appears wherever the thumb lands on its half. */
int rd_add_stick(rd_controls *controls, int corner, float x, float y, float radius, bool floating);
int rd_add_dpad(rd_controls *controls, int corner, float x, float y, float radius);
int rd_add_button(rd_controls *controls, int corner, float x, float y, float radius, const char *label);
/* Call every frame with that frame's events; not needed with rd_ui_controls. */
void rd_controls_update(rd_controls *controls, const rd_event *events, size_t count,
                        int width, int height, const rd_metrics *metrics);
/* Right and down are positive. */
void rd_control_value(const rd_controls *controls, int id, float *x, float *y);
bool rd_control_held(const rd_controls *controls, int id);
bool rd_control_pressed(const rd_controls *controls, int id);
bool rd_control_released(const rd_controls *controls, int id);
void rd_controls_reset(rd_controls *controls);
typedef struct {
    float x, y, radius; /* window pixels */
    bool solid, active;
    char label[16];
} rd_shape;
/* What to draw, back to front. Returns how many there are. */
size_t rd_controls_shapes(const rd_controls *controls, rd_shape *out, size_t max);
/* For software drawing, without labels. */
void rd_controls_paint(const rd_controls *controls, rd_frame *frame, uint32_t color);
/* Under rd_run_ui: updates and draws the controls. */
void rd_ui_controls(rd_ui *ui, rd_controls *controls);

/* ---- GPU ---------------------------------------------------------------- */

/* OpenGL ES 3.0. NULL if unavailable. Get GL functions with rd_gl_proc. */
rd_gl *rd_gl_new(void);
void rd_gl_free(rd_gl *gl);
bool rd_gl_frame(rd_gl *gl, rd_app *app, void (*paint)(int width, int height, void *user), void *user);
void *rd_gl_proc(const char *name);
/* Lends the ANativeWindow*, for your own EGL or Vulkan. False while nothing is
 * visible. Do not keep the pointer. */
bool rd_with_window(rd_app *app, void (*use)(void *window, int width, int height, void *user), void *user);

/* ---- GUI ---------------------------------------------------------------- */

/* Calls build every frame until the app closes. */
void rd_run_ui(rd_app *app, void (*build)(rd_ui *ui, void *user), void *user);

typedef void (*rd_content)(rd_ui *ui, void *user);
typedef void (*rd_item)(rd_ui *ui, size_t index, void *user);

/* Panels: declare these before the rest of the screen. */
void rd_sidebar(rd_ui *ui, const char *id, float width, rd_content content, void *user);
void rd_top_bar(rd_ui *ui, const char *title);
void rd_bottom_panel(rd_ui *ui, const char *id, rd_content content, void *user);
void rd_open_drawer(rd_ui *ui);
void rd_close_drawer(rd_ui *ui);
void rd_stick_to_bottom(rd_ui *ui);

/* Layout. Sizes are in dp; a column width of 0 shares what is left. */
void rd_card(rd_ui *ui, rd_content content, void *user);
void rd_grid(rd_ui *ui, float min_width, size_t count, rd_item item, void *user);
void rd_columns(rd_ui *ui, const float *widths, size_t count, rd_item item, void *user);
void rd_divider(rd_ui *ui);
void rd_spacer(rd_ui *ui, float height);
float rd_ui_width(rd_ui *ui);

void rd_title(rd_ui *ui, const char *text);
void rd_heading(rd_ui *ui, const char *text);
void rd_label(rd_ui *ui, const char *text);
bool rd_button(rd_ui *ui, const char *text);
bool rd_button_secondary(rd_ui *ui, const char *text);
bool rd_list_item(rd_ui *ui, const char *text, bool selected);
bool rd_toggle(rd_ui *ui, const char *text, bool *on);
bool rd_checkbox(rd_ui *ui, const char *text, bool *on);
bool rd_radio(rd_ui *ui, const char *text, size_t *selected, size_t value);
bool rd_chips(rd_ui *ui, const char *const *names, bool *on, size_t count);
void rd_badge(rd_ui *ui, const char *text, uint32_t count);
bool rd_stepper(rd_ui *ui, const char *text, int *value, int min, int max);
bool rd_slider(rd_ui *ui, float *value, float min, float max);
void rd_progress(rd_ui *ui, float fraction);
void rd_spinner(rd_ui *ui);
void rd_skeleton(rd_ui *ui, size_t lines);
bool rd_tabs(rd_ui *ui, size_t *selected, const char *const *names, size_t count);
bool rd_dropdown(rd_ui *ui, const char *text, size_t *selected, const char *const *options, size_t count);
void rd_expander(rd_ui *ui, const char *text, rd_content content, void *user);
/* Shown while *open; content may set *open to false. */
void rd_dialog(rd_ui *ui, const char *title, bool *open,
               void (*content)(rd_ui *ui, bool *open, void *user), void *user);
void rd_toast(rd_ui *ui, const char *text);
/* Edits the NUL terminated text in buffer. True when Enter is pressed. */
bool rd_text_field(rd_ui *ui, const char *id, char *buffer, size_t size, const char *placeholder);
bool rd_text_field_kind(rd_ui *ui, const char *id, char *buffer, size_t size, const char *placeholder, int kind);

/* Images are copied; create once, reuse, then free. */
rd_image *rd_image_from_bytes(const void *data, size_t length);
rd_image *rd_image_from_rgba(size_t width, size_t height, const void *pixels);
void rd_image_free(rd_image *image);
void rd_show_image(rd_ui *ui, const rd_image *image);
/* picture may be NULL. */
bool rd_avatar(rd_ui *ui, const char *name, uint32_t color, const rd_image *picture, bool selected);
void rd_message(rd_ui *ui, const char *sender, uint32_t color, const rd_image *picture, const char *text);

enum { RD_MOTION_OFF, RD_MOTION_SMOOTH, RD_MOTION_SNAPPY, RD_MOTION_BOUNCY, RD_MOTION_GENTLE };
void rd_set_motion(rd_ui *ui, int motion);
int rd_get_motion(rd_ui *ui);
float rd_animate(rd_ui *ui, const char *id, float target);
enum { RD_FADE, RD_SLIDE_UP, RD_SLIDE_DOWN, RD_SLIDE_SIDE };
void rd_appear(rd_ui *ui, const char *id, int transition, rd_content content, void *user);

/* This frame's input, from index 0. */
bool rd_ui_event(rd_ui *ui, size_t index, rd_event *out);
bool rd_is_dark(rd_ui *ui);
void rd_set_dark(rd_ui *ui, bool dark);
bool rd_is_rtl(rd_ui *ui);
void rd_set_rtl(rd_ui *ui, bool rtl);

/* Starts fresh every frame: get, change, set, before drawing. */
typedef struct {
    uint32_t background, surface, outline, text, muted, accent, on_accent, track, shadow;
} rd_theme;
void rd_get_theme(rd_ui *ui, rd_theme *out);
void rd_set_theme(rd_ui *ui, const rd_theme *theme);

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

enum { RD_PERMISSION_GRANTED, RD_PERMISSION_NOT_ASKED, RD_PERMISSION_PENDING, RD_PERMISSION_DENIED };
int rd_permission(rd_app *app, const char *name);

/* RD_ASKING: the permission dialog is up, try again later. */
enum { RD_READY, RD_ASKING, RD_DENIED, RD_UNAVAILABLE };
typedef struct {
    double latitude, longitude;
    float accuracy_metres;
    uint64_t age_seconds;
} rd_location_fix;
int rd_location(rd_app *app, rd_location_fix *out);
int rd_notify(rd_app *app, const char *title, const char *text);

enum { RD_OFFLINE, RD_WIFI, RD_CELLULAR, RD_ETHERNET, RD_OTHER_NETWORK };
typedef struct {
    int kind;
    bool internet, metered, vpn;
} rd_network_state;
int rd_network(rd_app *app, rd_network_state *out);

typedef struct {
    char name[248];
    char address[18];
} rd_bluetooth_device;
/* count receives how many devices were written, at most max. */
int rd_bluetooth_devices(rd_app *app, rd_bluetooth_device *out, size_t max, size_t *count);
/* Connects in the background. Poll until it is not RD_BT_CONNECTING. */
rd_bluetooth *rd_bluetooth_connect(rd_app *app, const char *address);
enum { RD_BT_CONNECTING, RD_BT_CONNECTED, RD_BT_FAILED };
int rd_bluetooth_poll(rd_bluetooth *link);
bool rd_bluetooth_write(rd_bluetooth *link, const void *data, size_t length);
/* Blocks, so call it from rd_spawn. -1 once the link is gone. */
long rd_bluetooth_read(rd_bluetooth *link, void *buffer, size_t size);
void rd_bluetooth_close(rd_bluetooth *link);
/* Only once no thread is reading. */
void rd_bluetooth_free(rd_bluetooth *link);

/* ---- threads ------------------------------------------------------------ */

/* Runs work on its own thread. From it you may call rd_log, rd_running, HTTP,
 * storage functions and Bluetooth reads and writes, on objects no other thread
 * is using. */
rd_task *rd_spawn(rd_app *app, void (*work)(void *user), void *user);
bool rd_task_done(const rd_task *task);
void rd_task_free(rd_task *task);

/* ---- storage ------------------------------------------------------------ */

bool rd_save(rd_app *app, const char *name, const void *data, size_t length);
/* Copies up to size bytes and returns the file's full length, or -1. */
long rd_load(rd_app *app, const char *name, void *buffer, size_t size);

/* Private directories, kept until uninstall; the cache may be emptied. */
long rd_data_dir(rd_app *app, char *buffer, size_t size);
long rd_cache_dir(rd_app *app, char *buffer, size_t size);

/* Named values, written out as they change. Open each name once. */
rd_store *rd_store_open(rd_app *app, const char *name);
long rd_store_get(const rd_store *store, const char *key, char *buffer, size_t size);
bool rd_store_set(rd_store *store, const char *key, const char *value);
bool rd_store_remove(rd_store *store, const char *key);
void rd_store_free(rd_store *store);

/* ---- HTTP (needs --permission internet) --------------------------------- */

/* Starts at once. body may be NULL; content_type is used only with a body. */
rd_request *rd_http(rd_app *app, const char *method, const char *url,
                    const char *content_type, const void *body, size_t length);

typedef struct {
    int status;        /* 0 if the request failed */
    const void *body;  /* NUL terminated; the error message if it failed */
    size_t length;
} rd_response;

/* For headers and limits. rd_http_send uses up the builder. */
rd_http_builder *rd_http_new(const char *method, const char *url);
void rd_http_header(rd_http_builder *builder, const char *name, const char *value);
void rd_http_body(rd_http_builder *builder, const char *content_type, const void *body, size_t length);
void rd_http_timeout(rd_http_builder *builder, uint32_t milliseconds);
void rd_http_max_bytes(rd_http_builder *builder, size_t bytes);
rd_request *rd_http_send(rd_app *app, rd_http_builder *builder);

/* A response header, once rd_poll has returned true. */
long rd_response_header(const rd_request *request, const char *name, char *buffer, size_t size);

/* False while still waiting. The response lasts until rd_request_free. */
bool rd_poll(rd_request *request, rd_response *out);
void rd_request_free(rd_request *request);

#ifdef __cplusplus
}
#endif
#endif
