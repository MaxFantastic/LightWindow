use super::*;
use engine_webview2::{MenuCommand, SelectionInvocation};
use plugin_host::{CommandContext, Record, SELECTION_NOTES};
use serde_json::Value;

const DELIVERY_WINDOW: Duration = Duration::from_secs(10);
const SELECTION_BYTES: usize = 8192;

struct Document {
    view: u64,
    generation: u64,
    source: String,
}

pub(super) struct Delivery {
    pub panel: u64,
    pub plugin: String,
    id: String,
    document: Document,
    text: String,
    created: Instant,
}

fn can_receive(record: &Record) -> bool {
    record.enabled
        && record
            .manifest
            .permissions
            .required
            .is_subset(&record.grants)
}

impl App {
    pub(super) fn selection_menu_commands(&self) -> Vec<MenuCommand> {
        let extensions = self.extensions.borrow();
        let Some(ext) = extensions.as_ref() else {
            return Vec::new();
        };
        ext.registry
            .records
            .values()
            .filter(|row| can_receive(row))
            .flat_map(|row| {
                row.manifest.commands.iter().map(|command| MenuCommand {
                    plugin: row.manifest.id.clone(),
                    id: command.id.clone(),
                    title: if row.manifest.id == SELECTION_NOTES {
                        command.title.clone()
                    } else {
                        format!("{} · {}", command.title, row.manifest.name)
                    },
                })
            })
            .take(8)
            .collect()
    }

    fn current_document(&self, document: &Document) -> bool {
        let state = self.state.borrow();
        let active = state.session.active;
        state
            .tabs
            .get(&active)
            .is_some_and(|tab| tab.view == Some(document.view) && !tab.loading)
            && state.views.get(&document.view).is_some_and(|slot| {
                slot.role == Role::Page(active)
                    && slot
                        .view
                        .matches_document(document.generation, &document.source)
            })
    }

    fn selection_recipient(&self, plugin: &str, id: &str) -> Option<String> {
        let extensions = self.extensions.borrow();
        let row = extensions.as_ref()?.registry.records.get(plugin)?;
        (can_receive(row)
            && row.grants.contains("page.selection.read")
            && row.manifest.commands.iter().any(|command| {
                command.id == id && command.context == CommandContext::PageSelection
            }))
        .then(|| row.manifest.name.clone())
    }

    pub(super) fn selection_command(self: &Rc<Self>, view: u64, invocation: SelectionInvocation) {
        let document = Document {
            view,
            generation: invocation.generation,
            source: invocation.source,
        };
        let result = self.run_selection_command(invocation.command, document, || {
            text(|out| unsafe { invocation.target.SelectionText(out) })
                .map_err(|error| error.to_string())
        });
        if let Err(error) = result {
            self.fail(&error);
        }
    }

    fn run_selection_command(
        self: &Rc<Self>,
        command: MenuCommand,
        document: Document,
        read: impl FnOnce() -> std::result::Result<String, String>,
    ) -> std::result::Result<(), String> {
        let site = origin(&document.source);
        if self.private
            || !(site.starts_with("https://") || site.starts_with("http://"))
            || !self.current_document(&document)
        {
            return Err("选区所在网页已变化或不支持读取".into());
        }
        let name = self
            .selection_recipient(&command.plugin, &command.id)
            .ok_or("该插件命令已停用")?;
        if self
            .extensions
            .borrow()
            .as_ref()
            .is_some_and(|ext| ext.command.is_some())
        {
            return Err("上一条插件命令正在处理，请稍后再试".into());
        }
        let message = format!(
            "网站：{site}\r\n接收插件：{name} ({})\r\n\r\n允许插件读取这次选中的网页文字？下次使用会再次询问。",
            command.plugin
        );
        let accepted = crate::dialogs::show(
            Some(self.hwnd),
            self.dark.get(),
            crate::dialogs::Options {
                title: "允许读取这次选区？",
                message: &message,
                accept: "仅此一次",
                cancel: Some("拒绝"),
                input: None,
            },
        )
        .accepted;
        self.journal.record(
            "selection_consent",
            json!({"plugin":command.plugin,"command":command.id,"accepted":accepted}),
        );
        if !accepted {
            return Ok(());
        }
        if !self.current_document(&document)
            || self
                .selection_recipient(&command.plugin, &command.id)
                .is_none()
        {
            return Err("网页或插件状态已变化，请重新选择文字".into());
        }
        let selected = read()?;
        if !self.current_document(&document) || selected.trim().is_empty() {
            return Err("选区已失效，请重新选择文字".into());
        }
        if selected.len() > SELECTION_BYTES {
            return Err("这次选区超过 8 KiB，请缩小选区后重试".into());
        }
        self.show_plugin_panel(&command.plugin)?;
        let panel = {
            let state = self.state.borrow();
            state
                .views
                .iter()
                .find(|(_, slot)| slot.role == Role::Library)
                .map(|(&id, _)| id)
                .or_else(|| {
                    state
                        .pending
                        .iter()
                        .find(|(_, role)| **role == Role::Library)
                        .map(|(&id, _)| id)
                })
                .ok_or("无法启动接收选区的插件面板")?
        };
        self.extensions.borrow_mut().as_mut().unwrap().command = Some(Delivery {
            panel,
            plugin: command.plugin,
            id: command.id,
            document,
            text: selected,
            created: Instant::now(),
        });
        unsafe {
            SetTimer(Some(self.hwnd), PLUGIN_TIMER, 100, None);
        }
        self.notify_selection_command(panel);
        Ok(())
    }

