use super::*;
use serde_json::json;

const ZOOM_LEVELS: &[u32] = &[50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200];

impl App {
    pub(super) fn ensure_page(self: &Rc<Self>, id: u64) -> Result<()> {
        if self.defers_blank_page()
            && self
                .state
                .borrow()
                .session
                .tabs
                .iter()
                .any(|t| t.id == id && t.url == NEW_TAB)
        {
            return Ok(());
        }
        let s = self.state.borrow();
        if s.env_web.is_none()
            || !s.tabs.contains_key(&id)
            || s.tabs[&id].view.is_some()
            || s.pending.values().any(|r| *r == Role::Page(id))
        {
            return Ok(());
        }
        drop(s);
        self.create(Role::Page(id))
    }

    pub(super) fn activate(self: &Rc<Self>, id: u64) -> Result<()> {
        let old = {
            let mut s = self.state.borrow_mut();
            if !s.tabs.contains_key(&id) {
                return Ok(());
            }
            let old = s.session.active;
            if old != id {
                s.pending.retain(|_, r| *r != Role::Page(old));
            }
            s.session.active = id;
            s.clock += 1;
            let tick = s.clock;
            if let Some(t) = s.tabs.get_mut(&id) {
                t.last_use = tick;
            }
            old
        };
        if old != id {
            self.probe_background_tab(old);
        }
        self.ensure_page(id)?;
        self.resize();
        self.focus_role(Role::Page(id));
        self.checkpoint();
        Ok(())
    }

    pub(super) fn probe_background_tab(&self, tab: u64) {
        let (view, generation) = {
            let mut state = self.state.borrow_mut();
            if state.session.active == tab {
                return;
            }
            let Some(runtime) = state.tabs.get_mut(&tab) else {
                return;
            };
            let Some(view) = runtime.view else {
                return;
            };
            // Keep the view until the asynchronous check of its current page completes.
            runtime.protected = true;
            runtime.cache_probe = runtime.cache_probe.wrapping_add(1);
            (view, runtime.cache_probe)
        };
        if let Some(slot) = self.state.borrow().views.get(&view) {
            let _ = slot
                .view
                .evaluate(PROTECTION, &format!("cache_protection:{generation}"));
        }
    }

    pub(super) fn new_tab(self: &Rc<Self>, url: String) -> Result<()> {
        let id = {
            let mut s = self.state.borrow_mut();
            if s.session.tabs.len() >= MAX_TABS {
                s.message = "标签数量已达到上限".into();
                return Ok(());
            }
            let id = s.session.next_id;
            s.session.next_id += 1;
            s.session.tabs.push(TabRecord::new(id, url));
            s.tabs.insert(id, TabState::default());
            id
        };
        self.activate(id)?;
        self.journal.record("tab_created", json!({"tabId":id}));
        Ok(())
    }

    pub(super) fn close_tab(self: &Rc<Self>, id: u64) -> Result<()> {
        let s = self.state.borrow();
        let view = s
            .tabs
            .get(&id)
            .and_then(|t| t.view)
            .and_then(|v| s.views.get(&v));
        let blank = s
            .session
            .tabs
            .iter()
            .find(|t| t.id == id)
            .is_none_or(|t| t.url == NEW_TAB);
        if let Some(v) = view.filter(|_| !blank) {
            v.view.evaluate(PROTECTION, "close_check")?;
            return Ok(());
        }
        drop(s);
        self.close_tab_now(id)
    }

    pub(super) fn close_tab_now(self: &Rc<Self>, id: u64) -> Result<()> {
        let (old, next) = {
            let mut s = self.state.borrow_mut();
            let Some(index) = s.session.tabs.iter().position(|t| t.id == id) else {
                return Ok(());
            };
            let t = s.session.tabs.remove(index);
            s.session.closed.insert(0, t);
            s.session.closed.truncate(10);
            let view = s
                .tabs
                .remove(&id)
                .and_then(|t| t.view)
                .and_then(|v| s.views.remove(&v));
            s.pending.retain(|_, r| *r != Role::Page(id));
            if s.session.tabs.is_empty() {
                let n = s.session.next_id;
                s.session.next_id += 1;
                s.session.tabs.push(TabRecord::new(n, NEW_TAB.into()));
                s.tabs.insert(n, TabState::default());
            }
            if s.session.active == id {
                s.session.active = s.session.tabs[index.min(s.session.tabs.len() - 1)].id;
            }
            (view, s.session.active)
        };
        drop(old);
        self.activate(next)?;
        self.checkpoint();
        self.journal.record("tab_closed", json!({"tabId":id}));
        Ok(())
    }

