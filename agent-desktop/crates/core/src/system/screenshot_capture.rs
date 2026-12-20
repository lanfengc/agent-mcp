use crate::ImageBuffer;

#[derive(Debug)]
pub struct ScreenshotCapture {
    pub image: ImageBuffer,
    pub backend: Option<&'static str>,
    pub blank_suspected: Option<bool>,
}

impl From<ImageBuffer> for ScreenshotCapture {
    fn from(image: ImageBuffer) -> Self {
        Self {
            image,
            backend: None,
            blank_suspected: None,
        }
    }
}
