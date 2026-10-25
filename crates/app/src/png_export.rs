//! Saving a picture of the wave view as a PNG file, for documentation and
//! reviews. The picture comes from a screenshot of the window (cut down to
//! the wave view); this writes its pixels out. No GUI code, so it can be
//! tested.

use std::io::BufWriter;
use std::path::Path;

/// Writes an RGBA picture (`width` x `height`, 4 bytes per pixel, rows top
/// to bottom) to `path` as a PNG.
pub fn save_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    if rgba.len() != (width as usize) * (height as usize) * 4 {
        return Err(std::io::Error::other("the picture's size doesn't match its pixels"));
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(rgba).map_err(std::io::Error::other)?;
    writer.finish().map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_png_that_reads_back_the_same() {
        let dir = std::env::temp_dir().join("nvc-studio-tests").join("png_export");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("picture.png");
        // 2 x 1: a red pixel, then a green one.
        let pixels = [255, 0, 0, 255, 0, 255, 0, 255];
        save_png(&path, 2, 1, &pixels).unwrap();

        let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut read = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut read).unwrap();
        assert_eq!((info.width, info.height), (2, 1));
        assert_eq!(&read[..info.buffer_size()], &pixels);

        assert!(save_png(&path, 3, 3, &pixels).is_err(), "wrong size");
    }
}
