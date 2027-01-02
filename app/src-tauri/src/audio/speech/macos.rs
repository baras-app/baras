//! Not the `tts` crate: on macOS it can create one engine per process, which leaves none to list
//! voices with or to go back to the system voice.

use std::sync::mpsc::{Receiver, Sender, channel};

use baras_types::{AudioSettings, VoiceOption};
use objc2::rc::autoreleasepool;
use objc2_avf_audio::{AVSpeechSynthesisVoice, AVSpeechSynthesizer, AVSpeechUtterance};
use objc2_foundation::NSString;

/// `AVSpeechUtteranceDefaultSpeechRate`, on a scale that ends at 1
const NORMAL_RATE: f32 = 0.5;

struct Line {
    text: String,
    /// Empty: the system's voice
    voice: String,
    rate: f32,
    volume: f32,
}

/// Apple doesn't call the synthesizer thread-safe, and the audio service moves between threads:
/// one thread creates, uses and releases it
pub struct Speaker {
    lines: Sender<Line>,
}

impl Speaker {
    pub fn new() -> Self {
        let (lines, queue) = channel();
        std::thread::spawn(move || speak_lines(queue));
        Self { lines }
    }

    pub fn speak(&mut self, text: &str, settings: &AudioSettings) {
        let line = Line {
            text: text.to_string(),
            voice: settings.tts_voice.clone(),
            rate: (NORMAL_RATE * f32::from(settings.tts_rate) / 100.0).clamp(0.1, 1.0),
            // Speech can't be amplified past its max, so 100-200 is full volume
            volume: f32::from(settings.volume.min(100)) / 100.0,
        };
        if self.lines.send(line).is_err() {
            tracing::warn!("Not spoken: the speech thread has ended");
        }
    }
}

fn speak_lines(lines: Receiver<Line>) {
    // SAFETY: a plain `new`; the object never leaves this thread
    let synthesizer = unsafe { AVSpeechSynthesizer::new() };
    for line in lines {
        autoreleasepool(|_| {
            // SAFETY: rate and volume are inside the documented ranges, and the synthesizer retains
            // the utterances it queues
            unsafe {
                let utterance = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(&line.text));
                utterance.setRate(line.rate);
                utterance.setVolume(line.volume);
                if !line.voice.is_empty() {
                    // None once the voice was removed from the system
                    let voice = AVSpeechSynthesisVoice::voiceWithIdentifier(&NSString::from_str(&line.voice));
                    utterance.setVoice(voice.as_deref());
                }
                synthesizer.speakUtterance(&utterance);
            }
        });
    }
}

pub fn list_voices() -> Vec<VoiceOption> {
    autoreleasepool(|_| {
        // SAFETY: a class method without preconditions
        let voices = unsafe { AVSpeechSynthesisVoice::speechVoices() };
        let mut options: Vec<VoiceOption> = voices
            .to_vec()
            .iter()
            .map(|voice| {
                // SAFETY: read-only properties of an immutable object
                let (id, name, language) = unsafe { (voice.identifier(), voice.name(), voice.language()) };
                VoiceOption {
                    id: id.to_string(),
                    name: format!("{name} ({language})"),
                }
            })
            .collect();
        options.sort_by(|a, b| a.name.cmp(&b.name));
        options
    })
}
