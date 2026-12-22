//! Names for downloaded files.
use std::path::{Path, PathBuf};

/// A path in `folder` for a download called `name` that does not exist yet, like `report (2).pdf`.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    // The site chooses the name, so keep only its last part and drop what Windows does not allow.
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control() && !r#"<>:"|?*"#.contains(*c)).collect();
    let name = name.trim_matches([' ', '.']);
    let name = if name.is_empty() { "download" } else { name };
    let (stem, dot_ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    (1..)
        .map(|n| folder.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}){dot_ext}") }))
        .find(|p| !p.exists())
        .expect("some number is free")
}

#[cfg(test)]
mod tests {
    use super::free_path;

    #[test]
    fn names() {
        let dir = std::env::temp_dir().join(format!("aurel-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = |n: &str| free_path(&dir, n).strip_prefix(&dir).unwrap().to_string_lossy().into_owned();
        assert_eq!(name("a.pdf"), "a.pdf");
        std::fs::write(dir.join("a.pdf"), "").unwrap();
        assert_eq!(name("a.pdf"), "a (2).pdf");
        assert_eq!(name(r"..\..\evil.exe"), "evil.exe");
        assert_eq!(name("C:/x/b?.txt:stream"), "b.txtstream");
        assert_eq!(name(".."), "download");
        assert_eq!(name(""), "download");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
