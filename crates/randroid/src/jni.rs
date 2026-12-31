//! The little that only Java offers: the system bars.

use crate::Insets;
use jni_sys::{jobject, JNIEnv};
use std::ffi::CStr;

macro_rules! jni {
    ($env:ident, $f:ident $(, $arg:expr)*) => {
        ((**$env).$f?)($env $(, $arg)*)
    };
}

unsafe fn object(env: *mut JNIEnv, on: jobject, name: &CStr, signature: &CStr) -> Option<jobject> {
    let class = jni!(env, GetObjectClass, on);
    let method = jni!(env, GetMethodID, class, name.as_ptr(), signature.as_ptr());
    if method.is_null() {
        return None;
    }
    let result = jni!(env, CallObjectMethodA, on, method, std::ptr::null());
    (!result.is_null()).then_some(result)
}

unsafe fn int(env: *mut JNIEnv, on: jobject, name: &CStr) -> Option<i32> {
    let class = jni!(env, GetObjectClass, on);
    let method = jni!(env, GetMethodID, class, name.as_ptr(), c"()I".as_ptr());
    if method.is_null() {
        return None;
    }
    Some(jni!(env, CallIntMethodA, on, method, std::ptr::null()))
}

unsafe fn query(env: *mut JNIEnv, activity: jobject) -> Option<Insets> {
    let window = object(env, activity, c"getWindow", c"()Landroid/view/Window;")?;
    let view = object(env, window, c"getDecorView", c"()Landroid/view/View;")?;
    let insets = object(env, view, c"getRootWindowInsets", c"()Landroid/view/WindowInsets;")?;
    Some(Insets {
        left: int(env, insets, c"getSystemWindowInsetLeft")?,
        top: int(env, insets, c"getSystemWindowInsetTop")?,
        right: int(env, insets, c"getSystemWindowInsetRight")?,
        bottom: int(env, insets, c"getSystemWindowInsetBottom")?,
    })
}

/// `None` until the window has been laid out.
///
/// # Safety
/// `env` must belong to the current thread and `activity` be a live Activity.
pub unsafe fn system_insets(env: *mut JNIEnv, activity: jobject) -> Option<Insets> {
    let frame = |env: *mut JNIEnv| -> Option<Option<Insets>> {
        if jni!(env, PushLocalFrame, 8) != 0 {
            return None;
        }
        let insets = query(env, activity);
        if jni!(env, ExceptionCheck) != 0 {
            jni!(env, ExceptionClear);
        }
        jni!(env, PopLocalFrame, std::ptr::null_mut());
        Some(insets)
    };
    frame(env).flatten()
}

/// # Safety
/// As for [`system_insets`], and this must be the UI thread.
pub unsafe fn set_light_bars(env: *mut JNIEnv, activity: jobject, light: bool) {
    let apply = |env: *mut JNIEnv| -> Option<()> {
        if jni!(env, PushLocalFrame, 8) != 0 {
            return None;
        }
        let view = object(env, activity, c"getWindow", c"()Landroid/view/Window;")
            .and_then(|window| object(env, window, c"getDecorView", c"()Landroid/view/View;"));
        if let Some(view) = view {
            let class = jni!(env, GetObjectClass, view);
            let method = jni!(env, GetMethodID, class, c"setSystemUiVisibility".as_ptr(), c"(I)V".as_ptr());
            if !method.is_null() {
                // SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
                let flags = jni_sys::jvalue { i: if light { 0x2010 } else { 0 } };
                jni!(env, CallVoidMethodA, view, method, &flags);
            }
        }
        if jni!(env, ExceptionCheck) != 0 {
            jni!(env, ExceptionClear);
        }
        jni!(env, PopLocalFrame, std::ptr::null_mut());
        Some(())
    };
    apply(env);
}
