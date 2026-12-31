//! Where the app keeps its data.

use crate::storage::{inside, replace};
use crate::{App, Store};
use jni::objects::JString;
use std::{fs, io, path::PathBuf};

impl App {
    fn folder(&self, method: &str) -> PathBuf {
        self.java()
            .with(|env, activity| {
                let file = env.call_method(activity, method, "()Ljava/io/File;", &[])?.l()?;
                let path = env.call_method(&file, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?;
                Ok(PathBuf::from(String::from(env.get_string(&JString::from(path))?)))
            })
            .expect("every app has its folders")
    }

    /// Private to the app, and kept until it is uninstalled or its data is
    /// cleared. Use `std::fs` here as usual.
    pub fn data_dir(&self) -> PathBuf {
        self.folder("getFilesDir")
    }

    /// As [`App::data_dir`], but the system may empty it when space runs low.
    pub fn cache_dir(&self) -> PathBuf {
        self.folder("getCacheDir")
    }

    /// Settings, high scores and the like.
    pub fn store(&self, name: &str) -> Store {
        let folder = self.data_dir();
        let path = inside(&folder, &format!("{name}.store"));
        Store::open(path.unwrap_or_else(|_| folder.join("default.store")))
    }

    /// Writes a whole file in [`App::data_dir`], all of it or nothing.
    pub fn save(&self, name: &str, data: &[u8]) -> io::Result<()> {
        replace(&inside(&self.data_dir(), name)?, data)
    }

    /// `None` if it was never saved or cannot be read.
    pub fn load(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(inside(&self.data_dir(), name).ok()?).ok()
    }
}
