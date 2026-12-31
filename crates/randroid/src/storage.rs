//! Keeping data between runs: a key-value [`Store`] and whole files. Nothing
//! here touches the platform; [`crate::App::store`] picks the folder.

use std::{
    collections::BTreeMap,
    fmt::Display,
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    str::FromStr,
};

/// Replaces the file in one step, so a kill part way leaves the old contents.
pub(crate) fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".new");
    fs::write(&temporary, data)?;
    fs::rename(&temporary, path)
}

/// A plain file name inside `folder`, never a path leading out of it.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn inside(folder: &Path, name: &str) -> io::Result<PathBuf> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        return Err(io::Error::new(ErrorKind::InvalidInput, "not a plain file name"));
    }
    Ok(folder.join(name))
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('=', "\\e")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('e') => '=',
                other => other.unwrap_or('\\'),
            },
            c => c,
        });
    }
    out
}

/// Named values that are written out as soon as they change. Open each name
/// once: two open copies overwrite each other.
pub struct Store {
    path: PathBuf,
    values: BTreeMap<String, String>,
    /// Memory is ahead of the file.
    unsaved: bool,
    /// The file exists but could not be read, so it must not be overwritten.
    read_only: bool,
}

impl Store {
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let (data, read_only) = match fs::read(&path) {
            Ok(data) => (data, false),
            Err(error) => (Vec::new(), error.kind() != ErrorKind::NotFound),
        };
        let values = String::from_utf8_lossy(&data)
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(k, v)| (unescape(k), unescape(v)))
            .collect();
        Self { path, values, unsaved: false, read_only }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// A number, `bool` or anything else that parses, or `default` if it is
    /// missing or does not.
    pub fn get_or<T: FromStr>(&self, key: &str, default: T) -> T {
        self.get(key).and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    /// Cheap when nothing changes, so it can be called every frame. False if
    /// the file could not be written; the value is still held in memory.
    pub fn set(&mut self, key: &str, value: impl Display) -> bool {
        let value = value.to_string();
        if self.get(key) != Some(&value) {
            self.values.insert(key.to_owned(), value);
            self.unsaved = true;
        }
        self.save()
    }

    pub fn remove(&mut self, key: &str) -> bool {
        self.unsaved |= self.values.remove(key).is_some();
        self.save()
    }

    fn save(&mut self) -> bool {
        if self.unsaved && !self.read_only {
            let text: String =
                self.values.iter().map(|(k, v)| format!("{}={}\n", escape(k), escape(v))).collect();
            self.unsaved = replace(&self.path, text.as_bytes()).is_err();
        }
        !self.unsaved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_survive_reopening() {
        let path = std::env::temp_dir().join(format!("randroid-store-{}", std::process::id()));
        let mut store = Store::open(&path);
        assert!(store.set("a=b\n", "x\\n = שלום\r\n"));
        assert!(store.set("count", 3));
        assert!(store.set("gone", true));
        assert!(store.remove("gone"));
        let store = Store::open(&path);
        assert_eq!(store.get("a=b\n"), Some("x\\n = שלום\r\n"));
        assert_eq!(store.get_or("count", 0), 3);
        assert_eq!(store.get_or("gone", false), false);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn names_stay_inside_their_folder() {
        for bad in ["", ".", "..", "../x", "a/b", "/etc"] {
            assert!(inside(Path::new("/data"), bad).is_err(), "{bad:?}");
        }
        assert_eq!(inside(Path::new("/data"), "save.bin").unwrap(), Path::new("/data/save.bin"));
    }
}
