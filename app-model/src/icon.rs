//! Minimal replacement for `System.Drawing.Icon`/`Bitmap` as used by the
//! engine when it extracts icons from files (`IconBitmap`).

/// Raw top-down 32-bit BGRA pixels, one icon frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconBitmap {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}

impl IconBitmap {
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}
