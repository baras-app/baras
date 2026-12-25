use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Tank,
    Healer,
    Dps,
}

impl Role {
    pub const fn icon_name(&self) -> &'static str {
        match self {
            Role::Tank => "icon_tank.png",
            Role::Healer => "icon_heal.png",
            Role::Dps => "icon_dps.png",
        }
    }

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
}

impl std::str::FromStr for Role {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "Tank" => Ok(Role::Tank),
            "Healer" => Ok(Role::Healer),
            "Dps" => Ok(Role::Dps),
            _ => Err(()),
        }
    }
}
