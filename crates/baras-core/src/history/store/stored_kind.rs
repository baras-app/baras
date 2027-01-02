//! The names a fight's kind has in the history files on players' disks

use baras_engine::fight::FightKind;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Serialize, Deserialize)]
#[serde(remote = "FightKind")]
enum StoredKind {
    OpenWorld,
    #[serde(rename = "Raid")]
    Operation,
    Flashpoint,
    #[serde(rename = "PvP")]
    Pvp,
    #[serde(rename = "DummyParse")]
    Dummy,
}

pub(super) fn serialize<S: Serializer>(kind: &FightKind, to: S) -> Result<S::Ok, S::Error> {
    StoredKind::serialize(kind, to)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<FightKind, D::Error> {
    StoredKind::deserialize(from)
}
