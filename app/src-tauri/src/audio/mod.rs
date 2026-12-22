//! Audio subsystem for timer alerts and countdowns
//!
//! Provides TTS-based audio for timer countdowns and alerts,
//! with optional support for custom sound files.

mod events;
mod loudness;
mod path;
mod playback;
mod service;
mod speech;

pub use events::AudioEvent;
pub use path::{resolve_bundled_sounds_dir, resolve_sound_path};
pub use playback::play_file;
pub use service::{AudioSender, AudioService, create_audio_channel};
pub use speech::list_voices;
