use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

pub const BUILTIN: &str = "builtin.default-shell";
pub const HORIZONTAL_TAB_BAR: &str = "builtin.horizontal-tabs";
pub const VERTICAL_TAB_BAR: &str = "builtin.vertical-tabs";
pub const SELECTION_NOTES: &str = "builtin.selection-notes";
pub const API_VERSION: u32 = 1;
pub const MAX_PACKAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_STORAGE_BYTES: usize = 64 * 1024;
pub const PERMISSIONS: &[(&str, &str)] = &[
    ("tabs.read", "读取标签标题及状态"),
    ("tabs.url.read", "读取标签网址"),
    ("tabs.create", "创建标签"),
    ("tabs.activate", "切换标签"),
    ("tabs.close", "关闭和恢复标签"),
    ("tabs.navigate", "导航、前进后退及刷新"),
    ("bookmarks.read", "读取书签"),
    ("bookmarks.write", "添加、编辑和删除书签"),
    ("history.read", "读取浏览历史"),
    ("history.clear", "删除浏览历史"),
    ("downloads.read", "读取下载任务"),
    ("downloads.manage", "暂停、继续、取消和重试下载"),
    ("ui.library", "打开浏览资料界面"),
    ("ui.shell.provide", "提供浏览器界面"),
    ("ui.tabs.provide", "提供标签栏布局"),
    ("page.selection.read", "在逐次确认后读取网页选区"),
    ("storage.local", "保存插件自己的本地数据"),
    ("files.export", "经保存对话框确认后导出插件自己的文档"),
    ("network.fetch", "向声明的 HTTPS 域名发起受控网络请求"),
];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Permissions {
    pub required: BTreeSet<String>,
    #[serde(default)]
    pub optional: BTreeSet<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entry: String,
    pub permissions: Permissions,
    #[serde(default)]
    pub description: String,
    #[serde(default = "top_layout")]
    pub chrome_layout: String,
    #[serde(default)]
    pub new_tab_page: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_layout: Option<TabLayout>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<CommandSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_hosts: Vec<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandSpec {
    pub id: String,
    pub title: String,
    pub context: CommandContext,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CommandContext {
    PageSelection,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TabLayout {
    Horizontal,
    Vertical,
}
fn top_layout() -> String {
    "top".into()
}
impl Manifest {
    pub fn parse(bytes: &[u8], builtin: bool) -> Result<Self, String> {
        if bytes.len() > 16384 {
            return Err("清单超过 16 KiB".into());
        }
        let m: Self = serde_json::from_slice(bytes).map_err(|e| format!("清单格式错误：{e}"))?;
        if m.manifest_version != 1 || m.api_version != API_VERSION {
            return Err("插件协议版本不兼容".into());
        }
        if !valid_id(&m.id) || (!builtin && m.id.starts_with("builtin.")) {
            return Err("插件 ID 无效或使用了内置保留名称".into());
        }
        if m.name.trim().is_empty()
            || m.name.chars().count() > 80
            || m.description.chars().count() > 500
        {
            return Err("插件名称或说明长度无效".into());
        }
        if m.version.split('.').count() != 3
            || !m
                .version
                .split('.')
                .all(|p| !p.is_empty() && p.parse::<u32>().is_ok())
        {
            return Err("版本必须为三个整数，例如 0.1.0".into());
        }
        if !matches!(m.chrome_layout.as_str(), "top" | "activity-bar")
            || (m.kind != "shell" && m.chrome_layout != "top")
        {
            return Err("不支持的浏览器界面布局".into());
        }
        if m.permissions.required.len() + m.permissions.optional.len() > PERMISSIONS.len() {
            return Err("权限过多".into());
        }
        if !m.permissions.required.is_disjoint(&m.permissions.optional) {
            return Err("必需权限和可选权限不能重复".into());
        }
        for p in m.permissions.required.union(&m.permissions.optional) {
            if !PERMISSIONS.iter().any(|(n, _)| n == p) {
                return Err(format!("不支持的权限：{p}"));
            }
        }
        if m.kind == "tab-bar" {
            if !m.entry.is_empty()
                || m.tab_layout.is_none()
                || m.permissions.required.len() != 1
                || !m.permissions.required.contains("ui.tabs.provide")
                || !m.permissions.optional.is_empty()
            {
                return Err("标签栏插件只能声明布局和 ui.tabs.provide 权限".into());
            }
        } else if !matches!(m.kind.as_str(), "shell" | "panel")
            || !safe_path(&m.entry)
            || !m.entry.ends_with(".html")
            || m.tab_layout.is_some()
            || m.declares("ui.tabs.provide")
        {
            return Err("入口、插件类型或标签栏声明无效".into());
        }
        if m.kind == "shell" && !m.permissions.required.contains("ui.shell.provide") {
            return Err("界面插件必须声明 ui.shell.provide".into());
        }
        if m.kind != "shell" && m.declares("ui.shell.provide") {
            return Err("仅界面插件可以声明界面提供者权限".into());
        }
        if m.new_tab_page && m.kind != "shell" {
            return Err("仅界面插件可以提供新标签页".into());
        }
        if !m.commands.is_empty() || m.declares("page.selection.read") {
            let mut ids = BTreeSet::new();
            if m.kind != "panel"
                || !m.permissions.required.contains("page.selection.read")
                || m.commands.is_empty()
                || m.commands.len() > 8
                || m.commands.iter().any(|command| {
                    !valid_id(&command.id)
                        || !ids.insert(&command.id)
                        || command.title.trim().is_empty()
                        || command.title.chars().count() > 48
                        || command.title.chars().any(char::is_control)
                })
            {
                return Err("网页选区命令须由工具面板声明，且使用有效的命令 ID 和名称".into());
            }
        }
        let mut hosts = BTreeSet::new();
        if m.allowed_hosts.len() > 8
            || m.allowed_hosts
                .iter()
                .any(|h| !valid_allowed_host(h) || !hosts.insert(h.as_str()))
        {
            return Err("allowedHosts 最多 8 个有效且不重复的公开 HTTPS 域名".into());
        }
        if m.declares("network.fetch") != !m.allowed_hosts.is_empty() {
            return Err("network.fetch 权限与 allowedHosts 声明必须同时存在".into());
        }
        Ok(m)
    }
    pub fn declares(&self, p: &str) -> bool {
        self.permissions.required.contains(p) || self.permissions.optional.contains(p)
    }
}
pub fn valid_allowed_host(host: &str) -> bool {
    if !(3..=253).contains(&host.len())
        || !host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        || !host.contains('.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return false;
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.parse::<std::net::IpAddr>().is_ok()
    {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels
        .iter()
        .any(|l| l.is_empty() || l.len() > 63 || l.starts_with('-') || l.ends_with('-'))
    {
        return false;
    }
    !labels
        .last()
        .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit()))
}
pub fn valid_id(s: &str) -> bool {
    (3..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        && !s.starts_with('.')
        && !s.ends_with('.')
}
pub fn safe_path(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 240
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-'))
        && !s.contains(['\\', ':', '%', '?', '#'])
        && Path::new(s)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        && !s.split('/').any(|c| c.is_empty() || c == "." || c == "..")
}
fn supported(path: &str) -> bool {
    matches!(
        Path::new(path).extension().and_then(|x| x.to_str()),
        Some(
            "html"
                | "js"
                | "mjs"
                | "css"
                | "json"
                | "svg"
                | "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "woff2"
                | "txt"
        )
    )
}

pub type Assets = Arc<BTreeMap<String, Vec<u8>>>;
#[derive(Clone)]
pub struct Package {
    pub manifest: Manifest,
    pub digest: String,
    pub assets: Assets,
}
fn digest(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut h = Sha256::new();
    for (name, bytes) in files {
        h.update((name.len() as u64).to_le_bytes());
        h.update(name.as_bytes());
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    }
    format!("{:x}", h.finalize())
}
fn reparse(m: &fs::Metadata) -> bool {
    if m.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}
pub fn read_package(root: &Path, builtin: bool) -> Result<Package, String> {
    if reparse(&fs::symlink_metadata(root).map_err(|e| e.to_string())?) {
        return Err("不接受符号链接或目录联接".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    let mut total = 0;
    fn walk(
        dir: &Path,
        root: &Path,
        files: &mut BTreeMap<String, Vec<u8>>,
        total: &mut usize,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 8 {
            return Err("目录层级过深".into());
        }
        for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            let path = item.path();
            let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if reparse(&meta) {
                return Err("包中不允许符号链接或目录联接".into());
            }
            if meta.is_dir() {
                walk(&path, root, files, total, depth + 1)?;
            } else if meta.is_file() {
                let name = path
                    .strip_prefix(root)
                    .map_err(|_| "路径越界")?
                    .to_str()
                    .ok_or("非 UTF-8 路径")?
                    .replace('\\', "/");
                if !safe_path(&name) || !supported(&name) {
                    return Err(format!("不支持的包文件：{name}"));
                }
                if files.len() >= 128 || meta.len() > MAX_PACKAGE_BYTES as u64 {
                    return Err("包超过文件数或大小限制".into());
                }
                let bytes = fs::read(&path).map_err(|e| e.to_string())?;
                *total += bytes.len();
                if *total > MAX_PACKAGE_BYTES {
                    return Err("插件包超过 8 MiB".into());
                }
                files.insert(name, bytes);
            } else {
                return Err("不支持的文件类型".into());
            }
        }
        Ok(())
    }
    walk(&root, &root, &mut files, &mut total, 0)?;
    package_from_assets(files, builtin)
}
pub fn package_from_assets(
    files: BTreeMap<String, Vec<u8>>,
    builtin: bool,
) -> Result<Package, String> {
    let m = Manifest::parse(
        files.get("manifest.json").ok_or("缺少 manifest.json")?,
        builtin,
    )?;
    if m.kind == "tab-bar" {
        if files.len() != 1 {
            return Err("声明式标签栏包只允许 manifest.json".into());
        }
    } else if !files.contains_key(&m.entry) {
        return Err("插件入口不存在".into());
    }
    Ok(Package {
        manifest: m,
        digest: digest(&files),
        assets: Arc::new(files),
    })
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Record {
    pub manifest: Manifest,
    pub digest: String,
    pub enabled: bool,
    pub grants: BTreeSet<String>,
    pub builtin: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    version: u32,
    active_shell: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_tab_bar: Option<String>,
    records: Vec<Record>,
}
pub struct Registry {
    pub root: PathBuf,
    pub records: BTreeMap<String, Record>,
    pub active_shell: String,
    pub active_tab_bar: String,
}
impl Registry {
    pub fn open(root: &Path, builtin: &Package) -> Result<Self, String> {
        Self::open_with_components(root, builtin, &[], false)
    }
    pub fn open_with_components(
        root: &Path,
        builtin: &Package,
        components: &[Package],
        legacy_vertical: bool,
    ) -> Result<Self, String> {
        fs::create_dir_all(root.join("packages")).map_err(|e| e.to_string())?;
        fs::create_dir_all(root.join("storage")).map_err(|e| e.to_string())?;
        let mut r = Self {
            root: root.to_owned(),
            records: BTreeMap::new(),
            active_shell: BUILTIN.into(),
            active_tab_bar: if legacy_vertical {
                VERTICAL_TAB_BAR
            } else {
                HORIZONTAL_TAB_BAR
            }
            .into(),
        };
        let config = root.join("state.json");
        if config.exists() {
            let bytes = fs::read(config).map_err(|e| e.to_string())?;
            if bytes.len() > 256 * 1024 {
                return Err("插件状态文件过大".into());
            }
            let c: Config =
                serde_json::from_slice(&bytes).map_err(|e| format!("插件状态文件损坏：{e}"))?;
            if c.version != 1 {
                return Err("插件状态版本不支持".into());
            }
            for row in c.records.into_iter().filter(|row| !row.builtin).take(32) {
                let m = Manifest::parse(&serde_json::to_vec(&row.manifest).unwrap(), row.builtin)?;
                if !valid_digest(&row.digest) || row.grants.iter().any(|p| !m.declares(p)) {
                    return Err("插件状态校验失败".into());
                }
                r.records.insert(m.id.clone(), row);
            }
            r.active_shell = c.active_shell;
            if let Some(id) = c.active_tab_bar {
                r.active_tab_bar = id;
            }
        }
        for package in std::iter::once(builtin).chain(components) {
            r.records.insert(
                package.manifest.id.clone(),
                Record {
                    manifest: package.manifest.clone(),
                    digest: package.digest.clone(),
                    enabled: true,
                    grants: package.manifest.permissions.required.clone(),
                    builtin: true,
                },
            );
        }
        if !r.records.get(&r.active_shell).is_some_and(|p| {
            p.enabled
                && p.manifest.kind == "shell"
                && p.manifest.permissions.required.is_subset(&p.grants)
        }) {
            r.active_shell = BUILTIN.into();
        }
        r.repair_tab_bar();
        r.save()?;
        Ok(r)
    }
    pub fn save(&self) -> Result<(), String> {
        let c = Config {
            version: 1,
            active_shell: self.active_shell.clone(),
            active_tab_bar: Some(self.active_tab_bar.clone()),
            records: self.records.values().cloned().collect(),
        };
        let temp = self.root.join("state.json.tmp");
        fs::write(
            &temp,
            serde_json::to_vec_pretty(&c).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        fs::rename(temp, self.root.join("state.json")).map_err(|e| e.to_string())
    }
    pub fn tab_layout(&self, id: &str) -> Option<TabLayout> {
        self.records
            .get(id)
            .filter(|r| r.enabled && r.grants.contains("ui.tabs.provide"))
            .and_then(|r| r.manifest.tab_layout)
    }
    pub fn select_tab_bar(&mut self, id: &str) -> Result<(), String> {
        if self.tab_layout(id).is_none() {
            return Err("请先启用标签栏插件".into());
        }
        if self.active_tab_bar == id {
            return Ok(());
        }
        // Revalidate an installed snapshot before applying a different provider.
        if !self.records[id].builtin {
            self.package(id)?;
        }
        let previous = std::mem::replace(&mut self.active_tab_bar, id.into());
        self.save().inspect_err(|_| self.active_tab_bar = previous)
    }
    fn repair_tab_bar(&mut self) {
        if self.tab_layout(&self.active_tab_bar).is_none()
            || (!self.records[&self.active_tab_bar].builtin
                && self.package(&self.active_tab_bar).is_err())
        {
            self.active_tab_bar = HORIZONTAL_TAB_BAR.into();
        }
    }
    pub fn install(source: &Path, root: &Path) -> Result<Record, String> {
        let meta = fs::symlink_metadata(source).map_err(|e| e.to_string())?;
        if reparse(&meta) {
            return Err("不接受符号链接或目录联接".into());
        }
        let package = if meta.is_file()
            && source
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            install_zip(source, root)?
        } else {
            read_package(source, false)?
        };
        let target = root.join("packages").join(&package.digest);
        if !target.exists() {
            let stage =
                root.join("packages")
                    .join(format!(".{}-{}", package.digest, std::process::id()));
            if stage.exists() {
                return Err("已有未完成的安装快照，请重试".into());
            }
            fs::create_dir(&stage).map_err(|e| e.to_string())?;
            for (path, bytes) in package.assets.iter() {
                let dest = stage.join(path);
                if let Some(p) = dest.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::write(dest, bytes).map_err(|e| e.to_string())?;
            }
            fs::rename(stage, &target).map_err(|e| e.to_string())?;
        }
        Ok(Record {
            manifest: package.manifest,
            digest: package.digest,
            enabled: false,
            grants: BTreeSet::new(),
            builtin: false,
        })
    }
    pub fn add(&mut self, row: Record) -> Result<(), String> {
        if self.records.len() >= 32 {
            return Err("插件数量已达 32 个上限".into());
        }
        if self.records.contains_key(&row.manifest.id) {
            return Err("该 ID 已安装；请先卸载旧版本".into());
        }
        self.records.insert(row.manifest.id.clone(), row);
        self.save()
    }
    pub fn upsert(&mut self, mut row: Record) -> Result<bool, String> {
        if let Some(existing) = self.records.get(&row.manifest.id) {
            if existing.builtin {
                return Err("内置插件不可覆盖安装".into());
            }
            let declared: BTreeSet<String> = row
                .manifest
                .permissions
                .required
                .union(&row.manifest.permissions.optional)
                .cloned()
                .collect();
            row.grants = existing.grants.intersection(&declared).cloned().collect();
            row.enabled =
                existing.enabled && row.manifest.permissions.required.is_subset(&row.grants);
            self.records.insert(row.manifest.id.clone(), row);
            self.save()?;
            return Ok(true);
        }
        self.add(row)?;
        Ok(false)
    }
    pub fn remove_storage(&self, id: &str) -> Result<(), String> {
        if !valid_id(id) {
            return Err("插件 ID 无效".into());
        }
        let path = self.root.join("storage").join(format!("{id}.json"));
        if path.exists() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn package(&self, id: &str) -> Result<Package, String> {
        let row = self.records.get(id).ok_or("插件未安装")?;
        let p = read_package(&self.root.join("packages").join(&row.digest), false)?;
        if p.digest != row.digest
            || p.manifest.id != id
            || p.manifest.tab_layout != row.manifest.tab_layout
            || p.manifest.commands != row.manifest.commands
        {
            return Err("安装快照已被修改，拒绝加载".into());
        }
        Ok(p)
    }
    pub fn enable(&mut self, id: &str) -> Result<(), String> {
        let row = self.records.get_mut(id).ok_or("插件未安装")?;
        if !row.manifest.permissions.required.is_subset(&row.grants) {
            return Err("尚未授予全部必需权限".into());
        }
        row.enabled = true;
        self.save()
    }
    pub fn disable(&mut self, id: &str) -> Result<(), String> {
        self.records.get_mut(id).ok_or("插件未安装")?.enabled = false;
        if self.active_shell == id {
            self.active_shell = BUILTIN.into();
        }
        self.repair_tab_bar();
        self.save()
    }
    pub fn grant(&mut self, id: &str, p: &str) -> Result<(), String> {
        let row = self.records.get_mut(id).ok_or("插件未安装")?;
        if !row.manifest.declares(p) {
            return Err("权限未在清单中声明".into());
        }
        row.grants.insert(p.into());
        self.save()
    }
    pub fn revoke(&mut self, id: &str, p: &str) -> Result<(), String> {
        let row = self.records.get_mut(id).ok_or("插件未安装")?;
        row.grants.remove(p);
        if row.manifest.permissions.required.contains(p) {
            row.enabled = false;
        }
        self.repair_tab_bar();
        self.save()
    }
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if id == BUILTIN {
            return Err("内置恢复界面不能卸载".into());
        }
        self.records.remove(id).ok_or("插件未安装")?;
        if self.active_shell == id {
            self.active_shell = BUILTIN.into();
        }
        self.repair_tab_bar();
        self.save()
    }
    pub fn storage(
        &self,
        id: &str,
        key: &str,
        value: Option<Value>,
        remove: bool,
    ) -> Result<Value, String> {
        if !self.records.contains_key(id) || !valid_id(id) || key.is_empty() || key.len() > 128 {
            return Err("存储参数无效".into());
        }
        let path = self.root.join("storage").join(format!("{id}.json"));
        let mut data: BTreeMap<String, Value> = if path.exists() {
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            if bytes.len() > MAX_STORAGE_BYTES {
                return Err("存储超过配额".into());
            }
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?
        } else {
            BTreeMap::new()
        };
        if remove {
            data.remove(key);
        } else if let Some(v) = value {
            data.insert(key.into(), v);
        } else {
            return Ok(data.get(key).cloned().unwrap_or(Value::Null));
        }
        let bytes = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_STORAGE_BYTES || data.len() > 128 {
            return Err("插件存储超过 64 KiB 或 128 个键".into());
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        fs::rename(temp, path).map_err(|e| e.to_string())?;
        Ok(Value::Null)
    }
}
fn install_zip(source: &Path, root: &Path) -> Result<Package, String> {
    static ZIP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let meta = fs::metadata(source).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("ZIP 安装源必须是文件".into());
    }
    if meta.len() > MAX_PACKAGE_BYTES as u64 {
        return Err("插件 ZIP 包超过 8 MiB".into());
    }
    struct Guard(PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let packages_dir = root.join("packages");
    fs::create_dir_all(&packages_dir).map_err(|e| e.to_string())?;
    let seq = ZIP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temp = packages_dir.join(format!(".zip-{}-{seq}", std::process::id()));
    if temp.exists() {
        let _ = fs::remove_dir_all(&temp);
    }
    fs::create_dir(&temp).map_err(|e| e.to_string())?;
    let _guard = Guard(temp.clone());

    let mut cmd = std::process::Command::new("tar.exe");
    cmd.arg("-xf").arg(source).arg("-C").arg(&temp);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().map_err(|e| format!("无法解压 ZIP：{e}"))?;
    if !output.status.success() {
        return Err("ZIP 解压失败，请确认压缩包格式有效".into());
    }
    let package_root = locate_zip_root(&temp)?;
    read_package(&package_root, false)
}

fn locate_zip_root(dir: &Path) -> Result<PathBuf, String> {
    if dir.join("manifest.json").is_file() {
        return Ok(dir.to_path_buf());
    }
    let mut subdirs = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() && entry.file_name().to_str() != Some("__MACOSX") {
            subdirs.push(path);
        }
    }
    let with_manifest: Vec<PathBuf> = subdirs
        .iter()
        .filter(|d| d.join("manifest.json").is_file())
        .cloned()
        .collect();
    if with_manifest.len() > 1 {
        return Err("ZIP 包含多个插件目录，请解压后选择具体插件文件夹安装".into());
    }
    if with_manifest.len() == 1 && subdirs.len() == 1 {
        return Ok(with_manifest.into_iter().next().unwrap());
    }
    if with_manifest.len() == 1 {
        return Ok(with_manifest.into_iter().next().unwrap());
    }
    Err("ZIP 包中未找到 manifest.json".into())
}

fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub protocol_version: u32,
    pub request_id: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}
#[derive(Clone, Debug, Serialize)]
pub struct RpcError {
    pub code: &'static str,
    pub message: String,
}
impl RpcError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
pub struct Binding {
    pub plugin: String,
    pub source: String,
    pub subscribed: bool,
    pub preparing: bool,
    window: Instant,
    count: u32,
}
#[derive(Default)]
pub struct Broker {
    pub bindings: HashMap<u64, Binding>,
}
impl Broker {
    pub fn bind(&mut self, view: u64, id: String, source: String, preparing: bool) {
        self.bindings.insert(
            view,
            Binding {
                plugin: id,
                source,
                subscribed: false,
                preparing,
                window: Instant::now(),
                count: 0,
            },
        );
    }
    pub fn unbind(&mut self, view: u64) {
        self.bindings.remove(&view);
    }
    pub fn authorize(
        &mut self,
        registry: &Registry,
        view: u64,
        source: &str,
        raw: &str,
    ) -> Result<Request, RpcError> {
        let b = self
            .bindings
            .get_mut(&view)
            .ok_or_else(|| RpcError::new("E_REVOKED", "实例已撤销"))?;
        if b.source != source {
            return Err(RpcError::new("E_SOURCE", "消息来源不匹配"));
        }
        let row = registry
            .records
            .get(&b.plugin)
            .filter(|p| p.enabled)
            .ok_or_else(|| RpcError::new("E_DISABLED", "插件已停用"))?;
        if raw.len() > 65536 {
            return Err(RpcError::new("E_QUOTA", "消息超过 64 KiB"));
        }
        if b.window.elapsed() > Duration::from_secs(1) {
            b.window = Instant::now();
            b.count = 0;
        }
        b.count += 1;
        if b.count > 64 {
            return Err(RpcError::new("E_RATE_LIMIT", "每秒最多 64 次请求"));
        }
        let req: Request =
            serde_json::from_str(raw).map_err(|_| RpcError::new("E_SCHEMA", "请求格式错误"))?;
        if req.protocol_version != API_VERSION
            || req.request_id.is_empty()
            || req.request_id.len() > 64
            || !req
                .request_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(RpcError::new("E_PROTOCOL", "请求版本或编号无效"));
        }
        let permission = method_permission(&req.method)
            .ok_or_else(|| RpcError::new("E_METHOD", "不支持此方法"))?;
        if b.preparing
            && !matches!(
                req.method.as_str(),
                "ui.ready" | "state.subscribe" | "state.get" | "storage.get" | "host.settings.get"
            )
        {
            return Err(RpcError::new("E_NOT_ACTIVE", "界面尚未提交"));
        }
        if !permission.is_empty() && !row.grants.contains(permission) {
            return Err(RpcError::new(
                "E_PERMISSION_DENIED",
                format!("缺少权限：{permission}"),
            ));
        }
        Ok(req)
    }
}
pub fn method_permission(method: &str) -> Option<&'static str> {
    Some(match method {
        "ui.ready"
        | "state.get"
        | "state.subscribe"
        | "permissions.request"
        | "host.openPlugins"
        | "host.togglePlugins"
        | "host.recovery" => "",
        "host.settings.get" | "host.settings.update" | "host.settings.chooseDownloadFolder" => "",
        "host.tabs.setPinned"
        | "host.tabs.move"
        | "host.tabs.setMuted"
        | "host.tabs.duplicate"
        | "host.tabs.closeOthers"
        | "host.tabs.closeRight"
        | "host.tabs.showMenu" => "",
        "host.plugins.togglePanel" | "host.plugins.setPinned" => "",
        "host.privacy.clearSiteData" | "host.app.checkUpdates" => "",
        "commands.take" => "page.selection.read",
        "net.fetch" => "network.fetch",
        "host.tools.setVerticalTabs"
        | "host.tools.setTabBudget"
        | "host.tools.openTaskManager"
        | "host.tools.openDevTools"
        | "host.tools.openPrivateWindow" => "",
        "tabs.list" => "tabs.read",
        "tabs.create" => "tabs.create",
        "tabs.activate" => "tabs.activate",
        "tabs.close" | "tabs.reopen" => "tabs.close",
        "navigation.home"
        | "navigation.navigate"
        | "navigation.back"
        | "navigation.forward"
        | "navigation.reload"
        | "navigation.stop" => "tabs.navigate",
        "bookmarks.list" => "bookmarks.read",
        "bookmarks.toggle" | "bookmarks.remove" | "bookmarks.rename" => "bookmarks.write",
        "history.list" => "history.read",
        "history.remove" | "history.clear" => "history.clear",
        "downloads.list" => "downloads.read",
        "downloads.action" | "downloads.clear" | "downloads.openFolder" => "downloads.manage",
        "ui.openLibrary" | "ui.toggleLibrary" | "ui.closeLibrary" => "ui.library",
        "ui.setTheme" => "ui.shell.provide",
        "storage.get" | "storage.set" | "storage.remove" => "storage.local",
        "storage.documents.info"
        | "storage.documents.list"
        | "storage.documents.get"
        | "storage.documents.put"
        | "storage.documents.remove" => "storage.local",
        "storage.documents.export" => "files.export",
        _ => return None,
    })
}
pub fn redact(mut state: Value, grants: &BTreeSet<String>) -> Value {
    if !grants.contains("tabs.read") {
        for k in [
            "tabs",
            "active",
            "loading",
            "canBack",
            "canForward",
            "error",
            "newTabVisible",
        ] {
            state.as_object_mut().unwrap().remove(k);
        }
    }
    if !grants.contains("tabs.url.read") {
        state.as_object_mut().unwrap().remove("url");
        if let Some(tabs) = state.get_mut("tabs").and_then(Value::as_array_mut) {
            for t in tabs {
                t.as_object_mut().unwrap().remove("url");
            }
        }
    }
    for (permission, fields) in [
        ("bookmarks.read", &["bookmarks", "bookmarked"][..]),
        ("history.read", &["history"][..]),
        ("downloads.read", &["downloads", "downloadsFolder"][..]),
        ("ui.library", &["panelPlugins"][..]),
    ] {
        if !grants.contains(permission) {
            for f in fields {
                state.as_object_mut().unwrap().remove(*f);
            }
        }
    }
    state
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "light-plugin-test-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn files(
        id: &str,
        kind: &str,
        required: &[&str],
        optional: &[&str],
    ) -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([("manifest.json".into(),serde_json::to_vec(&json!({"manifestVersion":1,"id":id,"name":"Test","version":"0.1.0","apiVersion":1,"kind":kind,"entry":"index.html","permissions":{"required":required,"optional":optional}})).unwrap()),("index.html".into(),b"<!doctype html>test".to_vec())])
    }
    fn builtin() -> Package {
        package_from_assets(files(BUILTIN, "shell", &["ui.shell.provide"], &[]), true).unwrap()
    }
    #[test]
    fn tab_bar_migrates_validates_and_falls_back_independently_of_shell() {
        fn declaration(id: &str, layout: &str) -> BTreeMap<String, Vec<u8>> {
            [(
                "manifest.json".into(),
                serde_json::to_vec(&json!({
                    "manifestVersion":1,"apiVersion":1,"id":id,"name":"标签栏",
                    "version":"0.1.0","kind":"tab-bar","tabLayout":layout,
                    "permissions":{"required":["ui.tabs.provide"]}
                }))
                .unwrap(),
            )]
            .into()
        }
        let builtin_bars = [
            package_from_assets(declaration(HORIZONTAL_TAB_BAR, "horizontal"), true).unwrap(),
            package_from_assets(declaration(VERTICAL_TAB_BAR, "vertical"), true).unwrap(),
        ];
        let tmp = Temp::new();
        let root = tmp.0.join("registry");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("state.json"),
            r#"{"version":1,"activeShell":"builtin.default-shell","records":[]}"#,
        )
        .unwrap();
        let open = |legacy| {
            Registry::open_with_components(&root, &builtin(), &builtin_bars, legacy).unwrap()
        };
        let mut registry = open(true);
        assert_eq!(registry.active_tab_bar, VERTICAL_TAB_BAR);
        assert_eq!(open(false).active_tab_bar, VERTICAL_TAB_BAR);
        let id = "test.declarative-tabs";
        let mut manifest = declaration(id, "vertical");
        assert!(package_from_assets(declaration(id, "diagonal"), false).is_err());
        assert!(package_from_assets(declaration(VERTICAL_TAB_BAR, "vertical"), false).is_err());
        manifest.insert("index.html".into(), b"invalid entry".to_vec());
        assert!(package_from_assets(manifest, false).is_err());
        let source = tmp.0.join("source");
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("manifest.json"),
            &declaration(id, "vertical")["manifest.json"],
        )
        .unwrap();
        registry
            .add(Registry::install(&source, &root).unwrap())
            .unwrap();
        assert!(registry.select_tab_bar(id).is_err());
        registry.grant(id, "ui.tabs.provide").unwrap();
        registry.enable(id).unwrap();
        registry.select_tab_bar(id).unwrap();
        assert_eq!(open(false).active_tab_bar, id);
        registry.revoke(id, "ui.tabs.provide").unwrap();
        assert_eq!(registry.active_tab_bar, HORIZONTAL_TAB_BAR);
        assert_eq!(open(true).active_tab_bar, HORIZONTAL_TAB_BAR);
        assert_eq!(registry.active_shell, BUILTIN);
    }
    fn write_package(path: &Path, id: &str, required: &[&str], optional: &[&str]) {
        fs::create_dir_all(path).unwrap();
        for (name, bytes) in files(id, "panel", required, optional) {
            fs::write(path.join(name), bytes).unwrap();
        }
    }
    fn req(method: &str) -> String {
        json!({"protocolVersion":1,"requestId":"r1","method":method,"params":{}}).to_string()
    }
    #[test]
    fn manifest_rejects_unknown_api_permissions_reserved_identity_and_traversal() {
        for field in ["apiVersion", "permissions", "id", "entry"] {
            let mut data: Value =
                serde_json::from_slice(&files("test.notes", "panel", &[], &[])["manifest.json"])
                    .unwrap();
            data[field] = match field {
                "apiVersion" => json!(99),
                "permissions" => json!({"required":["fs.anything"]}),
                "id" => json!(BUILTIN),
                _ => json!("../secret.html"),
            };
            assert!(
                Manifest::parse(&serde_json::to_vec(&data).unwrap(), false).is_err(),
                "{field}"
            );
        }
        for path in [
            "../a",
            "/absolute",
            "C:/a",
            r"a\b",
            "a//b",
            "a/%2e%2e/b",
            "./x",
            "a?b",
        ] {
            assert!(!safe_path(path), "{path}");
        }
        assert!(safe_path("assets/main.js"));
        let mut panel: Value =
            serde_json::from_slice(&files("test.notes", "panel", &[], &[])["manifest.json"])
                .unwrap();
        panel["newTabPage"] = json!(true);
        assert!(Manifest::parse(&serde_json::to_vec(&panel).unwrap(), false).is_err());
        let mut shell: Value = serde_json::from_slice(
            &files("test.shell", "shell", &["ui.shell.provide"], &[])["manifest.json"],
        )
        .unwrap();
        assert!(
            !Manifest::parse(&serde_json::to_vec(&shell).unwrap(), false)
                .unwrap()
                .new_tab_page
        );
        shell["newTabPage"] = json!(true);
        assert!(
            Manifest::parse(&serde_json::to_vec(&shell).unwrap(), false)
                .unwrap()
                .new_tab_page
        );
    }
    #[test]
    fn installation_is_immutable_and_detects_snapshot_tampering() {
        let temp = Temp::new();
        let source = temp.0.join("source");
        write_package(&source, "test.notes", &["storage.local"], &[]);
        let mut r = Registry::open(&temp.0.join("registry"), &builtin()).unwrap();
        let row = Registry::install(&source, &r.root).unwrap();
        let digest = row.digest.clone();
        r.add(row).unwrap();
        fs::write(source.join("index.html"), b"changed source").unwrap();
        assert_eq!(
            &r.package("test.notes").unwrap().assets["index.html"],
            b"<!doctype html>test"
        );
        fs::write(
            r.root.join("packages").join(digest).join("index.html"),
            b"tampered installed snapshot",
        )
        .unwrap();
        assert!(r.package("test.notes").is_err());
    }
    #[test]
    fn enable_grant_revoke_and_restart_preserve_the_permission_contract() {
        let temp = Temp::new();
        let source = temp.0.join("source");
        write_package(&source, "test.notes", &["storage.local"], &["tabs.read"]);
        let root = temp.0.join("registry");
        let mut r = Registry::open(&root, &builtin()).unwrap();
        r.add(Registry::install(&source, &root).unwrap()).unwrap();
        assert!(!r.records["test.notes"].enabled);
        assert!(r.enable("test.notes").is_err());
        assert!(r.grant("test.notes", "history.read").is_err());
        r.grant("test.notes", "storage.local").unwrap();
        r.enable("test.notes").unwrap();
        r.grant("test.notes", "tabs.read").unwrap();
        let mut r = Registry::open(&root, &builtin()).unwrap();
        assert!(r.records["test.notes"].enabled);
        r.revoke("test.notes", "tabs.read").unwrap();
        assert!(r.records["test.notes"].enabled);
        r.revoke("test.notes", "storage.local").unwrap();
        assert!(!r.records["test.notes"].enabled);
    }
    #[test]
    fn broker_rejects_identity_source_unknown_method_missing_grant_and_revoked_instance() {
        let temp = Temp::new();
        let source = temp.0.join("source");
        write_package(&source, "test.notes", &["storage.local"], &["tabs.read"]);
        let mut r = Registry::open(&temp.0.join("registry"), &builtin()).unwrap();
        r.add(Registry::install(&source, &r.root).unwrap()).unwrap();
        r.grant("test.notes", "storage.local").unwrap();
        r.enable("test.notes").unwrap();
        let mut b = Broker::default();
        let origin = "http://127.0.0.1:4567/index.html?mode=panel";
        b.bind(7, "test.notes".into(), origin.into(), false);
        assert!(b.authorize(&r, 7, origin, &req("storage.get")).is_ok());
        assert!(b
            .authorize(&r, 7, origin, &req("storage.documents.list"))
            .is_ok());
        assert_eq!(
            b.authorize(&r, 7, origin, &req("storage.documents.export"))
                .unwrap_err()
                .code,
            "E_PERMISSION_DENIED"
        );
        assert_eq!(
            b.authorize(&r, 7, "http://evil.test/", &req("storage.get"))
                .unwrap_err()
                .code,
            "E_SOURCE"
        );
        assert_eq!(
            b.authorize(&r, 7, origin, &req("tabs.list"))
                .unwrap_err()
                .code,
            "E_PERMISSION_DENIED"
        );
        assert_eq!(
            b.authorize(&r, 7, origin, &req("host.install"))
                .unwrap_err()
                .code,
            "E_METHOD"
        );
        let mut spoof: Value = serde_json::from_str(&req("storage.get")).unwrap();
        spoof["pluginId"] = json!(BUILTIN);
        assert_eq!(
            b.authorize(&r, 7, origin, &spoof.to_string())
                .unwrap_err()
                .code,
            "E_SCHEMA"
        );
        r.grant("test.notes", "tabs.read").unwrap();
        assert!(b.authorize(&r, 7, origin, &req("tabs.list")).is_ok());
        r.disable("test.notes").unwrap();
        assert_eq!(
            b.authorize(&r, 7, origin, &req("storage.get"))
                .unwrap_err()
                .code,
            "E_DISABLED"
        );
        b.unbind(7);
        assert_eq!(
            b.authorize(&r, 7, origin, &req("storage.get"))
                .unwrap_err()
                .code,
            "E_REVOKED"
        );
    }
    #[test]
    fn broker_limits_rate_size_and_uncommitted_shell_capabilities() {
        let temp = Temp::new();
        let r = Registry::open(&temp.0, &builtin()).unwrap();
        let mut b = Broker::default();
        b.bind(1, BUILTIN.into(), "origin".into(), true);
        assert_eq!(
            b.authorize(&r, 1, "origin", &req("tabs.create"))
                .unwrap_err()
                .code,
            "E_NOT_ACTIVE"
        );
        assert!(b.authorize(&r, 1, "origin", &req("ui.ready")).is_ok());
        assert_eq!(
            b.authorize(&r, 1, "origin", &"x".repeat(65537))
                .unwrap_err()
                .code,
            "E_QUOTA"
        );
        for _ in 0..62 {
            b.authorize(&r, 1, "origin", &req("state.get")).unwrap();
        }
        assert_eq!(
            b.authorize(&r, 1, "origin", &req("state.get"))
                .unwrap_err()
                .code,
            "E_RATE_LIMIT"
        );
    }
    #[test]
    fn snapshots_redact_sensitive_fields_independently() {
        let state = json!({"revision":1,"tabs":[{"id":1,"url":"https://private.test/","title":"A"}],"url":"https://private.test/","active":1,"bookmarks":[1],"bookmarked":true,"history":[2],"downloads":[3],"downloadsFolder":"private","error":"private"});
        let none = redact(state.clone(), &BTreeSet::new());
        for field in [
            "tabs",
            "url",
            "active",
            "bookmarks",
            "bookmarked",
            "history",
            "downloads",
            "downloadsFolder",
            "error",
        ] {
            assert!(none.get(field).is_none(), "{field}");
        }
        let titles = redact(state.clone(), &BTreeSet::from(["tabs.read".into()]));
        assert_eq!(titles["tabs"][0]["title"], "A");
        assert!(titles["tabs"][0].get("url").is_none());
        let urls = redact(
            state,
            &BTreeSet::from(["tabs.read".into(), "tabs.url.read".into()]),
        );
        assert_eq!(urls["tabs"][0]["url"], "https://private.test/");
    }
    #[test]
    fn storage_is_namespaced_bounded_and_survives_uninstall_and_restart() {
        let temp = Temp::new();
        let root = temp.0.join("registry");
        let mut r = Registry::open(&root, &builtin()).unwrap();
        for id in ["test.alpha", "test.beta"] {
            let source = temp.0.join(id);
            write_package(&source, id, &["storage.local"], &[]);
            r.add(Registry::install(&source, &root).unwrap()).unwrap();
        }
        r.storage("test.alpha", "note", Some(json!("中文笔记")), false)
            .unwrap();
        assert_eq!(
            r.storage("test.beta", "note", None, false).unwrap(),
            Value::Null
        );
        assert!(r
            .storage(
                "test.alpha",
                "large",
                Some(json!("x".repeat(MAX_STORAGE_BYTES))),
                false
            )
            .is_err());
        r.remove("test.alpha").unwrap();
        r.add(Registry::install(&temp.0.join("test.alpha"), &root).unwrap())
            .unwrap();
        let r = Registry::open(&root, &builtin()).unwrap();
        assert_eq!(
            r.storage("test.alpha", "note", None, false).unwrap(),
            "中文笔记"
        );
    }

    #[test]
    fn allowed_hosts_validation_matches_network_fetch_permission() {
        for valid in ["api.github.com", "example.org", "sub-1.my-site.co.uk"] {
            assert!(valid_allowed_host(valid), "{valid}");
        }
        for invalid in [
            "*.github.com",
            "localhost",
            "api.localhost",
            "printer.local",
            "svc.internal",
            "127.0.0.1",
            "10.0.0.1",
            "api.github.com:443",
            "https://api.github.com",
            "bad_host.com",
            "-bad.com",
            "bad-.com",
            "singlelabel",
        ] {
            assert!(!valid_allowed_host(invalid), "{invalid}");
        }
        let with_perm_no_hosts = json!({
            "manifestVersion":1,"id":"test.net","name":"Net","version":"0.1.0",
            "apiVersion":1,"kind":"panel","entry":"index.html",
            "permissions":{"required":["network.fetch"],"optional":[]}
        });
        assert!(Manifest::parse(&serde_json::to_vec(&with_perm_no_hosts).unwrap(), false).is_err());

        let with_hosts_no_perm = json!({
            "manifestVersion":1,"id":"test.net","name":"Net","version":"0.1.0",
            "apiVersion":1,"kind":"panel","entry":"index.html",
            "permissions":{"required":[],"optional":[]},
            "allowedHosts":["api.github.com"]
        });
        assert!(Manifest::parse(&serde_json::to_vec(&with_hosts_no_perm).unwrap(), false).is_err());

        let valid_net = json!({
            "manifestVersion":1,"id":"test.net","name":"Net","version":"0.1.0",
            "apiVersion":1,"kind":"panel","entry":"index.html",
            "permissions":{"required":["network.fetch"],"optional":[]},
            "allowedHosts":["api.github.com"]
        });
        let parsed = Manifest::parse(&serde_json::to_vec(&valid_net).unwrap(), false).unwrap();
        assert_eq!(parsed.allowed_hosts, vec!["api.github.com"]);
    }

    #[test]
    fn upsert_updates_in_place_and_revalidates_new_required_permissions() {
        let temp = Temp::new();
        let root = temp.0.join("registry");
        let mut r = Registry::open(&root, &builtin()).unwrap();

        let v1_dir = temp.0.join("v1");
        write_package(&v1_dir, "test.up", &["storage.local"], &[]);
        assert!(!r
            .upsert(Registry::install(&v1_dir, &root).unwrap())
            .unwrap());
        r.grant("test.up", "storage.local").unwrap();
        r.enable("test.up").unwrap();
        assert!(r.records["test.up"].enabled);

        let v2_dir = temp.0.join("v2");
        write_package(&v2_dir, "test.up", &["storage.local"], &["tabs.read"]);
        fs::write(v2_dir.join("index.html"), b"<!doctype html>v2").unwrap();
        assert!(r
            .upsert(Registry::install(&v2_dir, &root).unwrap())
            .unwrap());
        assert!(r.records["test.up"].enabled);
        assert_eq!(
            &r.package("test.up").unwrap().assets["index.html"],
            b"<!doctype html>v2"
        );

        let v3_dir = temp.0.join("v3");
        write_package(
            &v3_dir,
            "test.up",
            &["storage.local", "bookmarks.read"],
            &[],
        );
        assert!(r
            .upsert(Registry::install(&v3_dir, &root).unwrap())
            .unwrap());
        assert!(!r.records["test.up"].enabled);

        r.storage("test.up", "k", Some(json!(123)), false).unwrap();
        r.remove_storage("test.up").unwrap();
        assert_eq!(r.storage("test.up", "k", None, false).unwrap(), Value::Null);
    }

    #[test]
    fn install_supports_zip_packages() {
        let temp = Temp::new();
        let src = temp.0.join("pkg");
        write_package(&src, "test.zipped", &["storage.local"], &[]);
        let zip_path = temp.0.join("plugin.zip");
        let status = std::process::Command::new("tar.exe")
            .args(["-a", "-cf"])
            .arg(&zip_path)
            .args(["-C"])
            .arg(&src)
            .arg(".")
            .status()
            .unwrap();
        assert!(status.success());

        let root = temp.0.join("registry");
        let mut r = Registry::open(&root, &builtin()).unwrap();
        let row = Registry::install(&zip_path, &root).unwrap();
        assert_eq!(row.manifest.id, "test.zipped");
        r.add(row).unwrap();
        assert_eq!(
            &r.package("test.zipped").unwrap().assets["index.html"],
            b"<!doctype html>test"
        );
    }
}
