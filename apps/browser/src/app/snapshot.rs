use super::*;
use serde_json::Value;

pub(super) struct LibraryCache {
    bookmarks_ver: u64,
    bookmarks: Value,
    history_ver: u64,
    history: Value,
    downloads_ver: u64,
    downloads: Value,
}

impl Default for LibraryCache {
    fn default() -> Self {
        Self {
            bookmarks_ver: u64::MAX,
            bookmarks: Value::Null,
            history_ver: u64::MAX,
            history: Value::Null,
            downloads_ver: u64::MAX,
            downloads: Value::Null,
        }
    }
}

impl App {
    fn cached_library_arrays(&self) -> (Value, Value, Value) {
        let mut s = self.state.borrow_mut();
        let ver = s.library_ver;
        if s.library_cache.bookmarks_ver != ver {
            s.library_cache.bookmarks = json!(s.library.bookmarks);
            s.library_cache.bookmarks_ver = ver;
        }
        if s.library_cache.history_ver != ver {
            s.library_cache.history = json!(s.library.history);
            s.library_cache.history_ver = ver;
        }
        if s.library_cache.downloads_ver != ver {
            s.library_cache.downloads = json!(s.library.downloads);
            s.library_cache.downloads_ver = ver;
        }
        (
            s.library_cache.bookmarks.clone(),
            s.library_cache.history.clone(),
            s.library_cache.downloads.clone(),
        )
    }

