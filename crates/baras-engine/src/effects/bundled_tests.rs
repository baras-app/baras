//! Bundled effect files must parse (the app's loader drops an unparsable file silently) and
//! must not share effect ids across files (the loader keeps the first one).

use std::collections::HashMap;
use std::path::Path;

use super::DefinitionConfig;

#[test]
fn bundled_effect_files_parse() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects");
    let mut seen: HashMap<String, String> = HashMap::new();
    for entry in std::fs::read_dir(&dir).expect("definitions/effects exists") {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        let config: DefinitionConfig = toml::from_str(&text).unwrap_or_else(|e| panic!("{name} does not parse: {e}"));
        for def in config.effects {
            if let Some(other) = seen.insert(def.id.clone(), name.clone())
                && other != name
            {
                panic!("effect id {} is in both {other} and {name}", def.id);
            }
        }
    }
}