    pub(super) fn reopen(self: &Rc<Self>) -> Result<()> {
        if self.state.borrow().session.tabs.len() >= MAX_TABS {
            self.fail("打开的标签已达上限，请先关闭一些标签");
            return Ok(());
        }
        let tab = { self.state.borrow_mut().session.closed.first().cloned() };
        if let Some(mut t) = tab {
            let id = {
                let mut s = self.state.borrow_mut();
                s.session.closed.remove(0);
                t.id = s.session.next_id;
                s.session.next_id += 1;
                let id = t.id;
                s.session.insert_tab(t);
                s.tabs.insert(id, TabState::default());
                id
            };
            self.activate(id)?;
        }
        Ok(())
    }

    pub(super) fn trim_cache(&self) {
        loop {
            let candidate = {
                let s = self.state.borrow();
                let count = s
                    .views
                    .values()
                    .filter(|v| matches!(v.role, Role::Page(_)))
                    .count();
                if count <= self.settings.borrow().value.live_tab_budget {
                    return;
                }
                s.tabs
                    .iter()
                    .filter(|(id, t)| {
                        **id != s.session.active
                            && t.view.is_some()
                            && !t.protected
                            && !t.loading
                            && !s.operations.iter().any(|(d, (owner, _))| {
                                owner == *id
                                    && s.library.downloads.iter().any(|v| {
                                        v.id == *d
                                            && matches!(v.status.as_str(), "running" | "paused")
                                    })
                            })
                    })
                    .min_by_key(|(_, t)| t.last_use)
                    .map(|(id, _)| *id)
            };
            let Some(tab) = candidate else {
                return;
            };
            let old = {
                let mut s = self.state.borrow_mut();
                let id = s.tabs.get_mut(&tab).and_then(|t| t.view.take());
                id.and_then(|i| s.views.remove(&i))
            };
            drop(old);
            self.journal.record("tab_unloaded", json!({"tabId":tab}));
        }
    }

    pub(super) fn navigate(self: &Rc<Self>, input: &str) {
        match address_url(input) {
            Ok(url) => {
                if let Err(error) = self.navigate_to(url, None) {
                    self.fail(&error.to_string());
                }
            }
            Err(e) => self.fail(e),
        }
    }

    pub(super) fn traverse(self: &Rc<Self>, back: bool) -> Result<()> {
        let mut s = self.state.borrow_mut();
        let id = s.session.active;
        let Some(record) = s.session.tabs.iter().find(|t| t.id == id) else {
            return Ok(());
        };
        let target = if back {
            record.cursor.checked_sub(1)
        } else {
            (record.cursor + 1 < record.entries.len()).then_some(record.cursor + 1)
        };
        let fallback = target.map(|i| (i, record.entries[i].clone()));
        let t = s.tabs.get_mut(&id).unwrap();
        let native = !t.virtual_history
            && if back {
                t.native_back
            } else {
                t.native_forward
            };
        if let Some((index, _)) = &fallback {
            t.traverse = Some(*index);
        }
        let view = t.view;
        if let Some(v) = view.and_then(|i| s.views.get(&i)) {
            if native {
                if back {
                    v.view.back()?;
                } else {
                    v.view.forward()?;
                }
            } else if let Some((_, url)) = fallback {
                v.view.navigate(&url)?;
            }
        } else if let Some((index, url)) = fallback {
            drop(s);
            self.navigate_to(url, Some(index))?;
        }
        Ok(())
    }

    pub(super) fn page_action(&self, stop: bool) -> Result<()> {
        let s = self.state.borrow();
        if let Some(v) = s
            .tabs
            .get(&s.session.active)
            .and_then(|t| t.view)
            .and_then(|v| s.views.get(&v))
        {
            if stop {
                v.view.stop()?;
            } else {
                v.view.reload()?;
            }
        }
        Ok(())
    }

