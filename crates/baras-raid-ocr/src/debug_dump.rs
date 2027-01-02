//! No failure here leaves it: a diagnostic that breaks detection is worse than none.

use std::fmt::Write as _;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use crate::analysis::{Band, BandKind, PreparedCrop};
use baras_overlay::capture::CapturedImage;
use jiff::ZonedDateTime;

/// `<root>/<timestamp>/`
fn session_dir(root: &Path) -> Option<PathBuf> {
    let stamp = ZonedDateTime::now().strftime("%Y%m%d-%H%M%S%.3f").to_string();
    let dir = root.join(stamp);
    std::fs::create_dir_all(&dir)
        .inspect_err(|e| tracing::warn!(error = %e, "No folder for an OCR debug dump"))
        .ok()?;
    Some(dir)
}

/// Counts the dump about to be written; checked only when dumping, so leaving the option on is free.
fn prune(root: &Path, max_dumps: u32) {
    let keep = max_dumps.saturating_sub(1) as usize;
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    // Timestamped names sort oldest-first.
    let mut dumps: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.path())
        .collect();
    if dumps.len() <= keep {
        return;
    }
    dumps.sort();

    for path in &dumps[..dumps.len() - keep] {
        if std::fs::remove_dir_all(path).is_ok() {
            tracing::debug!(folder = ?path.file_name().unwrap_or_default(), "Removed an old OCR debug dump");
        }
    }
}

pub struct DebugDump {
    dir: PathBuf,
    notes: String,
}

impl DebugDump {
    /// In a new folder of `root`, which keeps the newest `max_dumps`
    pub fn new(root: &Path, slot_count: usize, max_dumps: u32) -> Option<Self> {
        prune(root, max_dumps);
        let dir = session_dir(root)?;
        let mut notes = String::new();
        let _ = writeln!(notes, "BARAS raid OCR debug dump");
        let _ = writeln!(
            notes,
            "captured {}",
            ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S%.3f")
        );
        let _ = writeln!(notes, "slots {slot_count}");
        Some(Self { dir, notes })
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    pub fn capture(&mut self, image: &CapturedImage) {
        let _ = writeln!(self.notes, "capture {}x{} -> capture.png", image.width, image.height);
        write_rgba(&self.dir.join("capture.png"), image);
    }

    pub fn slot(&mut self, slot: u8, rect: (i32, i32, u32, u32)) {
        let _ = writeln!(
            self.notes,
            "\nslot {slot:<2} rect x={} y={} w={} h={}",
            rect.0, rect.1, rect.2, rect.3
        );
    }

    pub fn bar(&mut self, slot: u8, bar: Option<(u32, u32)>, inferred: bool) {
        let _ = match bar {
            Some((top, height)) if inferred => writeln!(
                self.notes,
                "  bar top={top} h={height} (borrowed from the grid; not recognized)"
            ),
            Some((top, height)) => writeln!(self.notes, "  bar top={top} h={height}"),
            None => writeln!(self.notes, "  (slot {slot}: no bar found anywhere in the grid)"),
        };
    }

    pub fn no_bands(&mut self, slot: u8) {
        let _ = writeln!(self.notes, "  (slot {slot}: no bands detected)");
    }

    pub fn band(&mut self, slot: u8, band: &Band, crop: &PreparedCrop, text: &str, outcome: &str) {
        let kind = match band.kind {
            BandKind::Name => "name",
            BandKind::Health => "health",
        };
        let file = format!("slot{slot:02}-{kind}.png");

        let _ = writeln!(
            self.notes,
            "  {kind:<6} band top={} h={}  crop {}x{}  -> {file}",
            band.top, band.height, crop.width, crop.height
        );
        let _ = writeln!(self.notes, "         text={text:?}");
        let _ = writeln!(self.notes, "         {outcome}");

        write_gray(&self.dir.join(file), crop);
    }

    pub fn band_skipped(&mut self, band: &Band, reason: &str) {
        let _ = writeln!(
            self.notes,
            "  {:?} band top={} h={} skipped: {reason}",
            band.kind, band.top, band.height
        );
    }

    pub fn finish(self) {
        let path = self.dir.join("readings.txt");
        if let Err(e) = std::fs::write(&path, self.notes) {
            not_written(&path, &e);
        } else {
            tracing::info!(folder = ?self.dir.file_name().unwrap_or_default(), "OCR debug dump written");
        }
    }
}

fn not_written(path: &Path, error: &dyn std::fmt::Display) {
    tracing::warn!(file = ?path.file_name().unwrap_or_default(), %error, "File of an OCR debug dump not written");
}

/// Failures are logged, never propagated.
fn write_gray(path: &Path, crop: &PreparedCrop) {
    if crop.gray.len() != (crop.width as usize * crop.height as usize) {
        not_written(path, &"the picture is not as large as it says");
        return;
    }
    let result = File::create(path).map_err(|e| e.to_string()).and_then(|file| {
        let mut encoder = png::Encoder::new(BufWriter::new(file), crop.width, crop.height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&crop.gray))
            .map_err(|e| e.to_string())
    });
    if let Err(e) = result {
        not_written(path, &e);
    }
}

fn write_rgba(path: &Path, image: &CapturedImage) {
    let expected = image.width as usize * image.height as usize * 4;
    if image.rgba.len() < expected {
        not_written(path, &"the picture is not as large as it says");
        return;
    }
    let result = File::create(path).map_err(|e| e.to_string()).and_then(|file| {
        let mut encoder = png::Encoder::new(BufWriter::new(file), image.width, image.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&image.rgba[..expected]))
            .map_err(|e| e.to_string())
    });
    if let Err(e) = result {
        not_written(path, &e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_readable_grayscale_png() {
        let dir = std::env::temp_dir().join("baras-ocr-dump-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crop.png");
        let _ = std::fs::remove_file(&path);

        let crop = PreparedCrop {
            width: 4,
            height: 2,
            gray: vec![0, 64, 128, 255, 255, 128, 64, 0],
        };
        write_gray(&path, &crop);

        let decoder = png::Decoder::new(std::io::BufReader::new(File::open(&path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();

        assert_eq!((info.width, info.height), (4, 2));
        assert_eq!(&buf[..info.buffer_size()], &crop.gray[..]);
    }

    #[test]
    fn malformed_crop_is_skipped_rather_than_panicking() {
        let dir = std::env::temp_dir().join("baras-ocr-dump-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("malformed.png");
        let _ = std::fs::remove_file(&path);

        // Claims 4x2 but carries two pixels.
        write_gray(
            &path,
            &PreparedCrop {
                width: 4,
                height: 2,
                gray: vec![1, 2],
            },
        );

        assert!(!path.exists(), "a malformed crop must not produce a file");
    }
}
