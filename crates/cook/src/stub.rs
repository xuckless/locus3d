//! What a finished game has in the place of a picture that it only needs as cooked: one of the same size that has its mean
//! colour everywhere, for what is seen from far away, with the name of what the picture held at its end. By that the cooked
//! one is found, as in the project.

use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};

const MARK: &[u8] = b"locus content";

/// Of what a picture holds, or held before a stub took its place.
pub fn content(bytes: &[u8]) -> blake3::Hash {
    let held = bytes.split_last_chunk::<{ blake3::OUT_LEN }>();
    match held.filter(|(before, _)| before.ends_with(MARK)) {
        Some((_, held)) => (*held).into(),
        None => blake3::hash(bytes),
    }
}

/// The mean of all texels as light is counted, in sRGB.
pub fn mean(picture: &image::DynamicImage) -> [u8; 3] {
    let small = picture.thumbnail(64, 64).into_rgb8();
    let count = f64::from(small.width() * small.height());
    std::array::from_fn(|part| {
        let light = small.pixels().map(|texel| {
            let value = f64::from(texel.0[part]) / 255.0;
            match value <= 0.04045 {
                true => value / 12.92,
                false => ((value + 0.055) / 1.055).powf(2.4),
            }
        });
        let mean = light.sum::<f64>() / count;
        let value = match mean <= 0.003_130_8 {
            true => mean * 12.92,
            false => 1.055 * mean.powf(1.0 / 2.4) - 0.055,
        };
        (value * 255.0).round() as u8
    })
}

pub fn stub(picture: &[u8]) -> Result<Vec<u8>, String> {
    let open = image::load_from_memory(picture).map_err(|error| error.to_string())?;
    let plain = RgbImage::from_pixel(open.width(), open.height(), Rgb(mean(&open)));
    let mut stub = Cursor::new(Vec::new());
    (plain.write_to(&mut stub, ImageFormat::Png)).map_err(|error| error.to_string())?;
    let mut stub = stub.into_inner();
    stub.extend_from_slice(MARK);
    stub.extend_from_slice(content(picture).as_bytes());
    Ok(stub)
}