    pub(super) fn notify_selection_command(&self, view: u64) {
        let pending = self.extensions.borrow().as_ref().is_some_and(|ext| {
            ext.command
                .as_ref()
                .is_some_and(|command| command.panel == view)
        });
        if pending {
            if let Some(slot) = self.state.borrow().views.get(&view) {
                let _ = slot
                    .view
                    .post(r#"{"protocolVersion":1,"event":"commands.available","data":{}}"#);
            }
        }
    }

    pub(super) fn take_selection_command(&self, view: u64, plugin: &str) -> Value {
        let command = {
            let mut extensions = self.extensions.borrow_mut();
            let ext = extensions.as_mut().unwrap();
            if !ext
                .command
                .as_ref()
                .is_some_and(|command| command.panel == view && command.plugin == plugin)
            {
                return Value::Null;
            }
            ext.command.take().unwrap()
        };
        if command.created.elapsed() >= DELIVERY_WINDOW
            || !self.current_document(&command.document)
            || self.selection_recipient(plugin, &command.id).is_none()
            || self.active_surface().as_deref() != Some(&format!("plugin:{plugin}"))
            || self.sidebar_closing()
        {
            return Value::Null;
        }
        self.journal.record(
            "selection_delivered",
            json!({"plugin":plugin,"command":command.id}),
        );
        json!({"id":command.id,"selection":command.text})
    }

    pub(super) fn expire_selection_command(&self) {
        if let Some(ext) = self.extensions.borrow_mut().as_mut() {
            if ext
                .command
                .as_ref()
                .is_some_and(|command| command.created.elapsed() >= DELIVERY_WINDOW)
            {
                ext.command = None;
            }
        }
    }

    #[cfg(test)]
    pub(super) fn test_selection_command(
        self: &Rc<Self>,
        view: u64,
        stale: bool,
        read: impl FnOnce() -> std::result::Result<String, String>,
    ) -> std::result::Result<(), String> {
        self.test_selection_command_for(SELECTION_NOTES, view, stale, read)
    }
    #[cfg(test)]
    pub(super) fn test_selection_command_for(
        self: &Rc<Self>,
        plugin: &str,
        view: u64,
        stale: bool,
        read: impl FnOnce() -> std::result::Result<String, String>,
    ) -> std::result::Result<(), String> {
        let document = {
            let state = self.state.borrow();
            let generation = state.views[&view].view.document_generation();
            Document {
                view,
                generation: if stale {
                    generation.wrapping_sub(1)
                } else {
                    generation
                },
                source: state.tabs[&state.session.active].actual_url.clone(),
            }
        };
        let command = self
            .selection_menu_commands()
            .into_iter()
            .find(|command| command.plugin == plugin)
            .unwrap();
        self.run_selection_command(command, document, read)
    }
}
