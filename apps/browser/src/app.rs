use crate::{
    data::{self, Database, Download, Job, Library, Reply},
    server::{Journal, Servers},
};
use browser_core::{
    address_url, navigation_url, origin, persistent_url, runtime_url, safe_filename,
    tabbed_workbench_layout, trusted_source, Session, TabRecord, MAX_TABS, NEW_TAB,
};
use engine_webview2::{
    create_environment, runtime_version, text, EventKind, Sink, View, ViewEvent, ViewOptions,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    fs::OpenOptions,
    path::PathBuf,
    rc::Rc,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use webview2_com::{
    BytesReceivedChangedEventHandler, Microsoft::Web::WebView2::Win32::*, StateChangedEventHandler,
};
use windows::{
    core::{w, Result, BOOL, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE},
            Gdi::*,
        },
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{
            Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
};
const WAKE: u32 = WM_APP + 1;
const SAVE_TIMER: usize = 7;
const DOWNLOAD_TIMER: usize = 8;
const PLUGIN_TIMER: usize = 9;
const SIDEBAR_TIMER: usize = 10;
const RECOVERY: usize = 101;
const REBUILD: usize = 201;
const RELOAD_PAGE: usize = 202;
const CLOSE_LIBRARY: usize = 203;
const FOCUS_PAGE: usize = 204;
const HANG_UI: usize = 205;
const PROTECTION: &str = r#"JSON.stringify({dirty:[...document.querySelectorAll('input,textarea,select,[contenteditable]')].some(e=>e.isContentEditable||(e.tagName==='SELECT'?[...e.options].some(o=>o.selected!==o.defaultSelected):e.type==='checkbox'||e.type==='radio'?e.checked!==e.defaultChecked:e.type==='file'?e.files.length>0:e.value!==e.defaultValue)),media:[...document.querySelectorAll('video,audio')].some(e=>!e.paused&&!e.ended)})"#;
thread_local! {static APP:RefCell<Option<Rc<App>>>=const{RefCell::new(None)};}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Shell,
    Page(u64),
    Library,
}
struct Slot {
    role: Role,
    view: View,
}
struct TabState {
    view: Option<u64>,
    loading: bool,
    error: Option<String>,
    native_back: bool,
    native_forward: bool,
    last_use: u64,
    protected: bool,
    cache_probe: u64,
    traverse: Option<usize>,
    actual_url: String,
    virtual_history: bool,
    focus_on_create: bool,
}
impl Default for TabState {
    fn default() -> Self {
        Self {
            view: None,
            loading: false,
            error: None,
            native_back: false,
            native_forward: false,
            last_use: 0,
            protected: true,
            cache_probe: 0,
            traverse: None,
            actual_url: String::new(),
            virtual_history: false,
            focus_on_create: false,
        }
    }
}
struct State {
    env_ui: Option<ICoreWebView2Environment>,
    env_web: Option<ICoreWebView2Environment>,
    views: HashMap<u64, Slot>,
    pending: HashMap<u64, Role>,
    next_view: u64,
    session: Session,
    tabs: HashMap<u64, TabState>,
    clock: u64,
    focused: Role,
    library: Library,
    panel: String,
    sidebar: Option<HWND>,
    recovery: Option<HWND>,
    recovery_text: Option<HWND>,
    operations: HashMap<u64, (u64, ICoreWebView2DownloadOperation)>,
    retired_downloads: HashMap<u64, Vec<ICoreWebView2DownloadOperation>>,
    resumes: HashMap<u64, Instant>,
    next_download: u64,
    message: String,
    startup_ms: u128,
    recoveries: u32,
}
enum Event {
    Environment {
        ui: bool,
        result: Result<ICoreWebView2Environment>,
    },
    Created {
        role: Role,
        id: u64,
        result: Result<View>,
    },
    View(ViewEvent),
    DownloadChanged(u64, ICoreWebView2DownloadOperation),
}
struct App {
    hwnd: HWND,
    shell_host: HWND,
    private: bool,
    dark: Cell<bool>,
    state: RefCell<State>,
    queue: RefCell<VecDeque<Event>>,
    servers: Servers,
    journal: Journal,
    db: Database,
    db_rx: Receiver<Reply>,
    started: Instant,
    runtime: String,
    downloads: PathBuf,
    settings: RefCell<crate::settings::Store>,
    splitter: Cell<HWND>,
    sidebar_drag: RefCell<Option<workbench::SidebarDrag>>,
    sidebar_motion: RefCell<Option<workbench::SidebarMotion>>,
    extensions: RefCell<Option<extensions::Extensions>>,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Ready,
    NewTab { url: Option<String> },
    ActivateTab { id: u64 },
    CloseTab { id: u64 },
    ReopenTab,
    Navigate { url: String },
    Home { url: Option<String> },
    Back,
    Forward,
    Reload,
    Stop,
    Bookmark,
    Library { panel: String },
    ToggleLibrary { panel: String },
    CloseLibrary,
    RemoveBookmark { id: i64 },
    RenameBookmark { id: i64, title: String },
    RemoveHistory { id: i64 },
    ClearHistory,
    OpenLink { url: String },
    DownloadAction { id: u64, kind: String },
    ClearDownloads,
    OpenDownloadsFolder,
    Recovery,
    RefreshLibrary,
}
pub fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or("无法定位程序目录")?;
    let root = if dir
        .parent()
        .is_some_and(|p| p.file_name().is_some_and(|n| n == "target"))
    {
        dir.parent().and_then(|p| p.parent()).unwrap_or(dir)
    } else {
        dir
    };
    let private = std::env::args_os().any(|arg| arg == "--private");
    let private_data = private.then(private_window::Data::create).transpose()?;
    let data = if let Some(data) = &private_data {
        data.0.clone()
    } else if let Some(data) = std::env::var_os("LIGHT_BROWSER_DATA") {
        PathBuf::from(data)
    } else if dir.join("LightWindow.installed").is_file() {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("无法定位本机应用数据目录")?)
            .join("LightWindow")
    } else {
        root.join(".runtime")
    };
    let downloads = if private {
        private_window::downloads_folder()?
    } else {
        let downloads = data.join("downloads");
        std::fs::create_dir_all(&downloads)?;
        downloads
    };
    for p in ["profiles/ui", "profiles/web"] {
        std::fs::create_dir_all(data.join(p))?;
    }
    let _instance = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("browser.lock"))?;
    _instance
        .try_lock()
        .map_err(|_| "此数据目录已被另一个浏览器实例使用")?;
    let journal = if private {
        Journal::disabled()
    } else {
        Journal::open(&data.join("latest-events.jsonl"))?
    };
    let panic_log = journal.clone();
    std::panic::set_hook(Box::new(move |info| {
        panic_log.record("panic", json!({"message":info.to_string()}))
    }));
    let runtime = runtime_version()?;
    let servers = Servers::start(journal.clone())?;
    let settings = crate::settings::Store::open(data.join("browser-settings.json"));
    let extensions =
        extensions::Extensions::open(&data.join("plugins"), settings.value.vertical_tabs)?;
    let hwnd = unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: w!("LightBrowserM1"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut _),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("LightBrowserM1"),
            if private {
                w!("LightWindow · 无痕")
            } else {
                w!("LightWindow")
            },
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1320,
            920,
            None,
            None,
            Some(instance),
            None,
        )?
    };
    crate::dialogs::set_icon(hwnd, private);
    for (id, title) in [(301, "—"), (302, "□"), (303, "×")] {
        control(
            hwnd,
            "BUTTON",
            title,
            id,
            [0, 0, 46, 38],
            WINDOW_STYLE(BS_OWNERDRAW as u32),
        )?;
    }
    let shell_host = control(
        hwnd,
        "STATIC",
        "",
        103,
        [0, 0, 1, 1],
        WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
    )?;
    let (db_tx, db_rx) = mpsc::channel();
    let window_id = hwnd.0 as usize;
    let database_path = if private {
        PathBuf::from(":memory:")
    } else {
        data.join("browser.sqlite3")
    };
    let (db, mut initial) = Database::start(&database_path, move |reply| {
        let _ = db_tx.send(reply);
        let _ =
            unsafe { PostMessageW(Some(HWND(window_id as *mut _)), WAKE, WPARAM(0), LPARAM(0)) };
    })?;
    initial.session = settings.value.startup_session(initial.session);
    initial.session.normalize();
    for t in initial
        .session
        .tabs
        .iter_mut()
        .chain(&mut initial.session.closed)
    {
        t.url = runtime_url(&t.url, &servers.fixture);
        for u in &mut t.entries {
            *u = runtime_url(u, &servers.fixture);
        }
    }
    let tabs = initial
        .session
        .tabs
        .iter()
        .map(|t| (t.id, TabState::default()))
        .collect();
    let next_download = initial
        .library
        .downloads
        .iter()
        .map(|d| d.id)
        .max()
        .unwrap_or(0)
        + 1;
    let restored = initial.session.tabs.len();
    let state = State {
        env_ui: None,
        env_web: None,
        views: HashMap::new(),
        pending: HashMap::new(),
        next_view: 1,
        session: initial.session,
        tabs,
        clock: 0,
        focused: Role::Shell,
        library: initial.library,
        panel: "bookmarks".into(),
        sidebar: None,
        recovery: None,
        recovery_text: None,
        operations: HashMap::new(),
        retired_downloads: HashMap::new(),
        resumes: HashMap::new(),
        next_download,
        message: if !extensions.warning.is_empty() {
            extensions.warning.clone()
        } else if initial.recovered {
            format!("已恢复异常退出前的 {restored} 个标签")
        } else {
            String::new()
        },
        startup_ms: 0,
        recoveries: 0,
    };
    let app = Rc::new(App {
        hwnd,
        shell_host,
        private,
        dark: Cell::new(false),
        state: RefCell::new(state),
        queue: RefCell::new(VecDeque::new()),
        servers,
        journal,
        db,
        db_rx,
        started,
        runtime,
        downloads,
        settings: RefCell::new(settings),
        splitter: Cell::new(HWND::default()),
        sidebar_drag: RefCell::new(None),
        sidebar_motion: RefCell::new(None),
        extensions: RefCell::new(Some(extensions)),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    app.journal.record("startup",json!({"stage":"M3","hostPid":std::process::id(),"runtime":app.runtime,"uiOrigin":app.servers.ui,"fixtureOrigin":app.servers.fixture,"restoredTabs":restored,"liveTabBudget":app.settings.borrow().value.live_tab_budget,"dpi":unsafe{GetDpiForWindow(hwnd)}}));
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
    }
    for (ui, name) in [(true, "ui"), (false, "web")] {
        let weak = Rc::downgrade(&app);
        create_environment(&data.join("profiles").join(name), move |result| {
            if let Some(app) = weak.upgrade() {
                app.enqueue(Event::Environment { ui, result });
            }
        })?;
    }
    unsafe {
        let mut msg = MSG::default();
        loop {
            let status = GetMessageW(&mut msg, None, 0, 0);
            if status.0 <= 0 {
                break;
            }
            if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_F12.0 as usize {
                app.show_recovery();
                continue;
            }
            let recovery = app.state.borrow().recovery;
            if recovery.is_some_and(|h| {
                IsWindowVisible(h).as_bool() && IsDialogMessageW(h, &msg).as_bool()
            }) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let old = std::mem::take(&mut app.state.borrow_mut().views);
    drop(old);
    app.journal.record("shutdown", json!({"normal":true}));
    APP.with(|a| *a.borrow_mut() = None);
    drop(app);
    unsafe {
        CoUninitialize();
    }
    Ok(())
}
impl App {
    fn enqueue(&self, e: Event) {
        let mut queue = self.queue.borrow_mut();
        let needs_wake = queue.is_empty();
        queue.push_back(e);
        if needs_wake {
            let _ = unsafe { PostMessageW(Some(self.hwnd), WAKE, WPARAM(0), LPARAM(0)) };
        }
    }
    fn sink(self: &Rc<Self>) -> Sink {
        let weak = Rc::downgrade(self);
        Rc::new(move |e| {
            if let Some(app) = weak.upgrade() {
                app.enqueue(Event::View(e));
            }
        })
    }
    fn fail(&self, s: &str) {
        self.journal.record("error", json!({"message":s}));
        self.state.borrow_mut().message = format!("操作失败：{s}");
        self.publish();
    }
    fn send_db(&self, job: Job) {
        if let Err(e) = self.db.send(job) {
            self.fail(&e);
        }
    }
    fn session(&self) -> Session {
        let mut s = self.state.borrow().session.clone();
        for t in s.tabs.iter_mut().chain(s.closed.iter_mut()) {
            t.url = persistent_url(&t.url, &self.servers.fixture);
            for u in &mut t.entries {
                *u = persistent_url(u, &self.servers.fixture);
            }
        }
        s
    }
    fn checkpoint(&self) {
        unsafe {
            SetTimer(Some(self.hwnd), SAVE_TIMER, 400, None);
        }
    }
    fn drain(self: &Rc<Self>) {
        self.poll_extensions();
        while let Ok(reply) = self.db_rx.try_recv() {
            match reply {
                Reply::Document {
                    view,
                    request,
                    plugin,
                    permission,
                    result,
                } => {
                    self.document_reply(view, &request, &plugin, permission, result);
                }
                Reply::Error(e) => self.fail(&e),
                Reply::Library(mut lib) => {
                    let mut s = self.state.borrow_mut();
                    for current in &s.library.downloads {
                        if s.operations.contains_key(&current.id) {
                            if let Some(row) = lib.downloads.iter_mut().find(|d| d.id == current.id)
                            {
                                *row = current.clone();
                            } else {
                                lib.downloads.push(current.clone());
                            }
                        }
                    }
                    lib.downloads.sort_by_key(|d| std::cmp::Reverse(d.id));
                    s.library = lib;
                }
            }
        }
        loop {
            let e = self.queue.borrow_mut().pop_front();
            let Some(e) = e else {
                break;
            };
            if let Err(err) = self.handle(e) {
                self.fail(&err.to_string());
            }
        }
        self.publish();
    }
    fn handle(self: &Rc<Self>, e: Event) -> Result<()> {
        match e {
            Event::Environment { ui, result } => {
                let env = result?;
                if ui {
                    self.state.borrow_mut().env_ui = Some(env);
                    self.create(Role::Shell)?;
                } else {
                    self.state.borrow_mut().env_web = Some(env);
                    let id = self.state.borrow().session.active;
                    self.ensure_page(id)?;
                }
            }
            Event::Created { role, id, result } => {
                if self.state.borrow_mut().pending.remove(&id) != Some(role) {
                    return Ok(());
                }
                let view = match result {
                    Ok(view) => view,
                    Err(error) if role == Role::Shell => {
                        self.shell_failed(id, &error.to_string());
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                };
                let pid = view.pid();
                let messaging = view.messaging_enabled()?;
                if matches!(role, Role::Page(_)) {
                    self.apply_page_settings(&view);
                    if !self.private && self.extensions.borrow().is_some() {
                        let weak = Rc::downgrade(self);
                        if let Err(error) = view.add_selection_menu(move || {
                            weak.upgrade()
                                .map(|app| app.selection_menu_commands())
                                .unwrap_or_default()
                        }) {
                            self.journal.record(
                                "selection_menu_unavailable",
                                json!({"error":error.to_string()}),
                            );
                        }
                    }
                }
                {
                    let mut s = self.state.borrow_mut();
                    if let Role::Page(tab) = role {
                        if !s.tabs.contains_key(&tab) {
                            return Ok(());
                        }
                        s.tabs.get_mut(&tab).unwrap().view = Some(id);
                    }
                    s.views.insert(id, Slot { role, view });
                }
                self.journal.record("view_created",json!({"id":id,"role":format!("{role:?}"),"pid":pid,"messagingEnabled":messaging}));
                self.resize();
                if let Role::Page(tab) = role {
                    let focus = {
                        let mut s = self.state.borrow_mut();
                        let active = s.session.active == tab;
                        s.tabs
                            .get_mut(&tab)
                            .is_some_and(|t| std::mem::take(&mut t.focus_on_create) && active)
                    };
                    if focus {
                        self.focus_role(role);
                    }
                }
                if role == Role::Library {
                    self.focus_role(role);
                }
                if let Role::Page(tab) = role {
                    self.probe_background_tab(tab);
                }
                self.trim_cache();
            }
            Event::DownloadChanged(id, operation) => {
                let current = self.state.borrow().operations.get(&id).map(|t| t.1.clone());
                if current.as_ref() == Some(&operation) {
                    self.download_progress(id)?;
                }
            }
            Event::View(e) => {
                let role = self.state.borrow().views.get(&e.id).map(|v| v.role);
                let Some(role) = role else {
                    if let EventKind::DownloadRequested(args, deferral) = e.kind {
                        unsafe {
                            let _ = args.SetCancel(true);
                            let _ = deferral.Complete();
                        }
                    } else if let EventKind::ScriptDialog(_, deferral) = e.kind {
                        unsafe {
                            deferral.Complete()?;
                        }
                    }
                    return Ok(());
                };
                match e.kind {
                    EventKind::ScriptDialog(args, deferral) => {
                        let result = (|| -> Result<()> {
                            let active = matches!(role,Role::Page(tab) if tab==self.state.borrow().session.active);
                            if !active {
                                return Ok(());
                            }
                            unsafe {
                                let uri = text(|p| args.Uri(p))?;
                                let message = text(|p| args.Message(p))?;
                                let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT;
                                args.Kind(&mut kind)?;
                                let prompt = kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT;
                                let initial = if prompt {
                                    Some(text(|p| args.DefaultText(p))?)
                                } else {
                                    None
                                };
                                let title = if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD
                                {
                                    "离开这个网页？"
                                } else {
                                    "网页提示"
                                };
                                let content = format!("来自 {}\r\n\r\n{}", origin(&uri), message);
                                let response = crate::dialogs::show(
                                    Some(self.hwnd),
                                    self.dark.get(),
                                    crate::dialogs::Options {
                                        title,
                                        message: &content,
                                        accept: "确定",
                                        cancel: if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT {
                                            None
                                        } else {
                                            Some("取消")
                                        },
                                        input: initial.as_deref(),
                                    },
                                );
                                if response.accepted {
                                    if prompt {
                                        let value: Vec<u16> =
                                            response.text.encode_utf16().chain(Some(0)).collect();
                                        args.SetResultText(PCWSTR(value.as_ptr()))?;
                                    }
                                    args.Accept()?;
                                }
                            }
                            Ok(())
                        })();
                        unsafe {
                            deferral.Complete()?;
                        }
                        result?;
                    }
                    EventKind::Started(url) => {
                        if let Role::Page(tab) = role {
                            if let Some(t) = self.state.borrow_mut().tabs.get_mut(&tab) {
                                t.loading = true;
                                t.error = None;
                            }
                        }
                        self.journal.record(
                            "navigation_started",
                            json!({"viewId":e.id,"origin":origin(&url)}),
                        );
                    }
                    EventKind::Source(url) => {
                        if let Role::Page(tab) = role {
                            let mut s = self.state.borrow_mut();
                            let mut traversal = None;
                            if let Some(t) = s.tabs.get_mut(&tab) {
                                t.actual_url = url.clone();
                                traversal = t.traverse.take();
                            }
                            if let Some(record) = s.session.tabs.iter_mut().find(|t| t.id == tab) {
                                record.commit(url, traversal);
                            }
                            drop(s);
                            self.checkpoint();
                            self.resize();
                        }
                    }
                    EventKind::Title(title) => {
                        if let Role::Page(tab) = role {
                            let update = {
                                let mut s = self.state.borrow_mut();
                                s.session.tabs.iter_mut().find(|t| t.id == tab).map(|t| {
                                    t.title = if t.url == NEW_TAB {
                                        "新标签页".into()
                                    } else {
                                        title.chars().take(500).collect()
                                    };
                                    (
                                        persistent_url(&t.url, &self.servers.fixture),
                                        t.title.clone(),
                                    )
                                })
                            };
                            if let Some((u, t)) = update {
                                self.send_db(Job::Title(u, t));
                                self.checkpoint();
                            }
                        }
                    }
                    EventKind::Completed(ok, error) => {
                        if let Role::Page(tab) = role {
                            if self
                                .state
                                .borrow()
                                .session
                                .tabs
                                .iter()
                                .any(|t| t.id == tab && t.url == NEW_TAB)
                            {
                                if let Some(v) = self.state.borrow().views.get(&e.id) {
                                    let _ =
                                        v.view.evaluate(&self.blank_theme_script(), "blank_theme");
                                }
                            }
                            let mut s = self.state.borrow_mut();
                            if let Some(t) = s.tabs.get_mut(&tab) {
                                t.loading = false;
                                t.error = (!ok).then(|| format!("网页加载失败（{error}）"));
                            }
                            let record = s.session.tabs.iter().find(|t| t.id == tab).cloned();
                            drop(s);
                            if ok && !self.private && self.settings.borrow().value.record_history {
                                if let Some(t) = record {
                                    if t.url != NEW_TAB {
                                        self.send_db(Job::Visit(
                                            persistent_url(&t.url, &self.servers.fixture),
                                            t.title,
                                        ));
                                    }
                                }
                            }
                            self.checkpoint();
                            self.trim_cache();
                        }
                        self.journal.record(
                            "navigation_completed",
                            json!({"viewId":e.id,"ok":ok,"error":error}),
                        );
                    }
                    EventKind::History(back, forward) => {
                        if let Role::Page(tab) = role {
                            if let Some(t) = self.state.borrow_mut().tabs.get_mut(&tab) {
                                t.native_back = back;
                                t.native_forward = forward;
                            }
                        }
                    }
                    EventKind::Focus => {
                        self.state.borrow_mut().focused = role;
                    }
                    EventKind::Message { source, json: body } => {
                        if self.extensions.borrow().is_some() {
                            self.extension_message(e.id, &source, &body);
                            return Ok(());
                        }
                        let valid = self
                            .state
                            .borrow()
                            .views
                            .get(&e.id)
                            .and_then(|v| v.view.expected_source.as_ref())
                            .is_some_and(|expected| trusted_source(&source, expected));
                        if !valid {
                            self.journal
                                .record("bridge_rejected", json!({"reason":"source"}));
                            return Ok(());
                        }
                        match serde_json::from_str::<Command>(&body) {
                            Ok(cmd) => self.command(cmd)?,
                            Err(_) => self
                                .journal
                                .record("bridge_rejected", json!({"reason":"schema"})),
                        }
                    }
                    EventKind::Popup(url) => {
                        if let Ok(url) = navigation_url(&url) {
                            self.new_tab(url)?;
                        }
                    }
                    EventKind::Failed(kind) => {
                        self.journal
                            .record("process_failed", json!({"viewId":e.id,"kind":kind}));
                        self.state.borrow_mut().message =
                            "网页视图发生故障，可从原生恢复入口重新加载".into();
                        if role == Role::Shell {
                            self.shell_failed(e.id, "界面进程异常");
                        }
                    }
                    EventKind::Shortcut(action) => self.shortcut(action)?,
                    EventKind::SelectionCommand(invocation) => {
                        self.selection_command(e.id, invocation)
                    }
                    EventKind::DownloadRequested(args, deferral) => {
                        let result = self.download_start(role, &args);
                        unsafe {
                            if result.is_err() {
                                let _ = args.SetCancel(true);
                            }
                            deferral.Complete()?;
                        }
                        result?;
                    }
                    EventKind::Script { tag, ok, result } => {
                        let probe = tag
                            .strip_prefix("cache_protection:")
                            .and_then(|generation| generation.parse::<u64>().ok());
                        if probe.is_some() || tag == "close_check" {
                            let protected = if ok {
                                serde_json::from_str::<String>(&result)
                                    .ok()
                                    .and_then(|s| {
                                        serde_json::from_str::<serde_json::Value>(&s).ok()
                                    })
                                    .map(|v| {
                                        v["dirty"].as_bool().unwrap_or(true)
                                            || v["media"].as_bool().unwrap_or(true)
                                    })
                                    .unwrap_or(true)
                            } else {
                                true
                            };
                            if let Role::Page(tab) = role {
                                if tag == "close_check" {
                                    if !protected
                                        || confirm(
                                            self.hwnd,
                                            "此标签可能包含未保存内容。仍然关闭？",
                                        )
                                    {
                                        self.close_tab_now(tab)?;
                                    }
                                } else {
                                    {
                                        let mut state = self.state.borrow_mut();
                                        if state.session.active == tab {
                                            return Ok(());
                                        }
                                        let Some(runtime) = state.tabs.get_mut(&tab) else {
                                            return Ok(());
                                        };
                                        if probe != Some(runtime.cache_probe) {
                                            return Ok(());
                                        }
                                        runtime.protected = protected;
                                    }
                                    if let Some(v) = self.state.borrow().views.get(&e.id) {
                                        let _ = v.view.background();
                                    }
                                    self.trim_cache();
                                }
                            }
                        } else if tag == "suspend" {
                            if let Role::Page(tab) = role {
                                if self.state.borrow().session.active == tab {
                                    if let Some(v) = self.state.borrow().views.get(&e.id) {
                                        let _ = v.view.resume();
                                    }
                                }
                            }
                            self.journal.record(
                                "suspend",
                                json!({"viewId":e.id,"ok":ok,"suspended":result}),
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn create(self: &Rc<Self>, role: Role) -> Result<()> {
        if !matches!(role, Role::Page(_)) && self.extensions.borrow().is_some() {
            return self.create_extension(role);
        }
        let (env, parent, id, url) = {
            let mut s = self.state.borrow_mut();
            let env = if matches!(role, Role::Page(_)) {
                s.env_web.clone()
            } else {
                s.env_ui.clone()
            }
            .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            let id = s.next_view;
            s.next_view += 1;
            s.pending.insert(id, role);
            let parent = if role == Role::Library {
                s.sidebar.unwrap_or(self.hwnd)
            } else {
                self.hwnd
            };
            let url = if let Role::Page(tab) = role {
                let (url, restoring) = s
                    .session
                    .tabs
                    .iter()
                    .find(|t| t.id == tab)
                    .map(|t| (t.url.clone(), t.entries.len() > 1))
                    .unwrap_or((NEW_TAB.into(), false));
                if restoring {
                    if let Some(t) = s.tabs.get_mut(&tab) {
                        t.virtual_history = true;
                    }
                }
                url
            } else {
                format!(
                    "{}/?mode={}",
                    self.servers.ui,
                    if role == Role::Shell {
                        "shell"
                    } else {
                        "library"
                    }
                )
            };
            (env, parent, id, url)
        };
        let weak = Rc::downgrade(self);
        View::create(
            &env,
            parent,
            id,
            url,
            ViewOptions {
                trusted: matches!(role, Role::Shell | Role::Library),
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
    fn ensure_page(self: &Rc<Self>, id: u64) -> Result<()> {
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
    fn activate(self: &Rc<Self>, id: u64) -> Result<()> {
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
    fn probe_background_tab(&self, tab: u64) {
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
    fn new_tab(self: &Rc<Self>, url: String) -> Result<()> {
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
    fn close_tab(self: &Rc<Self>, id: u64) -> Result<()> {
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
    fn close_tab_now(self: &Rc<Self>, id: u64) -> Result<()> {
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
    fn reopen(self: &Rc<Self>) -> Result<()> {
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
    fn trim_cache(&self) {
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
    fn navigate(self: &Rc<Self>, input: &str) {
        match address_url(input) {
            Ok(url) => {
                if let Err(error) = self.navigate_to(url, None) {
                    self.fail(&error.to_string());
                }
            }
            Err(e) => self.fail(e),
        }
    }
    fn traverse(self: &Rc<Self>, back: bool) -> Result<()> {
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
    fn command(self: &Rc<Self>, cmd: Command) -> Result<()> {
        match cmd {
            Command::Ready => {
                if self.state.borrow().startup_ms == 0 {
                    let ms = self.started.elapsed().as_millis();
                    self.state.borrow_mut().startup_ms = ms;
                    self.journal
                        .record("shell_interactive", json!({"elapsedMs":ms}));
                    self.address();
                }
            }
            Command::NewTab { url } => {
                let u = if let Some(url) = url {
                    navigation_url(&runtime_url(&url, &self.servers.fixture))
                        .map_err(|_| windows::core::Error::from(E_INVALIDARG))?
                } else {
                    NEW_TAB.into()
                };
                self.new_tab(u)?;
                self.address();
            }
            Command::ActivateTab { id } => self.activate(id)?,
            Command::CloseTab { id } => self.close_tab(id)?,
            Command::ReopenTab => self.reopen()?,
            Command::Navigate { url } => self.navigate(&url),
            Command::Home { url } => {
                let target = if let Some(url) =
                    url.filter(|s| !s.trim().is_empty() && s != "about:blank")
                {
                    navigation_url(&url).map_err(|_| windows::core::Error::from(E_INVALIDARG))?
                } else {
                    NEW_TAB.into()
                };
                self.navigate_to(target, None)?;
            }
            Command::Back => self.traverse(true)?,
            Command::Forward => self.traverse(false)?,
            Command::Reload => self.page_action(false)?,
            Command::Stop => self.page_action(true)?,
            Command::Bookmark => self.bookmark(),
            Command::Library { panel } => self.show_library(&panel)?,
            Command::ToggleLibrary { panel } => self.toggle_library(&panel)?,
            Command::CloseLibrary => self.close_library(),
            Command::RemoveBookmark { id } => self.send_db(Job::RemoveBookmark(id)),
            Command::RenameBookmark { id, title } => {
                if !title.trim().is_empty() {
                    self.send_db(Job::Rename(id, title.chars().take(500).collect()));
                }
            }
            Command::RemoveHistory { id } => self.send_db(Job::RemoveHistory(id)),
            Command::ClearHistory => {
                if confirm(self.hwnd, "清除全部浏览历史？书签和打开的标签将保留。")
                {
                    self.send_db(Job::ClearHistory);
                }
            }
            Command::OpenLink { url } => {
                let real = runtime_url(&url, &self.servers.fixture);
                if navigation_url(&real).is_ok() {
                    self.new_tab(real)?;
                    self.close_library();
                }
            }
            Command::DownloadAction { id, kind } => self.download_action(id, &kind)?,
            Command::ClearDownloads => {
                let mut s = self.state.borrow_mut();
                let ids: Vec<_> = s
                    .library
                    .downloads
                    .iter()
                    .filter(|d| !matches!(d.status.as_str(), "running" | "paused"))
                    .map(|d| d.id)
                    .collect();
                for id in ids {
                    s.operations.remove(&id);
                    s.retired_downloads.remove(&id);
                    s.resumes.remove(&id);
                }
                s.library
                    .downloads
                    .retain(|d| matches!(d.status.as_str(), "running" | "paused"));
                drop(s);
                self.send_db(Job::ClearDownloads);
            }
            Command::OpenDownloadsFolder => {
                let p: Vec<u16> = self
                    .download_directory()
                    .to_string_lossy()
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                unsafe {
                    ShellExecuteW(
                        Some(self.hwnd),
                        w!("open"),
                        PCWSTR(p.as_ptr()),
                        None,
                        None,
                        SW_SHOWNORMAL,
                    );
                }
            }
            Command::Recovery => self.show_recovery(),
            Command::RefreshLibrary => self.send_db(Job::Query),
        }
        self.publish();
        Ok(())
    }
    fn page_action(&self, stop: bool) -> Result<()> {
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
    fn bookmark(&self) {
        let t = {
            let s = self.state.borrow();
            s.session
                .tabs
                .iter()
                .find(|t| t.id == s.session.active)
                .cloned()
        };
        if let Some(t) = t.filter(|t| t.url != NEW_TAB) {
            self.send_db(Job::Bookmark(
                persistent_url(&t.url, &self.servers.fixture),
                t.title,
            ));
        }
    }
    fn shortcut(self: &Rc<Self>, a: &str) -> Result<()> {
        match a {
            "recovery" => self.show_recovery(),
            "close_overlay" => self.close_library(),
            "address" => self.address(),
            "cycle_focus" => {
                if matches!(self.state.borrow().focused, Role::Page(_)) {
                    self.address();
                } else {
                    let id = self.state.borrow().session.active;
                    self.focus_role(Role::Page(id));
                }
            }
            "new_tab" => {
                self.new_tab(NEW_TAB.into())?;
                self.address();
            }
            "private_window" => {
                if let Err(error) = private_window::open() {
                    self.show_library("tools")?;
                    self.state.borrow_mut().message = error;
                }
            }
            "close_tab" => {
                let id = self.state.borrow().session.active;
                self.close_tab(id)?;
            }
            "reopen_tab" => self.reopen()?,
            "next_tab" | "previous_tab" => {
                let id = {
                    let s = self.state.borrow();
                    let i = s
                        .session
                        .tabs
                        .iter()
                        .position(|t| t.id == s.session.active)
                        .unwrap_or(0);
                    let len = s.session.tabs.len();
                    s.session.tabs[if a == "next_tab" {
                        (i + 1) % len
                    } else {
                        (i + len - 1) % len
                    }]
                    .id
                };
                self.activate(id)?;
            }
            "bookmark" => self.bookmark(),
            "plugins" => self.toggle_plugins()?,
            "task_manager" | "devtools" => {
                if let Err(error) = self.open_browser_tool(a) {
                    self.show_library("tools")?;
                    self.state.borrow_mut().message = error;
                }
            }
            "bookmarks" | "history" | "downloads" => self.toggle_library(a)?,
            "reload" => self.page_action(false)?,
            "back" => self.traverse(true)?,
            "forward" => self.traverse(false)?,
            _ => {}
        }
        self.publish();
        Ok(())
    }
    fn address(&self) {
        self.focus_role(Role::Shell);
        let s = self.state.borrow();
        if let Some(v) = self
            .active_shell_view()
            .and_then(|id| s.views.get(&id))
            .or_else(|| s.views.values().find(|v| v.role == Role::Shell))
        {
            let _ = v
                .view
                .post(r#"{"protocolVersion":1,"event":"focus-address","data":{}}"#);
        }
    }
    fn focus_role(&self, role: Role) {
        let role = if matches!(role,Role::Page(id) if self.new_tab_visible() && id==self.state.borrow().session.active)
        {
            Role::Shell
        } else {
            role
        };
        let s = self.state.borrow();
        let selected = if role == Role::Shell {
            self.active_shell_view().and_then(|id| s.views.get(&id))
        } else {
            s.views.values().find(|v| v.role == role)
        };
        if let Some(v) = selected {
            let _ = v.view.focus();
        }
    }
    fn restore_focus(&self) {
        let role = {
            let s = self.state.borrow();
            match s.focused {
                Role::Library if s.sidebar.is_some() => Role::Library,
                Role::Page(id) if id == s.session.active => Role::Page(id),
                _ => Role::Shell,
            }
        };
        self.focus_role(role);
    }
    fn chrome_colors(&self) -> (u32, u32) {
        if self.dark.get() {
            (0x181818, 0xcccccc)
        } else {
            (0xf3f3f3, 0x555555)
        }
    }
    fn blank_theme_script(&self) -> String {
        format!("if(location.href==='about:blank'){{document.documentElement.style.background='{}';document.documentElement.style.colorScheme='{}';}}",if self.dark.get(){"#1e1e1e"}else{"#ffffff"},if self.dark.get(){"dark"}else{"light"})
    }
    fn set_chrome_theme(&self, theme: &str) -> std::result::Result<(), String> {
        if !matches!(theme, "light" | "dark") {
            return Err("theme 仅支持 light 或 dark".into());
        }
        if self.dark.replace(theme == "dark") == (theme == "dark") {
            return Ok(());
        }
        let windows = {
            let s = self.state.borrow();
            [s.recovery]
        };
        for window in windows.into_iter().flatten() {
            native_popup_theme(window, self.dark.get());
        }
        unsafe {
            let _ = RedrawWindow(
                Some(self.hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
        let script = self.blank_theme_script();
        let s = self.state.borrow();
        for slot in s.views.values().filter(|v| matches!(v.role, Role::Page(_))) {
            let _ = slot.view.evaluate(&script, "blank_theme");
        }
        Ok(())
    }
    fn clip_shell(
        &self,
        shell: browser_core::Bounds,
        page: browser_core::Bounds,
        rail: bool,
        sidebar: Option<browser_core::Bounds>,
    ) {
        unsafe {
            let _ = MoveWindow(
                self.shell_host,
                shell.x,
                shell.y,
                shell.width,
                shell.height,
                true,
            );
            let region = CreateRectRgn(
                0,
                0,
                shell.width,
                if self.new_tab_visible() {
                    shell.height
                } else {
                    page.y - shell.y
                },
            );
            if rail {
                let left = CreateRectRgn(
                    0,
                    0,
                    (page.x - shell.x - sidebar.map(|p| p.width).unwrap_or(0)).max(0),
                    shell.height,
                );
                CombineRgn(Some(region), Some(region), Some(left), RGN_OR);
                let _ = DeleteObject(HGDIOBJ(left.0));
            }
            if let Some(panel) = sidebar {
                let cut = CreateRectRgn(
                    panel.x - shell.x,
                    panel.y - shell.y,
                    panel.x - shell.x + panel.width,
                    panel.y - shell.y + panel.height,
                );
                CombineRgn(Some(region), Some(region), Some(cut), RGN_DIFF);
                let _ = DeleteObject(HGDIOBJ(cut.0));
            }
            let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
            let caption = CreateRectRgn(
                (shell.width - 138 * dpi / 96).max(0),
                0,
                shell.width,
                (if rail { 40 } else { 38 }) * dpi / 96,
            );
            CombineRgn(Some(region), Some(region), Some(caption), RGN_DIFF);
            let _ = DeleteObject(HGDIOBJ(caption.0));
            if SetWindowRgn(self.shell_host, Some(region), true) == 0 {
                let _ = DeleteObject(HGDIOBJ(region.0));
            }
        }
    }
    fn current_layout(&self) -> browser_core::WorkbenchLayout {
        let mut rect = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rect);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        let mut layout = tabbed_workbench_layout(
            rect.right,
            rect.bottom,
            dpi,
            self.has_activity_bar(),
            self.state.borrow().sidebar.is_some(),
            self.sidebar_motion
                .borrow()
                .as_ref()
                .map(|m| m.current)
                .unwrap_or_else(|| self.sidebar_preferred_width()),
            self.vertical_tabs_enabled(),
        );
        if self.new_tab_visible() {
            layout.shell.height = layout.page.y + layout.page.height - layout.shell.y;
        }
        layout
    }
    fn sidebar_width(&self) -> f64 {
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        self.current_layout()
            .sidebar
            .map(|p| p.width as f64 * 96.0 / dpi as f64)
            .unwrap_or(0.0)
    }
    fn resize(&self) {
        unsafe {
            let mut r = RECT::default();
            if GetClientRect(self.hwnd, &mut r).is_err() {
                return;
            }
            let dpi = GetDpiForWindow(self.hwnd).max(96);
            let rail = self.has_activity_bar();
            let layout = self.current_layout();
            let (shell, page) = (layout.shell, layout.page);
            self.clip_shell(shell, page, rail, layout.sidebar);
            if let (Some(hwnd), Some(panel)) = (self.state.borrow().sidebar, layout.sidebar) {
                let _ = MoveWindow(hwnd, panel.x, panel.y, panel.width, panel.height, true);
            }
            self.position_splitter(layout.sidebar, dpi);
            let active_shell = self.active_shell_view();
            let s = self.state.borrow();
            for (id, slot) in &s.views {
                match slot.role {
                    Role::Shell
                        if active_shell.is_some_and(|active| active != *id)
                            || (active_shell.is_none() && self.extensions.borrow().is_some()) =>
                    {
                        let _ = slot.view.bounds(0, 0, 0, 0);
                    }
                    Role::Shell => {
                        let _ = slot.view.bounds(0, 0, shell.width, shell.height);
                    }
                    Role::Page(id) if id == s.session.active && !self.new_tab_visible() => {
                        let _ = slot.view.resume();
                        let _ = slot.view.bounds(page.x, page.y, page.width, page.height);
                    }
                    Role::Page(_) => {
                        let _ = slot.view.bounds(0, page.y, 0, 0);
                    }
                    Role::Library => {
                        if let Some(h) = s.sidebar {
                            let mut rect = RECT::default();
                            if GetClientRect(h, &mut rect).is_ok() {
                                let width = self
                                    .sidebar_motion
                                    .borrow()
                                    .as_ref()
                                    .map(|m| m.from.max(m.to) as i32 * dpi as i32 / 96)
                                    .unwrap_or(rect.right);
                                let _ = slot.view.bounds(0, 0, width, rect.bottom);
                            }
                        }
                    }
                }
            }
            let scale = |v: i32| v * dpi as i32 / 96;
            for (i, id) in [301, 302, 303].iter().enumerate() {
                if let Ok(h) = GetDlgItem(Some(self.hwnd), *id) {
                    let _ = MoveWindow(
                        h,
                        r.right - scale(4 + (3 - i as i32) * 46),
                        scale(4),
                        scale(46),
                        scale(if rail { 40 } else { 38 }),
                        true,
                    );
                    let _ = SetWindowPos(
                        h,
                        Some(HWND_TOP),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }
    fn full_snapshot(&self) -> serde_json::Value {
        let s = self.state.borrow();
        let Some(tab) = s.session.tabs.iter().find(|t| t.id == s.session.active) else {
            return json!({});
        };
        let runtime = s.tabs.get(&tab.id);
        let tabs:Vec<_>=s.session.tabs.iter().map(|t|{let r=s.tabs.get(&t.id);json!({"id":t.id,"url":t.url,"title":t.title,"pinned":t.pinned,"loading":r.is_some_and(|r|r.loading),"sleeping":t.url!=NEW_TAB&&r.is_none_or(|r|r.view.is_none()),"protected":r.is_some_and(|r|r.protected)})}).collect();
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
        json!({"privateWindow":self.private,"tabBarPlugin":tab_bar.map(|(id,_)| id),"verticalTabs":vertical_tabs,"verticalTabsWidth":tabs_width,"newTabVisible":self.new_tab_visible(),"reducedMotion":!self.motion_enabled(),"sidebarClosing":self.sidebar_closing(),"theme":if self.dark.get(){"dark"}else{"light"},"surface":self.active_surface(),"sidebarWidth":self.sidebar_width(),"revision":self.extensions.borrow().as_ref().map(|e|e.revision).unwrap_or(0),"active":s.session.active,"tabs":tabs,"url":tab.url,"canBack":runtime.is_some_and(|r|r.native_back&&!r.virtual_history)||tab.cursor>0,"canForward":runtime.is_some_and(|r|r.native_forward&&!r.virtual_history)||tab.cursor+1<tab.entries.len(),"loading":runtime.is_some_and(|r|r.loading),"error":runtime.and_then(|r|r.error.as_ref()),"bookmarked":s.library.bookmarks.iter().any(|b|b.url==bookmark_url),"panel":s.panel,"bookmarks":s.library.bookmarks,"history":s.library.history,"downloads":s.library.downloads,"downloadsFolder":self.download_directory().to_string_lossy(),"message":s.message,"loadedTabs":s.views.values().filter(|v|matches!(v.role,Role::Page(_))).count(),"liveTabBudget":self.settings.borrow().value.live_tab_budget})
    }
    fn publish(&self) {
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
            set_text(edit,&format!("当前标签：{}\r\n真实地址：{}\r\n打开标签：{}；已加载网页：{}\r\n界面恢复次数：{}\r\nWebView2：{}\r\nF12 恢复会切换回内置默认界面，保留网页及会话。",tab.title,actual,s.session.tabs.len(),s.views.values().filter(|v|matches!(v.role,Role::Page(_))).count(),s.recoveries,self.runtime));
        }
    }
    fn toggle_library(self: &Rc<Self>, panel: &str) -> Result<()> {
        if self.active_surface().as_deref() == Some(panel) && !self.sidebar_closing() {
            self.close_library();
            Ok(())
        } else {
            self.show_library(panel)
        }
    }
    fn show_library(self: &Rc<Self>, panel: &str) -> Result<()> {
        if ![
            "bookmarks",
            "history",
            "downloads",
            "settings",
            "profile",
            "tools",
        ]
        .contains(&panel)
        {
            return Ok(());
        }
        self.finish_sidebar_drag(true);
        let from = self.sidebar_width().round() as u32;
        self.prepare_library();
        self.state.borrow_mut().panel = panel.into();
        let title = match panel {
            "bookmarks" => "收藏夹",
            "history" => "历史记录",
            "downloads" => "下载管理",
            "settings" => "设置",
            "profile" => "用户管理",
            "tools" => "更多工具",
            _ => "",
        };
        self.open_sidebar(title, from)?;
        self.send_db(Job::Query);
        self.publish();
        Ok(())
    }
    /// Revoke and release the content while retaining the native sidebar host.
    /// Surface changes retain the webpage controller while adjusting its viewport.
    fn detach_library(&self) {
        self.revoke_role(Role::Library);
        let old = {
            let mut s = self.state.borrow_mut();
            let ids: Vec<_> = s
                .views
                .iter()
                .filter(|(_, v)| v.role == Role::Library)
                .map(|(id, _)| *id)
                .collect();
            let old: Vec<_> = ids
                .into_iter()
                .filter_map(|id| s.views.remove(&id))
                .collect();
            s.pending.retain(|_, role| *role != Role::Library);
            old
        };
        // Closing a controller may synchronously trigger native focus callbacks.
        drop(old);
    }
    fn close_library(&self) {
        self.finish_sidebar_drag(true);
        if self.begin_sidebar_close() {
            return;
        }
        self.close_library_now();
    }
    fn close_library_now(&self) {
        self.finish_sidebar_drag(true);
        self.sidebar_motion.borrow_mut().take();
        let _ = unsafe { KillTimer(Some(self.hwnd), SIDEBAR_TIMER) };
        self.detach_library();
        let hwnd = self.state.borrow_mut().sidebar.take();
        if let Some(hwnd) = hwnd {
            let _ = unsafe { DestroyWindow(hwnd) };
            self.resize();
            let active = self.state.borrow().session.active;
            self.focus_role(Role::Page(active));
            self.journal
                .record("sidebar_closed", json!({"pageViewsPreserved":true}));
            self.publish();
        }
    }
    fn show_recovery(self: &Rc<Self>) {
        let existing = self.state.borrow().recovery;
        let result = if let Some(h) = existing {
            Ok(h)
        } else {
            (|| -> Result<HWND> {
                let h = popup(self.hwnd, "浏览器恢复 · 原生", 760, 380)?;
                let edit = control(
                    h,
                    "EDIT",
                    "",
                    210,
                    [16, 16, 710, 210],
                    WINDOW_STYLE(ES_MULTILINE as u32 | ES_READONLY as u32) | WS_VSCROLL | WS_BORDER,
                )?;
                control(
                    h,
                    "BUTTON",
                    "重建浏览器界面",
                    REBUILD,
                    [16, 240, 165, 34],
                    WINDOW_STYLE(0),
                )?;
                control(
                    h,
                    "BUTTON",
                    "重新加载网页",
                    RELOAD_PAGE,
                    [195, 240, 165, 34],
                    WINDOW_STYLE(0),
                )?;
                control(
                    h,
                    "BUTTON",
                    "回到当前网页",
                    FOCUS_PAGE,
                    [374, 240, 155, 34],
                    WINDOW_STYLE(0),
                )?;
                control(
                    h,
                    "BUTTON",
                    "收起侧边面板",
                    CLOSE_LIBRARY,
                    [16, 290, 165, 30],
                    WINDOW_STYLE(0),
                )?;
                control(
                    h,
                    "BUTTON",
                    "测试界面卡死",
                    HANG_UI,
                    [195, 290, 165, 30],
                    WINDOW_STYLE(0),
                )?;
                let mut s = self.state.borrow_mut();
                s.recovery = Some(h);
                s.recovery_text = Some(edit);
                Ok(h)
            })()
        };
        match result {
            Ok(h) => {
                self.publish();
                unsafe {
                    let _ = ShowWindow(h, SW_SHOW);
                    let _ = SetForegroundWindow(h);
                }
                self.journal.record("recovery_open", json!({}));
            }
            Err(e) => self.fail(&e.to_string()),
        }
    }
    fn rebuild(self: &Rc<Self>) {
        self.reset_extensions();
        self.close_library_now();
        let old = {
            let mut s = self.state.borrow_mut();
            let ids: Vec<_> = s
                .views
                .iter()
                .filter(|(_, v)| v.role == Role::Shell)
                .map(|(id, _)| *id)
                .collect();
            let old: Vec<_> = ids
                .into_iter()
                .filter_map(|id| s.views.remove(&id))
                .collect();
            s.pending.retain(|_, r| *r != Role::Shell);
            s.recoveries += 1;
            s.message = "界面已恢复，当前网页保持运行".into();
            old
        };
        drop(old);
        self.journal
            .record("ui_rebuild", json!({"webViewsPreserved":true}));
        if let Err(e) = self.create(Role::Shell) {
            self.fail(&e.to_string());
        }
    }
    fn native_command(self: &Rc<Self>, id: usize) {
        match id {
            RECOVERY => self.show_recovery(),
            REBUILD => self.rebuild(),
            RELOAD_PAGE => {
                if let Err(e) = self.page_action(false) {
                    self.fail(&e.to_string());
                }
            }
            CLOSE_LIBRARY => self.close_library(),
            FOCUS_PAGE => {
                let id = self.state.borrow().session.active;
                self.focus_role(Role::Page(id));
            }
            HANG_UI => {
                if let Some(v) = self
                    .state
                    .borrow()
                    .views
                    .values()
                    .find(|v| v.role == Role::Shell)
                {
                    let _ = v.view.evaluate("while(true){}", "intentional_ui_hang");
                }
            }
            301 => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            302 => unsafe {
                let _ = ShowWindow(
                    self.hwnd,
                    if IsZoomed(self.hwnd).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
                self.restore_focus();
            },
            303 => {
                let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            _ => {}
        }
    }
    fn close(&self) -> bool {
        let running = self
            .state
            .borrow()
            .library
            .downloads
            .iter()
            .any(|d| matches!(d.status.as_str(), "running" | "paused"));
        if running && !confirm(self.hwnd, "仍有下载任务。退出后下载会中断，是否继续？")
        {
            return false;
        }
        match self.db.flush(self.session()) {
            Ok(()) => true,
            Err(e) => {
                self.fail(&format!("保存会话失败：{e}"));
                false
            }
        }
    }
    fn download_start(
        self: &Rc<Self>,
        role: Role,
        args: &ICoreWebView2DownloadStartingEventArgs,
    ) -> Result<()> {
        unsafe {
            let op = args.DownloadOperation()?;
            let uri = text(|p| op.Uri(p))?;
            let proposed = text(|p| args.ResultFilePath(p))?;
            // A resumed transfer can return a new operation and its original suggested
            // path. Correlate it to an explicit recent resume of this tab and URL.
            let existing = {
                let s = self.state.borrow();
                let owner = if let Role::Page(id) = role {
                    id
                } else {
                    s.session.active
                };
                let stored_uri = persistent_url(&uri, &self.servers.fixture);
                s.operations
                    .iter()
                    .find(|(id, (tab, current))| {
                        *current == op
                            || (*tab == owner
                                && s.resumes
                                    .get(id)
                                    .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
                                && s.library
                                    .downloads
                                    .iter()
                                    .any(|d| d.id == **id && d.url == stored_uri))
                    })
                    .and_then(|(id, _)| s.library.downloads.iter().find(|d| d.id == *id))
                    .map(|d| (d.id, d.path.clone()))
            };
            if let Some((id, path)) = existing {
                let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
                args.SetResultFilePath(PCWSTR(wide.as_ptr()))?;
                args.SetHandled(true)?;
                let previous = {
                    let mut s = self.state.borrow_mut();
                    s.resumes.remove(&id);
                    let task = s.operations.get_mut(&id).unwrap();
                    if task.1 != op {
                        Some(std::mem::replace(&mut task.1, op.clone()))
                    } else {
                        None
                    }
                };
                if let Some(previous) = previous {
                    // Keep the original operation alive until the resumed transfer ends.
                    self.state
                        .borrow_mut()
                        .retired_downloads
                        .entry(id)
                        .or_default()
                        .push(previous);
                    self.watch_download(id, &op)?;
                }
                self.journal.record("download_resumed", json!({"id":id}));
                self.download_progress(id)?;
                return Ok(());
            }
            let attempts: Vec<_> = {
                let s = self.state.borrow();
                s.resumes.iter().map(|(id,at)|json!({"id":id,"elapsedMs":at.elapsed().as_millis(),"urlMatches":s.library.downloads.iter().any(|d|d.id==*id&&d.url==persistent_url(&uri,&self.servers.fixture)),"owner":s.operations.get(id).map(|t|t.0)})).collect()
            };
            self.journal.record("download_new_operation",json!({"role":format!("{role:?}"),"suggestedName":safe_filename(&proposed),"resumeAttempts":attempts}));
            let name = safe_filename(&proposed);
            let stem = std::path::Path::new(&name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            let extension = std::path::Path::new(&name)
                .extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default();
            let downloads = self.download_directory();
            let mut destination = downloads.join(&name);
            let mut reserved = false;
            for n in 0..1000 {
                if n > 0 {
                    destination = downloads.join(format!("{stem} ({n}){extension}"));
                }
                match OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&destination)
                {
                    Ok(_) => {
                        reserved = true;
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(_) => break,
                }
            }
            if !reserved {
                args.SetCancel(true)?;
                self.fail("无法创建下载文件");
                return Ok(());
            }
            let raw = destination.to_string_lossy();
            let dos = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
            let wide: Vec<u16> = dos.encode_utf16().chain(Some(0)).collect();
            args.SetResultFilePath(PCWSTR(wide.as_ptr()))?;
            args.SetHandled(true)?;
            let id = {
                let mut s = self.state.borrow_mut();
                let id = s.next_download;
                s.next_download += 1;
                let owner = if let Role::Page(t) = role {
                    t
                } else {
                    s.session.active
                };
                if let Some(tab) = s.tabs.get_mut(&owner) {
                    tab.error = None;
                    tab.loading = false;
                }
                s.operations.insert(id, (owner, op.clone()));
                s.library.downloads.insert(
                    0,
                    Download {
                        id,
                        url: persistent_url(&uri, &self.servers.fixture),
                        name: destination
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        path: dos.into(),
                        received: 0,
                        total: 0,
                        status: "running".into(),
                        time: data::now(),
                        can_resume: false,
                        reason: 0,
                    },
                );
                id
            };
            self.watch_download(id, &op)?;
            self.download_progress(id)?;
            self.state.borrow_mut().message = "下载已开始，可在下载列表中查看".into();
            self.journal.record("download_started", json!({"id":id}));
            Ok(())
        }
    }
    fn watch_download(self: &Rc<Self>, id: u64, op: &ICoreWebView2DownloadOperation) -> Result<()> {
        unsafe {
            SetTimer(Some(self.hwnd), DOWNLOAD_TIMER, 500, None);
            let weak = Rc::downgrade(self);
            let mut token = 0;
            op.add_StateChanged(
                &StateChangedEventHandler::create(Box::new(move |operation, _| {
                    if let (Some(app), Some(operation)) = (weak.upgrade(), operation) {
                        app.enqueue(Event::DownloadChanged(id, operation));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let weak = Rc::downgrade(self);
            let mut last = Instant::now();
            op.add_BytesReceivedChanged(
                &BytesReceivedChangedEventHandler::create(Box::new(move |operation, _| {
                    if last.elapsed() >= Duration::from_millis(250) {
                        last = Instant::now();
                        if let (Some(app), Some(operation)) = (weak.upgrade(), operation) {
                            app.enqueue(Event::DownloadChanged(id, operation));
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        Ok(())
    }
    fn download_progress(&self, id: u64) -> Result<()> {
        let op = self
            .state
            .borrow()
            .operations
            .get(&id)
            .map(|(_, op)| op.clone());
        let Some(op) = op else {
            return Ok(());
        };
        let (mut received, mut total) = (0, 0);
        let mut status = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
        let mut can = BOOL::default();
        unsafe {
            op.BytesReceived(&mut received)?;
            op.TotalBytesToReceive(&mut total)?;
            op.State(&mut status)?;
            op.InterruptReason(&mut reason)?;
            op.CanResume(&mut can)?;
        }
        let record = {
            let mut s = self.state.borrow_mut();
            if s.resumes
                .get(&id)
                .is_some_and(|at| at.elapsed() >= Duration::from_secs(2))
            {
                s.resumes.remove(&id);
            }
            let Some(d) = s.library.downloads.iter_mut().find(|d| d.id == id) else {
                return Ok(());
            };
            d.received = received;
            d.total = total;
            d.reason = reason.0;
            d.can_resume = can.as_bool();
            if status == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                d.status = "completed".into();
            } else if d.status != "cancelled" && d.status != "paused" {
                d.status = if status == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                    "interrupted"
                } else {
                    "running"
                }
                .into();
            }
            d.clone()
        };
        self.send_db(Job::Download(record.clone()));
        if matches!(record.status.as_str(), "completed" | "cancelled") {
            let mut s = self.state.borrow_mut();
            s.operations.remove(&id);
            s.retired_downloads.remove(&id);
            s.resumes.remove(&id);
        }
        {
            let mut s = self.state.borrow_mut();
            let mut ended = 0;
            s.library.downloads.retain(|d| {
                if matches!(d.status.as_str(), "running" | "paused") || d.can_resume {
                    true
                } else {
                    ended += 1;
                    ended <= 200
                }
            });
        }
        if record.status != "running" {
            self.journal.record(
                "download_state",
                json!({"id":id,"status":record.status,"received":received,"reason":reason.0}),
            );
        }
        self.publish();
        if matches!(record.status.as_str(), "completed" | "cancelled") {
            self.trim_cache();
        }
        Ok(())
    }
    fn download_action(self: &Rc<Self>, id: u64, kind: &str) -> Result<()> {
        if kind == "retry" {
            let url = self
                .state
                .borrow()
                .library
                .downloads
                .iter()
                .find(|d| d.id == id)
                .map(|d| d.url.clone());
            if let Some(url) = url {
                let url = runtime_url(&url, &self.servers.fixture);
                if navigation_url(&url).is_ok() {
                    self.navigate(&url);
                }
            }
            return Ok(());
        }
        let op = self
            .state
            .borrow()
            .operations
            .get(&id)
            .map(|(_, op)| op.clone());
        if let Some(op) = op {
            unsafe {
                match kind {
                    "pause" => {
                        op.Pause()?;
                        if let Some(d) = self
                            .state
                            .borrow_mut()
                            .library
                            .downloads
                            .iter_mut()
                            .find(|d| d.id == id)
                        {
                            d.status = "paused".into();
                        }
                    }
                    "resume" => {
                        SetTimer(Some(self.hwnd), DOWNLOAD_TIMER, 500, None);
                        {
                            let mut s = self.state.borrow_mut();
                            s.resumes
                                .retain(|_, at| at.elapsed() < Duration::from_secs(2));
                            s.resumes.insert(id, Instant::now());
                        }
                        op.Resume()?;
                        if let Some(d) = self
                            .state
                            .borrow_mut()
                            .library
                            .downloads
                            .iter_mut()
                            .find(|d| d.id == id)
                        {
                            d.status = "running".into();
                        }
                    }
                    "cancel" => {
                        let previous = self
                            .state
                            .borrow()
                            .retired_downloads
                            .get(&id)
                            .cloned()
                            .unwrap_or_default();
                        for operation in previous {
                            let _ = operation.Cancel();
                        }
                        op.Cancel()?;
                        if let Some(d) = self
                            .state
                            .borrow_mut()
                            .library
                            .downloads
                            .iter_mut()
                            .find(|d| d.id == id)
                        {
                            d.status = "cancelled".into();
                        }
                    }
                    _ => return Ok(()),
                }
            }
            self.download_progress(id)?;
        }
        Ok(())
    }
}
fn set_text(hwnd: HWND, text: &str) {
    let s: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let _ = unsafe { SetWindowTextW(hwnd, PCWSTR(s.as_ptr())) };
}
fn confirm(hwnd: HWND, text: &str) -> bool {
    let dark = APP
        .try_with(|a| a.borrow().as_ref().is_some_and(|app| app.dark.get()))
        .unwrap_or(false);
    let (title, accept, cancel) = if text.starts_with("此标签") {
        ("关闭这个标签？", "仍然关闭", "继续浏览")
    } else if text.starts_with("清除") {
        ("清除浏览历史？", "清除历史", "取消")
    } else if text.starts_with("仍有下载") {
        ("退出 LightWindow？", "退出", "继续下载")
    } else {
        ("插件权限确认", "允许", "取消")
    };
    crate::dialogs::show(
        Some(hwnd),
        dark,
        crate::dialogs::Options {
            title,
            message: text,
            accept,
            cancel: Some(cancel),
            input: None,
        },
    )
    .accepted
}
fn control(
    parent: HWND,
    class: &str,
    title: &str,
    id: usize,
    b: [i32; 4],
    extra: WINDOW_STYLE,
) -> Result<HWND> {
    let c: Vec<u16> = class.encode_utf16().chain(Some(0)).collect();
    let t: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(c.as_ptr()),
            PCWSTR(t.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | extra,
            b[0],
            b[1],
            b[2],
            b[3],
            Some(parent),
            Some(HMENU(id as *mut _)),
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            None,
        )?;
        let font = GetStockObject(DEFAULT_GUI_FONT);
        SendMessageW(
            h,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
        Ok(h)
    }
}
fn popup(owner: HWND, title: &str, width: i32, height: i32) -> Result<HWND> {
    let t: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(owner, &mut r)?;
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("LightBrowserM1"),
            PCWSTR(t.as_ptr()),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN,
            r.left + (r.right - r.left - width) / 2,
            r.top + (r.bottom - r.top - height) / 2,
            width,
            height,
            Some(owner),
            None,
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            None,
        )?;
        let dark = APP
            .try_with(|a| a.borrow().as_ref().is_some_and(|app| app.dark.get()))
            .unwrap_or(false);
        native_popup_theme(hwnd, dark);
        Ok(hwnd)
    }
}
fn native_popup_theme(hwnd: HWND, dark: bool) {
    let enabled = BOOL::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &enabled as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
    }
}
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    std::panic::catch_unwind(|| {
        let app = APP.try_with(|a| a.borrow().clone()).ok().flatten();
        if let Some(app) = app {
            match msg {
                WM_NCCALCSIZE if hwnd == app.hwnd && wp.0 != 0 => return LRESULT(0),
                WM_NCHITTEST if hwnd == app.hwnd => {
                    let mut r = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut r);
                    let x = (lp.0 as u16 as i16) as i32;
                    let y = ((lp.0 >> 16) as u16 as i16) as i32;
                    let edge = (6 * GetDpiForWindow(hwnd) / 96) as i32;
                    if !IsZoomed(hwnd).as_bool() {
                        let l = x < r.left + edge;
                        let t = y < r.top + edge;
                        let rr = x >= r.right - edge;
                        let b = y >= r.bottom - edge;
                        let hit = match (l, t, rr, b) {
                            (true, true, _, _) => HTTOPLEFT,
                            (_, true, true, _) => HTTOPRIGHT,
                            (true, _, _, true) => HTBOTTOMLEFT,
                            (_, _, true, true) => HTBOTTOMRIGHT,
                            (true, _, _, _) => HTLEFT,
                            (_, true, _, _) => HTTOP,
                            (_, _, true, _) => HTRIGHT,
                            (_, _, _, true) => HTBOTTOM,
                            _ => HTCLIENT,
                        };
                        return LRESULT(hit as isize);
                    }
                    return LRESULT(HTCLIENT as isize);
                }
                WM_CTLCOLORSTATIC if hwnd == app.hwnd => {
                    let dc = HDC(wp.0 as *mut _);
                    let (background, foreground) = app.chrome_colors();
                    SetTextColor(dc, COLORREF(foreground));
                    SetBkColor(dc, COLORREF(background));
                    SetDCBrushColor(dc, COLORREF(background));
                    return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
                }
                WM_ERASEBKGND if hwnd == app.hwnd => {
                    let dc = HDC(wp.0 as *mut _);
                    let mut rect = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rect);
                    SetDCBrushColor(dc, COLORREF(app.chrome_colors().0));
                    FillRect(dc, &rect, HBRUSH(GetStockObject(DC_BRUSH).0));
                    return LRESULT(1);
                }
                WM_DRAWITEM if hwnd == app.hwnd => {
                    let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                    if (301..=303).contains(&d.CtlID) || d.CtlID == RECOVERY as u32 {
                        SetDCBrushColor(
                            d.hDC,
                            COLORREF(if d.itemState.0 & ODS_SELECTED.0 != 0 {
                                if d.CtlID == 303 {
                                    0x2f32c4
                                } else {
                                    if app.dark.get() {
                                        0x454545
                                    } else {
                                        0xdddddd
                                    }
                                }
                            } else {
                                app.chrome_colors().0
                            }),
                        );
                        FillRect(d.hDC, &d.rcItem, HBRUSH(GetStockObject(DC_BRUSH).0));
                        SetBkMode(d.hDC, TRANSPARENT);
                        SetTextColor(
                            d.hDC,
                            COLORREF(if d.CtlID == 303 && d.itemState.0 & ODS_SELECTED.0 != 0 {
                                0xffffff
                            } else {
                                app.chrome_colors().1
                            }),
                        );
                        if d.CtlID >= 301 {
                            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                            let size = 10 * dpi / 96;
                            let x = (d.rcItem.left + d.rcItem.right) / 2;
                            let y = (d.rcItem.top + d.rcItem.bottom) / 2;
                            let color = if d.CtlID == 303 && d.itemState.0 & ODS_SELECTED.0 != 0 {
                                0xffffff
                            } else {
                                app.chrome_colors().1
                            };
                            let pen = CreatePen(PS_SOLID, (dpi + 95) / 96, COLORREF(color));
                            let old_pen = SelectObject(d.hDC, HGDIOBJ(pen.0));
                            let old_brush = SelectObject(d.hDC, GetStockObject(NULL_BRUSH));
                            match d.CtlID {
                                301 => {
                                    let _ = MoveToEx(d.hDC, x - size / 2, y, None);
                                    let _ = LineTo(d.hDC, x + size / 2, y);
                                }
                                302 => {
                                    let offset = if IsZoomed(hwnd).as_bool() {
                                        2 * dpi / 96
                                    } else {
                                        0
                                    };
                                    if offset > 0 {
                                        let _ = Rectangle(
                                            d.hDC,
                                            x - size / 2 + offset,
                                            y - size / 2 - offset,
                                            x + size / 2 + offset,
                                            y + size / 2 - offset,
                                        );
                                    }
                                    let _ = Rectangle(
                                        d.hDC,
                                        x - size / 2,
                                        y - size / 2,
                                        x + size / 2,
                                        y + size / 2,
                                    );
                                }
                                _ => {
                                    let _ = MoveToEx(d.hDC, x - size / 2, y - size / 2, None);
                                    let _ = LineTo(d.hDC, x + size / 2, y + size / 2);
                                    let _ = MoveToEx(d.hDC, x + size / 2, y - size / 2, None);
                                    let _ = LineTo(d.hDC, x - size / 2, y + size / 2);
                                }
                            }
                            SelectObject(d.hDC, old_brush);
                            SelectObject(d.hDC, old_pen);
                            let _ = DeleteObject(HGDIOBJ(pen.0));
                            return LRESULT(1);
                        }
                        let title = match d.CtlID {
                            101 => "恢复 F12",
                            301 => "—",
                            302 => {
                                if IsZoomed(hwnd).as_bool() {
                                    "▣"
                                } else {
                                    "□"
                                }
                            }
                            _ => "×",
                        };
                        let mut text: Vec<u16> = title.encode_utf16().collect();
                        let mut rect = d.rcItem;
                        DrawTextW(
                            d.hDC,
                            &mut text,
                            &mut rect,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                        return LRESULT(1);
                    }
                }
                WAKE => {
                    app.drain();
                    return LRESULT(0);
                }
                WM_SIZE => {
                    app.resize();
                    app.publish();
                    return LRESULT(0);
                }
                WM_SETFOCUS if hwnd == app.hwnd => {
                    app.restore_focus();
                    return LRESULT(0);
                }
                WM_COMMAND => {
                    app.native_command(wp.0 & 0xffff);
                    return LRESULT(0);
                }
                WM_TIMER if wp.0 == SAVE_TIMER => {
                    let _ = KillTimer(Some(hwnd), SAVE_TIMER);
                    app.send_db(Job::Session(app.session()));
                    return LRESULT(0);
                }
                WM_TIMER if wp.0 == DOWNLOAD_TIMER => {
                    let ids: Vec<_> = {
                        let s = app.state.borrow();
                        s.library
                            .downloads
                            .iter()
                            .filter(|d| d.status == "running" && s.operations.contains_key(&d.id))
                            .map(|d| d.id)
                            .collect()
                    };
                    if ids.is_empty() {
                        let _ = KillTimer(Some(hwnd), DOWNLOAD_TIMER);
                    }
                    for id in ids {
                        if let Err(e) = app.download_progress(id) {
                            app.fail(&e.to_string());
                        }
                    }
                    return LRESULT(0);
                }
                WM_TIMER if wp.0 == PLUGIN_TIMER => {
                    app.poll_extensions();
                    app.publish();
                    return LRESULT(0);
                }
                WM_TIMER if wp.0 == SIDEBAR_TIMER => {
                    app.tick_sidebar();
                    return LRESULT(0);
                }
                WM_CLOSE => {
                    if hwnd == app.hwnd {
                        if app.close() {
                            let _ = DestroyWindow(hwnd);
                        }
                    } else if app.state.borrow().sidebar == Some(hwnd) {
                        app.close_library();
                    } else {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    return LRESULT(0);
                }
                WM_DESTROY if hwnd == app.hwnd => {
                    PostQuitMessage(0);
                    return LRESULT(0);
                }
                WM_GETMINMAXINFO if hwnd == app.hwnd => {
                    let info = &mut *(lp.0 as *mut MINMAXINFO);
                    let dpi = GetDpiForWindow(hwnd).max(96);
                    info.ptMinTrackSize = POINT {
                        x: (820 * dpi / 96) as i32,
                        y: (560 * dpi / 96) as i32,
                    };
                    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    let mut m = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(monitor, &mut m).as_bool() {
                        info.ptMaxPosition = POINT {
                            x: m.rcWork.left - m.rcMonitor.left,
                            y: m.rcWork.top - m.rcMonitor.top,
                        };
                        info.ptMaxSize = POINT {
                            x: m.rcWork.right - m.rcWork.left,
                            y: m.rcWork.bottom - m.rcWork.top,
                        };
                    }
                    return LRESULT(0);
                }
                WM_DPICHANGED if hwnd == app.hwnd => {
                    let r = &*(lp.0 as *const RECT);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    app.resize();
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    })
    .unwrap_or(LRESULT(0))
}

#[cfg(test)]
#[path = "download_test.rs"]
mod download_test;

#[cfg(test)]
#[path = "plugin_test.rs"]
mod plugin_test;

mod commands;
mod documents;
mod extensions;
mod workbench;

mod new_tab;
mod private_window;
mod tools;
