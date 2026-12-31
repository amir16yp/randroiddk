# randroiddk

Build native Android apps and games in Rust or LLVM without the Android SDK or
NDK. Includes APK packaging and signing, its own adb client, OpenGL ES and Vulkan
support, and a responsive GUI library.

You need a Rust toolchain and an Android device.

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
| `randroid` | lifecycle, touch, software drawing, screen metrics |
| `randroid-gles` | OpenGL ES 3.0 through [`glow`](https://docs.rs/glow) |
| `randroid-vk` | Vulkan device and swapchain through [`ash`](https://docs.rs/ash) |
| `randroid-ui` | responsive widgets with light and dark themes, drawn with OpenGL ES |

Demos are in `examples/`: `bounce`, `gles-triangle`, `vulkan-triangle` and
`showcase` (the GUI).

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
`slider`, `progress`, `card`, and `grid` for columns that follow the width.

Colours come from `Color::rgb`, `rgba`, `hsl`, `hsla` or `hex`. Override any
part of `ui.theme` at the start of a frame:

```rust
ui.theme.accent = randroid_ui::Color::hsl(160.0, 0.7, 0.45);
```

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

## Commands

- `randroid build [--release] [--abi arm64|x86_64]...`
- `randroid run [--device <serial|host:port>]`
- `randroid pack --name demo file.o lib.a` packages LLVM output from any
  language. It must export `ANativeActivity_onCreate`.
- `radb devices | install | shell | logcat` (`cargo install --path crates/randroid-adb`)

A C example for `pack`:

```c
#include <stddef.h>
int __android_log_write(int, const char *, const char *);
void ANativeActivity_onCreate(void *activity, void *state, size_t size) {
    __android_log_write(4, "randroid", "hello from C");
}
```

```bash
clang --target=aarch64-linux-android26 -ffreestanding -fPIC -c hello.c
```

## Keys

`~/.randroid/` holds a debug signing key and an adb key, created on first use.
Android only updates an app signed with the same key.

## Limits

- Android 8.0 and newer; arm64 and x86_64 only.
- The GUI has no text input, images, icons, nested scrolling or accessibility
  support, and shapes text one character at a time (fine for Latin scripts).
- Touch input only: no keyboard, gamepad, audio, sensors or Java (JNI) helpers.
- No icons or other resources, no permissions, no Play Store (AAB) output.
- Apps draw under the system bars; `App::metrics` reports the insets, which the
  GUI applies for you.
- C and C++ get no system headers, and C++ has no standard library.
- Wireless debugging with TLS pairing is not supported.
- A symbol missing at link time means adding it to the matching list in `symbols/`.
