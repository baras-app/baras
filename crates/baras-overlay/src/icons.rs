use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::{Arc, Mutex};
use zip::ZipArchive;
use zip::result::ZipError;

/// Decoded icon shared with the overlays: (width, height, RGBA)
pub type IconData = Arc<(u32, u32, Vec<u8>)>;

/// `icons.csv` and `icons.zip` of one folder. Every name in both is lowercase
pub struct IconCache {
    ability_to_icon: HashMap<u64, String>,
    /// Decoded, by icon name
    cache: Mutex<HashMap<String, IconData>>,
    /// Open for good: finding a file in it takes its whole table of contents
    archive: Mutex<ZipArchive<BufReader<File>>>,
    max_cache_size: usize,
}

impl IconCache {
    pub fn new(dir: &Path, max_cache_size: usize) -> Result<Self, String> {
        let ability_to_icon = load_icon_csv(&dir.join("icons.csv"))?;
        let archive = File::open(dir.join("icons.zip"))
            .map_err(ZipError::from)
            .and_then(|file| ZipArchive::new(BufReader::new(file)))
            .map_err(|e| format!("Failed to open icons.zip: {e}"))?;
        Ok(Self {
            ability_to_icon,
            cache: Mutex::new(HashMap::new()),
            archive: Mutex::new(archive),
            max_cache_size,
        })
    }

    pub fn icon_name(&self, ability_id: u64) -> Option<&str> {
        self.ability_to_icon.get(&ability_id).map(String::as_str)
    }

    /// The file as it is. None when there is no such icon
    pub fn png(&self, icon_name: &str) -> Option<Vec<u8>> {
        let mut archive = self.archive.lock().unwrap_or_else(|p| p.into_inner());
        let mut png = Vec::new();
        let read = (archive.by_name(&format!("{icon_name}.png")))
            .and_then(|mut file| file.read_to_end(&mut png).map_err(ZipError::from));
        match read {
            Ok(_) => Some(png),
            Err(ZipError::FileNotFound) => None,
            Err(e) => {
                tracing::warn!(icon = icon_name, error = %e, "Icon not read");
                None
            }
        }
    }

    pub fn get_icon(&self, ability_id: u64) -> Option<IconData> {
        self.get_icon_by_name(self.icon_name(ability_id)?)
    }

    fn get_icon_by_name(&self, icon_name: &str) -> Option<IconData> {
        {
            let cache = self.cache.lock().ok()?;
            if let Some(data) = cache.get(icon_name) {
                return Some(data.clone());
            }
        }

        let data = decode_png(&self.png(icon_name)?)?;

        {
            let mut cache = self.cache.lock().ok()?;
            if cache.len() >= self.max_cache_size
                && let Some(key) = cache.keys().next().cloned()
            {
                cache.remove(&key);
            }
            cache.insert(icon_name.to_string(), data.clone());
        }

        Some(data)
    }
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