    pub(super) fn panel_plugins_summary(&self) -> Vec<Value> {
        let pinned = self.settings.borrow().value.pinned_plugins.clone();
        let ext = self.extensions.borrow();
        let Some(e) = ext.as_ref() else {
            return Vec::new();
        };
        let mut items: Vec<Value> = e
            .registry
            .records
            .values()
            .filter(|r| {
                r.enabled
                    && r.manifest.kind == "panel"
                    && r.manifest.permissions.required.is_subset(&r.grants)
            })
            .map(|r| {
                json!({
                    "id": r.manifest.id,
                    "name": r.manifest.name,
                    "description": r.manifest.description,
                    "pinned": pinned.iter().any(|p| p == &r.manifest.id),
                })
            })
            .collect();
        items.sort_by(|a, b| {
            let ap = a["pinned"].as_bool().unwrap_or(false);
            let bp = b["pinned"].as_bool().unwrap_or(false);
            bp.cmp(&ap).then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["name"].as_str().unwrap_or(""))
            })
        });
        items
    }

    pub(super) fn full_snapshot(&self) -> Value {
        self.build_snapshot(true, true, true, true)
    }

    pub(super) fn build_snapshot(
        &self,
        include_bookmarks: bool,
        include_history: bool,
        include_downloads: bool,
        include_panels: bool,
    ) -> Value {
        let (bookmarks, history, downloads) =
            if include_bookmarks || include_history || include_downloads {
                self.cached_library_arrays()
            } else {
                (Value::Null, Value::Null, Value::Null)
            };
        let panel_plugins = if include_panels {
            Value::Array(self.panel_plugins_summary())
        } else {
            Value::Null
        };

        let s = self.state.borrow();
        let Some(tab) = s.session.tabs.iter().find(|t| t.id == s.session.active) else {
            return json!({});
        };
        let runtime = s.tabs.get(&tab.id);
        let tabs: Vec<_> = s
            .session
            .tabs
            .iter()
            .map(|t| {
                let r = s.tabs.get(&t.id);
                json!({
                    "id": t.id,
                    "url": t.url,
                    "title": t.title,
                    "pinned": t.pinned,
                    "favicon": r.and_then(|r| r.favicon.as_ref()),
                    "audible": r.is_some_and(|r| r.audible),
                    "muted": r.is_some_and(|r| r.muted),
                    "loading": r.is_some_and(|r| r.loading),
                    "sleeping": t.url != NEW_TAB && r.is_none_or(|r| r.view.is_none()),
                    "protected": r.is_some_and(|r| r.protected),
                })
            })
            .collect();
        let bookmark_url = persistent_url(&tab.url, &self.servers.fixture);
        let layout = self.current_layout();
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) } as f64;
        let tab_bar = self.tab_bar_plugin();
        let vertical_tabs = tab_bar
            .as_ref()
            .is_some_and(|(_, layout)| *layout == plugin_host::TabLayout::Vertical);
        let tabs_width = if vertical_tabs {
            ((layout.page.x - layout.shell.x - layout.sidebar.map(|p| p.width).unwrap_or(0)) as f64
                * 96.0
                / dpi
                - 48.0)
                .max(0.0)
        } else {
            0.0
        };
        let mut obj = serde_json::Map::new();
        obj.insert("privateWindow".into(), json!(self.private));
        obj.insert("tabBarPlugin".into(), json!(tab_bar.map(|(id, _)| id)));
        obj.insert("verticalTabs".into(), json!(vertical_tabs));
        obj.insert("verticalTabsWidth".into(), json!(tabs_width));
        obj.insert("newTabVisible".into(), json!(self.new_tab_visible()));
        obj.insert("reducedMotion".into(), json!(!self.motion_enabled()));
        obj.insert("sidebarClosing".into(), json!(self.sidebar_closing()));
        obj.insert(
            "theme".into(),
            json!(if self.dark.get() { "dark" } else { "light" }),
        );
        obj.insert("surface".into(), json!(self.active_surface()));
        obj.insert("sidebarWidth".into(), json!(self.sidebar_width()));
        obj.insert(
            "revision".into(),
            json!(self
                .extensions
                .borrow()
                .as_ref()
                .map(|e| e.revision)
                .unwrap_or(0)),
        );
        obj.insert("active".into(), json!(s.session.active));
        obj.insert("tabs".into(), json!(tabs));
        obj.insert("url".into(), json!(tab.url));
        obj.insert(
            "canBack".into(),
            json!(runtime.is_some_and(|r| r.native_back && !r.virtual_history) || tab.cursor > 0),
        );
        obj.insert(
            "canForward".into(),
            json!(
                runtime.is_some_and(|r| r.native_forward && !r.virtual_history)
                    || tab.cursor + 1 < tab.entries.len()
            ),
        );
        obj.insert("loading".into(), json!(runtime.is_some_and(|r| r.loading)));
        obj.insert(
            "error".into(),
            json!(runtime.and_then(|r| r.error.as_ref())),
        );
        obj.insert(
            "bookmarked".into(),
            json!(s.library.bookmarks.iter().any(|b| b.url == bookmark_url)),
        );
        obj.insert("panel".into(), json!(s.panel));
        if include_bookmarks {
            obj.insert("bookmarks".into(), bookmarks);
        }
        if include_history {
            obj.insert("history".into(), history);
        }
        if include_downloads {
            obj.insert("downloads".into(), downloads);
            obj.insert(
                "downloadsFolder".into(),
                json!(self.download_directory().to_string_lossy()),
            );
        }
        if include_panels {
            obj.insert("panelPlugins".into(), panel_plugins);
        }
        obj.insert("message".into(), json!(s.message));
        obj.insert(
            "loadedTabs".into(),
            json!(s
                .views
                .values()
                .filter(|v| matches!(v.role, Role::Page(_)))
                .count()),
        );
        obj.insert(
            "liveTabBudget".into(),
            json!(self.settings.borrow().value.live_tab_budget),
        );
        Value::Object(obj)
    }

    pub(super) fn publish(&self) {
        if let Some(e) = self.extensions.borrow_mut().as_mut() {
            e.revision = e.revision.wrapping_add(1);
        }
        let targets: Vec<_> = self
            .extensions
            .borrow()
            .as_ref()
            .map(|e| {
                e.broker
                    .bindings
                    .iter()
                    .filter(|(_, b)| b.subscribed)
                    .map(|(id, _)| *id)
                    .collect()
            })
            .unwrap_or_default();
        for id in targets {
            let snapshot = self.plugin_snapshot(id);
            let unchanged = self
                .extensions
                .borrow()
                .as_ref()
                .and_then(|e| e.snapshots.get(&id))
                .is_some_and(|previous| {
                    let before = previous.as_object().unwrap();
                    let current = snapshot.as_object().unwrap();
                    before.len() == current.len()
                        && current
                            .iter()
                            .all(|(key, value)| key == "revision" || before.get(key) == Some(value))
                });
            if unchanged {
                continue;
            }
            let payload = json!({"protocolVersion":1,"event":"state.changed","data":&snapshot});
            let delivered = self
                .state
                .borrow()
                .views
                .get(&id)
                .is_some_and(|slot| slot.view.post(&payload.to_string()).is_ok());
            if delivered {
                if let Some(e) = self.extensions.borrow_mut().as_mut() {
                    e.snapshots.insert(id, snapshot);
                }
            }
        }
        self.publish_manager();
        let s = self.state.borrow();
        let Some(tab) = s.session.tabs.iter().find(|t| t.id == s.session.active) else {
            return;
        };
        let actual = s
            .tabs
            .get(&tab.id)
            .map(|r| r.actual_url.as_str())
            .filter(|url| !url.is_empty())
            .unwrap_or(NEW_TAB);
        if let Some(edit) = s.recovery_text {
            set_text(
                edit,
                &format!(
                    "当前标签：{}\r\n真实地址：{}\r\n打开标签：{}；已加载网页：{}\r\n界面恢复次数：{}\r\nWebView2：{}\r\nF12 恢复会切换回内置默认界面，保留网页及会话。",
                    tab.title,
                    actual,
                    s.session.tabs.len(),
                    s.views.values().filter(|v| matches!(v.role, Role::Page(_))).count(),
                    s.recoveries,
                    self.runtime
                ),
            );
        }
    }
}
