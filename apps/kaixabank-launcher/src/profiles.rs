//! Local portable configuration profiles stored beside `launcher.ini`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::config::LauncherConfig;
use crate::paths::Root;

pub const DEFAULT_PROFILE: &str = "Profile 1";

#[derive(Clone, Debug)]
pub struct ProfileStore {
    pub active: String,
    pub names: Vec<String>,
}

impl Default for ProfileStore {
    fn default() -> Self {
        Self {
            active: DEFAULT_PROFILE.to_owned(),
            names: vec![DEFAULT_PROFILE.to_owned()],
        }
    }
}

fn profiles_dir(root: &Root) -> PathBuf {
    root.home_dir.join("profiles")
}

fn meta_path(root: &Root) -> PathBuf {
    profiles_dir(root).join("profiles.ini")
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().to_owned();
    if trimmed.is_empty() {
        DEFAULT_PROFILE.to_owned()
    } else {
        trimmed
    }
}

fn profile_file(root: &Root, name: &str) -> PathBuf {
    let slug: String = sanitize_name(name)
        .chars()
        .map(|c| if c == ' ' { '-' } else { c.to_ascii_lowercase() })
        .collect();
    profiles_dir(root).join(format!("{slug}.ini"))
}

impl ProfileStore {
    pub fn load(root: &Root) -> Self {
        let dir = profiles_dir(root);
        let mut store = Self::default();
        if let Ok(text) = std::fs::read_to_string(meta_path(root)) {
            let mut active = None;
            let mut names = Vec::new();
            for raw in text.lines() {
                let line = raw.trim();
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "active" if !v.trim().is_empty() => active = Some(v.trim().to_owned()),
                        "profile" if !v.trim().is_empty() => names.push(v.trim().to_owned()),
                        _ => {}
                    }
                }
            }
            if !names.is_empty() {
                store.names = names;
            }
            if let Some(a) = active
                && store.names.iter().any(|n| n.eq_ignore_ascii_case(&a))
            {
                store.active = a;
            } else {
                store.active = store.names[0].clone();
            }
        } else if dir.is_dir() {
            store.active = DEFAULT_PROFILE.to_owned();
        }
        store
    }

    pub fn save_meta(&self, root: &Root) -> Result<()> {
        let dir = profiles_dir(root);
        std::fs::create_dir_all(&dir)?;
        let mut out = format!("active = {}\r\n", self.active);
        for name in &self.names {
            out.push_str(&format!("profile = {name}\r\n"));
        }
        std::fs::write(meta_path(root), out)?;
        Ok(())
    }

    pub fn save_profile(&self, root: &Root, cfg: &LauncherConfig) -> Result<()> {
        let dir = profiles_dir(root);
        std::fs::create_dir_all(&dir)?;
        cfg.save(&profile_file(root, &self.active))?;
        self.save_meta(root)
    }

    pub fn switch_to(&mut self, root: &Root, name: &str) -> Result<LauncherConfig> {
        let Some(found) = self
            .names
            .iter()
            .find(|n| n.eq_ignore_ascii_case(name))
            .cloned()
        else {
            bail!("Profile '{name}' does not exist.");
        };
        let path = profile_file(root, &found);
        let cfg = if path.is_file() {
            LauncherConfig::load(&path)
        } else {
            LauncherConfig::load(&root.ini_path())
        };
        self.active = found;
        self.save_meta(root)?;
        Ok(cfg)
    }

    pub fn create(&mut self, root: &Root, name: &str, cfg: &LauncherConfig) -> Result<String> {
        let clean = sanitize_name(name);
        if self.names.iter().any(|n| n.eq_ignore_ascii_case(&clean)) {
            bail!("A profile named '{clean}' already exists.");
        }
        self.names.push(clean.clone());
        self.active = clean.clone();
        self.save_profile(root, cfg)?;
        Ok(clean)
    }

    pub fn duplicate(&mut self, root: &Root, source: &str, cfg: &LauncherConfig) -> Result<String> {
        let base = sanitize_name(source);
        let mut idx = 2usize;
        let name = loop {
            let candidate = format!("{base} {idx}");
            if !self.names.iter().any(|n| n.eq_ignore_ascii_case(&candidate)) {
                break candidate;
            }
            idx += 1;
        };
        self.create(root, &name, cfg)
    }

    pub fn rename(&mut self, root: &Root, old: &str, new_name: &str) -> Result<String> {
        let clean = sanitize_name(new_name);
        let Some(pos) = self.names.iter().position(|n| n.eq_ignore_ascii_case(old)) else {
            bail!("Profile '{old}' does not exist.");
        };
        if self
            .names
            .iter()
            .enumerate()
            .any(|(i, n)| i != pos && n.eq_ignore_ascii_case(&clean))
        {
            bail!("A profile named '{clean}' already exists.");
        }
        let old_path = profile_file(root, &self.names[pos]);
        let new_path = profile_file(root, &clean);
        if old_path.is_file() && old_path != new_path {
            std::fs::rename(&old_path, &new_path)
                .with_context(|| format!("renaming {}", old_path.display()))?;
        }
        if self.active.eq_ignore_ascii_case(&self.names[pos]) {
            self.active = clean.clone();
        }
        self.names[pos] = clean.clone();
        self.save_meta(root)?;
        Ok(clean)
    }

    pub fn delete(&mut self, root: &Root, name: &str) -> Result<Option<LauncherConfig>> {
        if self.names.len() <= 1 {
            bail!("At least one profile must remain.");
        }
        let Some(pos) = self.names.iter().position(|n| n.eq_ignore_ascii_case(name)) else {
            bail!("Profile '{name}' does not exist.");
        };
        let removed = self.names.remove(pos);
        let path = profile_file(root, &removed);
        if path.is_file() {
            let _ = std::fs::remove_file(path);
        }
        let switched = if self.active.eq_ignore_ascii_case(&removed) {
            let next = self.names[0].clone();
            Some(self.switch_to(root, &next)?)
        } else {
            self.save_meta(root)?;
            None
        };
        Ok(switched)
    }
}

#[allow(dead_code)]
pub fn profile_path_for(root: &Root, name: &str) -> PathBuf {
    profile_file(root, name)
}

#[allow(dead_code)]
pub fn is_valid_profile_file(p: &Path) -> bool {
    p.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_crud_roundtrips_cleanly() {
        let tmp = std::env::temp_dir().join(format!("kaixabank-prof-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let root = Root::at(&tmp);

        let mut store = ProfileStore::load(&root);
        assert_eq!(store.active, DEFAULT_PROFILE);

        let mut cfg = LauncherConfig::default();
        cfg.draw_scale = "70%".to_owned();
        let created = store.create(&root, "Streaming", &cfg).unwrap();
        assert_eq!(created, "Streaming");

        let dup = store.duplicate(&root, "Streaming", &cfg).unwrap();
        assert_eq!(dup, "Streaming 2");

        let renamed = store.rename(&root, "Streaming 2", "Travel").unwrap();
        assert_eq!(renamed, "Travel");

        let reloaded = ProfileStore::load(&root);
        assert_eq!(reloaded.names.len(), 3);
        assert_eq!(reloaded.active, "Travel");

        let loaded_cfg = store.switch_to(&root, "Streaming").unwrap();
        assert_eq!(loaded_cfg.draw_scale, "70%");

        let _ = store.delete(&root, "Travel").unwrap();
        assert_eq!(store.names.len(), 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
