use melodia_engrave::Page;
use melodia_model::Length;
use vello_cpu::color::palette::css::{BLACK, WHITE};
use vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources};

use crate::{RenderError, outline};

/// How a page becomes a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageOptions {
    /// Pixels in an inch. 300 is good for print.
    pub dots_per_inch: u16,
    /// Leaves the paper see-through instead of white.
    pub transparent: bool,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            dots_per_inch: 300,
            transparent: false,
        }
    }
}

/// Draws a page as a PNG picture.
///
/// # Errors
/// When the picture would be empty or more than 65535 pixels wide or high.
pub fn png(page: &Page, options: &ImageOptions) -> Result<Vec<u8>, RenderError> {
    encode(&draw(page, options)?, options)
}

/// Draws a page as a lossless WebP picture, which is smaller than PNG.
///
/// # Errors
/// When the picture would be empty or more than 16384 pixels wide or high.
pub fn webp(page: &Page, options: &ImageOptions) -> Result<Vec<u8>, RenderError> {
    let picture = draw(page, options)?;
    let (width, height) = (picture.width(), picture.height());
    if width.max(height) > 16_384 {
        return Err(RenderError::PageSize);
    }
    let (is_transparent, data) = channels(&picture, options);
    let color = if is_transparent {
        image_webp::ColorType::La8
    } else {
        image_webp::ColorType::L8
    };
    let mut file = Vec::new();
    image_webp::WebPEncoder::new(&mut file)
        .encode(&data, width.into(), height.into(), color)
        .map_err(|error| RenderError::Format(error.to_string()))?;
    Ok(file)
}

fn draw(page: &Page, options: &ImageOptions) -> Result<Pixmap, RenderError> {
    let scale = f64::from(options.dots_per_inch);
    let (width, height) = (pixels(page.width, scale)?, pixels(page.height, scale)?);
    let mut context = RenderContext::new(width, height);
    if !options.transparent {
        context.set_paint(WHITE);
        let paper = kurbo::Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        context.fill_rect(&paper);
    }
    context.set_paint(BLACK);
    for instruction in &page.instructions {
        context.fill_path(&outline(&instruction.shape, scale));
    }
    context.flush();
    let mut picture = Pixmap::new(width, height);
    context.render_with(
        &mut picture,
        &mut Resources::new(),
        RasterizerSettings::default(),
    );
    Ok(picture)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked"
)]
fn pixels(length: Length, scale: f64) -> Result<u16, RenderError> {
    let pixels = (length.to_inches() * scale).round();
    if (1.0..=f64::from(u16::MAX)).contains(&pixels) {
        Ok(pixels as u16)
    } else {
        Err(RenderError::PageSize)
    }
}

/// Everything is black on white or on nothing, so one channel holds it all, or
/// two when the paper is see-through.
fn channels(picture: &Pixmap, options: &ImageOptions) -> (bool, Vec<u8>) {
    let pixels = picture.data().iter();
    let data = if options.transparent {
        pixels.flat_map(|pixel| [0, pixel.a]).collect()
    } else {
        pixels.map(|pixel| pixel.g).collect()
    };
    (options.transparent, data)
}

fn encode(picture: &Pixmap, options: &ImageOptions) -> Result<Vec<u8>, RenderError> {
    let (width, height) = (picture.width(), picture.height());
    let (is_transparent, data) = channels(picture, options);
    let color = if is_transparent {
        png::ColorType::GrayscaleAlpha
    } else {
        png::ColorType::Grayscale
    };
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width.into(), height.into());
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    // Tells other programs how large the picture is on paper.
    let per_metre = (u32::from(options.dots_per_inch) * 10_000 + 127) / 254;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: per_metre,
        yppu: per_metre,
        unit: png::Unit::Meter,
    }));
    let failed = |error: png::EncodingError| RenderError::Format(error.to_string());
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&data).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(file)
}
