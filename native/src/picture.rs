//! Avoid images that briefly return “loading” when GPUI first encounters a
//! fresh compressed preview. Workers deliver a ready BGRA surface instead.
use gpui::{Image, ImageFormat, ImageSource, RenderImage};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub enum Picture {
    Encoded(Arc<Image>),
    Ready(Arc<RenderImage>),
}

pub fn picture(png: Vec<u8>) -> Picture {
    Picture::Encoded(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
}

impl Picture {
    pub fn rgba(mut pixels: image::RgbaImage) -> Self {
        // Match the BGRA convention used by GPUI's own PNG decoder.
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Self::Ready(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Encoded(a), Self::Encoded(b)) => a == b,
            (Self::Ready(a), Self::Ready(b)) => {
                Arc::ptr_eq(a, b) || (a.size(0) == b.size(0) && a.as_bytes(0) == b.as_bytes(0))
            }
            _ => false,
        }
    }
}

impl From<Picture> for ImageSource {
    fn from(value: Picture) -> Self {
        match value {
            Picture::Encoded(png) => Self::Image(png),
            Picture::Ready(surface) => Self::Render(surface),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renderer_format_swaps_red_blue_without_altering_alpha() {
        let Picture::Ready(image) = Picture::rgba(image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([14, 77, 247, 60]),
        )) else {
            panic!("not ready")
        };
        assert_eq!(image.as_bytes(0), Some([247, 77, 14, 60].as_slice()));
    }
}
