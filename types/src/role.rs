//! Character role in group content

use serde::{Deserialize, Serialize};

/// Character role in group content
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Tank,
    Healer,
    Dps,
}

impl Role {
    /// Get the icon filename for this role (without path)
    pub const fn icon_name(&self) -> &'static str {
        match self {
            Role::Tank => "icon_tank.png",
            Role::Healer => "icon_heal.png",
            Role::Dps => "icon_dps.png",
        }
    }

    /// Serde/TOML name ("Tank", "Healer", "Dps")
    pub const fn as_str(self) -> &'static str {
        match self {
            Role::Tank => "Tank",
            Role::Healer => "Healer",
            Role::Dps => "Dps",
        }
    }

    pub const fn to_u8(self) -> u8 {
        match self {
            Role::Tank => 1,
            Role::Healer => 2,
            Role::Dps => 3,
        }
    }

    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Role::Tank),
            2 => Some(Role::Healer),
            3 => Some(Role::Dps),
            _ => None,
        }
    }
}

impl std::str::FromStr for Role {
    type Err = ();

    /// Inverse of [`Role::as_str`]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "Tank" => Ok(Role::Tank),
            "Healer" => Ok(Role::Healer),
            "Dps" => Ok(Role::Dps),
            _ => Err(()),
        }
    }
}
