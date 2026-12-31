//! Things behind a permission, each as one call: it asks the user when it has
//! to and tells you where that stands. Call again on a later frame.

use crate::{Access, App, Battery, Location, PermissionState};
use jni::{
    errors::Result,
    objects::{JObject, JValue},
    JNIEnv,
};

pub(crate) fn service<'a>(env: &mut JNIEnv<'a>, activity: &JObject, name: &str) -> Result<JObject<'a>> {
    let name = env.new_string(name)?;
    env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&name)])?
        .l()
}

impl App {
    pub(crate) fn with_permission<T>(&self, name: &str, run: impl FnOnce() -> Option<T>) -> Access<T> {
        match self.permission(name) {
            PermissionState::Granted => run().map_or(Access::Unavailable, Access::Ready),
            PermissionState::NotAsked => {
                self.request_permission(name);
                Access::Asking
            }
            PermissionState::Pending => Access::Asking,
            PermissionState::Denied => Access::Denied,
        }
    }

    /// The most recent position the system has. It can be old, so check
    /// [`Location::age_seconds`]; it is `Unavailable` if there is none yet.
    /// List `"location"` under `permissions` in `Cargo.toml`.
    pub fn location(&self) -> Access<Location> {
        self.with_permission("location", || {
            self.java()
                .with(|env, activity| {
                    let manager = service(env, activity, "location")?;
                    let mut best: Option<Location> = None;
                    let now = env.call_static_method("java/lang/System", "currentTimeMillis", "()J", &[])?.j()?;
                    for provider in ["fused", "gps", "network", "passive"] {
                        let name = env.new_string(provider)?;
                        let found = env.call_method(
                            &manager,
                            "getLastKnownLocation",
                            "(Ljava/lang/String;)Landroid/location/Location;",
                            &[JValue::Object(&name)],
                        );
                        // A missing provider, or GPS with only rough access, throws.
                        let location = match found.and_then(|v| v.l()) {
                            Ok(location) if !location.is_null() => location,
                            _ => {
                                env.exception_clear()?;
                                continue;
                            }
                        };
                        let time = env.call_method(&location, "getTime", "()J", &[])?.j()?;
                        let candidate = Location {
                            latitude: env.call_method(&location, "getLatitude", "()D", &[])?.d()?,
                            longitude: env.call_method(&location, "getLongitude", "()D", &[])?.d()?,
                            accuracy_metres: env.call_method(&location, "getAccuracy", "()F", &[])?.f()?,
                            age_seconds: (now - time).max(0) as u64 / 1000,
                        };
                        if best.is_none_or(|b| candidate.age_seconds < b.age_seconds) {
                            best = Some(candidate);
                        }
                    }
                    Ok(best)
                })
                .flatten()
        })
    }

    /// Charge level and power state. Needs no permission.
    pub fn battery(&self) -> Option<Battery> {
        self.java().with(|env, activity| {
            let battery = service(env, activity, "batterymanager")?;
            // BATTERY_PROPERTY_CAPACITY
            let percent = env.call_method(&battery, "getIntProperty", "(I)I", &[JValue::Int(4)])?.i()?;
            let charging = env.call_method(&battery, "isCharging", "()Z", &[])?.z()?;
            let power = service(env, activity, "power")?;
            let saver = env.call_method(&power, "isPowerSaveMode", "()Z", &[])?.z()?;
            Ok(Battery { percent: percent.clamp(0, 100) as u8, charging, saver })
        })
    }

    /// Posts a notification. List `"notifications"` under `permissions`.
    pub fn notify(&self, title: &str, text: &str) -> Access<()> {
        self.with_permission("notifications", || {
            self.java().with(|env, activity| {
                let manager = service(env, activity, "notification")?;
                let channel_id = env.new_string("randroid")?;
                let channel_name = env.new_string("General")?;
                let channel = env.new_object(
                    "android/app/NotificationChannel",
                    "(Ljava/lang/String;Ljava/lang/CharSequence;I)V",
                    // IMPORTANCE_DEFAULT
                    &[JValue::Object(&channel_id), JValue::Object(&channel_name), JValue::Int(3)],
                )?;
                env.call_method(
                    &manager,
                    "createNotificationChannel",
                    "(Landroid/app/NotificationChannel;)V",
                    &[JValue::Object(&channel)],
                )?;
                let builder = env.new_object(
                    "android/app/Notification$Builder",
                    "(Landroid/content/Context;Ljava/lang/String;)V",
                    &[JValue::Object(activity), JValue::Object(&channel_id)],
                )?;
                for (method, value) in [("setContentTitle", title), ("setContentText", text)] {
                    let value = env.new_string(value)?;
                    env.call_method(
                        &builder,
                        method,
                        "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
                        &[JValue::Object(&value)],
                    )?;
                }
                // android.R.drawable.ic_dialog_info
                env.call_method(&builder, "setSmallIcon", "(I)Landroid/app/Notification$Builder;", &[JValue::Int(0x0108_009b)])?;
                let notification = env.call_method(&builder, "build", "()Landroid/app/Notification;", &[])?.l()?;
                env.call_method(
                    &manager,
                    "notify",
                    "(ILandroid/app/Notification;)V",
                    &[JValue::Int(1), JValue::Object(&notification)],
                )?;
                Ok(())
            })
        })
    }

    /// Buzzes for `milliseconds`. Needs no prompt, but `"vibrate"` must be
    /// listed under `permissions`.
    pub fn vibrate(&self, milliseconds: u32) {
        self.java().with(|env, activity| {
            let vibrator = service(env, activity, "vibrator")?;
            let effect = env
                .call_static_method(
                    "android/os/VibrationEffect",
                    "createOneShot",
                    "(JI)Landroid/os/VibrationEffect;",
                    // DEFAULT_AMPLITUDE
                    &[JValue::Long(milliseconds.into()), JValue::Int(-1)],
                )?
                .l()?;
            env.call_method(&vibrator, "vibrate", "(Landroid/os/VibrationEffect;)V", &[JValue::Object(&effect)])?;
            Ok(())
        });
    }
}
