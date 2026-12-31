//! Short names for Android permissions, shared by the app and the `randroid`
//! build tool so both mean the same thing.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionState {
    Granted,
    /// Not granted, and not asked for during this run.
    NotAsked,
    /// The system dialog is up.
    Pending,
    Denied,
}

/// Expands `"camera"`, `"microphone"`, `"location"`, `"notifications"` and the
/// like into full permission names. A name containing a dot is kept as it is.
pub fn permission_names(name: &str) -> Vec<String> {
    if name.contains('.') {
        return vec![name.to_owned()];
    }
    let short: &[&str] = match name {
        "microphone" => &["RECORD_AUDIO"],
        "notifications" => &["POST_NOTIFICATIONS"],
        "contacts" => &["READ_CONTACTS"],
        "photos" => &["READ_MEDIA_IMAGES"],
        "network" => &["ACCESS_NETWORK_STATE"],
        "bluetooth" => &["BLUETOOTH_CONNECT"],
        // Precise location may not be requested without approximate.
        "location" => &["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"],
        "coarse-location" => &["ACCESS_COARSE_LOCATION"],
        _ => return vec![format!("android.permission.{}", name.to_uppercase().replace('-', "_"))],
    };
    short.iter().map(|s| format!("android.permission.{s}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_short_names() {
        assert_eq!(permission_names("camera"), ["android.permission.CAMERA"]);
        assert_eq!(permission_names("record-audio"), ["android.permission.RECORD_AUDIO"]);
        assert_eq!(permission_names("location").len(), 2);
        assert_eq!(permission_names("com.example.CUSTOM"), ["com.example.CUSTOM"]);
    }
}
