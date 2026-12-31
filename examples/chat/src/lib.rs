//! A chat layout: server rail, channel sidebar, top bar, messages and a
//! composer. On a phone the sidebars fold into a drawer.

use randroid::{Access, App, Pending, Response};
use randroid_ui::{Color, Image, Motion, Transition, Ui};

randroid::main!(run);

const SERVERS: [&str; 3] = ["Rust", "עברית", "Games"];
const CHANNELS: [&str; 3] = ["general", "שלום", "device"];

struct Message {
    sender: &'static str,
    hue: f32,
    text: String,
    picture: bool,
}

fn message(sender: &'static str, hue: f32, text: &str) -> Message {
    Message { sender, hue, text: text.into(), picture: false }
}

fn run(app: &App) {
    let sunset = Image::from_bytes(include_bytes!("sunset.png").as_slice());
    let mut server = 0;
    let mut channel = 0;
    let mut draft = String::new();
    let mut status = String::from("Nothing asked yet.");
    let mut waiting = None;
    let mut online = Online::default();
    let mut history = [
        vec![
            message("Ada", 210.0, "Every script works: English, Ελληνικά, Русский, हिन्दी, ไทย, 中文, 日本語, 한국어."),
            message("נועה", 330.0, "היי! גם עברית מימין לשמאל, עם מספרים 123 ומילים באנגלית כמו Rust."),
            message("ليلى", 140.0, "وكذلك العربية: مرحباً بالعالم 👋"),
            Message { picture: true, ..message("Sam", 30.0, "Emoji 🎉🦀🌅 and pictures too:") },
        ],
        vec![message("נועה", 330.0, "שלום לכולם")],
        Vec::new(),
    ];

    randroid_ui::run(app, |ui| {
        ui.set_motion(Motion::Smooth);
        ui.sidebar("servers", 72.0, |ui| {
            for (i, name) in SERVERS.iter().enumerate() {
                let color = Color::hsl(i as f32 * 110.0 + 230.0, 0.6, 0.55);
                if ui.avatar(name, color, None, server == i) {
                    server = i;
                }
            }
        });
        ui.sidebar("channels", 220.0, |ui| {
            ui.heading(SERVERS[server]);
            for (i, name) in CHANNELS.iter().enumerate() {
                if ui.list_item(&format!("# {name}"), channel == i) {
                    channel = i;
                    randroid::log(&format!("channel: {name}"));
                    ui.close_drawer();
                }
            }
            let mut dark = ui.is_dark();
            if ui.toggle("Dark", &mut dark) {
                ui.set_dark(dark);
            }
            let mut mirrored = ui.is_rtl();
            if ui.toggle("Right to left", &mut mirrored) {
                ui.set_rtl(mirrored);
                randroid::log(&format!("rtl: {mirrored}"));
            }
        });
        ui.top_bar(&format!("# {}", CHANNELS[channel]));

        if channel == 2 {
            ui.appear("device", Transition::SlideSide, |ui| {
                device(ui, app, &mut status, &mut waiting);
                online.show(ui, app);
            });
            return;
        }
        ui.bottom_panel("composer", |ui| {
            let button = 76.0;
            let widths = [0.0, button];
            ui.columns(&widths, |ui, column| {
                let send = match column {
                    0 => ui.text_field("draft", &mut draft, "Message").submitted,
                    _ => ui.button("Send"),
                };
                if send && !draft.trim().is_empty() {
                    randroid::log(&format!("sent: {draft}"));
                    history[channel].push(message("You", 260.0, draft.trim()));
                    draft.clear();
                }
            });
        });
        ui.stick_to_bottom();
        // A new name each channel, so switching replays it.
        ui.appear(&format!("channel/{channel}"), Transition::SlideSide, |ui| {
            for m in &history[channel] {
                ui.message(m.sender, Color::hsl(m.hue, 0.6, 0.55), None, &m.text);
                if m.picture {
                    ui.image(&sunset);
                }
            }
        });
    });
}

#[derive(Clone, Copy)]
enum Request {
    Location,
    Notify,
}

/// Permission-backed features, each one call.
fn device(ui: &mut Ui, app: &App, status: &mut String, waiting: &mut Option<Request>) {
    ui.card(|ui| {
        ui.heading("Device");
        ui.label(status);
        if let Some(b) = app.battery() {
            let charging = if b.charging { ", charging" } else { "" };
            let saver = if b.saver { ", battery saver" } else { "" };
            ui.label(&format!("Battery {}%{charging}{saver}", b.percent));
            ui.progress(f32::from(b.percent) / 100.0);
        }
        if ui.button("Where am I?") {
            *waiting = Some(Request::Location);
        }
        if ui.button("Notify me") {
            *waiting = Some(Request::Notify);
        }
        if ui.button_secondary("Vibrate") {
            app.vibrate(80);
        }
    });
    let Some(request) = *waiting else { return };
    let answer = match request {
        Request::Location => match app.location() {
            Access::Ready(at) => Ok(format!(
                "{:.3}, {:.3} (±{:.0} m, {} s old)",
                at.latitude, at.longitude, at.accuracy_metres, at.age_seconds
            )),
            other => Err(other.map_to_message()),
        },
        Request::Notify => match app.notify("randroid", "Hello from native code 👋") {
            Access::Ready(()) => Ok("Notification sent.".into()),
            other => Err(other.map_to_message()),
        },
    };
    let done = !matches!(&answer, Err(None));
    *status = match answer {
        Ok(text) => text,
        Err(text) => text.unwrap_or("Waiting for permission…").into(),
    };
    if done {
        randroid::log(match request {
            Request::Location => "location answered",
            Request::Notify => "notify answered",
        });
        *waiting = None;
    }
}

#[derive(Default)]
struct Online {
    request: Option<Pending<Result<Response, String>>>,
    answer: String,
    devices: String,
    asking_bluetooth: bool,
}

impl Online {
    fn show(&mut self, ui: &mut Ui, app: &App) {
        if let Some(result) = self.request.as_ref().and_then(|r| r.take()) {
            self.answer = match result {
                Ok(r) => format!("{} · {} bytes · {}", r.status, r.body.len(), r.header("content-type").unwrap_or("?")),
                Err(error) => error,
            };
            randroid::log(&format!("fetch: {}", self.answer));
            self.request = None;
        }
        ui.card(|ui| {
            ui.heading("Online");
            if let Access::Ready(n) = app.network() {
                ui.label(&format!("{:?}{}", n.kind, if n.metered { ", metered" } else { "" }));
            }
            if self.request.is_some() {
                ui.spinner();
            } else if ui.button("Fetch example.com") {
                self.request = Some(app.get("https://example.com"));
            }
            ui.label(&self.answer);
            if ui.button_secondary("Paired Bluetooth devices") {
                self.asking_bluetooth = true;
            }
            ui.label(&self.devices);
        });
        if self.asking_bluetooth {
            self.devices = match app.bluetooth_devices() {
                Access::Ready(list) => list.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", "),
                other => other.map_to_message().unwrap_or("Waiting for permission…").into(),
            };
            self.asking_bluetooth = app.permission("bluetooth") == randroid::PermissionState::Pending;
        }
    }
}

trait Explain {
    /// `None` while the dialog is still up.
    fn map_to_message(&self) -> Option<&'static str>;
}

impl<T> Explain for Access<T> {
    fn map_to_message(&self) -> Option<&'static str> {
        match self {
            Access::Asking => None,
            Access::Denied => Some("Permission denied."),
            _ => Some("Nothing available yet."),
        }
    }
}