    pub(super) fn duplicate_tab(self: &Rc<Self>, id: u64) -> Result<()> {
        let url = self
            .state
            .borrow()
            .session
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.url.clone());
        if let Some(url) = url {
            let resolved = if url == NEW_TAB || navigation_url(&url).is_ok() {
                url
            } else {
                NEW_TAB.into()
            };
            self.new_tab(resolved)?;
        }
        Ok(())
    }

    pub(super) fn close_other_tabs(self: &Rc<Self>, keep_id: u64) -> Result<()> {
        let targets: Vec<u64> = {
            let s = self.state.borrow();
            if !s.session.tabs.iter().any(|t| t.id == keep_id) {
                return Ok(());
            }
            s.session
                .tabs
                .iter()
                .filter(|t| t.id != keep_id && !t.pinned)
                .map(|t| t.id)
                .collect()
        };
        if targets.is_empty() {
            return Ok(());
        }
        let active_kept = {
            let mut s = self.state.borrow_mut();
            let mut removed_views = Vec::new();
            for id in &targets {
                if let Some(idx) = s.session.tabs.iter().position(|t| t.id == *id) {
                    let removed = s.session.tabs.remove(idx);
                    s.session.closed.insert(0, removed);
                    s.session.closed.truncate(10);
                }
                if let Some(view) = s
                    .tabs
                    .remove(id)
                    .and_then(|t| t.view)
                    .and_then(|v| s.views.remove(&v))
                {
                    removed_views.push(view);
                }
                s.pending.retain(|_, r| *r != Role::Page(*id));
            }
            if !s.session.tabs.iter().any(|t| t.id == s.session.active) {
                s.session.active = keep_id;
            }
            let active = s.session.active;
            drop(s);
            drop(removed_views);
            active
        };
        self.activate(active_kept)?;
        self.checkpoint();
        Ok(())
    }

    pub(super) fn close_tabs_right(self: &Rc<Self>, id: u64) -> Result<()> {
        let targets: Vec<u64> = {
            let s = self.state.borrow();
            let Some(pos) = s.session.tabs.iter().position(|t| t.id == id) else {
                return Ok(());
            };
            s.session.tabs[pos + 1..]
                .iter()
                .filter(|t| !t.pinned)
                .map(|t| t.id)
                .collect()
        };
        if targets.is_empty() {
            return Ok(());
        }
        let active_next = {
            let mut s = self.state.borrow_mut();
            let mut removed_views = Vec::new();
            for target in &targets {
                if let Some(idx) = s.session.tabs.iter().position(|t| t.id == *target) {
                    let removed = s.session.tabs.remove(idx);
                    s.session.closed.insert(0, removed);
                    s.session.closed.truncate(10);
                }
                if let Some(view) = s
                    .tabs
                    .remove(target)
                    .and_then(|t| t.view)
                    .and_then(|v| s.views.remove(&v))
                {
                    removed_views.push(view);
                }
                s.pending.retain(|_, r| *r != Role::Page(*target));
            }
            if !s.session.tabs.iter().any(|t| t.id == s.session.active) {
                s.session.active = id;
            }
            let active = s.session.active;
            drop(s);
            drop(removed_views);
            active
        };
        self.activate(active_next)?;
        self.checkpoint();
        Ok(())
    }

    pub(super) fn set_tab_muted(&self, id: u64, muted: bool) -> Result<()> {
        let view_id = {
            let mut s = self.state.borrow_mut();
            let Some(t) = s.tabs.get_mut(&id) else {
                return Ok(());
            };
            t.muted = muted;
            t.view
        };
        if let Some(vid) = view_id {
            if let Some(slot) = self.state.borrow().views.get(&vid) {
                slot.view.set_muted(muted)?;
            }
        }
        self.publish();
        Ok(())
    }

    pub(super) fn select_tab_index(self: &Rc<Self>, index: usize, last: bool) -> Result<()> {
        let id = {
            let s = self.state.borrow();
            if s.session.tabs.is_empty() {
                return Ok(());
            }
            if last {
                s.session.tabs.last().map(|t| t.id)
            } else {
                s.session.tabs.get(index).map(|t| t.id)
            }
        };
        if let Some(id) = id {
            self.activate(id)?;
        }
        Ok(())
    }

    pub(super) fn step_zoom(&self, delta: i32) {
        let current = self.settings.borrow().value.zoom_percent;
        let next = if delta == 0 {
            100
        } else {
            let idx = ZOOM_LEVELS.iter().position(|&z| z == current).unwrap_or(5);
            let target = (idx as i32 + delta).clamp(0, (ZOOM_LEVELS.len() - 1) as i32) as usize;
            ZOOM_LEVELS[target]
        };
        if next != current {
            let _ = self.update_host_settings(json!({"zoomPercent": next}));
        }
    }

    pub(super) fn show_tab_menu(self: &Rc<Self>, id: u64) -> Result<()> {
        let info = {
            let s = self.state.borrow();
            let Some(pos) = s.session.tabs.iter().position(|t| t.id == id) else {
                return Ok(());
            };
            let tab = &s.session.tabs[pos];
            let muted = s.tabs.get(&id).is_some_and(|t| t.muted);
            let has_others = s.session.tabs.iter().any(|t| t.id != id && !t.pinned);
            let has_right = s.session.tabs[pos + 1..].iter().any(|t| !t.pinned);
            (tab.pinned, muted, has_others, has_right)
        };
        let (pinned, muted, has_others, has_right) = info;
        let _guard = match crate::dialogs::ModalGuard::enter() {
            Some(g) => g,
            None => return Ok(()),
        };
        const CMD_DUPLICATE: usize = 1;
        const CMD_PIN: usize = 2;
        const CMD_MUTE: usize = 3;
        const CMD_CLOSE_OTHERS: usize = 4;
        const CMD_CLOSE_RIGHT: usize = 5;
        const CMD_CLOSE: usize = 6;
        let choice = unsafe {
            let menu = CreatePopupMenu()?;
            struct MenuGuard(HMENU);
            impl Drop for MenuGuard {
                fn drop(&mut self) {
                    let _ = unsafe { DestroyMenu(self.0) };
                }
            }
            let _menu_guard = MenuGuard(menu);
            let append = |flag: MENU_ITEM_FLAGS, cid: usize, text: &str| -> Result<()> {
                let w: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
                AppendMenuW(menu, flag, cid, PCWSTR(w.as_ptr()))
            };
            append(MF_STRING, CMD_DUPLICATE, "复制标签页")?;
            append(
                MF_STRING
                    | if pinned {
                        MF_CHECKED
                    } else {
                        MENU_ITEM_FLAGS(0)
                    },
                CMD_PIN,
                if pinned {
                    "取消固定标签页"
                } else {
                    "固定标签页"
                },
            )?;
            append(
                MF_STRING
                    | if muted {
                        MF_CHECKED
                    } else {
                        MENU_ITEM_FLAGS(0)
                    },
                CMD_MUTE,
                if muted {
                    "取消标签页静音"
                } else {
                    "静音标签页"
                },
            )?;
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            append(
                MF_STRING
                    | if has_others {
                        MENU_ITEM_FLAGS(0)
                    } else {
                        MF_GRAYED
                    },
                CMD_CLOSE_OTHERS,
                "关闭其他标签页",
            )?;
            append(
                MF_STRING
                    | if has_right {
                        MENU_ITEM_FLAGS(0)
                    } else {
                        MF_GRAYED
                    },
                CMD_CLOSE_RIGHT,
                "关闭右侧标签页",
            )?;
            append(MF_STRING, CMD_CLOSE, "关闭标签页")?;
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                self.hwnd,
                None,
            )
            .0 as usize
        };
        drop(_guard);
        match choice {
            CMD_DUPLICATE => self.duplicate_tab(id)?,
            CMD_PIN => {
                let changed = self.state.borrow_mut().session.set_tab_pinned(id, !pinned);
                if changed {
                    self.checkpoint();
                    self.publish();
                }
            }
            CMD_MUTE => self.set_tab_muted(id, !muted)?,
            CMD_CLOSE_OTHERS => self.close_other_tabs(id)?,
            CMD_CLOSE_RIGHT => self.close_tabs_right(id)?,
            CMD_CLOSE => self.close_tab(id)?,
            _ => {}
        }
        Ok(())
    }
}
