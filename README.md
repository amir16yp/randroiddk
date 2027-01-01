# randroiddk

Build native Android apps and games in Rust or LLVM without the Android SDK or
NDK. Includes APK packaging and signing, its own adb client, OpenGL ES and Vulkan
support, a responsive GUI library with text input, images and every script,
touch, keyboard, gamepad and sensor input, and on-screen game controls. Apps can
be written in Rust, C, C++ or anything else built on LLVM.

You need a Rust toolchain and an Android device.

[Start](#start) ·
[Windows kit](#windows-kit) ·
[Commands](#commands) ·
[GUI](#gui) ·
[Input](#input) ·
[On-screen game controls](#on-screen-game-controls) ·
[Permissions](#permissions) ·
[Network and Bluetooth](#network-and-bluetooth) ·
[Saving data](#saving-data) ·
[C, C++ and LLVM](#c-c-and-llvm) ·
[Icon, export and release signing](#icon-export-and-release-signing) ·
[Keys](#keys) ·
[Limits](#limits)

## What replaces what

| Usually from the SDK/NDK | Here |
|---|---|
| NDK clang/lld | the `ld.lld` that ships with Rust |
| NDK sysroot libraries | link stubs generated from `crates/randroid-cli/symbols/` |
| NDK libunwind | the `unwinding` crate |
| aapt2, zipalign | binary manifest and zip writer in `randroid-cli` |
| apksigner, keytool | APK Signature Scheme v2 in `randroid-cli` |
| adb | `randroid-adb`, over USB or TCP |
| glslc | `naga` in a build script (see the Vulkan demo) |

## Crates

| Crate | What it gives you |
|---|---|
| `randroid` | lifecycle, input and gestures, game controls, software drawing, text, permissions, device features, network, storage |
| `randroid-gles` | OpenGL ES 3.0 through [`glow`](https://docs.rs/glow) |
| `randroid-vk` | Vulkan device and swapchain through [`ash`](https://docs.rs/ash) |
| `randroid-cli` | the `randroid` tool: new, build, run, export, pack |
| `randroid-adb` | `radb`, and adb as a library |
| `randroid-capi` | a C header over the runtime and GUI, for any LLVM language |
| `randroid-ui` | responsive widgets with light and dark themes, drawn with OpenGL ES |

Demos are in `examples/`: `bounce`, `gles-triangle`, `vulkan-triangle`,
`showcase` (widgets and input), `chat` (panels, text input, images, RTL,
permissions, an icon), `controls` (on-screen game controls) and `c-demo` (plain C).

## Start

```bash
rustup target add aarch64-linux-android
```

```bash
cargo install --path crates/randroid-cli
```

On the phone, enable Developer options, then USB debugging. Then:

```bash
randroid new mygame
```

```bash
cd mygame && randroid run
```

Tap **Allow** on the phone the first time.

Projects made by `new` depend on the runtime crate in this checkout, so keep it
where it is.

## Windows kit

The [windows-kit workflow](.github/workflows/windows-kit.yml) builds
`randroid-windows-x64.zip`: `randroid`, `radb`, Rust, clang and the crates, for
building arm64 apps with nothing else installed. Get it from the workflow run's
artifacts, or from a release for `v*` tags. Unzip and read `START-HERE.txt`.

## Commands

- `randroid build [--release] [--abi arm64|x86_64]...`
- `randroid run [--device <serial|host:port>]`
- `randroid export [--key <file>] [--out <dir>]` and `randroid keygen <file>`
- `randroid pack --name demo main.c lib.a` builds from C, C++ or LLVM output;
  see below.
- `radb devices | install | shell | logcat` (`cargo install --path crates/randroid-adb`)

## GUI

```rust
randroid::main!(run);

fn run(app: &randroid::App) {
    let mut count = 0;
    randroid_ui::run(app, |ui| {
        ui.title("Counter");
        ui.card(|ui| {
            if ui.button(&format!("Pressed {count} times")) {
                count += 1;
            }
        });
    });
}
```

Widgets: `title`, `heading`, `label`, `button`, `button_secondary`, `toggle`,
`slider`, `progress`, `tabs`, `list_item`, `avatar`, `message`, `image`,
`text_field`, `card`, `grid` for columns that follow the width, and `columns`
for chosen widths.

Also: `checkbox`, `radio`, `chips`, `stepper`, `dropdown`, `expander`, `dialog`,
`toast`, `badge`, `spinner`, `skeleton`, `divider` and `spacer`.

Colours come from `Color::rgb`, `rgba`, `hsl`, `hsla` or `hex`. Override any
part of `ui.theme` at the start of a frame:

```rust
ui.theme.accent = randroid_ui::Color::hsl(160.0, 0.7, 0.45);
```

### Animation

Off unless you ask for it: `ui.set_motion(Motion::Smooth)`, or `Snappy`,
`Bouncy`, `Gentle`. Widgets and the drawer then animate by themselves, and the
drawer follows your finger. To animate a screen change, give each screen its own
`appear` name, so switching replays it:

```rust
ui.appear(&format!("channel/{channel}"), Transition::SlideSide, |ui| { /* ... */ });
```

```rust
ui.appear("news", Transition::SlideUp, |ui| ui.label("Fresh"));  // also Fade, SlideDown, SlideSide
let x = ui.animate("my-value", target);                          // for your own drawing
```

### Panels

```rust
ui.sidebar("channels", 220.0, |ui| { ui.list_item("# general", true); });
ui.top_bar("# general");
ui.bottom_panel("composer", |ui| { ui.text_field("draft", &mut draft, "Message"); });
ui.message("Ada", Color::hsl(210.0, 0.6, 0.55), None, "hello");
```

Declare panels before the content, sidebars first. On a narrow screen sidebars
become a drawer, opened from the top bar or by swiping.

### Text, images and right-to-left

`text_field` brings up the system keyboard; it returns `changed` and
`submitted`. Text is laid out by Android itself, so all installed scripts, bidi
and colour emoji work. The layout mirrors when the phone's language is
right-to-left, or with `ui.set_rtl(true)`.

```rust
let logo = randroid_ui::Image::from_bytes(include_bytes!("logo.png").as_slice());
ui.image(&logo);
```

## Input

```rust
for event in app.events() {
    // Event::Touch, Key { key, down, repeat }, Hover, Scroll
}
let walking = app.key_down(Key::Right);   // held
let jump = app.key_pressed(Key::Space);   // once per press; also key_released
let (x, y) = app.gamepad().left;          // also right stick, triggers, dpad
for finger in app.fingers() {}            // position and pressure

let mut gestures = Gestures::default();   // keep between frames
gestures.update(&events, seconds, app.metrics().density); // Tap, LongPress, Swipe, Pinch

app.use_motion_sensors(true);
app.acceleration();                       // and app.rotation_rate()
app.capture_back(true);                   // back arrives as Key::Back instead
```

With `randroid-ui`, read the frame's events from `ui.events()`; a mouse wheel
scrolls by itself.

## On-screen game controls

```rust
let mut controls = TouchControls::default();
let stick = controls.floating_stick(Place::new(Corner::BottomLeft, 110.0, 110.0, 64.0));
let jump = controls.button(Place::new(Corner::BottomRight, 80.0, 90.0, 38.0), "A");

// every frame, with randroid-ui:
ui.touch_controls(&mut controls);
let (x, y) = controls.value(stick);
if controls.pressed(jump) { /* ... */ }
```

There are sticks (fixed or floating), a d-pad and buttons, all usable at once.
Without `randroid-ui`, call `controls.update(...)` yourself and draw
`controls.shapes()` with GLES or Vulkan, or `controls.paint(frame, color)` in
software. The C functions are `rd_controls_*`. See
[`examples/controls`](examples/controls/src/lib.rs).

## Permissions

List them in the app's `Cargo.toml`:

```toml
[package.metadata.randroid]
permissions = ["location", "notifications", "vibrate"]
```

Short names are `location`, `coarse-location`, `microphone`, `notifications`,
`contacts`, `photos`, `bluetooth` and any other Android name such as `camera`.

These calls ask the user when needed and return `Ready`, `Asking`, `Denied` or
`Unavailable`; call again on a later frame while `Asking`:

```rust
if let randroid::Access::Ready(at) = app.location() { /* at.latitude, at.longitude */ }
app.notify("Title", "Body");
app.vibrate(80);
let battery = app.battery();   // percent, charging, saver; no permission
```

For anything else use `app.request_permission(name)` and `app.permission(name)`.
`location` returns the system's most recent fix, so check `age_seconds`.

## Network and Bluetooth

```rust
let pending = app.get("https://example.com");           // returns at once
if let Some(Ok(response)) = pending.take() { /* response.status, response.text() */ }

use randroid::Request;
app.http(Request::post(url).header("Authorization", token).json(body));
let work = app.spawn(|| slow_thing());                  // any blocking work
```

A `Pending` can be polled each frame with `take` or `.await`ed. HTTPS goes
through the system, so it uses the phone's certificates.

| Call | Needs in `permissions` |
|---|---|
| `get`, `http`, and `std::net` sockets | `internet` |
| `network()`: Wi-Fi or cellular, metered, VPN | `network` |
| `bluetooth_devices()`, `bluetooth_connect(address)` | `bluetooth` |
| `open_url(url)`, `share(text)` | nothing |

Plain `http://` is blocked unless you set `cleartext = true` under
`[package.metadata.randroid]`.

`bluetooth_connect` opens a serial (RFCOMM) link to an already paired device,
with `write` and a blocking `read`. Call `read` inside `app.spawn`.

## Saving data

```rust
let mut settings = app.store("settings");
let score: u32 = settings.get_or("score", 0);
settings.set("score", score + 1);        // written at once, only if changed

app.save("level.bin", &bytes)?;          // whole files
let bytes = app.load("level.bin");       // None if there is none
```

`app.data_dir()` and `app.cache_dir()` give the folders for `std::fs`. The data
is private to the app but not encrypted, and Android may include it in its
cloud backup.

## C, C++ and LLVM

`pack` takes `.c`, `.cpp`, `.s`, `.ll` and `.bc` files, objects and static
libraries, so anything built on LLVM works. Include `randroid.h` and define
`randroid_main`:

```c
#include <randroid.h>

static void build(rd_ui *ui, void *user) {
    if (rd_button(ui, "Buzz"))
        rd_vibrate(user, 80);
}

void randroid_main(rd_app *app) {
    rd_run_ui(app, build, app);
}
```

```bash
randroid pack --name demo --permission vibrate --release --run main.c
```

[`randroid.h`](crates/randroid-capi/include/randroid.h) covers what the Rust
crates offer: drawing, every kind of input and gesture, the whole GUI and its
theme, the keyboard, text and images, OpenGL ES, permissions, location,
notifications, battery, vibration, network, HTTP, Bluetooth serial, storage and
threads. There is no Vulkan wrapper; use `rd_with_window` to get the
`ANativeWindow*` and load Vulkan yourself.

Sources are compiled with `clang` (set `CC` or `CXX` to change it), without
system headers. To bring your own `ANativeActivity_onCreate` instead, add
`--bare`. Other languages can emit objects for `aarch64-linux-android` and
declare the same functions. See [`examples/c-demo`](examples/c-demo/main.c).

## Icon, export and release signing

```toml
[package.metadata.randroid]
icon = "icon.png"               # square PNG, 192 px is ideal
signing-key = "../release.pem"  # optional; used by export
```

```bash
randroid keygen release.pem
```

```bash
randroid export --key release.pem
```

`export` writes `dist/<name>-<version>.apk`, not debuggable. Without a key it
uses the debug key and says so. `--key` or `RANDROID_KEY` also work. For `pack`,
use `--icon`, `--key` and `--release`.

Android only installs an update signed with the same key, so back the file up.
It is not password protected; keep it out of git.

## Keys

`~/.randroid/` holds a debug signing key and an adb key, created on first use.
Android only updates an app signed with the same key.

## Limits

- Android 8.0 and newer; arm64 and x86_64 only.
- The GUI has no icon set, nested scrolling or accessibility support.
- Text fields are single line, with no selection or copy and paste.
- No audio or camera helpers.
- No Bluetooth LE or scanning for new devices (both need Java callback classes).
- HTTP responses arrive whole, up to 32 MB; no streaming or WebSockets.
- One bitmap app icon (no adaptive icon), no other resources, no Play Store (AAB)
  output.
- Apps draw under the system bars; `App::metrics` reports the insets, which the
  GUI applies for you.
- C and C++ get no system headers, and C++ has no standard library.
- Wireless debugging with TLS pairing is not supported.
- A symbol missing at link time means adding it to the matching list in `symbols/`.
