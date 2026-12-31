/// Packs a colour in the framebuffer's RGBA byte order.
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    u32::from_le_bytes([r, g, b, 255])
}

/// One frame of pixels. `stride` may be wider than `width`.
pub struct Frame<'a> {
    pixels: &'a mut [u32],
    width: usize,
    height: usize,
    stride: usize,
}

impl<'a> Frame<'a> {
    pub fn new(pixels: &'a mut [u32], width: usize, height: usize, stride: usize) -> Self {
        assert!(stride >= width && pixels.len() >= stride * height);
        Self { pixels, width, height, stride }
    }

    pub fn width(&self) -> i32 {
        self.width as i32
    }

    pub fn height(&self) -> i32 {
        self.height as i32
    }

    pub fn clear(&mut self, color: u32) {
        self.fill_rect(0, 0, self.width(), self.height(), color);
    }

    /// Fills a rectangle, clipped to the frame.
    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let clamp = |v: i32, max: usize| (v.max(0) as usize).min(max);
        let (x0, x1) = (clamp(x, self.width), clamp(x.saturating_add(w), self.width));
        let (y0, y1) = (clamp(y, self.height), clamp(y.saturating_add(h), self.height));
        if x0 >= x1 {
            return;
        }
        for row in y0..y1 {
            self.pixels[row * self.stride + x0..row * self.stride + x1].fill(color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_are_clipped_and_respect_stride() {
        let mut pixels = [0; 12];
        Frame::new(&mut pixels, 3, 3, 4).fill_rect(-5, 1, 7, 100, 1);
        assert_eq!(pixels, [0, 0, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0]);
    }
}
