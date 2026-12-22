//! Reads what AUREL needs to show an installed extension in its toolbar.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq)]
pub struct Extension {
    pub name: String,
    /// The page its toolbar button opens, if it has one.
    pub popup: Option<String>,
    /// Type and content of its picture.
    pub icon: Option<(&'static str, Vec<u8>)>,
}

/// A file inside `folder`. The manifest chooses the name, so anything that leads outside is refused.
fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    let folder = folder.canonicalize().ok()?;
    let file = folder.join(name.trim_start_matches(['/', '\\'])).canonicalize().ok()?;
    file.starts_with(&folder).then_some(file)
}

/// Replaces `__MSG_name__` with the extension's own text, in its default language.
fn translate(folder: &Path, manifest: &Value, text: &str) -> Option<String> {
    let Some(key) = text.strip_prefix("__MSG_").and_then(|t| t.strip_suffix("__")) else { return Some(text.into()) };
    let language = manifest["default_locale"].as_str()?;
    let messages = fs::read(inside(folder, &format!("_locales/{language}/messages.json"))?).ok()?;
    let messages: Value = serde_json::from_slice(&messages).ok()?;
    let entry = messages.as_object()?.iter().find(|(name, _)| name.eq_ignore_ascii_case(key))?.1;
    Some(entry["message"].as_str()?.into())
}

/// The smallest picture of at least 32 pixels, or else the largest one.
fn icon(folder: &Path, icons: &Value) -> Option<(&'static str, Vec<u8>)> {
    let name = match icons {
        Value::String(name) => name.as_str(),
        Value::Object(sizes) => {
            let mut sizes: Vec<(u32, &str)> =
                sizes.iter().filter_map(|(size, name)| Some((size.parse().ok()?, name.as_str()?))).collect();
            sizes.sort();
            sizes.iter().find(|s| s.0 >= 32).or(sizes.last())?.1
        }
        _ => return None,
    };
    let file = inside(folder, name)?;
    let mime = match file.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return None,
    };
    let bytes = fs::read(file).ok()?;
    (bytes.len() <= 256 << 10).then_some((mime, bytes))
}

/// Reads the extension in `folder`. `None` if it has no manifest or no toolbar button.
pub fn read(folder: &Path) -> Option<Extension> {
    let bytes = fs::read(folder.join("manifest.json")).ok()?;
    let manifest: Value = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).ok()?;
    let action = [&manifest["action"], &manifest["browser_action"]].into_iter().find(|a| a.is_object())?;
    let popup = action["default_popup"].as_str().filter(|p| !p.is_empty() && !p.contains("://"));
    let name = manifest["name"].as_str()?;
    Some(Extension {
        name: translate(folder, &manifest, name).unwrap_or_else(|| name.into()),
        popup: popup.map(|p| p.trim_start_matches('/').into()),
        icon: icon(folder, &action["default_icon"]).or_else(|| icon(folder, &manifest["icons"])),
    })
}

/// Folders of the enabled extensions in Chromium's `extensions.settings` preference, with their ids.
pub fn enabled(settings: &Value, extensions: &Path) -> Vec<(String, PathBuf)> {
    let Some(all) = settings.as_object() else { return Vec::new() };
    all.iter()
        .filter(|(id, _)| id.len() == 32 && id.bytes().all(|b| b.is_ascii_lowercase()))
        .filter(|(_, e)| {
            // 5 and 10 are parts of Chromium itself. Any reason at all means disabled.
            let built_in = matches!(e["location"].as_i64(), Some(5 | 10));
            let disabled = match &e["disable_reasons"] {
                Value::Array(reasons) => !reasons.is_empty(),
                Value::Number(n) => n.as_i64() != Some(0),
                _ => e["state"].as_i64() == Some(0),
            };
            !built_in && !disabled
        })
        .filter_map(|(id, e)| Some((id.clone(), extensions.join(e["path"].as_str()?))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn manifests() {
        let root = std::env::temp_dir().join(format!("aurel-ext-{}", std::process::id()));
        let dir = root.join("ext");
        fs::create_dir_all(dir.join("_locales/en")).unwrap();
        fs::write(root.join("secret.png"), "secret").unwrap();
        fs::write(dir.join("16.png"), "small").unwrap();
        fs::write(dir.join("48.png"), "good").unwrap();
        fs::write(dir.join("_locales/en/messages.json"), r#"{"appname":{"message":"Nice"}}"#).unwrap();
        let write = |m: Value| fs::write(dir.join("manifest.json"), m.to_string()).unwrap();

        write(json!({"name": "__MSG_appName__", "default_locale": "en", "icons": {"16": "16.png", "48": "/48.png"},
                     "action": {"default_popup": "/ui/popup.html"}}));
        let e = read(&dir).unwrap();
        assert_eq!((e.name.as_str(), e.popup.as_deref()), ("Nice", Some("ui/popup.html")));
        assert_eq!(e.icon, Some(("image/png", b"good".to_vec())));

        write(json!({"name": "X", "action": {"default_icon": "../secret.png", "default_popup": "https://evil.example/"}}));
        let e = read(&dir).unwrap();
        assert_eq!((e.icon, e.popup), (None, None), "nothing from outside the extension");

        write(json!({"name": "No button"}));
        assert!(read(&dir).is_none());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_enabled_ones() {
        let id = |c: char| c.to_string().repeat(32);
        let settings = json!({
            id('a'): {"location": 1, "path": "a/1_0"},
            id('b'): {"location": 5, "path": "b"},
            id('c'): {"location": 1, "path": "c", "disable_reasons": [1]},
            id('d'): {"location": 1, "path": "d", "disable_reasons": []},
            id('e'): {"location": 1, "path": "e", "state": 0},
            "../x": {"location": 1, "path": "x"},
        });
        let ids: Vec<_> = enabled(&settings, Path::new("E")).into_iter().map(|e| e.0).collect();
        assert_eq!(ids, [id('a'), id('d')]);
    }
}
