//! The little that only Java offers: the system bars, the keyboard and
//! permissions. No Java code of our own is involved.

use crate::{byte_index, InputKind, Insets, TextInput};
use jni::{
    errors::Result,
    objects::{GlobalRef, JObject, JString, JValue},
    JNIEnv, JavaVM,
};

pub struct Java {
    vm: JavaVM,
    activity: GlobalRef,
}

/// A hidden `EditText` that the input method types into.
pub struct TextField {
    view: GlobalRef,
    /// Attempts left to raise the keyboard; the view must be laid out first.
    pub(crate) show: u8,
    multiline: bool,
}

const VIEW: &str = "Landroid/view/View;";

impl Java {
    /// # Safety
    /// `vm` and `activity` must come from the running `ANativeActivity`.
    pub unsafe fn new(vm: *mut jni::sys::JavaVM, activity: jni::sys::jobject) -> Option<Self> {
        let vm = JavaVM::from_raw(vm).ok()?;
        let activity = {
            let env = vm.get_env().ok()?;
            env.new_global_ref(JObject::from_raw(activity)).ok()?
        };
        Some(Self { vm, activity })
    }

    pub fn attach(&self) {
        let _ = self.vm.attach_current_thread_permanently();
    }

    /// Runs `f` with an environment for this thread, cleaning up references and
    /// any exception afterwards.
    pub(crate) fn with<T>(&self, f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Option<T> {
        let mut env = self.vm.attach_current_thread_permanently().ok()?;
        let result = env.with_local_frame(32, |env| f(env, self.activity.as_obj()));
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        result.ok()
    }

    /// As [`Java::with`], reporting the Java exception as text.
    pub(crate) fn try_with<T>(
        &self,
        f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>,
    ) -> std::result::Result<T, String> {
        let text = |e: jni::errors::Error| e.to_string();
        let mut env = self.vm.attach_current_thread_permanently().map_err(text)?;
        let result = env.with_local_frame(32, |env| f(env, self.activity.as_obj()));
        if env.exception_check().unwrap_or(false) {
            let described = env.with_local_frame(4, |env| {
                let thrown = env.exception_occurred()?;
                env.exception_clear()?;
                let message = env.call_method(&thrown, "toString", "()Ljava/lang/String;", &[])?.l()?;
                Ok::<String, jni::errors::Error>(env.get_string(&JString::from(message))?.into())
            });
            let _ = env.exception_clear();
            return Err(described.unwrap_or_else(|e| e.to_string()));
        }
        result.map_err(text)
    }

    fn decor<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> Result<JObject<'a>> {
        let window = env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?.l()?;
        env.call_method(&window, "getDecorView", format!("(){VIEW}"), &[])?.l()
    }

    /// `None` until the window has been laid out.
    pub fn system_insets(&self) -> Option<Insets> {
        self.with(|env, activity| {
            let view = Self::decor(env, activity)?;
            let insets = env
                .call_method(&view, "getRootWindowInsets", "()Landroid/view/WindowInsets;", &[])?
                .l()?;
            let mut side = |name: &str| env.call_method(&insets, name, "()I", &[])?.i();
            Ok(Insets {
                left: side("getSystemWindowInsetLeft")?,
                top: side("getSystemWindowInsetTop")?,
                right: side("getSystemWindowInsetRight")?,
                bottom: side("getSystemWindowInsetBottom")?,
            })
        })
    }

    /// UI thread only.
    pub fn set_light_bars(&self, light: bool) {
        self.with(|env, activity| {
            let view = Self::decor(env, activity)?;
            // SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            let flags = if light { 0x2010 } else { 0 };
            env.call_method(&view, "setSystemUiVisibility", "(I)V", &[JValue::Int(flags)])?;
            Ok(())
        });
    }

    pub fn is_granted(&self, permission: &str) -> bool {
        self.with(|env, activity| {
            let name = env.new_string(permission)?;
            env.call_method(activity, "checkSelfPermission", "(Ljava/lang/String;)I", &[JValue::Object(&name)])?
                .i()
        }) == Some(0)
    }

    /// UI thread only.
    pub fn request_permissions(&self, names: &[String]) {
        self.with(|env, activity| {
            let array = env.new_object_array(names.len() as i32, "java/lang/String", JObject::null())?;
            for (i, name) in names.iter().enumerate() {
                let name = env.new_string(name)?;
                env.set_object_array_element(&array, i as i32, name)?;
            }
            env.call_method(
                activity,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[JValue::Object(&array), JValue::Int(1)],
            )?;
            Ok(())
        });
    }

