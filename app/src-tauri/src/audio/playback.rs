use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use super::loudness::GainCache;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

/// Long enough that a countdown and its alert share one device; short enough that a new default
/// device (headphones plugged in) is picked up by the next cue.
const IDLE: Duration = Duration::from_secs(30);

/// Output and decode failures only reach the app log: a missing alert sound must never interrupt the caller.
pub fn play_file(path: PathBuf, volume: u8, normalize: bool) {
    static JOBS: OnceLock<Sender<(PathBuf, u8, bool)>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || play_jobs(rx));
        tx
    });
    let _ = jobs.send((path, volume, normalize));
}

/// Owns the output device, opened on the first sound and kept until `IDLE` passes without one.
/// Sounds overlap: each gets its own player on the mixer.
fn play_jobs(jobs: Receiver<(PathBuf, u8, bool)>) {
    let mut device: Option<MixerDeviceSink> = None;
    let mut gains = GainCache::default();
    loop {
        let (path, volume, normalize) = match &device {
            Some(_) => match jobs.recv_timeout(IDLE) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    device = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match jobs.recv() {
                Ok(job) => job,
                Err(_) => return,
            },
        };
        if device.is_none() {
            match DeviceSinkBuilder::open_default_sink() {
                Ok(mut opened) => {
                    // Dropped on purpose once idle
                    opened.log_on_drop(false);
                    device = Some(opened);
                }
                Err(e) => tracing::warn!(error = %e, "Sound not played: no audio output"),
            }
        }
        let Some(open) = &device else { continue };
        let source = match File::open(&path)
            .map_err(|e| e.to_string())
            .and_then(|file| Decoder::new(BufReader::new(file)).map_err(|e| e.to_string()))
        {
            Ok(source) => source,
            Err(error) => {
                tracing::warn!(file = %baras_engine::shown(&path), error, "Sound not played");
                continue;
            }
        };
        let gain = if normalize { gains.gain(&path) } else { 1.0 };
        let player = Player::connect_new(open.mixer());
        player.set_volume(volume as f32 / 100.0 * gain);
        player.append(source);
        player.detach();
    }
}
