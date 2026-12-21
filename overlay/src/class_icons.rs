//! Embedded class icons with role-based tinting
//!
//! Icons are embedded as PNGs and only kept decoded at the sizes they are drawn at.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use crate::outlined_text::SURROUNDING;
use crate::renderer::draw_scaled;

/// One of the embedded icons
#[derive(Clone, Copy)]
pub struct ClassIcon {
    png: &'static [u8],
    /// Draws the icon as a silhouette in this color
    tint: Option<[u8; 3]>,
}

/// RGBA pixels of an icon
pub(crate) struct DecodedIcon {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// An icon's PNG address, tint and size in pixels
type SpriteKey = (usize, Option<[u8; 3]>, u32);

impl ClassIcon {
    pub(crate) fn decode(&self) -> Option<DecodedIcon> {
        let mut icon = decode_png(self.png)?;
        if let Some(tint) = self.tint {
            recolor(&mut icon.rgba, tint);
        }
        Some(icon)
    }

    /// The icon at `size` pixels with a dark 1px shadow around it: premultiplied RGBA,
    /// `size + 2` pixels wide. Made once and shared by every overlay
    pub(crate) fn sprite(&self, size: u32) -> Option<Arc<Vec<u8>>> {
        static SPRITES: LazyLock<Mutex<HashMap<SpriteKey, Arc<Vec<u8>>>>> = LazyLock::new(Mutex::default);
        let mut sprites = SPRITES.lock().unwrap_or_else(|p| p.into_inner());
        let key = (self.png.as_ptr() as usize, self.tint, size);
        if let Some(sprite) = sprites.get(&key) {
            return Some(sprite.clone());
        }

        let icon = self.decode()?;
        let mut shadow = icon.rgba.clone();
        recolor(&mut shadow, [0; 3]);
        let width = size + 2;
        let mut sprite = vec![0; (width * width * 4) as usize];
        let mut draw = |rgba: &[u8], (dx, dy): (i32, i32), opacity: u8| {
            let place = ((1 + dx) as f32, (1 + dy) as f32, size as f32, size as f32);
            draw_scaled(
                &mut sprite,
                (width, width),
                rgba,
                (icon.width, icon.height),
                place,
                opacity,
            );
        };
        for offset in SURROUNDING {
            draw(&shadow, offset, SHADOW_ALPHA);
        }
        draw(&icon.rgba, (0, 0), 255);
        let sprite = Arc::new(sprite);
        sprites.insert(key, sprite.clone());
        Some(sprite)
    }
}

const SHADOW_ALPHA: u8 = 180;

/// Set every pixel to one color, alpha preserved
fn recolor(rgba: &mut [u8], color: [u8; 3]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        px[..3].copy_from_slice(&color);
    }
}

/// Role for determining icon tint color
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Tank,
    Healer,
    Damage,
}

impl Role {
    pub(crate) fn tint_color(&self) -> [u8; 3] {
        match self {
            Role::Tank => [100, 149, 237], // Cornflower blue
            Role::Healer => [50, 205, 50], // Lime green
            Role::Damage => [220, 80, 80], // Soft red
        }
    }
}

impl From<baras_core::game_data::Role> for Role {
    fn from(role: baras_core::game_data::Role) -> Self {
        use baras_core::game_data::Role as GameRole;
        match role {
            GameRole::Tank => Role::Tank,
            GameRole::Healer => Role::Healer,
            GameRole::Dps => Role::Damage,
        }
    }
}

// Embed all class icons at compile time
static ICON_DATA: &[(&str, &[u8])] = &[
    ("assassin", include_bytes!("../assets/class/assassin.png")),
    ("bountyhunter", include_bytes!("../assets/class/bountyhunter.png")),
    ("commando", include_bytes!("../assets/class/commando.png")),
    ("guardian", include_bytes!("../assets/class/guardian.png")),
    ("gunslinger", include_bytes!("../assets/class/gunslinger.png")),
    ("jediconsular", include_bytes!("../assets/class/jediconsular.png")),
    ("jediknight", include_bytes!("../assets/class/jediknight.png")),
    ("juggernaut", include_bytes!("../assets/class/juggernaut.png")),
    ("marauder", include_bytes!("../assets/class/marauder.png")),
    ("mercenary", include_bytes!("../assets/class/mercenary.png")),
    ("operative", include_bytes!("../assets/class/operative.png")),
    ("powertech", include_bytes!("../assets/class/powertech.png")),
    ("sage", include_bytes!("../assets/class/sage.png")),
    ("scoundrel", include_bytes!("../assets/class/scoundrel.png")),
    ("sentinel", include_bytes!("../assets/class/sentinel.png")),
    ("shadow", include_bytes!("../assets/class/shadow.png")),
    ("sithsorcerer", include_bytes!("../assets/class/sithsorcerer.png")),
    ("sithwarrior", include_bytes!("../assets/class/sithwarrior.png")),
    ("smuggler", include_bytes!("../assets/class/smuggler.png")),
    ("sniper", include_bytes!("../assets/class/sniper.png")),
    ("sorcerer", include_bytes!("../assets/class/sorcerer.png")),
    ("spy", include_bytes!("../assets/class/spy.png")),
    ("trooper", include_bytes!("../assets/class/trooper.png")),
    ("vanguard", include_bytes!("../assets/class/vanguard.png")),
];

