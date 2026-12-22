//! The people who use AUREL. Each has a folder with their own cookies, passwords, history and settings.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

/// The first user. Its folder is Chromium's main profile, so it can never be removed.
pub const FIRST: &str = "Default";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    /// Also the name of the folder.
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    /// Whether a photo replaces the icon.
    #[serde(default)]
    pub photo: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Users {
    pub active: String,
    pub list: Vec<User>,
    next: u32,
    /// Folders to delete at the next start, when nothing has them open.
    #[serde(default)]
    removed: Vec<String>,
}

impl Default for Users {
    fn default() -> Self {
        let first = User {
            id: FIRST.into(),
            name: "Me".into(),
            icon: "user".into(),
            color: "#0A66CC".into(),
            photo: false,
        };
        Self { active: FIRST.into(), list: vec![first], next: 2, removed: Vec::new() }
    }
}

/// Whether `id` has the form AUREL gives out. Anything else must never become a path.
pub fn valid_id(id: &str) -> bool {
    id == FIRST
        || id.strip_prefix("User-").is_some_and(|n| (1..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

fn clean(name: &str, icon: &str, color: &str) -> Option<(String, String, String)> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    let icon_ok = (1..=24).contains(&icon.len()) && icon.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let color_ok = color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit());
    (!name.is_empty() && icon_ok && color_ok).then(|| (name, icon.into(), color.into()))
}

impl Users {
    /// Reads `users.json`. A missing file gives the first user; a damaged one is an error, so it is not overwritten.
    pub fn load(root: &Path) -> io::Result<Self> {
        let mut users: Self = match fs::read(root.join("users.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        users.list.retain(|u| valid_id(&u.id));
        if users.get(FIRST).is_none() {
            users.list.insert(0, Self::default().list.remove(0));
        }
        if users.get(&users.active).is_none() {
            users.active = FIRST.into();
        }
        Ok(users)
    }

    /// Writes a new file and then swaps it in, so a crash cannot leave half a list.
    pub fn save(&self, root: &Path) -> io::Result<()> {
        let temporary = root.join("users.json.new");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, root.join("users.json"))
    }

    pub fn get(&self, id: &str) -> Option<&User> {
        self.list.iter().find(|u| u.id == id)
    }

    /// Adds a user and returns the id, or `None` if the details are not usable.
    pub fn add(&mut self, name: &str, icon: &str, color: &str) -> Option<String> {
        let (name, icon, color) = clean(name, icon, color)?;
        let id = format!("User-{}", self.next);
        self.next += 1;
        self.list.push(User { id: id.clone(), name, icon, color, photo: false });
        Some(id)
    }

    pub fn edit(&mut self, id: &str, name: &str, icon: &str, color: &str, photo: bool) -> bool {
        let Some((name, icon, color)) = clean(name, icon, color) else { return false };
        let Some(user) = self.list.iter_mut().find(|u| u.id == id) else { return false };
        *user = User { id: id.into(), name, icon, color, photo };
        true
    }

    /// Removes a user. The first and the active one stay.
    pub fn remove(&mut self, id: &str) -> bool {
        if id == FIRST || id == self.active || self.get(id).is_none() {
            return false;
        }
        self.list.retain(|u| u.id != id);
        self.removed.push(id.into());
        true
    }

    /// Deletes the folders of removed users. Call at start, before any profile is opened.
    pub fn delete_removed(&mut self, root: &Path) {
        let listed: Vec<_> = self.list.iter().map(|u| u.id.clone()).collect();
        self.removed.retain(|id| {
            if !valid_id(id) || id == FIRST || listed.contains(id) {
                return false;
            }
            let _ = fs::remove_file(root.join("avatars").join(id));
            let folder = root.join(id);
            folder.exists() && fs::remove_dir_all(folder).is_err()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn users_and_their_folders() {
        let root = std::env::temp_dir().join(format!("aurel-users-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut u = Users::load(&root).unwrap();
        assert_eq!((u.active.as_str(), u.list.len()), (FIRST, 1));

        let a = u.add("  Sara ", "cat", "#AA00ff").unwrap();
        assert_eq!(u.get(&a).unwrap().name, "Sara");
        for bad in [("", "cat", "#000000"), ("x", "../x", "#000000"), ("x", "cat", "red")] {
            assert!(u.add(bad.0, bad.1, bad.2).is_none(), "{bad:?}");
        }
        assert!(u.edit(&a, "Sara B", "dog", "#000000", true) && !u.edit("User-99", "x", "cat", "#000000", false));

        fs::create_dir_all(root.join(&a)).unwrap();
        fs::create_dir_all(root.join(FIRST)).unwrap();
        u.active = a.clone();
        assert!(!u.remove(&a), "active user stays");
        u.active = FIRST.into();
        assert!(!u.remove(FIRST) && u.remove(&a));
        u.save(&root).unwrap();

        let mut u = Users::load(&root).unwrap();
        u.delete_removed(&root);
        assert!(!root.join(&a).exists() && root.join(FIRST).exists());
        assert_ne!(u.add("New", "cat", "#000000").unwrap(), a, "ids are never reused");

        // A file edited by hand must not be able to point anywhere else.
        u.removed = vec!["..".into(), FIRST.into(), r"User-1\..\Default".into()];
        u.delete_removed(&root);
        assert!(root.join(FIRST).exists());
        fs::write(root.join("users.json"), "{").unwrap();
        assert!(Users::load(&root).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ids() {
        assert!(valid_id("Default") && valid_id("User-12"));
        for bad in ["", "..", "User-", "User-1x", "User-1/..", "default", "User-1234567890"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }
}
