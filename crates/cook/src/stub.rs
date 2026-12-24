//! What a finished game has in the place of a picture that it only needs as cooked: a black one of the same size, with the
//! name of what the picture held at its end. By that the cooked one is found, as in the project.

use std::io::Cursor;

use image::{GrayImage, ImageFormat};

const MARK: &[u8] = b"locus content";

/// Of what a picture holds, or held before a stub took its place.
pub fn content(bytes: &[u8]) -> blake3::Hash {
    let held = bytes.split_last_chunk::<{ blake3::OUT_LEN }>();
    match held.filter(|(before, _)| before.ends_with(MARK)) {
        Some((_, held)) => (*held).into(),
        None => blake3::hash(bytes),
    }
}

pub fn stub(picture: &[u8]) -> Result<Vec<u8>, String> {
    let reader = image::ImageReader::new(Cursor::new(picture)).with_guessed_format();
    let size = reader.map_err(|error| error.to_string())?.into_dimensions();
    let (width, height) = size.map_err(|error| error.to_string())?;
    let mut stub = Cursor::new(Vec::new());
    (GrayImage::new(width, height).write_to(&mut stub, ImageFormat::Png))
        .map_err(|error| error.to_string())?;
    let mut stub = stub.into_inner();
    stub.extend_from_slice(MARK);
    stub.extend_from_slice(content(picture).as_bytes());
    Ok(stub)
}