// Embed discipline icons at compile time
static DISCIPLINE_ICON_DATA: &[(&str, &[u8])] = &[
    (
        "advanced-prototype",
        include_bytes!("../assets/discipline/advanced-prototype.png"),
    ),
    ("annihilation", include_bytes!("../assets/discipline/annihilation.png")),
    ("arsenal", include_bytes!("../assets/discipline/arsenal.png")),
    (
        "assault-specialist",
        include_bytes!("../assets/discipline/assault-specialist.png"),
    ),
    ("balance", include_bytes!("../assets/discipline/balance.png")),
    ("bodyguard", include_bytes!("../assets/discipline/bodyguard.png")),
    ("carnage", include_bytes!("../assets/discipline/carnage.png")),
    ("combat", include_bytes!("../assets/discipline/combat.png")),
    ("combat-medic", include_bytes!("../assets/discipline/combat-medic.png")),
    ("concealment", include_bytes!("../assets/discipline/concealment.png")),
    (
        "concentration",
        include_bytes!("../assets/discipline/concentration.png"),
    ),
    ("corruption", include_bytes!("../assets/discipline/corruption.png")),
    ("darkness", include_bytes!("../assets/discipline/darkness.png")),
    ("deception", include_bytes!("../assets/discipline/deception.png")),
    ("defense", include_bytes!("../assets/discipline/defense.png")),
    (
        "dirty-fighting",
        include_bytes!("../assets/discipline/dirty-fighting.png"),
    ),
    ("engineering", include_bytes!("../assets/discipline/engineering.png")),
    ("focus", include_bytes!("../assets/discipline/focus.png")),
    ("fury", include_bytes!("../assets/discipline/fury.png")),
    ("gunnery", include_bytes!("../assets/discipline/gunnery.png")),
    ("hatred", include_bytes!("../assets/discipline/hatred.png")),
    ("immortal", include_bytes!("../assets/discipline/immortal.png")),
    ("infiltration", include_bytes!("../assets/discipline/infiltration.png")),
    (
        "innovative-ordnance",
        include_bytes!("../assets/discipline/innovative-ordnance.png"),
    ),
    (
        "kinetic-combat",
        include_bytes!("../assets/discipline/kinetic-combat.png"),
    ),
    ("lethality", include_bytes!("../assets/discipline/lethality.png")),
    ("lightning", include_bytes!("../assets/discipline/lightning.png")),
    ("madness", include_bytes!("../assets/discipline/madness.png")),
    ("marksmanship", include_bytes!("../assets/discipline/marksmanship.png")),
    ("medicine", include_bytes!("../assets/discipline/medicine.png")),
    ("plasmatech", include_bytes!("../assets/discipline/plasmatech.png")),
    ("pyrotech", include_bytes!("../assets/discipline/pyrotech.png")),
    ("rage", include_bytes!("../assets/discipline/rage.png")),
    ("ruffian", include_bytes!("../assets/discipline/ruffian.png")),
    ("saboteur", include_bytes!("../assets/discipline/saboteur.png")),
    ("sawbones", include_bytes!("../assets/discipline/sawbones.png")),
    ("scrapper", include_bytes!("../assets/discipline/scrapper.png")),
    ("seer", include_bytes!("../assets/discipline/seer.png")),
    ("serenity", include_bytes!("../assets/discipline/serenity.png")),
    ("sharpshooter", include_bytes!("../assets/discipline/sharpshooter.png")),
    (
        "shield-specialist",
        include_bytes!("../assets/discipline/shield-specialist.png"),
    ),
    ("shield-tech", include_bytes!("../assets/discipline/shield-tech.png")),
    ("tactics", include_bytes!("../assets/discipline/tactics.png")),
    ("telekinetics", include_bytes!("../assets/discipline/telekinetics.png")),
    ("vengeance", include_bytes!("../assets/discipline/vengeance.png")),
    ("vigilance", include_bytes!("../assets/discipline/vigilance.png")),
    ("virulence", include_bytes!("../assets/discipline/virulence.png")),
    ("watchman", include_bytes!("../assets/discipline/watchman.png")),
];

// Embed role icons at compile time
static ROLE_ICON_DATA: &[(&str, &[u8])] = &[
    ("icon_tank", include_bytes!("../assets/role/icon_tank.png")),
    ("icon_heal", include_bytes!("../assets/role/icon_heal.png")),
    ("icon_dps", include_bytes!("../assets/role/icon_dps.png")),
];

