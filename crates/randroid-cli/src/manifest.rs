use crate::axml::{encode, Attr, Element, Value};
use crate::toolchain::{MIN_SDK, TARGET_SDK};

pub struct App {
    pub package: String,
    pub label: String,
    pub lib_name: String,
    pub version_code: u32,
    pub version_name: String,
    pub debuggable: bool,
    /// Full permission names.
    pub permissions: Vec<String>,
    /// Allows unencrypted `http://`.
    pub cleartext: bool,
    /// PNG data.
    pub icon: Option<Vec<u8>>,
}

fn android(id: u32, name: &'static str, value: Value) -> Attr {
    Attr { id: Some(id), name, value }
}

fn name(value: &str) -> Attr {
    android(0x0101_0003, "name", Value::Str(value.into()))
}

fn el(name: &'static str, attrs: Vec<Attr>, children: Vec<Element>) -> Element {
    Element { name, attrs, children }
}

pub fn build(app: &App) -> Vec<u8> {
    let activity = el(
        "activity",
        vec![
            name("android.app.NativeActivity"),
            android(0x0101_0010, "exported", Value::Bool(true)),
            // orientation | keyboardHidden | screenLayout | screenSize
            android(0x0101_001f, "configChanges", Value::Flags(0x05a0)),
            // adjustResize, so the keyboard is reported in the insets.
            android(0x0101_022b, "windowSoftInputMode", Value::Flags(0x10)),
        ],
        vec![
            el(
                "meta-data",
                vec![
                    name("android.app.lib_name"),
                    android(0x0101_0024, "value", Value::Str(app.lib_name.clone())),
                ],
                vec![],
            ),
            el(
                "intent-filter",
                vec![],
                vec![
                    el("action", vec![name("android.intent.action.MAIN")], vec![]),
                    el("category", vec![name("android.intent.category.LAUNCHER")], vec![]),
                ],
            ),
        ],
    );
    let mut application = el(
        "application",
        vec![
            // @android:style/Theme.NoTitleBar.Fullscreen
            android(0x0101_0000, "theme", Value::Ref(0x0103_0007)),
            android(0x0101_0001, "label", Value::Str(app.label.clone())),
            android(0x0101_000c, "hasCode", Value::Bool(false)),
            android(0x0101_000f, "debuggable", Value::Bool(app.debuggable)),
            android(0x0101_04ea, "extractNativeLibs", Value::Bool(false)),
            android(0x0101_04ec, "usesCleartextTraffic", Value::Bool(app.cleartext)),
        ],
        vec![activity],
    );
    if app.icon.is_some() {
        application.attrs.push(android(0x0101_0002, "icon", Value::Ref(crate::arsc::ICON_ID)));
    }
    let uses_sdk = el(
        "uses-sdk",
        vec![
            android(0x0101_020c, "minSdkVersion", Value::Int(MIN_SDK)),
            android(0x0101_0270, "targetSdkVersion", Value::Int(TARGET_SDK)),
        ],
        vec![],
    );
    encode(&el(
        "manifest",
        vec![
            android(0x0101_021b, "versionCode", Value::Int(app.version_code)),
            android(0x0101_021c, "versionName", Value::Str(app.version_name.clone())),
            Attr { id: None, name: "package", value: Value::Str(app.package.clone()) },
        ],
        std::iter::once(uses_sdk)
            .chain(app.permissions.iter().map(|p| el("uses-permission", vec![name(p)], vec![])))
            .chain([application])
            .collect(),
    ))
}
