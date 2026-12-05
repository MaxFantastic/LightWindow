use super::*;
use std::thread;

#[test]
#[ignore = "requires the installed WebView2 Runtime; runs a real hidden Windows engine for up to 100s"]
fn native_download_survives_long_pause_and_finishes() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.runtime/download-integration");
    let dir = root.join(data::now().to_string());
    std::fs::create_dir_all(dir.join("downloads")).unwrap();
    let canonical = std::fs::canonicalize(&dir).unwrap();
    let canonical = canonical.to_string_lossy();
    let dir = PathBuf::from(canonical.strip_prefix(r"\\?\").unwrap_or(&canonical));
    let journal = Journal::open(&dir.join("events.jsonl")).unwrap();
    let servers = Servers::start(journal.clone()).unwrap();
    let hwnd = unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: w!("LightBrowserDownloadIntegration"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("LightBrowserDownloadIntegration"),
            w!("Hidden download integration test"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            800,
            600,
            None,
            None,
            Some(instance),
            None,
        )
        .unwrap()
    };
    let _label = control(hwnd, "STATIC", "", 102, [0, 0, 100, 20], WINDOW_STYLE(0)).unwrap();
    let (db_tx, db_rx) = mpsc::channel();
    let handle = hwnd.0 as usize;
    let (db, initial) = Database::start(&dir.join("browser.sqlite3"), move |reply| {
        let _ = db_tx.send(reply);
        let _ = unsafe { PostMessageW(Some(HWND(handle as *mut _)), WAKE, WPARAM(0), LPARAM(0)) };
    })
    .unwrap();
    let mut session = Session::default();
    let url = format!("{}/download-slow", servers.fixture);
    session.tabs[0] = TabRecord::new(1, url);
    let state = State {
        env_ui: None,
        env_web: None,
        views: HashMap::new(),
        pending: HashMap::new(),
        next_view: 1,
        session,
        tabs: HashMap::from([(1, TabState::default())]),
        clock: 0,
        focused: Role::Page(1),
        library: initial.library,
        library_ver: 0,
        library_cache: snapshot::LibraryCache::default(),
        panel: "downloads".into(),
        sidebar: None,
        recovery: None,
        recovery_text: None,
        operations: HashMap::new(),
        retired_downloads: HashMap::new(),
        resumes: HashMap::new(),
        next_download: 1,
        message: String::new(),
        startup_ms: 0,
        recoveries: 0,
    };
    let app = Rc::new(App {
        hwnd,
        private: false,
        shell_host: control(
            hwnd,
            "STATIC",
            "",
            103,
            [0, 0, 1, 1],
            WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        )
        .unwrap(),
        dark: Cell::new(false),
        state: RefCell::new(state),
        queue: RefCell::new(VecDeque::new()),
        servers,
        journal,
        db,
        db_rx,
        started: Instant::now(),
        runtime: runtime_version().unwrap(),
        downloads: dir.join("downloads"),
        settings: RefCell::new(crate::settings::Store::open(
            dir.join("browser-settings.json"),
        )),
        splitter: Cell::new(HWND::default()),
        sidebar_drag: RefCell::new(None),
        sidebar_motion: RefCell::new(None),
        extensions: RefCell::new(None),
    });
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
    let custom_downloads = dir.join("custom-downloads");
    std::fs::create_dir_all(&custom_downloads).unwrap();
    app.settings
        .borrow_mut()
        .update(json!({"downloadDirectory":custom_downloads}))
        .unwrap();
    let weak = Rc::downgrade(&app);
    create_environment(&dir.join("profile"), move |result| {
        if let Some(app) = weak.upgrade() {
            app.enqueue(Event::Environment { ui: false, result });
        }
    })
    .unwrap();
    let started = Instant::now();
    let mut paused_at = None;
    let mut resumed = false;
    let mut last_print = Instant::now();
    let mut outcome = None;
    while started.elapsed() < Duration::from_secs(100) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let current = app.state.borrow().library.downloads.first().cloned();
        if let Some(d) = current {
            if paused_at.is_none() && d.received >= 2 * 1024 * 1024 && d.status == "running" {
                app.download_action(d.id, "pause").unwrap();
                paused_at = Some(Instant::now());
                eprintln!("paused id={} bytes={}", d.id, d.received);
            }
            if !resumed && paused_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(35)) {
                app.download_action(d.id, "resume").unwrap();
                resumed = true;
                eprintln!("resumed id={}", d.id);
            }
            if last_print.elapsed() > Duration::from_secs(5) {
                let native = app
                    .state
                    .borrow()
                    .operations
                    .get(&d.id)
                    .map(|(_, op)| unsafe {
                        let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                        let mut bytes = 0;
                        let _ = op.State(&mut state);
                        let _ = op.BytesReceived(&mut bytes);
                        (state.0, bytes)
                    });
                eprintln!(
                    "elapsed={} id={} status={} bytes={} native={native:?}",
                    started.elapsed().as_secs(),
                    d.id,
                    d.status,
                    d.received
                );
                last_print = Instant::now();
            }
            if d.status == "completed" {
                outcome = Some(d);
                break;
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    let downloaded = outcome.clone().map(|d| {
        assert!(PathBuf::from(&d.path).starts_with(&custom_downloads));
        std::fs::read(d.path).unwrap()
    });
    let count = app.state.borrow().library.downloads.len();
    let live_operations = app.state.borrow().operations.len();
    app.db.flush(app.session()).unwrap();
    APP.with(|slot| *slot.borrow_mut() = None);
    drop(app);
    unsafe {
        let _ = DestroyWindow(hwnd);
        CoUninitialize();
    }
    eprintln!("integration evidence: {}", dir.display());
    assert!(resumed, "download did not reach the pause/resume stage");
    assert!(
        outcome.is_some(),
        "native download did not complete after resuming"
    );
    assert_eq!(count, 1, "resume must keep one logical download record");
    assert_eq!(
        live_operations, 0,
        "completed download must release its operation"
    );
    let bytes = downloaded.unwrap();
    assert_eq!(bytes.len(), 8 * 1024 * 1024);
    assert!(
        bytes.iter().all(|b| *b == 0x5a),
        "resumed content must remain intact"
    );
}
