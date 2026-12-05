use super::*;
use crate::server::{builtin_package, builtin_selection_notes, builtin_tab_bars, AssetServer};
use plugin_host::{Broker, Package, Record, Registry, Request, RpcError, BUILTIN, SELECTION_NOTES};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, PartialEq)]
enum Surface {
    Library,
    Manager,
    Panel(String),
}
enum Work {
    Installed(std::result::Result<Record, String>),
    Loaded {
        view: u64,
        result: std::result::Result<Package, String>,
    },
    AsyncRpc {
        view: u64,
        request_id: String,
        result: std::result::Result<Value, RpcError>,
    },
}
pub(super) struct Extensions {
    pub registry: Registry,
    pub broker: Broker,
    builtin: Package,
    notes: Package,
    servers: HashMap<u64, AssetServer>,
    loads: HashMap<u64, String>,
    pub active: Option<u64>,
    candidate: Option<(u64, String, Instant)>,
    surface: Surface,
    rx: Receiver<Work>,
    tx: mpsc::Sender<Work>,
    installing: bool,
    pub revision: u64,
    pub(super) snapshots: HashMap<u64, Value>,
    pub warning: String,
    confirming: bool,
    pub(super) command: Option<commands::Delivery>,
}
impl Extensions {
    pub fn open(root: &Path, legacy_vertical: bool) -> std::result::Result<Self, String> {
        let builtin = builtin_package();
        let notes = builtin_selection_notes();
        let [horizontal, vertical] = builtin_tab_bars();
        let components = [horizontal, vertical, notes.clone()];
        let open = || Registry::open_with_components(root, &builtin, &components, legacy_vertical);
        let (registry, warning) = match open() {
            Ok(registry) => (registry, String::new()),
            Err(error) if root.join("state.json").exists() => {
                let backup = root.join(format!("state.corrupt-{}.json", data::now()));
                std::fs::rename(root.join("state.json"), &backup).map_err(|e| e.to_string())?;
                (
                    open()?,
                    format!("插件配置无效，已保留备份并恢复默认界面：{error}"),
                )
            }
            Err(error) => return Err(error),
        };
        let (tx, rx) = mpsc::channel();
        Ok(Self {
            registry,
            broker: Broker::default(),
            builtin,
            notes,
            servers: HashMap::new(),
            loads: HashMap::new(),
            active: None,
            candidate: None,
            surface: Surface::Library,
            rx,
            tx,
            installing: false,
            revision: 0,
            snapshots: HashMap::new(),
            warning,
            confirming: false,
            command: None,
        })
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Management {
    Ready,
    Install {
        path: String,
    },
    PickFolder,
    PickZip,
    Enable {
        id: String,
    },
    Disable {
        id: String,
    },
    Select {
        id: String,
    },
    SelectTabBar {
        id: String,
    },
    Open {
        id: String,
    },
    Pin {
        id: String,
        pinned: bool,
    },
    Revoke {
        id: String,
        permission: String,
    },
    Remove {
        id: String,
        #[serde(default)]
        purge_data: bool,
    },
    Close,
}
impl App {
    pub(super) fn active_shell_view(&self) -> Option<u64> {
        self.extensions.borrow().as_ref().and_then(|e| e.active)
    }
    pub(super) fn has_activity_bar(&self) -> bool {
        let ext = self.extensions.borrow();
        let Some(e) = ext.as_ref() else {
            return false;
        };
        let id = e
            .active
            .and_then(|v| e.broker.bindings.get(&v))
            .map(|b| b.plugin.as_str())
            .unwrap_or(&e.registry.active_shell);
        e.registry
            .records
            .get(id)
            .is_some_and(|r| r.manifest.chrome_layout == "activity-bar")
    }
    pub(super) fn provides_new_tab(&self) -> bool {
        let ext = self.extensions.borrow();
        ext.as_ref()
            .and_then(|e| {
                e.active
                    .and_then(|view| e.broker.bindings.get(&view))
                    .and_then(|b| e.registry.records.get(&b.plugin))
            })
            .is_some_and(|r| r.enabled && r.manifest.new_tab_page)
    }
    pub(super) fn active_surface(&self) -> Option<String> {
        let s = self.state.borrow();
        s.sidebar?;
        self.extensions.borrow().as_ref().map(|e| match &e.surface {
            Surface::Library => s.panel.clone(),
            Surface::Manager => "plugins".into(),
            Surface::Panel(id) => format!("plugin:{id}"),
        })
    }
    pub(super) fn post_rpc(
        &self,
        view: u64,
        request: &str,
        result: std::result::Result<Value, RpcError>,
    ) {
        let payload = match result {
            Ok(value) => json!({"protocolVersion":1,"requestId":request,"ok":true,"result":value}),
            Err(error) => {
                self.journal.record(
                    "plugin_rpc_rejected",
                    json!({"viewId":view,"code":error.code,"message":error.message}),
                );
                json!({"protocolVersion":1,"requestId":request,"ok":false,"error":error})
            }
        };
        if let Some(slot) = self.state.borrow().views.get(&view) {
            let _ = slot.view.post(&payload.to_string());
        }
    }
    pub(super) fn extension_message(self: &Rc<Self>, view: u64, source: &str, raw: &str) {
        let bound = self
            .extensions
            .borrow()
            .as_ref()
            .is_some_and(|e| e.broker.bindings.contains_key(&view));
        if !bound {
            let valid = self.state.borrow().views.get(&view).is_some_and(|s| {
                s.role == Role::Library && s.view.expected_source.as_deref() == Some(source)
            }) && source == format!("{}/?mode=plugins", self.servers.ui);
            if valid && raw.len() < 16384 {
                let result = serde_json::from_str::<Management>(raw)
                    .map_err(|e| e.to_string())
                    .and_then(|cmd| self.management(cmd));
                if let Err(error) = result {
                    self.fail(&error);
                }
                self.publish_manager();
            } else {
                self.journal
                    .record("bridge_rejected", json!({"reason":"unbound","viewId":view}));
            }
            return;
        }
        let authorization = {
            let mut ext = self.extensions.borrow_mut();
            let ext = ext.as_mut().unwrap();
            ext.broker.authorize(&ext.registry, view, source, raw)
        };
        let request = match authorization {
            Ok(r) => r,
            Err(error) => {
                let request = serde_json::from_str::<Value>(raw)
                    .ok()
                    .and_then(|v| v["requestId"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                self.post_rpc(view, &request, Err(error));
                return;
            }
        };
        if request.method.starts_with("storage.documents.") {
            if let Err(error) = self.document_request(view, &request) {
                self.post_rpc(view, &request.request_id, Err(error));
            }
            return;
        }
        if request.method == "host.privacy.clearSiteData" {
            let id = self.extensions.borrow().as_ref().unwrap().broker.bindings[&view]
                .plugin
                .clone();
            let allowed = id == BUILTIN && {
                let s = self.state.borrow();
                matches!(s.panel.as_str(), "settings" | "command")
                    && s.views.get(&view).is_some_and(|v| v.role == Role::Library)
            };
            if !allowed {
                self.post_rpc(
                    view,
                    &request.request_id,
                    Err(RpcError::new(
                        "E_PERMISSION",
                        "请从设置或命令面板清除网站数据",
                    )),
                );
                return;
            }
            self.clear_site_data(view, request.request_id);
            return;
        }
        if request.method == "host.app.checkUpdates" {
            let id = self.extensions.borrow().as_ref().unwrap().broker.bindings[&view]
                .plugin
                .clone();
            let allowed = id == BUILTIN && {
                let s = self.state.borrow();
                s.panel == "settings" && s.views.get(&view).is_some_and(|v| v.role == Role::Library)
            };
            if !allowed {
                self.post_rpc(
                    view,
                    &request.request_id,
                    Err(RpcError::new("E_PERMISSION", "请从设置关于页检查更新")),
                );
                return;
            }
            let tx = self.extensions.borrow().as_ref().unwrap().tx.clone();
            let handle = self.hwnd.0 as usize;
            let request_id = request.request_id;
            std::thread::spawn(move || {
                let result = network::check_github_updates(env!("CARGO_PKG_VERSION"))
                    .map_err(|e| RpcError::new("E_HOST", e));
                let _ = tx.send(Work::AsyncRpc {
                    view,
                    request_id,
                    result,
                });
                wake(handle);
            });
            return;
        }
        if request.method == "net.fetch" {
            let (allowed_hosts, tx) = {
                let ext = self.extensions.borrow();
                let e = ext.as_ref().unwrap();
                let id = &e.broker.bindings[&view].plugin;
                let hosts = e.registry.records[id].manifest.allowed_hosts.clone();
                (hosts, e.tx.clone())
            };
            let spec = match network::validate_plugin_fetch(&allowed_hosts, &request.params) {
                Ok(spec) => spec,
                Err(error) => {
                    self.post_rpc(view, &request.request_id, Err(error));
                    return;
                }
            };
            let handle = self.hwnd.0 as usize;
            let request_id = request.request_id;
            std::thread::spawn(move || {
                let req_headers = spec.headers;
                let result = network::https_request(
                    &spec.url,
                    &spec.method,
                    &req_headers,
                    spec.body.as_deref(),
                    256 * 1024,
                    15_000,
                    false,
                )
                .map(|resp| {
                    json!({
                        "status": resp.status,
                        "contentType": resp.content_type,
                        "body": resp.body,
                    })
                })
                .map_err(|e| RpcError::new("E_HOST", e));
                let _ = tx.send(Work::AsyncRpc {
                    view,
                    request_id,
                    result,
                });
                wake(handle);
            });
            return;
        }
        let result = self.plugin_call(view, &request);
        self.post_rpc(view, &request.request_id, result);
    }
    fn plugin_call(
        self: &Rc<Self>,
        view: u64,
        r: &Request,
    ) -> std::result::Result<Value, RpcError> {
        let id = self.extensions.borrow().as_ref().unwrap().broker.bindings[&view]
            .plugin
            .clone();
        let err = |s: String| RpcError::new("E_HOST", s);
        match r.method.as_str() {
            "host.tabs.setPinned"
            | "host.tabs.move"
            | "host.tabs.setMuted"
            | "host.tabs.duplicate"
            | "host.tabs.closeOthers"
            | "host.tabs.closeRight"
            | "host.tabs.showMenu" => {
                if id != BUILTIN || self.active_shell_view() != Some(view) {
                    return Err(RpcError::new("E_PERMISSION", "请从内置标签栏整理标签"));
                }
                let invalid = || RpcError::new("E_SCHEMA", "标签参数格式错误");
                let tab = r.params["id"].as_u64().ok_or_else(invalid)?;
                match r.method.as_str() {
                    "host.tabs.setPinned" => {
                        let pinned = r.params["pinned"].as_bool().ok_or_else(invalid)?;
                        let changed = self.state.borrow_mut().session.set_tab_pinned(tab, pinned);
                        if changed {
                            self.checkpoint();
                            self.publish();
                        }
                        Ok(json!(changed))
                    }
                    "host.tabs.move" => {
                        let target = r.params["target"].as_u64().ok_or_else(invalid)?;
                        let after = r.params["after"].as_bool().ok_or_else(invalid)?;
                        let changed = self.state.borrow_mut().session.move_tab(tab, target, after);
                        if changed {
                            self.checkpoint();
                            self.publish();
                        }
                        Ok(json!(changed))
                    }
                    "host.tabs.setMuted" => {
                        let muted = r.params["muted"].as_bool().ok_or_else(invalid)?;
                        self.set_tab_muted(tab, muted)
                            .map_err(|e| err(e.to_string()))?;
                        Ok(Value::Null)
                    }
                    "host.tabs.duplicate" => {
                        self.duplicate_tab(tab).map_err(|e| err(e.to_string()))?;
                        self.publish();
                        Ok(Value::Null)
                    }
                    "host.tabs.closeOthers" => {
                        self.close_other_tabs(tab).map_err(|e| err(e.to_string()))?;
                        self.publish();
                        Ok(Value::Null)
                    }
                    "host.tabs.closeRight" => {
                        self.close_tabs_right(tab).map_err(|e| err(e.to_string()))?;
                        self.publish();
                        Ok(Value::Null)
                    }
                    "host.tabs.showMenu" => {
                        self.show_tab_menu(tab).map_err(|e| err(e.to_string()))?;
                        self.publish();
                        Ok(Value::Null)
                    }
                    _ => unreachable!(),
                }
            }
            "host.plugins.togglePanel" | "host.plugins.setPinned" => {
                let allowed = id == BUILTIN
                    && (self.active_shell_view() == Some(view) || {
                        let s = self.state.borrow();
                        s.views.get(&view).is_some_and(|v| v.role == Role::Library)
                    });
                if !allowed {
                    return Err(RpcError::new(
                        "E_PERMISSION",
                        "请从内置界面或侧栏使用此功能",
                    ));
                }
                let plugin_id = r.params["id"]
                    .as_str()
                    .ok_or_else(|| RpcError::new("E_SCHEMA", "缺少插件 ID"))?;
                if r.method == "host.plugins.togglePanel" {
                    if self.active_surface().as_deref() == Some(&format!("plugin:{plugin_id}"))
                        && !self.sidebar_closing()
                    {
                        self.close_library();
                    } else {
                        self.show_plugin_panel(plugin_id).map_err(err)?;
                    }
                    self.publish();
                    Ok(Value::Null)
                } else {
                    let pinned = r.params["pinned"]
                        .as_bool()
                        .ok_or_else(|| RpcError::new("E_SCHEMA", "pinned 必须为布尔值"))?;
                    self.set_plugin_pinned(plugin_id, pinned).map_err(err)?;
                    Ok(Value::Null)
                }
            }
            "host.tools.setVerticalTabs"
            | "host.tools.setTabBudget"
            | "host.tools.openTaskManager"
            | "host.tools.openDevTools"
            | "host.tools.openPrivateWindow" => {
                let allowed = id == BUILTIN
                    && (self.active_shell_view() == Some(view) || {
                        let s = self.state.borrow();
                        s.panel == "tools"
                            && s.views.get(&view).is_some_and(|v| v.role == Role::Library)
                    });
                if !allowed {
                    return Err(RpcError::new(
                        "E_PERMISSION",
                        "请从内置更多工具界面使用此功能",
                    ));
                }
                match r.method.as_str() {
                    "host.tools.setVerticalTabs" => {
                        let enabled = r.params["enabled"]
                            .as_bool()
                            .ok_or_else(|| RpcError::new("E_SCHEMA", "enabled 必须为布尔值"))?;
                        self.set_vertical_tabs(enabled).map_err(err)
                    }
                    "host.tools.setTabBudget" => {
                        let value = r.params["value"]
                            .as_u64()
                            .ok_or_else(|| RpcError::new("E_SCHEMA", "value 必须为整数"))?;
                        self.update_host_settings(json!({"liveTabBudget":value}))
                            .map_err(err)
                    }
                    "host.tools.openPrivateWindow" => {
                        private_window::open().map_err(err)?;
                        Ok(Value::Null)
                    }
                    method => {
                        self.open_browser_tool(if method == "host.tools.openTaskManager" {
                            "task_manager"
                        } else {
                            "devtools"
                        })
                        .map_err(err)?;
                        Ok(Value::Null)
                    }
                }
            }
            "host.settings.get" | "host.settings.update" | "host.settings.chooseDownloadFolder" => {
                if id != BUILTIN {
                    return Err(RpcError::new(
                        "E_PERMISSION",
                        "浏览器设置仅向内置设置界面开放",
                    ));
                }
                if r.method == "host.settings.get" {
                    return Ok(self.host_settings());
                }
                let allowed = {
                    let s = self.state.borrow();
                    s.panel == "settings"
                        && s.views.get(&view).is_some_and(|v| v.role == Role::Library)
                };
                if !allowed {
                    return Err(RpcError::new("E_PERMISSION", "请从设置侧栏修改浏览器设置"));
                }
                if r.method == "host.settings.chooseDownloadFolder" {
                    return self
                        .choose_download_folder()
                        .map(|value| value.unwrap_or(Value::Null))
                        .map_err(err);
                }
                self.update_host_settings(r.params.clone()).map_err(err)
            }
            "ui.ready" => {
                self.commit_shell(view).map_err(err)?;
                self.notify_selection_command(view);
                Ok(Value::Null)
            }
            "commands.take" => {
                if r.params.as_object().is_none_or(|params| !params.is_empty()) {
                    return Err(RpcError::new("E_SCHEMA", "commands.take 不接受参数"));
                }
                Ok(self.take_selection_command(view, &id))
            }
            "state.get" | "state.subscribe" => {
                if r.method == "state.subscribe" {
                    self.extensions
                        .borrow_mut()
                        .as_mut()
                        .unwrap()
                        .broker
                        .bindings
                        .get_mut(&view)
                        .unwrap()
                        .subscribed = true;
                }
                Ok(self.plugin_snapshot(view))
            }
            "host.openPlugins" => {
                self.show_plugins().map_err(|e| err(e.to_string()))?;
                Ok(Value::Null)
            }
            "host.togglePlugins" => {
                self.toggle_plugins().map_err(|e| err(e.to_string()))?;
                Ok(Value::Null)
            }
            "host.recovery" => {
                self.show_recovery();
                Ok(Value::Null)
            }
            "ui.setTheme" => {
                if self.active_shell_view() != Some(view) {
                    return Err(RpcError::new(
                        "E_NOT_ACTIVE",
                        "只有当前界面可以设置窗口主题",
                    ));
                }
                let theme = r.params["theme"]
                    .as_str()
                    .ok_or_else(|| RpcError::new("E_SCHEMA", "缺少 theme"))?;
                self.set_chrome_theme(theme).map_err(err)?;
                Ok(Value::Null)
            }
            "storage.get" | "storage.set" | "storage.remove" => {
                let key = r.params["key"]
                    .as_str()
                    .ok_or_else(|| RpcError::new("E_SCHEMA", "缺少 key"))?;
                if r.method == "storage.set" && r.params.get("value").is_none() {
                    return Err(RpcError::new("E_SCHEMA", "缺少 value"));
                }
                let result = self
                    .extensions
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .registry
                    .storage(
                        &id,
                        key,
                        if r.method == "storage.set" {
                            Some(r.params["value"].clone())
                        } else {
                            None
                        },
                        r.method == "storage.remove",
                    )
                    .map_err(err)?;
                if r.method != "storage.get" {
                    let targets: Vec<_> = self
                        .extensions
                        .borrow()
                        .as_ref()
                        .unwrap()
                        .broker
                        .bindings
                        .iter()
                        .filter(|(_, b)| b.plugin == id)
                        .map(|(view, _)| *view)
                        .collect();
                    let event =
                        json!({"protocolVersion":1,"event":"storage.changed","data":{"key":key}})
                            .to_string();
                    let s = self.state.borrow();
                    for v in targets {
                        if let Some(slot) = s.views.get(&v) {
                            let _ = slot.view.post(&event);
                        }
                    }
                }
                Ok(result)
            }
            "permissions.request" => {
                let p = r.params["permission"]
                    .as_str()
                    .ok_or_else(|| RpcError::new("E_SCHEMA", "缺少 permission"))?;
                let (declared, granted, name) = {
                    let ext = self.extensions.borrow();
                    let row = &ext.as_ref().unwrap().registry.records[&id];
                    (
                        row.manifest.permissions.optional.contains(p),
                        row.grants.contains(p),
                        row.manifest.name.clone(),
                    )
                };
                if !declared {
                    return Err(RpcError::new(
                        "E_PERMISSION_DENIED",
                        "只能请求清单声明的可选权限",
                    ));
                }
                if granted {
                    return Ok(json!(true));
                }
                let label = permission_label(p);
                {
                    let mut ext = self.extensions.borrow_mut();
                    let e = ext.as_mut().unwrap();
                    if e.confirming {
                        return Err(RpcError::new("E_BUSY", "已有权限确认正在等待处理"));
                    }
                    e.confirming = true;
                }
                let accepted=confirm(self.hwnd,&format!("插件「{name}」[{id}] 请求可选权限：\r\n\r\n{label}\r\n({p})\r\n\r\n是否授予？可在插件管理中撤销。"));
                self.extensions.borrow_mut().as_mut().unwrap().confirming = false;
                if !accepted {
                    return Ok(json!(false));
                }
                let valid = self.extensions.borrow().as_ref().is_some_and(|e| {
                    e.broker.bindings.get(&view).is_some_and(|b| b.plugin == id)
                        && e.registry.records.get(&id).is_some_and(|r| r.enabled)
                });
                if !valid {
                    return Err(RpcError::new("E_REVOKED", "确认期间插件实例已撤销"));
                }
                // The identity is bound to the instance, never to a caller supplied ID.
                self.extensions
                    .borrow_mut()
                    .as_mut()
                    .unwrap()
                    .registry
                    .grant(&id, p)
                    .map_err(err)?;
                self.journal
                    .record("plugin_permission_granted", json!({"id":id,"permission":p}));
                Ok(json!(true))
            }
            "tabs.list" => Ok(self.plugin_snapshot(view)["tabs"].clone()),
            "bookmarks.list" | "history.list" | "downloads.list" => {
                let state = self.full_snapshot();
                Ok(state[r.method.split('.').next().unwrap()].clone())
            }
            method => {
                let action = match method {
                    "tabs.create" => "new_tab",
                    "tabs.activate" => "activate_tab",
                    "tabs.close" => "close_tab",
                    "tabs.reopen" => "reopen_tab",
                    "navigation.navigate" => "navigate",
                    "navigation.home" => "home",
                    "navigation.back" => "back",
                    "navigation.forward" => "forward",
                    "navigation.reload" => "reload",
                    "navigation.stop" => "stop",
                    "bookmarks.toggle" => "bookmark",
                    "bookmarks.remove" => "remove_bookmark",
                    "bookmarks.rename" => "rename_bookmark",
                    "history.remove" => "remove_history",
                    "history.clear" => "clear_history",
                    "downloads.action" => "download_action",
                    "downloads.clear" => "clear_downloads",
                    "downloads.openFolder" => "open_downloads_folder",
                    "ui.openLibrary" => "library",
                    "ui.toggleLibrary" => "toggle_library",
                    "ui.closeLibrary" => "close_library",
                    _ => return Err(RpcError::new("E_METHOD", "方法尚未实现")),
                };
                let mut params = r
                    .params
                    .as_object()
                    .cloned()
                    .ok_or_else(|| RpcError::new("E_SCHEMA", "params 必须为对象"))?;
                params.insert("action".into(), json!(action));
                let command = serde_json::from_value::<Command>(Value::Object(params))
                    .map_err(|_| RpcError::new("E_SCHEMA", "参数格式错误"))?;
                self.command(command).map_err(|e| err(e.to_string()))?;
                Ok(Value::Null)
            }
        }
    }
    pub(super) fn plugin_snapshot(&self, view: u64) -> Value {
        let grants = {
            let ext = self.extensions.borrow();
            let ext = ext.as_ref().unwrap();
            let Some(binding) = ext.broker.bindings.get(&view) else {
                return json!({});
            };
            let Some(record) = ext.registry.records.get(&binding.plugin) else {
                return json!({});
            };
            record.grants.clone()
        };
        let snapshot = self.build_snapshot(
            grants.contains("bookmarks.read"),
            grants.contains("history.read"),
            grants.contains("downloads.read"),
            grants.contains("ui.library"),
        );
        plugin_host::redact(snapshot, &grants)
    }
    pub(super) fn management(self: &Rc<Self>, cmd: Management) -> std::result::Result<(), String> {
        match cmd {
            Management::Ready => {}
            Management::Close => self.close_library(),
            Management::Install { path } => {
                let path = PathBuf::from(path.trim());
                if !path.is_absolute() {
                    return Err("请填写包含 manifest.json 的插件文件夹或 .zip 包绝对路径".into());
                }
                self.start_install(path)?;
            }
            Management::PickFolder => {
                if let Some(path) = self.pick_plugin_source(false)? {
                    self.start_install(path)?;
                }
            }
            Management::PickZip => {
                if let Some(path) = self.pick_plugin_source(true)? {
                    self.start_install(path)?;
                }
            }
            Management::Pin { id, pinned } => self.set_plugin_pinned(&id, pinned)?,
            Management::Enable { id } => {
                let (name, required, grants, allowed_hosts) = {
                    let ext = self.extensions.borrow();
                    let row = ext
                        .as_ref()
                        .unwrap()
                        .registry
                        .records
                        .get(&id)
                        .ok_or("插件未安装")?;
                    (
                        row.manifest.name.clone(),
                        row.manifest.permissions.required.clone(),
                        row.grants.clone(),
                        row.manifest.allowed_hosts.clone(),
                    )
                };
                let missing: Vec<_> = required.difference(&grants).cloned().collect();
                if !missing.is_empty() {
                    let mut labels = missing
                        .iter()
                        .map(|p| format!("• {} ({p})", permission_label(p)))
                        .collect::<Vec<_>>()
                        .join("\r\n");
                    if !allowed_hosts.is_empty() && missing.iter().any(|p| p == "network.fetch") {
                        labels.push_str(&format!(
                            "\r\n\r\n允许访问的 HTTPS 域名：\r\n{}",
                            allowed_hosts.join("、")
                        ));
                    }
                    if !confirm(self.hwnd,&format!("启用插件「{name}」需要以下权限：\r\n\r\n{labels}\r\n\r\n是否授予并启用？")){return Ok(());}
                }
                let mut ext = self.extensions.borrow_mut();
                let e = ext.as_mut().unwrap();
                for p in missing {
                    e.registry.grant(&id, &p)?;
                }
                e.registry.enable(&id)?;
                self.journal.record("plugin_enabled", json!({"id":id}));
                drop(ext);
                self.publish();
            }
            Management::Disable { id } => self.disable_plugin(&id, None)?,
            Management::Revoke { id, permission } => self.disable_plugin(&id, Some(&permission))?,
            Management::Remove { id, purge_data } => {
                self.disable_plugin(&id, None)?;
                {
                    let mut ext = self.extensions.borrow_mut();
                    let e = ext.as_mut().unwrap();
                    e.registry.remove(&id)?;
                    if purge_data {
                        e.registry.remove_storage(&id)?;
                    }
                }
                let _ = self.set_plugin_pinned(&id, false);
                if purge_data {
                    self.send_db(Job::PurgePluginDocuments(id.clone()));
                }
                self.journal.record(
                    "plugin_removed",
                    json!({"id":id,"storageRetained":!purge_data}),
                );
                self.state.borrow_mut().message = if purge_data {
                    "插件已卸载，本地存储和档案数据已清除".into()
                } else {
                    "插件已卸载，本地数据已保留".into()
                };
                self.publish();
            }
            Management::Select { id } => {
                let valid = self
                    .extensions
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .registry
                    .records
                    .get(&id)
                    .is_some_and(|r| r.enabled && r.manifest.kind == "shell");
                if !valid {
                    return Err("请先启用界面插件".into());
                }
                if self
                    .extensions
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .candidate
                    .is_some()
                {
                    return Err("正在加载另一套界面".into());
                }
                self.load_plugin(Role::Shell, &id)
                    .map_err(|e| e.to_string())?;
            }
            Management::SelectTabBar { id } => self.select_tab_bar(&id)?,
            Management::Open { id } => self.show_plugin_panel(&id)?,
        }
        Ok(())
    }
    fn disable_plugin(
        self: &Rc<Self>,
        id: &str,
        permission: Option<&str>,
    ) -> std::result::Result<(), String> {
        let (views, active, surface, tab_bar_changed) = {
            let mut ext = self.extensions.borrow_mut();
            let e = ext.as_mut().unwrap();
            if e.registry.records.get(id).is_some_and(|row| row.builtin) {
                return Err("宿主保留内置插件，可选择其他已启用的组件".into());
            }
            let previous_tab_bar = e.registry.active_tab_bar.clone();
            if let Some(p) = permission {
                e.registry.revoke(id, p)?;
            } else {
                e.registry.disable(id)?;
            }
            let mut ids: Vec<_> = e
                .broker
                .bindings
                .iter()
                .filter(|(_, b)| b.plugin == id)
                .map(|(id, _)| *id)
                .collect();
            ids.extend(
                e.loads
                    .iter()
                    .filter(|(_, plugin)| plugin.as_str() == id)
                    .map(|(view, _)| *view),
            );
            let active = e.active.is_some_and(|v| ids.contains(&v))
                || e.candidate.as_ref().is_some_and(|(_, p, _)| p == id);
            let surface = matches!(&e.surface,Surface::Panel(p)if p==id);
            for v in &ids {
                e.broker.unbind(*v);
                e.snapshots.remove(v);
                e.servers.remove(v);
                e.loads.remove(v);
            }
            if e.command
                .as_ref()
                .is_some_and(|command| command.plugin == id)
            {
                e.command = None;
            }
            if e.candidate.as_ref().is_some_and(|(_, p, _)| p == id) {
                e.candidate = None;
            }
            (
                ids,
                active,
                surface,
                previous_tab_bar != e.registry.active_tab_bar,
            )
        };
        let old = {
            let mut s = self.state.borrow_mut();
            views
                .into_iter()
                .filter_map(|id| {
                    s.pending.remove(&id);
                    s.views.remove(&id)
                })
                .collect::<Vec<_>>()
        };
        drop(old);
        if surface {
            self.close_library_now();
        }
        if active {
            self.rebuild();
        }
        if tab_bar_changed {
            self.apply_tab_bar_layout();
        }
        self.journal
            .record("plugin_revoked", json!({"id":id,"permission":permission}));
        self.publish();
        Ok(())
    }
    fn start_install(&self, path: PathBuf) -> std::result::Result<(), String> {
        let (root, tx) = {
            let mut ext = self.extensions.borrow_mut();
            let e = ext.as_mut().unwrap();
            if e.installing {
                return Err("正在安装另一个插件".into());
            }
            e.installing = true;
            (e.registry.root.clone(), e.tx.clone())
        };
        let handle = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let result = Registry::install(&path, &root);
            let _ = tx.send(Work::Installed(result));
            wake(handle);
        });
        Ok(())
    }
    fn pick_plugin_source(&self, zip: bool) -> std::result::Result<Option<PathBuf>, String> {
        use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, *};
        let _guard = crate::dialogs::ModalGuard::enter().ok_or("已有对话框打开")?;
        unsafe {
            let picker: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| e.to_string())?;
            let opts = picker.GetOptions().map_err(|e| e.to_string())?;
            let flags = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_DONTADDTORECENT;
            picker
                .SetOptions(if zip {
                    opts | flags | FOS_FILEMUSTEXIST
                } else {
                    opts | flags | FOS_PICKFOLDERS
                })
                .map_err(|e| e.to_string())?;
            if zip {
                let spec = [COMDLG_FILTERSPEC {
                    pszName: w!("LightWindow 插件压缩包 (*.zip)"),
                    pszSpec: w!("*.zip"),
                }];
                picker.SetFileTypes(&spec).map_err(|e| e.to_string())?;
                picker
                    .SetTitle(w!("LightWindow · 导入插件 ZIP 包"))
                    .map_err(|e| e.to_string())?;
                picker
                    .SetOkButtonLabel(w!("导入安装"))
                    .map_err(|e| e.to_string())?;
            } else {
                picker
                    .SetTitle(w!("LightWindow · 选择插件文件夹"))
                    .map_err(|e| e.to_string())?;
                picker
                    .SetOkButtonLabel(w!("选择文件夹"))
                    .map_err(|e| e.to_string())?;
            }
            if let Err(error) = picker.Show(Some(self.hwnd)) {
                if error.code() == windows::core::HRESULT(0x800704c7u32 as i32) {
                    return Ok(None);
                }
                return Err(error.to_string());
            }
            let ptr = picker
                .GetResult()
                .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
                .map_err(|e| e.to_string())?;
            let raw = webview2_com::CoTaskMemPWSTR::from(ptr).to_string();
            Ok(Some(PathBuf::from(raw)))
        }
    }
    fn set_plugin_pinned(&self, id: &str, pinned: bool) -> std::result::Result<(), String> {
        if !plugin_host::valid_id(id) {
            return Err("插件 ID 无效".into());
        }
        if pinned {
            let valid = self
                .extensions
                .borrow()
                .as_ref()
                .and_then(|e| e.registry.records.get(id))
                .is_some_and(|r| r.enabled && r.manifest.kind == "panel");
            if !valid {
                return Err("只有已启用的工具插件可以固定到侧栏".into());
            }
        }
        let mut list = self.settings.borrow().value.pinned_plugins.clone();
        list.retain(|item| item != id);
        if pinned {
            if list.len() >= 12 {
                return Err("侧栏最多固定 12 个工具插件".into());
            }
            list.push(id.to_string());
        }
        self.update_host_settings(json!({"pinnedPlugins": list}))?;
        Ok(())
    }
    fn revoke_plugin_views(self: &Rc<Self>, id: &str) -> (bool, bool) {
        let (views, active, surface) = {
            let mut ext = self.extensions.borrow_mut();
            let e = ext.as_mut().unwrap();
            let mut ids: Vec<_> = e
                .broker
                .bindings
                .iter()
                .filter(|(_, b)| b.plugin == id)
                .map(|(v, _)| *v)
                .collect();
            ids.extend(
                e.loads
                    .iter()
                    .filter(|(_, plugin)| plugin.as_str() == id)
                    .map(|(view, _)| *view),
            );
            let active = e.active.is_some_and(|v| ids.contains(&v))
                || e.candidate.as_ref().is_some_and(|(_, p, _)| p == id);
            let surface = matches!(&e.surface, Surface::Panel(p) if p == id);
            for v in &ids {
                e.broker.unbind(*v);
                e.snapshots.remove(v);
                e.servers.remove(v);
                e.loads.remove(v);
            }
            if e.command
                .as_ref()
                .is_some_and(|command| command.plugin == id)
            {
                e.command = None;
            }
            if e.candidate.as_ref().is_some_and(|(_, p, _)| p == id) {
                e.candidate = None;
            }
            (ids, active, surface)
        };
        let old = {
            let mut s = self.state.borrow_mut();
            views
                .into_iter()
                .filter_map(|v| {
                    s.pending.remove(&v);
                    s.views.remove(&v)
                })
                .collect::<Vec<_>>()
        };
        drop(old);
        (active, surface)
    }
    pub(super) fn create_extension(self: &Rc<Self>, role: Role) -> Result<()> {
        let plugin = {
            let ext = self.extensions.borrow();
            let e = ext.as_ref().unwrap();
            match role {
                Role::Shell => e.registry.active_shell.clone(),
                Role::Library => match &e.surface {
                    Surface::Manager => String::new(),
                    Surface::Library => BUILTIN.into(),
                    Surface::Panel(id) => id.clone(),
                },
                _ => unreachable!(),
            }
        };
        if plugin.is_empty() {
            let id = {
                let mut s = self.state.borrow_mut();
                let id = s.next_view;
                s.next_view += 1;
                s.pending.insert(id, role);
                id
            };
            return self.create_extension_view(
                role,
                id,
                format!("{}/?mode=plugins", self.servers.ui),
            );
        }
        self.load_plugin(role, &plugin)
    }
    fn load_plugin(self: &Rc<Self>, role: Role, id: &str) -> Result<()> {
        let view = {
            let mut s = self.state.borrow_mut();
            let v = s.next_view;
            s.next_view += 1;
            s.pending.insert(v, role);
            v
        };
        let (root, digest, tx, builtin) = {
            let mut ext = self.extensions.borrow_mut();
            let e = ext.as_mut().unwrap();
            let row = e
                .registry
                .records
                .get(id)
                .filter(|r| r.enabled)
                .ok_or_else(|| windows::core::Error::from(E_ACCESSDENIED))?;
            e.loads.insert(view, id.into());
            if role == Role::Shell {
                e.candidate = Some((view, id.into(), Instant::now()));
            }
            (
                e.registry.root.clone(),
                row.digest.clone(),
                e.tx.clone(),
                match id {
                    BUILTIN => Some(e.builtin.clone()),
                    SELECTION_NOTES => Some(e.notes.clone()),
                    _ => None,
                },
            )
        };
        unsafe {
            SetTimer(Some(self.hwnd), PLUGIN_TIMER, 100, None);
        }
        let plugin = id.to_owned();
        let handle = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let result = if let Some(p) = builtin {
                Ok(p)
            } else {
                plugin_host::read_package(&root.join("packages").join(&digest), false).and_then(
                    |p| {
                        if p.digest == digest && p.manifest.id == plugin {
                            Ok(p)
                        } else {
                            Err("安装快照已改变，拒绝加载".into())
                        }
                    },
                )
            };
            let _ = tx.send(Work::Loaded { view, result });
            wake(handle);
        });
        Ok(())
    }
    fn create_extension_view(self: &Rc<Self>, role: Role, id: u64, url: String) -> Result<()> {
        let (env, parent) = {
            let s = self.state.borrow();
            (
                s.env_ui
                    .clone()
                    .ok_or_else(|| windows::core::Error::from(E_FAIL))?,
                if role == Role::Library {
                    s.sidebar.unwrap_or(self.hwnd)
                } else {
                    self.shell_host
                },
            )
        };
        let weak = Rc::downgrade(self);
        View::create(
            &env,
            parent,
            id,
            url,
            ViewOptions {
                trusted: true,
                private: self.private,
            },
            self.sink(),
            move |result| {
                if let Some(app) = weak.upgrade() {
                    app.enqueue(Event::Created { role, id, result });
                }
            },
        )
    }
    pub(super) fn poll_extensions(self: &Rc<Self>) {
        loop {
            let work = self
                .extensions
                .borrow()
                .as_ref()
                .and_then(|e| e.rx.try_recv().ok());
            let Some(work) = work else {
                break;
            };
            match work {
                Work::Installed(result) => {
                    {
                        let mut ext = self.extensions.borrow_mut();
                        ext.as_mut().unwrap().installing = false;
                    }
                    match result {
                        Ok(row) => {
                            let id = row.manifest.id.clone();
                            let existing = self
                                .extensions
                                .borrow()
                                .as_ref()
                                .is_some_and(|e| e.registry.records.contains_key(&id));
                            let (was_active, was_surface) = if existing {
                                self.revoke_plugin_views(&id)
                            } else {
                                (false, false)
                            };
                            let outcome = {
                                let mut ext = self.extensions.borrow_mut();
                                let e = ext.as_mut().unwrap();
                                e.registry.upsert(row).map(|updated| {
                                    let enabled =
                                        e.registry.records.get(&id).is_some_and(|r| r.enabled);
                                    (updated, enabled)
                                })
                            };
                            match outcome {
                                Ok((updated, enabled)) => {
                                    if was_surface {
                                        self.close_library_now();
                                    }
                                    if was_active {
                                        self.rebuild();
                                    }
                                    self.journal.record(
                                        "plugin_installed",
                                        json!({"id":id,"updated":updated,"enabled":enabled}),
                                    );
                                    self.state.borrow_mut().message = if updated {
                                        if enabled {
                                            "插件已覆盖更新，保留原有授权并继续启用".into()
                                        } else {
                                            "插件已覆盖更新，需重新启用并确认权限".into()
                                        }
                                    } else {
                                        "插件已安装，启用时将确认所需权限".into()
                                    };
                                    self.publish();
                                }
                                Err(e) => self.fail(&e),
                            }
                        }
                        Err(e) => self.fail(&e),
                    }
                    self.publish_manager();
                }
                Work::AsyncRpc {
                    view,
                    request_id,
                    result,
                } => {
                    let valid = self
                        .extensions
                        .borrow()
                        .as_ref()
                        .is_some_and(|e| e.broker.bindings.contains_key(&view));
                    if valid {
                        self.post_rpc(view, &request_id, result);
                    }
                }
                Work::Loaded { view, result } => {
                    if self
                        .extensions
                        .borrow_mut()
                        .as_mut()
                        .unwrap()
                        .loads
                        .remove(&view)
                        .is_none()
                    {
                        continue;
                    }
                    let role = self.state.borrow().pending.get(&view).copied();
                    let Some(role) = role else {
                        continue;
                    };
                    let result = result.and_then(|p| {
                        let server = AssetServer::start(p.assets).map_err(|e| e.to_string())?;
                        let mode = if role == Role::Shell {
                            "shell"
                        } else if p.manifest.kind == "panel" {
                            "panel"
                        } else {
                            "library"
                        };
                        let url = format!("{}/{}?mode={mode}", server.origin, p.manifest.entry);
                        {
                            let mut ext = self.extensions.borrow_mut();
                            let e = ext.as_mut().unwrap();
                            if !e
                                .registry
                                .records
                                .get(&p.manifest.id)
                                .is_some_and(|r| r.enabled)
                            {
                                return Err("插件已停用".into());
                            }
                            e.broker
                                .bind(view, p.manifest.id, url.clone(), role == Role::Shell);
                            e.servers.insert(view, server);
                        }
                        self.create_extension_view(role, view, url)
                            .map_err(|e| e.to_string())
                    });
                    if let Err(error) = result {
                        self.state.borrow_mut().pending.remove(&view);
                        if role == Role::Shell {
                            self.shell_failed(view, &error);
                        } else {
                            self.fail(&error);
                        }
                    }
                }
            }
        }
        let expired = self.extensions.borrow().as_ref().and_then(|e| {
            e.candidate
                .as_ref()
                .filter(|(_, _, start)| start.elapsed() > Duration::from_secs(5))
                .map(|(view, _, _)| *view)
        });
        if let Some(view) = expired {
            self.shell_failed(view, "界面未在 5 秒内完成 ui.ready 握手");
        }
        self.expire_selection_command();
        if self
            .extensions
            .borrow()
            .as_ref()
            .is_none_or(|e| e.candidate.is_none() && e.command.is_none())
        {
            let _ = unsafe { KillTimer(Some(self.hwnd), PLUGIN_TIMER) };
        }
    }
    fn commit_shell(self: &Rc<Self>, view: u64) -> std::result::Result<(), String> {
        let (old, id) = {
            let mut ext = self.extensions.borrow_mut();
            let e = ext.as_mut().unwrap();
            let Some((candidate, id, _)) = e.candidate.clone() else {
                return Ok(());
            };
            if candidate != view {
                return Ok(());
            }
            if !self.state.borrow().views.contains_key(&view) {
                return Err("实例尚未创建".into());
            }
            let old = e.active.replace(view);
            e.candidate = None;
            e.broker
                .bindings
                .get_mut(&view)
                .ok_or("实例已撤销")?
                .preparing = false;
            e.registry.active_shell = id.clone();
            e.registry.save()?;
            (old, id)
        };
        if let Some(old) = old {
            self.revoke_view(old);
            let removed = self.state.borrow_mut().views.remove(&old);
            drop(removed);
        }
        self.journal.record(
            "plugin_shell_committed",
            json!({"id":id,"viewId":view,"webViewsPreserved":true}),
        );
        if self.state.borrow().startup_ms == 0 {
            let ms = self.started.elapsed().as_millis();
            self.state.borrow_mut().startup_ms = ms;
            self.journal
                .record("shell_interactive", json!({"elapsedMs":ms}));
        }
        self.sync_new_tab_views();
        self.resize();
        let tab = self.state.borrow().session.active;
        self.ensure_page(tab).map_err(|e| e.to_string())?;
        self.address();
        self.publish_manager();
        Ok(())
    }
    pub(super) fn shell_failed(self: &Rc<Self>, view: u64, reason: &str) {
        let (fallback, builtin) = {
            let mut ext = self.extensions.borrow_mut();
            let Some(e) = ext.as_mut() else {
                return;
            };
            let is_candidate = e.candidate.as_ref().is_some_and(|(id, _, _)| *id == view);
            if !is_candidate && e.active != Some(view) {
                return;
            }
            let builtin = e
                .broker
                .bindings
                .get(&view)
                .is_some_and(|b| b.plugin == BUILTIN)
                || e.candidate.as_ref().is_some_and(|(_, id, _)| id == BUILTIN);
            if is_candidate {
                e.candidate = None;
            }
            if e.active == Some(view) {
                e.active = None;
            }
            (e.active.is_none(), builtin)
        };
        self.revoke_view(view);
        let removed = {
            let mut s = self.state.borrow_mut();
            let removed = s.views.remove(&view);
            s.pending.remove(&view);
            s.message = format!("界面加载失败：{reason}");
            removed
        };
        drop(removed);
        self.journal.record(
            "plugin_shell_failed",
            json!({"viewId":view,"reason":reason,"oldShellPreserved":!fallback}),
        );
        if fallback && !builtin {
            {
                let mut ext = self.extensions.borrow_mut();
                let e = ext.as_mut().unwrap();
                e.registry.active_shell = BUILTIN.into();
                let _ = e.registry.save();
            }
            if let Err(error) = self.load_plugin(Role::Shell, BUILTIN) {
                self.fail(&error.to_string());
            }
        }
        self.resize();
        self.publish_manager();
    }
    fn revoke_view(&self, id: u64) {
        if let Some(e) = self.extensions.borrow_mut().as_mut() {
            e.broker.unbind(id);
            e.snapshots.remove(&id);
            e.servers.remove(&id);
            e.loads.remove(&id);
            if e.command
                .as_ref()
                .is_some_and(|command| command.panel == id)
            {
                e.command = None;
            }
        }
    }
    pub(super) fn revoke_role(&self, role: Role) {
        let ids: Vec<_> = {
            let s = self.state.borrow();
            s.views
                .iter()
                .filter(|(_, v)| v.role == role)
                .map(|(id, _)| *id)
                .chain(
                    s.pending
                        .iter()
                        .filter(|(_, r)| **r == role)
                        .map(|(id, _)| *id),
                )
                .collect()
        };
        for id in ids {
            self.revoke_view(id);
        }
    }
    pub(super) fn reset_extensions(&self) {
        self.revoke_role(Role::Shell);
        if let Some(e) = self.extensions.borrow_mut().as_mut() {
            e.active = None;
            e.candidate = None;
            e.registry.active_shell = BUILTIN.into();
            let _ = e.registry.save();
        }
    }
    fn set_surface(&self, surface: Surface) {
        let changed = self
            .extensions
            .borrow()
            .as_ref()
            .is_some_and(|e| e.surface != surface);
        if changed {
            self.detach_library();
        }
        if let Some(e) = self.extensions.borrow_mut().as_mut() {
            e.surface = surface;
        }
    }
    pub(super) fn prepare_library(&self) {
        self.set_surface(Surface::Library);
    }
    pub(super) fn toggle_plugins(self: &Rc<Self>) -> Result<()> {
        if self.active_surface().as_deref() == Some("plugins") && !self.sidebar_closing() {
            self.close_library();
            Ok(())
        } else {
            self.show_plugins()
        }
    }
    pub(super) fn show_plugins(self: &Rc<Self>) -> Result<()> {
        self.finish_sidebar_drag(true);
        let from = self.sidebar_width().round() as u32;
        self.set_surface(Surface::Manager);
        self.open_sidebar("扩展管理", from)?;
        self.publish();
        Ok(())
    }
    pub(super) fn show_plugin_panel(self: &Rc<Self>, id: &str) -> std::result::Result<(), String> {
        let title = {
            let extensions = self.extensions.borrow();
            extensions
                .as_ref()
                .and_then(|e| e.registry.records.get(id))
                .filter(|r| {
                    r.enabled
                        && r.manifest.kind == "panel"
                        && r.manifest.permissions.required.is_subset(&r.grants)
                })
                .map(|r| r.manifest.name.clone())
                .ok_or("请先启用工具插件")?
        };
        self.finish_sidebar_drag(true);
        let from = self.sidebar_width().round() as u32;
        self.set_surface(Surface::Panel(id.into()));
        self.open_sidebar(&title, from).map_err(|e| e.to_string())
    }
    pub(super) fn open_sidebar(self: &Rc<Self>, title: &str, from: u32) -> Result<()> {
        let existing = self.state.borrow().sidebar;
        if let Some(hwnd) = existing {
            set_text(hwnd, title);
        } else {
            // A child window in the main frame; no additional top-level window.
            let hwnd = control(
                self.hwnd,
                "STATIC",
                title,
                104,
                [0, 0, 1, 1],
                WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            )?;
            self.state.borrow_mut().sidebar = Some(hwnd);
            self.journal.record(
                "sidebar_opened",
                json!({"surface":self.active_surface(),"pageViewsPreserved":true}),
            );
        }
        self.begin_sidebar_open(from);
        self.resize();
        let exists = {
            let s = self.state.borrow();
            s.views.values().any(|v| v.role == Role::Library)
                || s.pending.values().any(|r| *r == Role::Library)
        };
        if !exists {
            self.create(Role::Library)?;
        } else {
            self.focus_role(Role::Library);
        }
        Ok(())
    }
    pub(super) fn publish_manager(&self) {
        let ext = self.extensions.borrow();
        let Some(e) = ext.as_ref() else {
            return;
        };
        if e.surface != Surface::Manager {
            return;
        }
        let sample_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        let payload = json!({"type":"plugin-manager","theme":if self.dark.get(){"dark"}else{"light"},"records":e.registry.records.values().collect::<Vec<_>>(),"activeShell":e.registry.active_shell,
            "activeTabBar":e.registry.active_tab_bar,"tabBarsAvailable":self.tab_bar_plugin().is_some(),"pinnedPlugins":self.settings.borrow().value.pinned_plugins,
            "installing":e.installing,"pendingShell":e.candidate.as_ref().map(|(_,id,_)|id),"permissions":plugin_host::PERMISSIONS,
            "samples":[sample_root.join("compact-shell"),sample_root.join("notes")],"message":self.state.borrow().message});
        for slot in self
            .state
            .borrow()
            .views
            .values()
            .filter(|s| s.role == Role::Library)
        {
            let _ = slot.view.post(&payload.to_string());
        }
    }
}
fn wake(window: usize) {
    let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WAKE, WPARAM(0), LPARAM(0)) };
}
fn permission_label(p: &str) -> &str {
    plugin_host::PERMISSIONS
        .iter()
        .find(|(name, _)| *name == p)
        .map(|(_, label)| *label)
        .unwrap_or(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_registry_restores_builtin_and_preserves_storage_and_backup() {
        let root = std::env::temp_dir().join(format!(
            "light-browser-corrupt-{}-{}",
            std::process::id(),
            data::now()
        ));
        std::fs::create_dir_all(root.join("storage")).unwrap();
        std::fs::write(root.join("state.json"), b"invalid JSON").unwrap();
        std::fs::write(
            root.join("storage/test.notes.json"),
            b"{\"note\":\"preserve\"}",
        )
        .unwrap();
        let ext = Extensions::open(&root, false).unwrap();
        assert_eq!(ext.registry.active_shell, BUILTIN);
        assert!(!ext.warning.is_empty());
        assert_eq!(
            std::fs::read(root.join("storage/test.notes.json")).unwrap(),
            b"{\"note\":\"preserve\"}"
        );
        assert!(std::fs::read_dir(&root).unwrap().any(|p| p
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("state.corrupt-")));
        drop(ext);
        std::fs::remove_dir_all(root).unwrap();
    }
}
