use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) enum Source {
    /// PNG, JPEG, WebP, ...
    Encoded(Vec<u8>),
    Rgba { width: usize, height: usize, pixels: Vec<u8> },
}

/// A picture to draw. Create it once and reuse it; cloning is cheap.
#[derive(Clone)]
pub struct Image(Arc<(u64, Source)>);

impl Image {
    fn new(source: Source) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(Arc::new((NEXT.fetch_add(1, Ordering::Relaxed), source)))
    }

    /// From the contents of an image file, e.g. `include_bytes!("cat.png")`.
    pub fn from_bytes(data: impl Into<Vec<u8>>) -> Self {
        Self::new(Source::Encoded(data.into()))
    }

    /// From raw RGBA pixels, row by row.
    pub fn from_rgba(width: usize, height: usize, pixels: Vec<u8>) -> Self {
        assert_eq!(pixels.len(), width * height * 4, "expected 4 bytes per pixel");
        Self::new(Source::Rgba { width, height, pixels })
    }

    pub(crate) fn id(&self) -> u64 {
        self.0 .0
    }

    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn source(&self) -> &Source {
        &self.0 .1
    }
}

impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Image({})", self.id())
    }
}
