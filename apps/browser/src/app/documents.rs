use super::*;
use crate::documents::{self, Operation};
use plugin_host::{Request, RpcError};
use serde_json::Value;

#[cfg(test)]
thread_local! {pub(super) static TEST_EXPORT_PATH: RefCell<Option<Option<PathBuf>>> = const { RefCell::new(None) };}

impl App {
    fn document_binding(&self, view: u64, plugin: &str, permission: &str) -> bool {
        self.extensions.borrow().as_ref().is_some_and(|ext| {
            ext.broker
                .bindings
                .get(&view)
                .is_some_and(|binding| binding.plugin == plugin)
                && ext.registry.records.get(plugin).is_some_and(|r| {
                    r.enabled
                        && r.manifest.permissions.required.is_subset(&r.grants)
                        && r.grants.contains(permission)
                })
        })
    }
    pub(super) fn document_request(
        &self,
        view: u64,
        r: &Request,
    ) -> std::result::Result<(), RpcError> {
        let plugin = self.extensions.borrow().as_ref().unwrap().broker.bindings[&view]
            .plugin
            .clone();
        let permission = plugin_host::method_permission(&r.method).unwrap();
        // An export also reads this plugin's private document storage.
        if !self.document_binding(view, &plugin, "storage.local") {
            return Err(RpcError::new(
                "E_PERMISSION_DENIED",
                "缺少 storage.local 权限",
            ));
        }
        let operation = if r.method == "storage.documents.export" {
            let options = documents::parse_export(&r.params)?;
            let path = self
                .choose_document_export(options.format)
                .map_err(|e| RpcError::new("E_HOST", e))?;
            let Some(path) = path else {
                self.document_reply(view, &r.request_id, &plugin, permission, Ok(Value::Null));
                return Ok(());
            };
            Operation::Export { options, path }
        } else {
            documents::parse(&r.method, &r.params)?
        };
        if !self.document_binding(view, &plugin, permission)
            || !self.document_binding(view, &plugin, "storage.local")
        {
            return Err(RpcError::new("E_REVOKED", "插件实例或授权已变化"));
        }
        self.db
            .send(Job::Document {
                view,
                request: r.request_id.clone(),
                plugin,
                permission,
                operation,
            })
            .map_err(|_| RpcError::new("E_BUSY", "数据库繁忙，请稍后重试"))
    }
    pub(super) fn document_reply(
        &self,
        view: u64,
        request: &str,
        plugin: &str,
        permission: &str,
        result: std::result::Result<Value, RpcError>,
    ) {
        if self.document_binding(view, plugin, permission)
            && self.document_binding(view, plugin, "storage.local")
        {
            self.post_rpc(view, request, result);
        }
    }
    fn choose_document_export(
        &self,
        format: documents::Format,
    ) -> std::result::Result<Option<PathBuf>, String> {
        #[cfg(test)]
        if let Some(path) = TEST_EXPORT_PATH.with(|p| p.borrow_mut().take()) {
            return Ok(path);
        }
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        use windows::Win32::UI::Shell::*;
        let _guard = crate::dialogs::ModalGuard::enter().ok_or("已有对话框打开")?;
        unsafe {
            let picker: IFileSaveDialog =
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| e.to_string())?;
            picker
                .SetOptions(
                    picker.GetOptions().map_err(|e| e.to_string())?
                        | FOS_FORCEFILESYSTEM
                        | FOS_PATHMUSTEXIST
                        | FOS_OVERWRITEPROMPT
                        | FOS_DONTADDTORECENT
                        | FOS_NOCHANGEDIR
                        | FOS_STRICTFILETYPES,
                )
                .map_err(|e| e.to_string())?;
            picker
                .SetTitle(w!("LightWindow · 导出插件文档"))
                .map_err(|e| e.to_string())?;
            let (name, extension, filter) = match format {
                documents::Format::Markdown => (
                    w!("LightWindow-笔记.md"),
                    w!("md"),
                    COMDLG_FILTERSPEC {
                        pszName: w!("Markdown 文档 (*.md)"),
                        pszSpec: w!("*.md"),
                    },
                ),
                documents::Format::Json => (
                    w!("LightWindow-笔记.json"),
                    w!("json"),
                    COMDLG_FILTERSPEC {
                        pszName: w!("JSON 文档 (*.json)"),
                        pszSpec: w!("*.json"),
                    },
                ),
            };
            picker.SetFileTypes(&[filter]).map_err(|e| e.to_string())?;
            picker
                .SetDefaultExtension(extension)
                .map_err(|e| e.to_string())?;
            picker.SetFileName(name).map_err(|e| e.to_string())?;
            if let Err(e) = picker.Show(Some(self.hwnd)) {
                if e.code() == windows::core::HRESULT(0x800704c7u32 as i32) {
                    return Ok(None);
                }
                return Err(e.to_string());
            }
            let ptr = picker
                .GetResult()
                .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
                .map_err(|e| e.to_string())?;
            let path = PathBuf::from(webview2_com::CoTaskMemPWSTR::from(ptr).to_string());
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()))
            {
                return Err("导出文件扩展名不匹配".into());
            }
            Ok(Some(path))
        }
    }
}
