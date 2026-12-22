use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ebur128::{Channel, EbuR128, Mode};
use rodio::{Decoder, Source};

/// Keeps the bundled sounds about as loud overall as they are without normalization
const TARGET_LUFS: f64 = -18.0;
const PEAK_CEILING_DBFS: f64 = -1.0;
/// The player waits on the measurement, so a long file is judged by its start
const MEASURED_SECS: usize = 10;

/// Each file is measured once, and again when it changes
#[derive(Default)]
pub struct GainCache(HashMap<PathBuf, (Option<SystemTime>, f32)>);

impl GainCache {
    pub fn gain(&mut self, path: &Path) -> f32 {
        let modified = path.metadata().and_then(|m| m.modified()).ok();
        if let Some((measured, gain)) = self.0.get(path)
            && *measured == modified
        {
            return *gain;
        }
        let gain = measure(path).unwrap_or(1.0);
        self.0.insert(path.to_path_buf(), (modified, gain));
        gain
    }
}

fn measure(path: &Path) -> Option<f32> {
    let source = Decoder::new(BufReader::new(File::open(path).ok()?)).ok()?;
    let (channels, rate) = (u32::from(source.channels().get()), source.sample_rate().get());
    let mut meter = EbuR128::new(channels, rate, Mode::I | Mode::SAMPLE_PEAK).ok()?;
    if channels == 1 {
        // Mono plays on both speakers, 3 dB louder than one channel measures
        meter.set_channel(0, Channel::DualMono).ok()?;
    }
    let samples: Vec<f32> = source.take(MEASURED_SECS * rate as usize * channels as usize).collect();
    meter.add_frames_f32(&samples).ok()?;
    let peak = (0..channels)
        .filter_map(|ch| meter.sample_peak(ch).ok())
        .fold(0.0, f64::max);
    gain_for(meter.loudness_global().ok()?, peak)
}

/// None when there is no loudness to go by: silence, or a clip under 0.4 s
fn gain_for(lufs: f64, peak: f64) -> Option<f32> {
    let from_db = |db: f64| 10f64.powf(db / 20.0);
    (lufs.is_finite() && peak > 0.0).then(|| from_db(TARGET_LUFS - lufs).min(from_db(PEAK_CEILING_DBFS) / peak) as f32)
}

#[cfg(test)]
mod tests {
    use super::gain_for;

    #[test]
    fn gain_reaches_the_target_without_clipping() {
        let db = |lufs, peak_db: f64| gain_for(lufs, 10f64.powf(peak_db / 20.0)).map(|g| (20.0 * g.log10()).round());
        assert_eq!(db(-28.0, -14.0), Some(10.0));
        assert_eq!(db(-10.0, 0.0), Some(-8.0));
        assert_eq!(db(-28.0, -4.0), Some(3.0));
        assert_eq!(gain_for(f64::NEG_INFINITY, 0.0), None);
    }
}
