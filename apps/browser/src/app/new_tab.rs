use super::*;
impl App {
    pub(super) fn defers_blank_page(&self) -> bool {
        self.provides_new_tab()
            || self.extensions.borrow().as_ref().is_some_and(|e| {
                e.active.is_none()
                    && e.registry
                        .records
                        .get(&e.registry.active_shell)
                        .is_some_and(|r| r.enabled && r.manifest.new_tab_page)
            })
    }
    pub(super) fn new_tab_visible(&self) -> bool {
        let s = self.state.borrow();
        self.provides_new_tab()
            && s.session
                .tabs
                .iter()
                .any(|t| t.id == s.session.active && t.url == NEW_TAB)
    }
    pub(super) fn sync_new_tab_views(&self) {
        if !self.provides_new_tab() {
            return;
        }
        let removed = {
            let mut s = self.state.borrow_mut();
            let blanks: Vec<_> = s
                .session
                .tabs
                .iter()
                .filter(|t| t.url == NEW_TAB && t.entries.len() == 1)
                .map(|t| t.id)
                .collect();
            let mut removed = Vec::new();
            for id in blanks {
                s.pending.retain(|_, role| *role != Role::Page(id));
                if let Some(view) = s
                    .tabs
                    .get_mut(&id)
                    .and_then(|t| t.view.take())
                    .and_then(|v| s.views.remove(&v))
                {
                    removed.push(view);
                }
            }
            removed
        };
        drop(removed);
    }
    pub(super) fn navigate_to(
        self: &Rc<Self>,
        url: String,
        traversal: Option<usize>,
    ) -> Result<()> {
        {
            let mut s = self.state.borrow_mut();
            let id = s.session.active;
            let tab = s.tabs.get_mut(&id).unwrap();
            tab.traverse = traversal;
            if let Some(slot) = tab.view.and_then(|v| s.views.get(&v)) {
                return slot.view.navigate(&url);
            }
            s.pending.retain(|_, role| *role != Role::Page(id));
            if let Some(record) = s.session.tabs.iter_mut().find(|t| t.id == id) {
                record.commit(url.clone(), traversal);
                record.title = if url == NEW_TAB {
                    "新标签页".into()
                } else {
                    url.clone()
                };
            }
            let tab = s.tabs.get_mut(&id).unwrap();
            if url == NEW_TAB {
                tab.favicon = None;
                tab.audible = false;
                tab.muted = false;
            }
            tab.actual_url = url;
            tab.virtual_history = true;
            tab.traverse = None;
            tab.focus_on_create = tab.actual_url != NEW_TAB;
            tab.loading = tab.focus_on_create;
            tab.error = None;
        }
        let id = self.state.borrow().session.active;
        self.ensure_page(id)?;
        self.resize();
        self.checkpoint();
        self.publish();
        Ok(())
    }
}
