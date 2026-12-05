use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub sidebar_width: u32,
    pub sidebar_widths: BTreeMap<String, u32>,
    pub startup_mode: String,
    pub startup_url: String,
    pub live_tab_budget: usize,
    pub zoom_percent: u32,
    pub record_history: bool,
    pub download_directory: String,
    pub reduced_motion: bool,
    pub vertical_tabs: bool,
    #[serde(default)]
    pub pinned_plugins: Vec<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            sidebar_width: 320,
            sidebar_widths: BTreeMap::new(),
            startup_mode: "restore".into(),
            startup_url: browser_core::NEW_TAB.into(),
            live_tab_budget: browser_core::LIVE_TAB_BUDGET,
            zoom_percent: 100,
            record_history: true,
            download_directory: String::new(),
            reduced_motion: false,
            vertical_tabs: false,
            pinned_plugins: Vec::new(),
        }
    }
}
impl Settings {
    pub fn sidebar_width_for(&self, section: Option<&str>) -> u32 {
        section
            .and_then(|key| self.sidebar_widths.get(key).copied())
            .unwrap_or(self.sidebar_width)
    }

    fn validate(&self) -> Result<(), String> {
        if !(240..=720).contains(&self.sidebar_width)
            || self.sidebar_widths.iter().any(|(key, width)| {
                !(240..=720).contains(width)
                    || !([
                        "bookmarks",
                        "history",
                        "downloads",
                        "settings",
                        "profile",
                        "tools",
                        "plugins",
                        "command",
                    ]
                    .contains(&key.as_str())
                        || key
                            .strip_prefix("plugin:")
                            .is_some_and(plugin_host::valid_id))
            })
            || self.pinned_plugins.len() > 12
            || self
                .pinned_plugins
                .iter()
                .any(|id| !plugin_host::valid_id(id))
            || !(1..=6).contains(&self.live_tab_budget)
            || ![50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200].contains(&self.zoom_percent)
            || !["restore", "blank", "homepage"].contains(&self.startup_mode.as_str())
        {
            return Err("设置值超出支持范围".into());
        }
        if self.startup_url != browser_core::NEW_TAB
            && browser_core::navigation_url(&self.startup_url).is_err()
        {
            return Err("启动地址仅支持 HTTP(S) 网址或 about:blank".into());
        }
        if !self.download_directory.is_empty()
            && (!Path::new(&self.download_directory).is_absolute()
                || !Path::new(&self.download_directory).is_dir())
        {
            return Err("下载位置必须是已存在的文件夹绝对路径".into());
        }
        Ok(())
    }
    pub fn startup_session(&self, saved: browser_core::Session) -> browser_core::Session {
        if self.startup_mode == "restore" {
            saved
        } else {
            let mut session = browser_core::Session::default();
            if self.startup_mode == "homepage" {
                session.tabs[0] = browser_core::TabRecord::new(1, self.startup_url.clone());
            }
            session
        }
    }
}
pub struct Store {
    path: PathBuf,
    pub value: Settings,
}
impl Store {
    pub fn open(path: PathBuf) -> Self {
        // A malformed preference file must never prevent the native recovery UI starting.
        let value = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
            .map(|mut s| {
                if !s.download_directory.is_empty() && !Path::new(&s.download_directory).is_dir() {
                    s.download_directory.clear();
                }
                s
            })
            .filter(|s| s.validate().is_ok())
            .unwrap_or_default();
        Self { path, value }
    }
    pub fn update(&mut self, patch: Value) -> Result<Settings, String> {
        let patch = patch.as_object().ok_or("设置必须为对象")?;
        let mut merged = serde_json::to_value(&self.value).map_err(|e| e.to_string())?;
        for (key, value) in patch {
            merged
                .as_object_mut()
                .unwrap()
                .insert(key.clone(), value.clone());
        }
        let next: Settings = serde_json::from_value(merged).map_err(|_| "设置格式无效")?;
        next.validate()?;
        self.save_value(&next)?;
        self.value = next.clone();
        Ok(next)
    }
    #[cfg(test)]
    pub fn path_for_test(&self) -> PathBuf {
        self.path.clone()
    }
    fn save_value(&self, value: &Settings) -> Result<(), String> {
        let temp = self.path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
        std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(temp, &self.path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn settings_roundtrip_rejects_bad_patch_and_preserves_preferences() {
        let dir = std::env::temp_dir().join(format!("browser-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut store = Store::open(path.clone());
        store
            .update(json!({"sidebarWidth":480,"startupMode":"blank","recordHistory":false,"verticalTabs":true}))
            .unwrap();
        assert!(store.update(json!({"sidebarWidth":0})).is_err());
        assert!(store
            .update(json!({"startupUrl":"file:///secret"}))
            .is_err());
        assert!(store.update(json!({"unknown":true})).is_err());
        assert!(store.update(json!({"verticalTabs":"yes"})).is_err());
        assert_eq!(Store::open(path.clone()).value, store.value);
        let downloads = dir.join("removable-downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        store
            .update(json!({"downloadDirectory":downloads}))
            .unwrap();
        std::fs::remove_dir(downloads).unwrap();
        let recovered = Store::open(path.clone()).value;
        assert_eq!(recovered.sidebar_width, 480);
        assert!(recovered.download_directory.is_empty());
        std::fs::write(&path, b"bad json").unwrap();
        assert_eq!(Store::open(path).value, Settings::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn startup_policy_uses_saved_session_only_when_requested() {
        let mut saved = browser_core::Session::default();
        saved.tabs[0].url = "https://example.com/old".into();
        let mut settings = Settings::default();
        assert_eq!(
            settings.startup_session(saved.clone()).tabs[0].url,
            saved.tabs[0].url
        );
        settings.startup_mode = "blank".into();
        assert_eq!(
            settings.startup_session(saved.clone()).tabs[0].url,
            browser_core::NEW_TAB
        );
        settings.startup_mode = "homepage".into();
        settings.startup_url = "https://example.com/home".into();
        assert_eq!(
            settings.startup_session(saved).tabs[0].url,
            settings.startup_url
        );
    }
}
