use hashbrown::HashMap;
use lasso::{Key, Spur, ThreadedRodeo};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cell::RefCell;
use std::fmt;
use std::sync::OnceLock;

/// A name as the log has it, in the game's language. Four bytes, and cheap to copy and compare: every distinct text is
/// kept once, until the program ends
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Name(Spur);

static NAMES: OnceLock<ThreadedRodeo> = OnceLock::new();

static EMPTY: OnceLock<Name> = OnceLock::new();

fn names() -> &'static ThreadedRodeo {
    NAMES.get_or_init(ThreadedRodeo::default)
}

// Per-thread caches in front of the shared interner. Its lookups take a
// shard lock and SipHash the key, which dominates both the parallel parse
// (lock contention on hot strings) and the serial paths that read names.
thread_local! {
    static KEYS: RefCell<HashMap<&'static str, Name>> = RefCell::new(HashMap::new());
    static TEXTS: RefCell<Vec<Option<&'static str>>> = const { RefCell::new(Vec::new()) };
}

impl Name {
    pub fn new(text: &str) -> Self {
        KEYS.with_borrow_mut(|cache| {
            if let Some(&name) = cache.get(text) {
                return name;
            }
            let key = names().get_or_intern(text);
            cache.insert(names().resolve(&key), Self(key));
            Self(key)
        })
    }

    pub fn as_str(self) -> &'static str {
        TEXTS.with_borrow_mut(|cache| {
            let idx = self.0.into_usize();
            if let Some(Some(text)) = cache.get(idx) {
                return *text;
            }
            let text = names().resolve(&self.0);
            if idx >= cache.len() {
                cache.resize(idx + 1, None);
            }
            cache[idx] = Some(text);
            text
        })
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// The empty name
impl Default for Name {
    #[inline]
    fn default() -> Self {
        *EMPTY.get_or_init(|| Self(names().get_or_intern("")))
    }
}

impl From<&str> for Name {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl PartialEq<str> for Name {
    fn eq(&self, text: &str) -> bool {
        self.as_str() == text
    }
}

impl PartialEq<&str> for Name {
    fn eq(&self, text: &&str) -> bool {
        self.as_str() == *text
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

/// As text: a key only holds within its process
impl Serialize for Name {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        String::deserialize(from).map(|text| Self::new(&text))
    }
}