fn find(icons: &[(&str, &'static [u8])], name: &str) -> Option<ClassIcon> {
    let &(_, png) = icons.iter().find(|(n, _)| *n == name)?;
    Some(ClassIcon { png, tint: None })
}

/// Map discipline icon names to their parent class icon names.
/// This allows the overlay to resolve discipline-based icon names (e.g., "lightning")
/// to the corresponding class silhouette PNG (e.g., "sorcerer").
fn discipline_to_class(name: &str) -> Option<&'static str> {
    match name {
        // Sorcerer
        "lightning" | "madness" | "corruption" => Some("sorcerer"),
        // Assassin
        "hatred" | "darkness" | "deception" => Some("assassin"),
        // Juggernaut
        "vengeance" | "immortal" | "rage" => Some("juggernaut"),
        // Marauder
        "annihilation" | "carnage" | "fury" => Some("marauder"),
        // Mercenary
        "arsenal" | "innovative-ordnance" | "bodyguard" => Some("mercenary"),
        // Powertech
        "shield-tech" | "pyrotech" | "advanced-prototype" => Some("powertech"),
        // Operative
        "concealment" | "lethality" | "medicine" => Some("operative"),
        // Sniper
        "marksmanship" | "engineering" | "virulence" => Some("sniper"),
        // Sage
        "telekinetics" | "seer" | "balance" => Some("sage"),
        // Shadow
        "infiltration" | "kinetic-combat" | "serenity" => Some("shadow"),
        // Guardian
        "focus" | "vigilance" | "defense" => Some("guardian"),
        // Sentinel
        "combat" | "watchman" | "concentration" => Some("sentinel"),
        // Commando
        "gunnery" | "assault-specialist" | "combat-medic" => Some("commando"),
        // Vanguard
        "plasmatech" | "shield-specialist" | "tactics" => Some("vanguard"),
        // Scoundrel
        "scrapper" | "ruffian" | "sawbones" => Some("scoundrel"),
        // Gunslinger
        "sharpshooter" | "saboteur" | "dirty-fighting" => Some("gunslinger"),
        _ => None,
    }
}

/// Get a class icon by name. Accepts class names (e.g., "assassin", "assassin.png")
/// or discipline names (e.g., "lightning", "lightning.png") which are resolved to
/// their parent class icon.
pub fn get_class_icon(name: &str) -> Option<ClassIcon> {
    let key = name.strip_suffix(".png").unwrap_or(name);
    find(ICON_DATA, key).or_else(|| find(ICON_DATA, discipline_to_class(key)?))
}

/// Get a role icon by name (e.g., "icon_tank", "icon_heal", or "icon_tank.png")
pub fn get_role_icon(name: &str) -> Option<ClassIcon> {
    let key = name.strip_suffix(".png").unwrap_or(name);
    find(ROLE_ICON_DATA, key)
}

/// Get a discipline icon by name (e.g., "lightning", "lightning.png").
/// Returns `None` if the discipline is unknown.
pub fn get_discipline_icon(name: &str) -> Option<ClassIcon> {
    let key = name.strip_suffix(".png").unwrap_or(name);
    find(DISCIPLINE_ICON_DATA, key)
}

/// Get a class icon as a role-colored silhouette (preserves alpha, all visible pixels
/// set to the role's light tint color). Useful for overlays where icons sit on colored bars.
pub fn get_role_colored_class_icon(name: &str, role: Role) -> Option<ClassIcon> {
    let tint = Some(role.tint_color());
    Some(ClassIcon {
        tint,
        ..get_class_icon(name)?
    })
}

/// Get a class icon as a white silhouette (preserves alpha, all visible pixels white)
pub fn get_white_class_icon(name: &str) -> Option<ClassIcon> {
    let tint = Some([255; 3]);
    Some(ClassIcon {
        tint,
        ..get_class_icon(name)?
    })
}

/// Decode PNG data to RGBA
fn decode_png(data: &[u8]) -> Option<DecodedIcon> {
    let decoder = png::Decoder::new(std::io::Cursor::new(data));
    let mut reader = decoder.read_info().ok()?;

    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;

    let width = info.width;
    let height = info.height;

    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => {
            let rgb = &buf[..info.buffer_size()];
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for chunk in rgb.chunks(3) {
                rgba.extend_from_slice(chunk);
                rgba.push(255);
            }
            rgba
        }
        png::ColorType::GrayscaleAlpha => {
            let ga = &buf[..info.buffer_size()];
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for chunk in ga.chunks(2) {
                let gray = chunk[0];
                let alpha = chunk[1];
                rgba.extend_from_slice(&[gray, gray, gray, alpha]);
            }
            rgba
        }
        png::ColorType::Grayscale => {
            let g = &buf[..info.buffer_size()];
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for &gray in g {
                rgba.extend_from_slice(&[gray, gray, gray, 255]);
            }
            rgba
        }
        png::ColorType::Indexed => return None,
    };

    Some(DecodedIcon { rgba, width, height })
}
