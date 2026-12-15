use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::{Arc, Mutex};
use zip::ZipArchive;

/// Decoded icon shared with the overlays: (width, height, RGBA)
pub type IconData = Arc<(u32, u32, Vec<u8>)>;

pub struct IconCache {
    /// ability_id → lowercase icon name
    ability_to_icon: HashMap<u64, String>,
    /// lowercase icon_name → IconData
    cache: Mutex<HashMap<String, IconData>>,
    zip_path: String,
    max_cache_size: usize,
}

impl IconCache {
    pub fn new(csv_path: &Path, zip_path: &Path, max_cache_size: usize) -> Result<Self, String> {
        let ability_to_icon = load_icon_csv(csv_path)?;
        tracing::debug!(count = ability_to_icon.len(), "Loaded ability→icon mappings from CSV");

        Ok(Self {
            ability_to_icon,
            cache: Mutex::new(HashMap::new()),
            zip_path: zip_path.to_string_lossy().to_string(),
            max_cache_size,
        })
    }

    pub fn get_icon(&self, ability_id: u64) -> Option<IconData> {
        let icon_name = self.ability_to_icon.get(&ability_id)?;
        self.get_icon_by_name(icon_name)
    }

    /// `icon_name` is lowercase, like every name in icons.csv and icons.zip
    fn get_icon_by_name(&self, icon_name: &str) -> Option<IconData> {
        // Fast path: check cache
        {
            let cache = self.cache.lock().ok()?;
            if let Some(data) = cache.get(icon_name) {
                return Some(data.clone());
            }
        }

        let icon_name_lower = icon_name.to_string();
        let data = self.load_from_zip(&icon_name_lower)?;

        {
            let mut cache = self.cache.lock().ok()?;
            if cache.len() >= self.max_cache_size
                && let Some(key) = cache.keys().next().cloned()
            {
                cache.remove(&key);
            }
            cache.insert(icon_name_lower, data.clone());
        }

        Some(data)
    }

    fn load_from_zip(&self, icon_name_lower: &str) -> Option<IconData> {
        let filename = format!("{}.png", icon_name_lower);

        let file = File::open(&self.zip_path).ok()?;
        let mut archive = ZipArchive::new(BufReader::new(file)).ok()?;
        let mut zip_file = archive.by_name(&filename).ok()?;
        read_and_decode(&mut zip_file)
    }

    pub fn has_icon(&self, ability_id: u64) -> bool {
        self.ability_to_icon.contains_key(&ability_id)
    }
}

fn read_and_decode<R: Read>(zip_file: &mut zip::read::ZipFile<'_, R>) -> Option<IconData> {
    let mut png_data = Vec::new();
    zip_file.read_to_end(&mut png_data).ok()?;
    decode_png(&png_data)
}

fn load_icon_csv(path: &Path) -> Result<HashMap<u64, String>, String> {
    let content = std::fs::read_to_string(path).map_err(|e| format!("Failed to read icons.csv: {}", e))?;

    let mut map = HashMap::new();
    for line in content.lines().skip(1) {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with("ability_id") {
            continue;
        }
        let parts: Vec<&str> = line.splitn(3, ',').collect();
        if parts.len() >= 3
            && let Ok(ability_id) = parts[0].parse::<u64>()
        {
            let icon_name = parts[2].trim().to_string();
            if !icon_name.is_empty() {
                map.insert(ability_id, icon_name);
            }
        }
    }
    Ok(map)
}

fn decode_png(data: &[u8]) -> Option<IconData> {
    // (unchanged from original)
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

    Some(Arc::new((width, height, rgba)))
}