    fn keyboard<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> Result<JObject<'a>> {
        let name = env.new_string("input_method")?;
        env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&name)])?
            .l()
    }

    /// UI thread only.
    pub fn open_field(&self, text: &str, cursor: usize, kind: InputKind) -> Option<TextField> {
        // InputType bits: class text or number, plus variations.
        let (input_type, multiline) = match kind {
            // Multi-line so that Enter shows up as a newline we can detect.
            InputKind::Text => (0x1 | 0x4000 | 0x20000, true),
            InputKind::Email => (0x1 | 0x20 | 0x20000, true),
            InputKind::Password => (0x1 | 0x80 | 0x20000, true),
            InputKind::Number => (0x2 | 0x1000 | 0x2000, false),
        };
        let view = self.with(|env, activity| {
            let view = env.new_object("android/widget/EditText", "(Landroid/content/Context;)V", &[JValue::Object(activity)])?;
            env.call_method(&view, "setInputType", "(I)V", &[JValue::Int(input_type)])?;
            // No full-screen editor in landscape.
            env.call_method(&view, "setImeOptions", "(I)V", &[JValue::Int(0x1200_0000)])?;
            env.call_method(&view, "setAlpha", "(F)V", &[JValue::Float(0.0)])?;
            let params = env.new_object("android/view/ViewGroup$LayoutParams", "(II)V", &[JValue::Int(1), JValue::Int(1)])?;
            env.call_method(
                activity,
                "addContentView",
                "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
                &[JValue::Object(&view), JValue::Object(&params)],
            )?;
            env.new_global_ref(view)
        })?;
        let field = TextField { view, show: 30, multiline };
        self.set_text(&field, text);
        self.set_cursor(&field, cursor);
        self.with(|env, _| env.call_method(&field.view, "requestFocus", "()Z", &[])?.z());
        Some(field)
    }

    /// UI thread only.
    pub fn set_text(&self, field: &TextField, text: &str) {
        self.with(|env, _| {
            let string = env.new_string(text)?;
            env.call_method(&field.view, "setText", "(Ljava/lang/CharSequence;)V", &[JValue::Object(&string)])?;
            Ok(())
        });
        self.set_cursor(field, crate::utf16_index(text, text.len()));
    }

    /// UI thread only. `cursor` counts UTF-16 units.
    pub fn set_cursor(&self, field: &TextField, cursor: usize) {
        self.with(|env, _| {
            env.call_method(&field.view, "setSelection", "(I)V", &[JValue::Int(cursor as i32)])?;
            Ok(())
        });
    }

    /// UI thread only.
    pub fn read_field(&self, field: &mut TextField) -> Option<TextInput> {
        let show = field.show > 0;
        let (mut text, mut cursor, shown) = self.with(|env, activity| {
            let shown = if show {
                let keyboard = Self::keyboard(env, activity)?;
                env.call_method(&keyboard, "showSoftInput", format!("({VIEW}I)Z"), &[JValue::Object(&field.view), JValue::Int(0)])?
                    .z()?
            } else {
                false
            };
            let editable = env.call_method(&field.view, "getText", "()Landroid/text/Editable;", &[])?.l()?;
            let string = JString::from(env.call_method(&editable, "toString", "()Ljava/lang/String;", &[])?.l()?);
            let text: String = env.get_string(&string)?.into();
            let cursor = env.call_method(&field.view, "getSelectionEnd", "()I", &[])?.i()?;
            let cursor = byte_index(&text, cursor.max(0) as usize);
            Ok((text, cursor, shown))
        })?;
        field.show = if shown { 0 } else { field.show.saturating_sub(1) };

        let submitted = field.multiline && text.contains('\n');
        if submitted {
            cursor -= text[..cursor].matches('\n').count();
            text.retain(|c| c != '\n');
            self.set_text(field, &text);
            self.set_cursor(field, crate::utf16_index(&text, cursor));
        }
        Some(TextInput { text, cursor, submitted })
    }

    /// UI thread only.
    pub fn close_field(&self, field: TextField) {
        self.with(|env, activity| {
            let keyboard = Self::keyboard(env, activity)?;
            let token = env.call_method(&field.view, "getWindowToken", "()Landroid/os/IBinder;", &[])?.l()?;
            env.call_method(
                &keyboard,
                "hideSoftInputFromWindow",
                "(Landroid/os/IBinder;I)Z",
                &[JValue::Object(&token), JValue::Int(0)],
            )?;
            let parent = env.call_method(&field.view, "getParent", "()Landroid/view/ViewParent;", &[])?.l()?;
            env.call_method(&parent, "removeView", format!("({VIEW})V"), &[JValue::Object(&field.view)])?;
            Ok(())
        });
    }
}
