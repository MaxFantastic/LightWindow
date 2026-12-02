use super::*;
use plugin_host::{TabLayout, BUILTIN, HORIZONTAL_TAB_BAR, VERTICAL_TAB_BAR};
use serde_json::Value;
use windows::core::Interface;

impl App {
    pub(super) fn vertical_tabs_enabled(&self) -> bool {
        self.tab_bar_plugin()
            .is_some_and(|(_, layout)| layout == TabLayout::Vertical)
    }
    pub(super) fn tab_bar_plugin(&self) -> Option<(String, TabLayout)> {
        let extensions = self.extensions.borrow();
        let ext = extensions.as_ref()?;
        let shell = ext
            .active
            .and_then(|v| ext.broker.bindings.get(&v).map(|b| b.plugin.as_str()))
            .unwrap_or(&ext.registry.active_shell);
        let id = &ext.registry.active_tab_bar;
        if shell == BUILTIN {
            ext.registry
                .tab_layout(id)
                .map(|layout| (id.clone(), layout))
        } else {
            None
        }
    }
    pub(super) fn set_vertical_tabs(&self, enabled: bool) -> std::result::Result<Value, String> {
        self.select_tab_bar(if enabled {
            VERTICAL_TAB_BAR
        } else {
            HORIZONTAL_TAB_BAR
        })?;
        Ok(self.host_settings())
    }
    pub(super) fn select_tab_bar(&self, id: &str) -> std::result::Result<(), String> {
        if self.tab_bar_plugin().is_none() {
            return Err("请先应用 LightWindow 默认界面，再切换标签栏".into());
        }
        self.extensions
            .borrow_mut()
            .as_mut()
            .unwrap()
            .registry
            .select_tab_bar(id)?;
        self.apply_tab_bar_layout();
        self.journal.record(
            "tab_bar_changed",
            json!({"id":id,"pageViewsPreserved":true}),
        );
        Ok(())
    }
    pub(super) fn apply_tab_bar_layout(&self) {
        self.finish_sidebar_drag(true);
        let closing = self.sidebar_closing();
        self.sidebar_motion.borrow_mut().take();
        let _ = unsafe { KillTimer(Some(self.hwnd), SIDEBAR_TIMER) };
        if closing {
            self.close_library_now();
        }
        self.resize();
        self.publish();
    }
    pub(super) fn open_browser_tool(&self, tool: &str) -> std::result::Result<(), String> {
        let (web, role) = {
            let s = self.state.borrow();
            let page = s
                .tabs
                .get(&s.session.active)
                .and_then(|t| t.view)
                .and_then(|v| s.views.get(&v));
            let target = if tool == "task_manager" {
                page.or_else(|| s.views.values().find(|v| matches!(v.role, Role::Page(_))))
                    .or_else(|| self.active_shell_view().and_then(|id| s.views.get(&id)))
            } else {
                page.filter(|_| !self.new_tab_visible())
            };
            let slot = target.ok_or("请先打开一个网页，再使用开发者工具。")?;
            (slot.view.web.clone(), slot.role)
        };
        unsafe {
            match tool {
                "task_manager" => web
                    .cast::<ICoreWebView2_6>()
                    .and_then(|v| v.OpenTaskManagerWindow()),
                "devtools" => web.OpenDevToolsWindow(),
                _ => return Err("未知工具".into()),
            }
        }
        .map_err(|e| format!("无法打开工具：{e}"))?;
        self.journal.record(
            "browser_tool_opened",
            json!({"tool":tool,"target":format!("{role:?}")}),
        );
        Ok(())
    }
}
