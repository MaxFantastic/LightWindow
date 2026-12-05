use super::extensions::Management;
use super::*;
use plugin_host::{BUILTIN, HORIZONTAL_TAB_BAR, SELECTION_NOTES, VERTICAL_TAB_BAR};
use serde_json::Value;
use webview2_com::{CoTaskMemPWSTR, ExecuteScriptCompletedHandler};

fn pump_until(mut condition: impl FnMut() -> bool, seconds: u64) {
    let start = Instant::now();
    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if condition() {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(seconds),
            "WebView2 test timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn eval(app: &App, view: u64, script: &str) -> Value {
    let result = Rc::new(RefCell::new(None));
    let copy = result.clone();
    let callback = ExecuteScriptCompletedHandler::create(Box::new(move |status, value| {
        status?;
        *copy.borrow_mut() = Some(value);
        Ok(())
    }));
    let source = CoTaskMemPWSTR::from(script);
    unsafe {
        app.state.borrow().views[&view]
            .view
            .web
            .ExecuteScript(*source.as_ref().as_pcwstr(), &callback)
            .unwrap();
    }
    pump_until(|| result.borrow().is_some(), 10);
    let raw = result.borrow_mut().take().unwrap();
    serde_json::from_str(&raw).unwrap()
}
fn rpc(app: &App, view: u64, method: &str, params: Value) -> Value {
    let source=format!("window.testResult=null;import('./sdk.js').then(async({{browser}})=>{{try{{window.testResult={{ok:true,value:await browser.request({},{})}}}}catch(e){{window.testResult={{ok:false,code:e.code,message:e.message}}}}}});",json!(method),params);
    eval(app, view, &source);
    let mut value = Value::Null;
    pump_until(
        || {
            value = eval(app, view, "window.testResult");
            !value.is_null()
        },
        10,
    );
    value
}
fn wire_rpc(app: &App, view: u64, method: &str, params: Value) -> Value {
    let request =
        json!({"protocolVersion":1,"requestId":"fixture","method":method,"params":params});
    eval(app,view,&format!("window.testResult=null;window.chrome.webview.addEventListener('message',function receive(e){{if(e.data.requestId==='fixture'){{window.chrome.webview.removeEventListener('message',receive);window.testResult=e.data;}}}});window.chrome.webview.postMessage({request});"));
    let mut result = Value::Null;
    pump_until(
        || {
            result = eval(app, view, "window.testResult");
            !result.is_null()
        },
        10,
    );
    result
}
fn assert_activity_region(app: &App) {
    assert!(app.has_activity_bar());
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        assert_ne!(GetWindowRgn(app.shell_host, region), RGN_ERROR);
        let dpi = GetDpiForWindow(app.hwnd).max(96) as i32;
        assert!(PtInRegion(region, 5 * dpi / 96, 5 * dpi / 96).as_bool());
        assert!(PtInRegion(region, 20 * dpi / 96, 160 * dpi / 96).as_bool());
        assert!(!PtInRegion(region, 160 * dpi / 96, 160 * dpi / 96).as_bool());
        let mut rect = RECT::default();
        GetClientRect(app.shell_host, &mut rect).unwrap();
        assert!(
            !PtInRegion(region, rect.right - 20 * dpi / 96, 20 * dpi / 96).as_bool(),
            "native caption buttons must remain outside plugin paint and hit regions"
        );
        let _ = DeleteObject(HGDIOBJ(region.0));
    }
}
fn exercise_state_delivery(app: &Rc<App>, shell: u64) {
    let settle = Instant::now();
    pump_until(|| settle.elapsed() > Duration::from_millis(200), 3);
    eval(
        app,
        shell,
        r#"
        window.stateProbe = { count: 0, messages: [] };
        window.stateProbe.receive = event => {
            if (event.data?.event === 'state.changed') {
                window.stateProbe.count++;
                window.stateProbe.messages.push(event.data.data.message);
            }
        };
        chrome.webview.addEventListener('message', window.stateProbe.receive);
    "#,
    );
    let original = app.state.borrow().message.clone();
    app.state.borrow_mut().message = "状态更新验证".into();
    app.publish();
    pump_until(
        || {
            eval(app, shell, "document.querySelector('.status')?.textContent")
                == json!("状态更新验证")
        },
        10,
    );
    let delivered = eval(app, shell, "window.stateProbe.count");
    for _ in 0..3 {
        app.publish();
    }
    let settle = Instant::now();
    pump_until(|| settle.elapsed() > Duration::from_millis(100), 3);
    assert_eq!(eval(app, shell, "window.stateProbe.count"), delivered);
    app.state.borrow_mut().message = original.clone();
    app.publish();
    pump_until(
        || eval(app, shell, "document.querySelector('.status')?.textContent") == json!(original),
        10,
    );
    eval(app, shell, "chrome.webview.removeEventListener('message', window.stateProbe.receive); delete window.stateProbe;");
}
fn sidebar_view(app: &App) -> Option<u64> {
    app.state
        .borrow()
        .views
        .iter()
        .find(|(_, v)| v.role == Role::Library)
        .map(|(id, _)| *id)
}
fn exercise_docked_panels(app: &Rc<App>, shell: u64, page: u64) {
    let width = eval(app, page, "innerWidth");
    assert!(app.state.borrow().sidebar.is_none());
    assert_eq!(
        wire_rpc(app, shell, "ui.toggleLibrary", json!({"panel":"bookmarks"}))["ok"],
        true
    );
    pump_until(|| sidebar_view(app).is_some(), 10);
    let library = sidebar_view(app).unwrap();
    pump_until(
        || eval(app, library, "!!document.querySelector('.search')") == json!(true),
        10,
    );
    let container = app.state.borrow().sidebar.unwrap();
    pump_until(|| app.sidebar_motion.borrow().is_none(), 3);
    unsafe {
        let style = GetWindowLongPtrW(container, GWL_STYLE) as u32;
        assert_ne!(style & WS_CHILD.0, 0);
        assert_eq!(
            style & WS_POPUP.0,
            0,
            "sidebar must not be a top-level popup"
        );
        assert!(IsChild(app.hwnd, container).as_bool());
        assert_eq!(GetAncestor(container, GA_ROOT), app.hwnd);
    }
    let frame = app.current_layout();
    let panel = frame.sidebar.unwrap();
    assert_eq!(panel.x + panel.width, frame.page.x);
    pump_until(
        || eval(app, page, "innerWidth").as_f64().unwrap() < width.as_f64().unwrap(),
        10,
    );
    let dock_width = app.sidebar_width();
    pump_until(
        || {
            (eval(
                app,
                shell,
                "document.querySelector('.tab-strip').getBoundingClientRect().left",
            )
            .as_f64()
            .unwrap()
                - (48.0 + dock_width))
                .abs()
                < 1.0
        },
        10,
    );
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        GetWindowRgn(app.shell_host, region);
        assert!(!PtInRegion(
            region,
            panel.x - frame.shell.x + 5,
            panel.y - frame.shell.y + 5
        )
        .as_bool());
        let _ = DeleteObject(HGDIOBJ(region.0));
    }
    let old_source = app.extensions.borrow().as_ref().unwrap().broker.bindings[&library]
        .source
        .clone();
    eval(app,library,"document.querySelector('.search').value='old-filter';document.querySelector('.search').dispatchEvent(new Event('input',{bubbles:true}))");
    assert_eq!(
        wire_rpc(app, shell, "ui.toggleLibrary", json!({"panel":"downloads"}))["ok"],
        true
    );
    assert_eq!(app.state.borrow().sidebar, Some(container));
    assert_eq!(
        sidebar_view(app),
        Some(library),
        "library switches should reuse their view"
    );
    pump_until(
        || {
            eval(
                app,
                library,
                "document.querySelector('.library-top h1')?.textContent",
            ) == json!("下载管理")
        },
        10,
    );
    assert_eq!(
        eval(app, library, "document.querySelector('.search').value"),
        json!("")
    );
    assert_eq!(
        wire_rpc(app, shell, "ui.openLibrary", json!({"panel":"downloads"}))["ok"],
        true
    );
    assert_eq!(
        app.state.borrow().sidebar,
        Some(container),
        "open API must remain idempotent"
    );
    assert_eq!(
        wire_rpc(app, shell, "host.togglePlugins", json!({}))["ok"],
        true
    );
    pump_until(|| sidebar_view(app).is_some_and(|id| id != library), 10);
    let manager = sidebar_view(app).unwrap();
    pump_until(
        || eval(app, manager, "document.querySelector('h1')?.textContent") == json!("扩展管理"),
        10,
    );
    assert_eq!(
        app.state.borrow().sidebar,
        Some(container),
        "different surfaces reuse the native dock"
    );
    assert!(!app
        .extensions
        .borrow()
        .as_ref()
        .unwrap()
        .broker
        .bindings
        .contains_key(&library));
    app.extension_message(library, &old_source, r#"{"action":"close"}"#);
    assert_eq!(
        sidebar_view(app),
        Some(manager),
        "revoked content cannot close the new manager"
    );
    let source = app.extensions.borrow().as_ref().unwrap().broker.bindings[&shell]
        .source
        .clone();
    app.extension_message(shell, &source, r#"{"action":"close"}"#);
    assert_eq!(
        sidebar_view(app),
        Some(manager),
        "shell cannot use private manager messages"
    );
    assert_eq!(
        wire_rpc(app, shell, "host.togglePlugins", json!({}))["ok"],
        true
    );
    pump_until(|| app.state.borrow().sidebar.is_none(), 3);
    assert!(sidebar_view(app).is_none());
    pump_until(|| eval(app, page, "innerWidth") == width, 10);
    pump_until(
        || {
            eval(
                app,
                shell,
                "document.querySelector('.tab-strip').getBoundingClientRect().left",
            ) == json!(48)
        },
        10,
    );
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(eval(app, page, "window.testMarker"), json!("保留网页"));
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    // Collapse before the asynchronously loaded content is created.
    app.toggle_library("bookmarks").unwrap();
    app.toggle_library("bookmarks").unwrap();
    let wait = Instant::now();
    pump_until(|| wait.elapsed() > Duration::from_millis(200), 3);
    assert!(app.state.borrow().sidebar.is_none());
    assert!(sidebar_view(app).is_none());
    assert_eq!(
        app.state.borrow().views.len(),
        2,
        "collapsed sidebar releases its content"
    );
}
fn exercise_native_prompts(app: &Rc<App>, page: u64) {
    crate::dialogs::TEST_ACTION.with(|action| action.set(Some(false)));
    assert!(!confirm(app.hwnd, "此标签可能包含未保存内容。仍然关闭？"));
    assert!(unsafe { IsWindowEnabled(app.hwnd).as_bool() });
    crate::dialogs::TEST_ACTION.with(|action| action.set(Some(false)));
    assert_eq!(eval(app, page, "confirm('取消网页确认测试')"), json!(false));
    crate::dialogs::TEST_ACTION.with(|action| action.set(Some(true)));
    assert_eq!(
        eval(app, page, "prompt('中文输入测试','默认中文内容')"),
        json!("默认中文内容")
    );
    crate::dialogs::TEST_ACTION.with(|action| action.set(Some(true)));
    assert_eq!(
        eval(app, page, "alert('网页提示测试');'已继续'"),
        json!("已继续")
    );
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(app.hwnd, &mut rect).unwrap();
        assert_eq!(
            app.current_layout().page.y + app.current_layout().page.height,
            rect.bottom
        );
    }
}
fn exercise_new_tab(app: &Rc<App>, shell: u64, page: u64) {
    let original = app.state.borrow().session.active;
    let mut created = Vec::new();
    for _ in 0..8 {
        app.new_tab(NEW_TAB.into()).unwrap();
        created.push(app.state.borrow().session.active);
    }
    app.publish();
    assert!(app.new_tab_visible());
    assert_eq!(
        app.state
            .borrow()
            .views
            .values()
            .filter(|v| matches!(v.role, Role::Page(_)))
            .count(),
        1,
        "empty tabs reuse the shell instead of allocating webviews"
    );
    pump_until(
        || {
            eval(
                app,
                shell,
                "document.querySelectorAll('.shortcut-open').length",
            ) == json!(6)
        },
        10,
    );
    assert_eq!(eval(app,shell,"document.querySelector('.newtab-search input').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,cancelable:true,bubbles:true}))"),json!(false));
    let target = format!("{}/left?newtab=1", app.servers.fixture);
    eval(
        app,
        shell,
        "document.querySelector('.newtab-links-heading button').click()",
    );
    pump_until(
        || eval(app, shell, "!!document.querySelector('.shortcut-add')") == json!(true),
        10,
    );
    eval(
        app,
        shell,
        "document.querySelector('.shortcut-add').click()",
    );
    pump_until(
        || eval(app, shell, "!!document.querySelector('.shortcut-editor')") == json!(true),
        10,
    );
    eval(app,shell,&format!("const n=document.querySelector('[aria-label=\"快捷入口名称\"]');n.value='本地入口';n.dispatchEvent(new Event('input',{{bubbles:true}}));const u=document.querySelector('[aria-label=\"快捷入口网址\"]');u.value={};u.dispatchEvent(new Event('input',{{bubbles:true}}));document.querySelector('.shortcut-editor').requestSubmit();",json!(target)));
    pump_until(
        || {
            eval(
                app,
                shell,
                "document.querySelectorAll('.shortcut-open').length",
            ) == json!(7)
        },
        10,
    );
    assert_eq!(
        wire_rpc(app, shell, "storage.get", json!({"key":"newtab.shortcuts"}))["result"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    app.activate(created[0]).unwrap();
    app.publish();
    pump_until(
        || {
            eval(
                app,
                shell,
                "[...document.querySelectorAll('.shortcut-name')].some(e=>e.textContent==='本地入口')",
            ) == json!(true)
        },
        10,
    );
    eval(
        app,
        shell,
        "[...document.querySelectorAll('.shortcut-open')].find(e=>e.textContent.includes('本地入口')).click()",
    );
    let id = created[0];
    pump_until(
        || app.state.borrow().tabs[&id].view.is_some() && !app.state.borrow().tabs[&id].loading,
        10,
    );
    let view = app.state.borrow().tabs[&id].view.unwrap();
    assert!(!app.state.borrow().views[&view]
        .view
        .messaging_enabled()
        .unwrap());
    assert!(!app.new_tab_visible());
    assert_eq!(
        app.state
            .borrow()
            .session
            .tabs
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .entries[0],
        NEW_TAB
    );
    app.traverse(true).unwrap();
    pump_until(|| app.new_tab_visible(), 10);
    assert_eq!(app.full_snapshot()["canBack"], false);
    assert_eq!(app.full_snapshot()["canForward"], true);
    app.traverse(false).unwrap();
    pump_until(
        || {
            !app.new_tab_visible()
                && eval(app, view, "!!document.querySelector('textarea')") == json!(true)
        },
        10,
    );
    assert_eq!(app.state.borrow().tabs[&id].view, Some(view));
    let removed = {
        let mut s = app.state.borrow_mut();
        s.tabs.get_mut(&id).unwrap().view = None;
        s.views.remove(&view)
    };
    drop(removed);
    app.ensure_page(id).unwrap();
    pump_until(
        || {
            let view = {
                let s = app.state.borrow();
                let tab = &s.tabs[&id];
                tab.view.filter(|_| !tab.loading)
            };
            view.is_some_and(|view| {
                eval(app, view, "!!document.querySelector('textarea')") == json!(true)
            })
        },
        10,
    );
    assert!(app.state.borrow().tabs[&id].virtual_history);
    app.traverse(true).unwrap();
    pump_until(|| app.new_tab_visible(), 10);
    assert_eq!(app.full_snapshot()["canBack"], false);
    pump_until(
        || {
            eval(
                app,
                shell,
                "!!document.querySelector('.newtab-search input')",
            ) == json!(true)
        },
        10,
    );
    let search_target = format!("{}/left?newtab-search=1", app.servers.fixture);
    eval(app,shell,&format!("const input=document.querySelector('.newtab-search input');input.value={};input.dispatchEvent(new Event('input',{{bubbles:true}}));document.querySelector('.newtab-search').requestSubmit();",json!(search_target)));
    pump_until(
        || {
            app.state.borrow().tabs[&id].actual_url == search_target
                && !app.state.borrow().tabs[&id].loading
        },
        10,
    );
    assert!(!app.new_tab_visible());
    for id in created {
        app.close_tab_now(id).unwrap();
    }
    app.activate(original).unwrap();
    app.publish();
    assert_eq!(app.state.borrow().tabs[&original].view, Some(page));
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    wire_rpc(
        app,
        shell,
        "storage.remove",
        json!({"key":"newtab.shortcuts"}),
    );
}

fn exercise_selection_notes(app: &Rc<App>, shell: u64, page: u64) {
    assert_eq!(
        wire_rpc(app, shell, "commands.take", json!({}))["error"]["code"],
        "E_PERMISSION_DENIED"
    );
    assert!(app
        .test_selection_command(page, true, || panic!("read stale selection"))
        .is_err());
    crate::dialogs::TEST_ACTION.with(|action| action.set(Some(false)));
    app.test_selection_command(page, false, || panic!("read denied selection"))
        .unwrap();
    assert!(sidebar_view(app).is_none());
    assert!(app.extensions.borrow().as_ref().unwrap().command.is_none());

    let approved = "同意后保存的中文选区";
    crate::dialogs::TEST_ACTION.with(|action| action.set(Some(true)));
    app.test_selection_command(page, false, || Ok(approved.into()))
        .unwrap();
    pump_until(|| sidebar_view(app).is_some(), 10);
    let panel = sidebar_view(app).unwrap();
    pump_until(
        || {
            eval(
                app,
                panel,
                "document.querySelector('#notes li p')?.textContent",
            ) == json!(approved)
        },
        10,
    );
    assert_eq!(
        wire_rpc(app, panel, "commands.take", json!({}))["result"],
        Value::Null
    );
    assert_eq!(
        wire_rpc(app, panel, "page.selection", json!({}))["error"]["code"],
        "E_METHOD"
    );
    crate::dialogs::TEST_ACTION.with(|action| action.set(Some(false)));
    app.test_selection_command(page, false, || {
        panic!("read denied selection while panel open")
    })
    .unwrap();
    assert_eq!(
        wire_rpc(app, panel, "commands.take", json!({}))["result"],
        Value::Null
    );
    assert_eq!(
        eval(app, panel, "document.querySelectorAll('#notes li').length"),
        json!(1)
    );
    let saved = wire_rpc(app, panel, "storage.documents.list", json!({}))["result"].clone();
    assert_eq!(saved["items"][0]["text"], approved);
    exercise_daily_notes(app, panel);
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    app.close_library_now();
}
fn exercise_daily_notes(app: &Rc<App>, mut panel: u64) {
    let id = wire_rpc(app, panel, "storage.documents.list", json!({}))["result"]["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    eval(
        app,
        panel,
        "document.querySelector('#notes button').click()",
    );
    pump_until(
        || eval(app, panel, "document.querySelector('#editor').hidden") == json!(false),
        10,
    );
    eval(
        app,
        panel,
        r#"document.querySelector('#title').value='每日笔记 Alpha';document.querySelector('#title').dispatchEvent(new Event('input'));
        document.querySelector('#text').value='中文编辑保存\n<script>只是笔记文本</script>';document.querySelector('#text').dispatchEvent(new InputEvent('input',{isComposing:true}));"#,
    );
    pump_until(
        || eval(app, panel, "document.querySelector('#status').textContent") == json!("已保存"),
        10,
    );
    let stored = wire_rpc(app, panel, "storage.documents.get", json!({"id":id}))["result"].clone();
    assert_eq!(stored["title"], "每日笔记 Alpha");
    assert_eq!(
        stored["text"],
        "中文编辑保存\n<script>只是笔记文本</script>"
    );
    eval(app, panel, "document.querySelector('#back').click()");
    pump_until(
        || eval(app, panel, "document.querySelector('#library').hidden") == json!(false),
        10,
    );
    eval(app,panel,"document.querySelector('#search').value='没有这个词';document.querySelector('#search').dispatchEvent(new Event('input'))");
    pump_until(
        || eval(app, panel, "document.querySelectorAll('#notes li').length") == json!(0),
        10,
    );
    eval(app,panel,"document.querySelector('#search').value='alpha';document.querySelector('#search').dispatchEvent(new Event('input'))");
    pump_until(
        || eval(app, panel, "document.querySelectorAll('#notes li').length") == json!(1),
        10,
    );
    eval(app,panel,"document.querySelector('#search').value='中文编辑';document.querySelector('#search').dispatchEvent(new Event('input'))");
    pump_until(
        || {
            eval(
                app,
                panel,
                "document.querySelector('#notes p')?.textContent",
            ) == stored["text"]
        },
        10,
    );
    assert_eq!(
        eval(
            app,
            panel,
            "document.querySelectorAll('#notes script').length"
        ),
        json!(0)
    );
    assert_eq!(
        wire_rpc(
            app,
            panel,
            "storage.documents.put",
            json!({"id":id,"title":"","text":"x".repeat(24577)})
        )["error"]["code"],
        "E_QUOTA"
    );
    assert_eq!(
        wire_rpc(app, panel, "storage.documents.get", json!({"id":id}))["result"]["text"],
        stored["text"]
    );

    // Reopen with an old-format array to exercise the shipped upgrade path.
    app.close_library_now();
    app.extensions
        .borrow()
        .as_ref()
        .unwrap()
        .registry
        .storage(
            SELECTION_NOTES,
            "notes",
            Some(json!([{"id":"legacy-daily","text":"旧版本的中文笔记","created":123}])),
            false,
        )
        .unwrap();
    app.show_plugin_panel(SELECTION_NOTES).unwrap();
    pump_until(|| sidebar_view(app).is_some(), 10);
    panel = sidebar_view(app).unwrap();
    pump_until(
        || {
            eval(
                app,
                panel,
                "document.querySelector('main')?.getAttribute('aria-busy')",
            ) == json!("false")
        },
        10,
    );
    assert_eq!(
        wire_rpc(app, panel, "storage.documents.info", json!({}))["result"]["count"],
        2
    );
    assert_eq!(
        wire_rpc(
            app,
            panel,
            "storage.documents.get",
            json!({"id":"legacy-daily"})
        )["result"]["created"],
        123
    );
    assert_eq!(
        app.extensions
            .borrow()
            .as_ref()
            .unwrap()
            .registry
            .storage(SELECTION_NOTES, "notes", None, false)
            .unwrap(),
        Value::Null
    );
    assert_eq!(
        wire_rpc(app, panel, "storage.documents.get", json!({"id":id}))["result"]["text"],
        stored["text"]
    );

    // Enter a new draft and collapse without pressing Save. Submitted writes
    // must survive destruction of the plugin view and its response channel.
    eval(app, panel, "document.querySelector('#new').click()");
    pump_until(
        || eval(app, panel, "document.querySelector('#editor').hidden") == json!(false),
        10,
    );
    eval(app,panel,"document.querySelector('#text').value='收起面板后保留的草稿';document.querySelector('#text').dispatchEvent(new Event('input'))");
    app.close_library_now();
    app.show_plugin_panel(SELECTION_NOTES).unwrap();
    pump_until(|| sidebar_view(app).is_some(), 10);
    panel = sidebar_view(app).unwrap();
    pump_until(
        || {
            eval(
                app,
                panel,
                "document.querySelector('main')?.getAttribute('aria-busy')",
            ) == json!("false")
        },
        10,
    );
    assert_eq!(
        wire_rpc(
            app,
            panel,
            "storage.documents.list",
            json!({"query":"保留的草稿"})
        )["result"]["total"],
        1
    );
    let export_root = std::env::temp_dir().join(format!(
        "lightwindow-note-export-{}-{}",
        std::process::id(),
        data::now()
    ));
    std::fs::create_dir(&export_root).unwrap();
    for (format, extension) in [("json", "json"), ("markdown", "md")] {
        let path = export_root.join(format!("notes.{extension}"));
        documents::TEST_EXPORT_PATH.with(|p| *p.borrow_mut() = Some(Some(path.clone())));
        let result = wire_rpc(
            app,
            panel,
            "storage.documents.export",
            json!({"format":format}),
        );
        assert_eq!(result["result"]["count"], 3, "export failed: {result}");
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("旧版本的中文笔记"));
        assert!(text.contains("收起面板后保留的草稿"));
        if format == "json" {
            assert_eq!(
                serde_json::from_str::<Value>(&text).unwrap()["documents"]
                    .as_array()
                    .unwrap()
                    .len(),
                3
            );
        }
    }
    let single = export_root.join("single.json");
    documents::TEST_EXPORT_PATH.with(|p| *p.borrow_mut() = Some(Some(single.clone())));
    assert_eq!(
        wire_rpc(
            app,
            panel,
            "storage.documents.export",
            json!({"format":"json","id":id})
        )["result"]["count"],
        1
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(single).unwrap()).unwrap()["documents"][0]
            ["text"],
        stored["text"]
    );
    documents::TEST_EXPORT_PATH.with(|p| *p.borrow_mut() = Some(None));
    assert_eq!(
        wire_rpc(
            app,
            panel,
            "storage.documents.export",
            json!({"format":"json"})
        )["result"],
        Value::Null
    );
    assert_eq!(
        wire_rpc(
            app,
            panel,
            "storage.documents.export",
            json!({"format":"json","path":"arbitrary.json"})
        )["error"]["code"],
        "E_SCHEMA"
    );
    assert_eq!(
        wire_rpc(
            app,
            panel,
            "storage.documents.remove",
            json!({"id":"legacy-daily"})
        )["result"]["removed"],
        true
    );
    assert_eq!(
        wire_rpc(app, panel, "storage.documents.info", json!({}))["result"]["count"],
        2
    );
}
fn exercise_sidebar_motion(app: &Rc<App>) {
    app.show_library("history").unwrap();
    if app.motion_enabled() {
        assert!(app.sidebar_motion.borrow().is_some());
        app.sidebar_motion.borrow_mut().as_mut().unwrap().started =
            Instant::now() - Duration::from_millis(90);
        app.tick_sidebar();
        let width = app.sidebar_width();
        assert!(width > 0.0 && width < app.settings.borrow().value.sidebar_width as f64);
        app.close_library();
        assert!(app.sidebar_closing());
        app.toggle_library("history").unwrap();
        assert!(!app.sidebar_closing());
    }
    pump_until(|| app.sidebar_motion.borrow().is_none(), 3);
    app.update_host_settings(json!({"reducedMotion":true}))
        .unwrap();
    app.close_library();
    assert!(app.state.borrow().sidebar.is_none());
    app.update_host_settings(json!({"reducedMotion":false}))
        .unwrap();
}
fn exercise_more_tools(app: &Rc<App>, shell: u64, page: u64) {
    for (view, expected) in [(shell, false), (page, true)] {
        let mut allowed = BOOL::from(false);
        unsafe {
            app.state.borrow().views[&view]
                .view
                .web
                .Settings()
                .unwrap()
                .AreDevToolsEnabled(&mut allowed)
                .unwrap();
        }
        assert_eq!(allowed.as_bool(), expected);
    }
    let before = app.current_layout();
    app.show_library("tools").unwrap();
    let mut tools = 0;
    pump_until(
        || {
            tools = sidebar_view(app).unwrap_or(0);
            tools != 0
                && eval(app, tools, "document.querySelectorAll('.tool-item').length") == json!(5)
        },
        10,
    );
    assert_eq!(
        wire_rpc(
            app,
            tools,
            "host.tools.setVerticalTabs",
            json!({"enabled":"yes"})
        )["error"]["code"],
        "E_SCHEMA"
    );
    eval(app, tools, "document.querySelector('.tool-item').click()");
    pump_until(|| app.vertical_tabs_enabled(), 10);
    let registry_root = app
        .extensions
        .borrow()
        .as_ref()
        .unwrap()
        .registry
        .root
        .clone();
    assert_eq!(
        extensions::Extensions::open(&registry_root, false)
            .unwrap()
            .registry
            .active_tab_bar,
        VERTICAL_TAB_BAR
    );
    let frame = app.current_layout();
    assert!(frame.page.y < before.page.y);
    assert_eq!(frame.sidebar.unwrap().y, frame.page.y);
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(eval(app, page, "window.testMarker"), json!("保留网页"));
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    pump_until(
        || {
            eval(
                app,
                shell,
                "document.querySelector('.tabs').getAttribute('aria-orientation')",
            ) == json!("vertical")
        },
        10,
    );
    assert_eq!(
        eval(
            app,
            shell,
            "Math.round(document.querySelector('.tab-strip').getBoundingClientRect().width)"
        ),
        json!(196)
    );
    eval(
        app,
        tools,
        "document.querySelectorAll('.tool-item')[1].click()",
    );
    pump_until(
        || eval(app, tools, "!!document.querySelector('#tools-tab-budget')") == json!(true),
        10,
    );
    assert_eq!(
        wire_rpc(app, tools, "host.tools.setTabBudget", json!({"value":0}))["ok"],
        false
    );
    eval(app,tools,"const select=document.querySelector('#tools-tab-budget');select.value='2';select.dispatchEvent(new Event('change',{bubbles:true}));");
    pump_until(|| app.settings.borrow().value.live_tab_budget == 2, 10);
    app.close_library();
    pump_until(|| app.state.borrow().sidebar.is_none(), 3);
    assert_eq!(app.full_snapshot()["verticalTabsWidth"], 196.0);
    assert_eq!(
        app.state.borrow().views.len(),
        2,
        "vertical tabs reuse the shell"
    );
    let original = app.state.borrow().session.active;
    app.new_tab(NEW_TAB.into()).unwrap();
    app.publish();
    assert!(
        app.open_browser_tool("devtools").is_err(),
        "new tab must not expose the privileged shell console"
    );
    pump_until(
        || eval(app, shell, "!!document.querySelector('.newtab-page')") == json!(true),
        10,
    );
    assert_eq!(
        eval(
            app,
            shell,
            "Math.round(document.querySelector('.newtab-page').getBoundingClientRect().top)"
        ),
        json!(40)
    );
    let blank = app.state.borrow().session.active;
    app.close_tab(blank).unwrap();
    app.activate(original).unwrap();
    app.publish();
    assert_eq!(
        wire_rpc(
            app,
            shell,
            "host.tools.setVerticalTabs",
            json!({"enabled":false})
        )["ok"],
        true
    );
    assert!(!app.vertical_tabs_enabled());
    app.update_host_settings(json!({"liveTabBudget":3}))
        .unwrap();
    assert_eq!(app.current_layout().page.x, before.page.x);
    assert_eq!(app.current_layout().page.y, before.page.y);
}

fn exercise_tab_bar_plugins(app: &Rc<App>, shell: u64, page: u64) {
    let active = app.state.borrow().session.active;
    let url = format!("{}/right", app.servers.fixture);
    app.new_tab(url.clone()).unwrap();
    let second = app.state.borrow().session.active;
    pump_until(
        || {
            let state = app.state.borrow();
            let tab = &state.tabs[&second];
            tab.view.is_some() && !tab.loading && tab.actual_url == url
        },
        10,
    );
    let other_page = app.state.borrow().tabs[&second].view.unwrap();
    eval(
        app,
        other_page,
        "document.querySelector('textarea').value='第二个网页的草稿'",
    );
    app.show_plugins().unwrap();
    let manager = sidebar_view(app).unwrap_or_else(|| {
        pump_until(|| sidebar_view(app).is_some(), 10);
        sidebar_view(app).unwrap()
    });
    for (plugin, orientation) in [
        (VERTICAL_TAB_BAR, "vertical"),
        (HORIZONTAL_TAB_BAR, "horizontal"),
    ] {
        let selector = format!("[data-plugin-id='{plugin}'] .plugin-actions button");
        pump_until(
            || {
                eval(
                    app,
                    manager,
                    &format!("document.querySelector({})?.textContent", json!(selector)),
                ) == json!("应用标签栏")
            },
            10,
        );
        eval(
            app,
            manager,
            &format!("document.querySelector({}).click()", json!(selector)),
        );
        pump_until(
            || {
                eval(app, shell, "[document.querySelector('.tab-strip')?.dataset.tabBarPlugin,document.querySelector('.tabs')?.getAttribute('aria-orientation')]")
                == json!([plugin, orientation])
            },
            10,
        );
        assert_eq!(app.active_shell_view(), Some(shell));
        assert_eq!(app.state.borrow().session.active, second);
        assert_eq!(app.state.borrow().tabs[&active].view, Some(page));
        assert_eq!(app.state.borrow().tabs[&second].view, Some(other_page));
        assert_eq!(
            eval(app, other_page, "document.querySelector('textarea').value"),
            json!("第二个网页的草稿")
        );
        app.activate(active).unwrap();
        assert_eq!(
            eval(app, page, "document.querySelector('textarea').value"),
            json!("未提交的中文")
        );
        app.activate(second).unwrap();
    }
    app.close_library_now();
    app.close_tab_now(second).unwrap();
    app.activate(active).unwrap();
}
fn exercise_tab_organization(app: &Rc<App>, shell: u64, page: u64, db_path: &std::path::Path) {
    let original = app.state.borrow().session.active;
    let mut added = Vec::new();
    for _ in 0..2 {
        app.new_tab(NEW_TAB.into()).unwrap();
        added.push(app.state.borrow().session.active);
    }
    let [second, third] = added[..] else {
        unreachable!()
    };
    app.publish();
    let order = || {
        app.state
            .borrow()
            .session
            .tabs
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>()
    };
    let pin = |id, pinned| {
        wire_rpc(
            app,
            shell,
            "host.tabs.setPinned",
            json!({"id":id,"pinned":pinned}),
        )
    };
    assert_eq!(pin(second, true)["result"], true);
    assert_eq!(order(), [second, original, third]);
    assert_eq!(
        wire_rpc(
            app,
            shell,
            "host.tabs.move",
            json!({"id":second,"target":third,"after":true})
        )["result"],
        false
    );

    let drag = |id, target, after: bool, vertical: bool| {
        eval(
            app,
            shell,
            &format!(
                r#"
            (() => {{
                const source = document.querySelector('.tab[data-tab-id="{id}"] .tab-select');
                const target = document.querySelector('.tab[data-tab-id="{target}"]');
                const from = source.getBoundingClientRect();
                const args = {{bubbles:true,cancelable:true,pointerId:1,isPrimary:true,pointerType:'mouse'}};
                source.dispatchEvent(new PointerEvent('pointerdown', {{...args,clientX:from.left+10,clientY:from.top+10}}));
                const rect = target.getBoundingClientRect();
                const side = {side};
                const clientX = rect.left + rect.width * ({vertical} ? .25 : side);
                const clientY = rect.top + rect.height * ({vertical} ? side : .25);
                const moved = {{...args,clientX,clientY}};
                const accepted = !source.dispatchEvent(new PointerEvent('pointermove', moved));
                source.dispatchEvent(new PointerEvent('pointerup', moved));
                return accepted;
            }})()
        "#,
                side = if after { 0.75 } else { 0.25 }
            ),
        )
    };
    pump_until(
        || eval(app, shell, "document.querySelectorAll('.tab').length") == json!(3),
        10,
    );
    assert_eq!(drag(third, original, false, false), true);
    pump_until(|| order() == [second, third, original], 10);
    app.set_vertical_tabs(true).unwrap();
    pump_until(
        || {
            eval(
                app,
                shell,
                "document.querySelector('.tabs').getAttribute('aria-orientation')",
            ) == json!("vertical")
        },
        10,
    );
    assert_eq!(drag(third, original, true, true), true);
    pump_until(|| order() == [second, original, third], 10);
    assert_eq!(app.state.borrow().session.active, third);
    assert_eq!(app.state.borrow().tabs[&original].view, Some(page));

    app.db.flush(app.session()).unwrap();
    let conn =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let saved: String = conn
        .query_row("SELECT value FROM meta WHERE key='session'", [], |row| {
            row.get(0)
        })
        .unwrap();
    let mut restored: Session = serde_json::from_str(&saved).unwrap();
    restored.normalize();
    assert_eq!(
        restored
            .tabs
            .iter()
            .map(|tab| (tab.id, tab.pinned))
            .collect::<Vec<_>>(),
        [(second, true), (original, false), (third, false)]
    );
    assert_eq!(restored.active, third);

    app.activate(original).unwrap();
    app.update_host_settings(json!({"liveTabBudget":1}))
        .unwrap();
    let target = format!("{}/left?tab-order-pressure=1", app.servers.fixture);
    app.new_tab(target.clone()).unwrap();
    let pressure = app.state.borrow().session.active;
    pump_until(
        || {
            let state = app.state.borrow();
            let tab = &state.tabs[&pressure];
            tab.view.is_some() && !tab.loading && tab.actual_url == target
        },
        10,
    );
    app.activate(original).unwrap();
    assert_eq!(app.state.borrow().tabs[&original].view, Some(page));
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    for id in [second, third, pressure] {
        app.close_tab_now(id).unwrap();
    }
    app.set_vertical_tabs(false).unwrap();
    app.update_host_settings(json!({"liveTabBudget":3}))
        .unwrap();
}

fn exercise_settings(app: &Rc<App>, shell: u64, settings: u64, page: u64) {
    assert_eq!(
        wire_rpc(app, shell, "host.settings.chooseDownloadFolder", json!({}))["error"]["code"],
        "E_PERMISSION"
    );
    assert_eq!(
        wire_rpc(
            app,
            shell,
            "host.settings.update",
            json!({"sidebarWidth":480})
        )["error"]["code"],
        "E_PERMISSION"
    );
    let before = app.settings.borrow().value.clone();
    assert_eq!(
        wire_rpc(
            app,
            settings,
            "host.settings.update",
            json!({"sidebarWidth":0})
        )["ok"],
        false
    );
    assert_eq!(app.settings.borrow().value, before);
    let changed = wire_rpc(
        app,
        settings,
        "host.settings.update",
        json!({"sidebarWidth":440,"zoomPercent":125,"liveTabBudget":2,"reducedMotion":true,"recordHistory":false}),
    );
    assert_eq!(changed["ok"], true);
    assert_eq!(app.sidebar_width().round(), 440.0);
    let mut zoom = 0.0;
    unsafe {
        app.state.borrow().views[&page]
            .view
            .controller
            .ZoomFactor(&mut zoom)
            .unwrap();
    }
    assert_eq!(zoom, 1.25);
    assert_eq!(app.full_snapshot()["liveTabBudget"], 2);
    pump_until(
        || eval(app, shell, "document.documentElement.dataset.reducedMotion") == json!("true"),
        10,
    );
    unsafe {
        SendMessageW(
            app.splitter.get(),
            WM_KEYDOWN,
            Some(WPARAM(VK_RIGHT.0 as usize)),
            Some(LPARAM(0)),
        );
    }
    assert_eq!(app.sidebar_width().round(), 456.0);
    let persisted = crate::settings::Store::open(app.settings.borrow().path_for_test());
    assert_eq!(persisted.value.sidebar_width, 440);
    assert_eq!(persisted.value.sidebar_width_for(Some("settings")), 456);
    app.show_library("downloads").unwrap();
    assert_eq!(
        wire_rpc(
            app,
            settings,
            "host.settings.update",
            json!({"sidebarWidth":480})
        )["error"]["code"],
        "E_PERMISSION"
    );
    assert_eq!(app.sidebar_width().round(), 440.0);
    unsafe {
        SendMessageW(
            app.splitter.get(),
            WM_KEYDOWN,
            Some(WPARAM(VK_LEFT.0 as usize)),
            Some(LPARAM(0)),
        );
    }
    assert_eq!(app.sidebar_width().round(), 424.0);
    app.show_library("settings").unwrap();
    assert_eq!(app.sidebar_width().round(), 456.0);
    let persisted = crate::settings::Store::open(app.settings.borrow().path_for_test());
    assert_eq!(persisted.value.sidebar_width_for(Some("downloads")), 424);
    assert_eq!(persisted.value.sidebar_width_for(Some("history")), 440);
    assert_eq!(persisted.value.sidebar_width_for(Some("settings")), 456);
    // Load a real extra webpage while history recording is disabled.
    let url = format!("{}/left?history-off=1", app.servers.fixture);
    app.new_tab(url.clone()).unwrap();
    let id = app.state.borrow().session.active;
    pump_until(
        || {
            app.state
                .borrow()
                .tabs
                .get(&id)
                .is_some_and(|t| t.view.is_some() && !t.loading && t.actual_url == url)
        },
        10,
    );
    app.db.flush(app.session()).unwrap();
    app.send_db(Job::Query);
    let wait = Instant::now();
    pump_until(|| wait.elapsed() > Duration::from_millis(100), 3);
    assert!(!app
        .state
        .borrow()
        .library
        .history
        .iter()
        .any(|h| h.url.contains("history-off")));
    app.close_tab_now(id).unwrap();
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    assert_eq!(
        wire_rpc(
            app,
            settings,
            "host.settings.update",
            serde_json::to_value(crate::settings::Settings::default()).unwrap()
        )["ok"],
        true
    );
    assert_eq!(app.sidebar_width().round(), 320.0);
}
fn registry_fixture_enable(app: &App, id: &str) {
    let mut ext = app.extensions.borrow_mut();
    let e = ext.as_mut().unwrap();
    let required = e.registry.records[id].manifest.permissions.required.clone();
    for p in required {
        e.registry.grant(id, &p).unwrap();
    }
    e.registry.enable(id).unwrap();
}
fn install(app: &Rc<App>, path: PathBuf, id: &str) {
    app.management(Management::Install {
        path: path.to_string_lossy().into_owned(),
    })
    .unwrap();
    pump_until(
        || {
            app.extensions
                .borrow()
                .as_ref()
                .unwrap()
                .registry
                .records
                .contains_key(id)
        },
        10,
    );
}
fn optional_panel(app: &Rc<App>, id: &str) -> u64 {
    app.show_plugin_panel(id).unwrap();
    pump_until(|| sidebar_view(app).is_some(), 10);
    let view = sidebar_view(app).unwrap();
    pump_until(
        || {
            eval(
                app,
                view,
                "document.querySelector('main')?.getAttribute('aria-busy')",
            ) == json!("false")
        },
        10,
    );
    view
}
fn exercise_common_plugins(
    app: &Rc<App>,
    root: &std::path::Path,
    evidence: &std::path::Path,
    page: u64,
) {
    let baseline = app.state.borrow().views.len();
    for (folder, id) in [
        ("todo", "lw.todo"),
        ("tab-sessions", "lw.tab-sessions"),
        ("text-tools", "lw.text-tools"),
    ] {
        install(app, root.join("plugins").join(folder), id);
        let record = app.extensions.borrow().as_ref().unwrap().registry.records[id].clone();
        assert!(!record.enabled);
        assert!(record.grants.is_empty());
        registry_fixture_enable(app, id);
    }
    assert_eq!(
        app.state.borrow().views.len(),
        baseline,
        "enabled optional plugins stay dormant"
    );
    let mut todo = optional_panel(app, "lw.todo");
    assert_eq!(
        wire_rpc(app, todo, "tabs.list", json!({}))["error"]["code"],
        "E_PERMISSION_DENIED"
    );
    eval(app,todo,"document.querySelector('#title').value='中文待办 Alpha';document.querySelector('#title').dispatchEvent(new CompositionEvent('compositionstart'));document.querySelector('#task-form').requestSubmit()");
    let wait = Instant::now();
    pump_until(|| wait.elapsed() > Duration::from_millis(100), 3);
    assert_eq!(
        eval(app, todo, "document.querySelectorAll('#tasks li').length"),
        0
    );
    eval(app,todo,"document.querySelector('#title').dispatchEvent(new CompositionEvent('compositionend'));document.querySelector('#task-form').requestSubmit()");
    pump_until(
        || eval(app, todo, "document.querySelectorAll('#tasks li').length") == json!(1),
        10,
    );
    eval(app,todo,"document.querySelector('#tasks .actions button').click();document.querySelector('#title').value='修改后的中文待办';document.querySelector('#priority').value='high';document.querySelector('#task-form').requestSubmit()");
    pump_until(
        || {
            eval(
                app,
                todo,
                "document.querySelector('.task-title')?.textContent",
            ) == json!("修改后的中文待办")
        },
        10,
    );
    eval(
        app,
        todo,
        "document.querySelector('#tasks input[type=checkbox]').click()",
    );
    pump_until(
        || eval(app, todo, "document.querySelectorAll('#tasks li').length") == json!(0),
        10,
    );
    let saved = wire_rpc(app, todo, "storage.get", json!({"key":"tasks.v1"}))["result"].clone();
    assert_eq!(saved["tasks"][0]["done"], true);
    app.close_library_now();
    assert!(!app
        .extensions
        .borrow()
        .as_ref()
        .unwrap()
        .broker
        .bindings
        .contains_key(&todo));
    todo = optional_panel(app, "lw.todo");
    assert_eq!(
        wire_rpc(app, todo, "storage.get", json!({"key":"tasks.v1"}))["result"],
        saved
    );
    eval(app,todo,"document.querySelector('#filter').value='done';document.querySelector('#filter').dispatchEvent(new Event('change'));document.querySelector('#search').value='修改后';document.querySelector('#search').dispatchEvent(new Event('input'))");
    assert_eq!(
        eval(app, todo, "document.querySelectorAll('#tasks li').length"),
        1
    );
    let was_dark = app.dark.get();
    app.set_chrome_theme(if was_dark { "light" } else { "dark" })
        .unwrap();
    app.publish();
    pump_until(
        || {
            eval(app, todo, "document.documentElement.dataset.theme")
                == json!(if was_dark { "light" } else { "dark" })
        },
        10,
    );
    app.set_chrome_theme(if was_dark { "dark" } else { "light" })
        .unwrap();
    app.publish();
    app.close_library_now();
    app.extensions
        .borrow()
        .as_ref()
        .unwrap()
        .registry
        .storage(
            "lw.todo",
            "tasks.v1",
            Some(json!({"version":99,"tasks":[]})),
            false,
        )
        .unwrap();
    app.show_plugin_panel("lw.todo").unwrap();
    pump_until(|| sidebar_view(app).is_some(), 10);
    todo = sidebar_view(app).unwrap();
    pump_until(
        || {
            eval(
                app,
                todo,
                "document.querySelector('#status')?.dataset.error",
            ) == json!("true")
        },
        10,
    );
    assert_eq!(
        wire_rpc(app, todo, "storage.get", json!({"key":"tasks.v1"}))["result"]["version"],
        99
    );
    assert_eq!(
        eval(app, todo, "document.querySelector('fieldset').disabled"),
        true
    );
    app.close_library_now();
    app.extensions
        .borrow()
        .as_ref()
        .unwrap()
        .registry
        .storage("lw.todo", "tasks.v1", Some(saved), false)
        .unwrap();

    crate::dialogs::TEST_ACTION.with(|answer| answer.set(Some(false)));
    app.test_selection_command_for("lw.text-tools", page, false, || {
        panic!("denied text tool must not read selection")
    })
    .unwrap();
    assert!(sidebar_view(app).is_none());
    crate::dialogs::TEST_ACTION.with(|answer| answer.set(Some(true)));
    app.test_selection_command_for("lw.text-tools", page, false, || Ok("获准的中文选区".into()))
        .unwrap();
    pump_until(|| sidebar_view(app).is_some(), 10);
    let mut text = sidebar_view(app).unwrap();
    pump_until(
        || eval(app, text, "document.querySelector('#source')?.value") == json!("获准的中文选区"),
        10,
    );
    assert_eq!(
        wire_rpc(app, text, "commands.take", json!({}))["result"],
        Value::Null
    );
    assert_eq!(
        wire_rpc(app, text, "storage.get", json!({"key":"tasks.v1"}))["error"]["code"],
        "E_PERMISSION_DENIED"
    );
    assert_eq!(
        wire_rpc(app, text, "tabs.list", json!({}))["error"]["code"],
        "E_PERMISSION_DENIED"
    );
    eval(app,text,"document.querySelector('#source').value='{\"中文\":1}';document.querySelector('#source').dispatchEvent(new Event('input'));document.querySelector('#run').click()");
    pump_until(
        || {
            eval(app, text, "document.querySelector('#result').value")
                == json!("{\n  \"中文\": 1\n}")
        },
        10,
    );
    eval(app,text,"document.querySelector('#source').value='<script>只是文本</script>';document.querySelector('#operation').value='unique-lines';document.querySelector('#run').click()");
    pump_until(
        || {
            eval(app, text, "document.querySelector('#result').value")
                == json!("<script>只是文本</script>")
        },
        10,
    );
    assert_eq!(
        eval(app, text, "document.querySelectorAll('main script').length"),
        0
    );
    crate::dialogs::TEST_ACTION.with(|answer| answer.set(Some(false)));
    app.test_selection_command_for("lw.text-tools", page, false, || {
        panic!("denied selection while text panel open")
    })
    .unwrap();
    assert_eq!(
        eval(app, text, "document.querySelector('#source').value"),
        "<script>只是文本</script>"
    );
    crate::dialogs::TEST_ACTION.with(|answer| answer.set(Some(true)));
    app.test_selection_command_for("lw.text-tools", page, false, || Ok("新的获准选区".into()))
        .unwrap();
    pump_until(
        || {
            eval(
                app,
                text,
                "document.querySelector('#selection-confirm').hidden",
            ) == json!(false)
        },
        10,
    );
    assert_eq!(
        eval(app, text, "document.querySelector('#source').value"),
        "<script>只是文本</script>"
    );
    eval(
        app,
        text,
        "document.querySelector('#replace-selection').click()",
    );
    assert_eq!(
        eval(app, text, "document.querySelector('#source').value"),
        "新的获准选区"
    );
    app.close_library_now();
    text = optional_panel(app, "lw.text-tools");
    assert_eq!(
        eval(app, text, "document.querySelector('#source').value"),
        ""
    );
    app.close_library_now();

    let sessions = optional_panel(app, "lw.tab-sessions");
    assert_eq!(
        wire_rpc(app, sessions, "history.list", json!({}))["error"]["code"],
        "E_PERMISSION_DENIED"
    );
    assert_eq!(
        wire_rpc(app, sessions, "storage.get", json!({"key":"tasks.v1"}))["result"],
        Value::Null
    );
    eval(app,sessions,"document.querySelector('#name').value='我的中文会话';document.querySelector('#save-form').requestSubmit()");
    pump_until(
        || {
            eval(
                app,
                sessions,
                "document.querySelectorAll('#sessions li').length",
            ) == json!(1)
        },
        10,
    );
    let count = app.state.borrow().session.tabs.len();
    eval(
        app,
        sessions,
        "document.querySelector('#sessions button').click()",
    );
    pump_until(
        || {
            eval(
                app,
                sessions,
                "document.querySelector('#status').textContent",
            ) == json!("这组网页已经全部打开。")
        },
        10,
    );
    assert_eq!(app.state.borrow().session.tabs.len(), count);
    eval(app,sessions,"document.querySelector('#skip-open').checked=false;document.querySelector('#sessions button').click()");
    pump_until(|| app.state.borrow().session.tabs.len() == count + 1, 10);
    pump_until(
        || {
            eval(
                app,
                sessions,
                "document.querySelector('#restore-controls').hidden",
            ) == json!(true)
        },
        10,
    );
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(
        eval(app, page, "document.querySelector('textarea').value"),
        "未提交的中文"
    );
    let extra = app.state.borrow().session.active;
    assert_ne!(extra, 1);
    app.close_tab_now(extra).unwrap();
    app.close_library_now();
    assert_eq!(app.state.borrow().views.len(), baseline);
    for id in ["lw.todo", "lw.tab-sessions", "lw.text-tools"] {
        app.management(Management::Disable { id: id.into() })
            .unwrap();
    }
    assert_eq!(app.state.borrow().views.len(), baseline);
    std::fs::write(evidence.join("optional-plugin-result.json"),serde_json::to_vec_pretty(&json!({
        "result":"passed","packVersion":"0.1.0","runtime":app.runtime,
        "checks":["external-install-default-disabled","enabled-dormant-no-webview","todo-ime-edit-complete-search-persist","todo-corrupt-state-preserved","live-theme","text-local-transform-no-html-execution","selection-denied-never-read","selection-single-delivery-and-replace-consent","text-no-storage-or-tabs-permission","text-ephemeral-on-close","sessions-save-skip-duplicate-restore","sessions-preserve-page-and-draft","storage-isolation","close-and-disable-release-view"]
    })).unwrap()).unwrap();
}
#[test]
#[ignore = "requires installed WebView2; hidden native plugin integration with isolated fixture grants"]
fn native_plugins_switch_revoke_and_recover_without_recreating_page() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let root_text = root.to_string_lossy();
    let root = PathBuf::from(root_text.strip_prefix(r"\\?\").unwrap_or(&root_text));
    let dir = root
        .join(".runtime/plugin-integration")
        .join(data::now().to_string());
    std::fs::create_dir_all(dir.join("downloads")).unwrap();
    let journal = Journal::open(&dir.join("events.jsonl")).unwrap();
    let servers = Servers::start(journal.clone()).unwrap();
    let hwnd = unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: w!("LightBrowserPluginIntegration"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // Popup class is used only as a hidden COM view parent; test code never sends native input.
        let popup_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: w!("LightBrowserM1"),
            ..Default::default()
        };
        RegisterClassW(&popup_class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("LightBrowserPluginIntegration"),
            w!("Hidden plugin integration"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1100,
            800,
            None,
            None,
            Some(instance),
            None,
        )
        .unwrap()
    };
    let _label = control(hwnd, "STATIC", "", 102, [0, 0, 100, 20], WINDOW_STYLE(0)).unwrap();
    let (tx, db_rx) = mpsc::channel();
    let handle = hwnd.0 as usize;
    let (db, initial) = Database::start(&dir.join("browser.sqlite3"), move |r| {
        let _ = tx.send(r);
        let _ = unsafe { PostMessageW(Some(HWND(handle as *mut _)), WAKE, WPARAM(0), LPARAM(0)) };
    })
    .unwrap();
    let mut session = Session::default();
    session.tabs[0] = TabRecord::new(1, format!("{}/left", servers.fixture));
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
        panel: "bookmarks".into(),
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
        extensions: RefCell::new(Some(
            extensions::Extensions::open(&dir.join("plugins"), false).unwrap(),
        )),
    });
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
    for (ui, name) in [(true, "ui"), (false, "web")] {
        let weak = Rc::downgrade(&app);
        create_environment(&dir.join("profiles").join(name), move |result| {
            if let Some(a) = weak.upgrade() {
                a.enqueue(Event::Environment { ui, result });
            }
        })
        .unwrap();
    }
    pump_until(
        || {
            app.active_shell_view().is_some()
                && app.state.borrow().tabs[&1].view.is_some()
                && !app.state.borrow().tabs[&1].loading
        },
        20,
    );
    let page = app.state.borrow().tabs[&1].view.unwrap();
    pump_until(
        || eval(&app, page, "!!document.querySelector('textarea')") == json!(true),
        10,
    );
    assert!(!app.state.borrow().views[&page]
        .view
        .messaging_enabled()
        .unwrap());
    assert_eq!(eval(&app,page,"window.testMarker='保留网页';document.querySelector('textarea').value='未提交的中文';window.testMarker"),json!("保留网页"));
    let initial_shell = app.active_shell_view().unwrap();
    assert_activity_region(&app);
    exercise_state_delivery(&app, initial_shell);
    exercise_docked_panels(&app, initial_shell, page);
    exercise_native_prompts(&app, page);
    exercise_new_tab(&app, initial_shell, page);
    exercise_sidebar_motion(&app);
    exercise_more_tools(&app, initial_shell, page);
    exercise_tab_bar_plugins(&app, initial_shell, page);
    exercise_selection_notes(&app, initial_shell, page);
    exercise_common_plugins(&app, &root, &dir, page);
    exercise_tab_organization(&app, initial_shell, page, &dir.join("browser.sqlite3"));
    app.show_library("settings").unwrap();
    let mut settings = 0;
    pump_until(
        || {
            settings = app
                .state
                .borrow()
                .views
                .iter()
                .find(|(_, v)| v.role == Role::Library)
                .map(|(id, _)| *id)
                .unwrap_or(0);
            settings != 0
        },
        10,
    );
    pump_until(
        || {
            eval(
                &app,
                settings,
                "document.querySelectorAll('.settings-category').length",
            ) == json!(11)
        },
        10,
    );
    exercise_settings(&app, initial_shell, settings, page);
    eval(&app,settings,"[...document.querySelectorAll('.settings-category')].find(e=>e.textContent.includes('外观')).click()");
    pump_until(
        || {
            eval(
                &app,
                settings,
                "document.querySelectorAll('.theme-options button').length",
            ) == json!(2)
        },
        10,
    );
    eval(
        &app,
        settings,
        "document.querySelectorAll('.theme-options button')[1].click()",
    );
    pump_until(|| app.dark.get(), 10);
    assert_eq!(
        eval(
            &app,
            initial_shell,
            "document.documentElement.dataset.theme"
        ),
        json!("dark")
    );
    assert_eq!(
        wire_rpc(&app, settings, "ui.setTheme", json!({"theme":"light"}))["error"]["code"],
        "E_NOT_ACTIVE"
    );
    app.close_library();
    pump_until(|| app.state.borrow().sidebar.is_none(), 3);
    app.set_chrome_theme("light").unwrap();
    app.rebuild();
    pump_until(|| app.active_shell_view().is_some() && app.dark.get(), 15);
    assert_activity_region(&app);
    let initial_shell = app.active_shell_view().unwrap();
    assert_eq!(
        eval(
            &app,
            initial_shell,
            "document.documentElement.dataset.theme"
        ),
        json!("dark")
    );
    assert_eq!(eval(&app, page, "window.testMarker"), json!("保留网页"));

    install(
        &app,
        root.join("plugins/compact-shell"),
        "demo.compact-shell",
    );
    install(&app, root.join("plugins/notes"), "demo.notes");
    install(
        &app,
        root.join("fixtures/plugins/broken-shell"),
        "test.broken-shell",
    );
    // Fixture setup grants permissions directly to the isolated test registry. No consent UI is clicked.
    assert!(app
        .extensions
        .borrow_mut()
        .as_mut()
        .unwrap()
        .registry
        .enable("demo.notes")
        .is_err());
    for id in ["demo.compact-shell", "demo.notes", "test.broken-shell"] {
        registry_fixture_enable(&app, id);
    }
    assert_eq!(
        app.state.borrow().views.len(),
        2,
        "enabled dormant plugins must allocate no webviews"
    );
    app.management(Management::Select {
        id: "demo.compact-shell".into(),
    })
    .unwrap();
    pump_until(
        || {
            app.extensions
                .borrow()
                .as_ref()
                .unwrap()
                .registry
                .active_shell
                == "demo.compact-shell"
        },
        15,
    );
    let compact = app.active_shell_view().unwrap();
    for method in [
        "host.tabs.setPinned",
        "host.tabs.move",
        "host.tools.setVerticalTabs",
        "host.tools.setTabBudget",
        "host.tools.openTaskManager",
        "host.tools.openDevTools",
        "host.tools.openPrivateWindow",
    ] {
        assert_eq!(
            rpc(&app, compact, method, json!({"enabled":true,"value":2}))["code"],
            "E_PERMISSION"
        );
    }
    assert_eq!(
        rpc(
            &app,
            compact,
            "host.settings.chooseDownloadFolder",
            json!({})
        )["code"],
        "E_PERMISSION"
    );
    assert_eq!(
        rpc(&app, compact, "host.settings.get", json!({}))["code"],
        "E_PERMISSION"
    );
    assert_eq!(
        rpc(
            &app,
            compact,
            "host.settings.update",
            json!({"recordHistory":false})
        )["code"],
        "E_PERMISSION"
    );
    assert!(!app.has_activity_bar());
    assert_ne!(compact, initial_shell);
    assert!(!app.state.borrow().views.contains_key(&initial_shell));
    assert!(!app
        .extensions
        .borrow()
        .as_ref()
        .unwrap()
        .broker
        .bindings
        .contains_key(&initial_shell));
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(eval(&app, page, "window.testMarker"), json!("保留网页"));
    app.management(Management::Select {
        id: "test.broken-shell".into(),
    })
    .unwrap();
    pump_until(|| app.state.borrow().message.contains("5 秒"), 10);
    assert_eq!(app.active_shell_view(), Some(compact));
    assert_eq!(
        app.extensions
            .borrow()
            .as_ref()
            .unwrap()
            .registry
            .active_shell,
        "demo.compact-shell"
    );
    app.management(Management::Open {
        id: "demo.notes".into(),
    })
    .unwrap();
    let mut panel = 0;
    pump_until(
        || {
            panel = app
                .state
                .borrow()
                .views
                .iter()
                .find(|(_, v)| v.role == Role::Library)
                .map(|(id, _)| *id)
                .unwrap_or(0);
            panel != 0
        },
        15,
    );
    pump_until(
        || eval(&app, panel, "!!document.querySelector('textarea')") == json!(true),
        10,
    );
    assert_eq!(
        rpc(&app, panel, "tabs.list", json!({}))["code"],
        "E_PERMISSION_DENIED"
    );
    assert_eq!(
        rpc(
            &app,
            panel,
            "storage.set",
            json!({"key":"note","value":"跨实例保存的中文笔记"})
        )["ok"],
        true
    );
    assert_eq!(
        rpc(&app, panel, "history.clear", json!({}))["code"],
        "E_PERMISSION_DENIED"
    );
    app.extensions
        .borrow_mut()
        .as_mut()
        .unwrap()
        .registry
        .grant("demo.notes", "tabs.read")
        .unwrap();
    let tabs = rpc(&app, panel, "tabs.list", json!({}));
    assert_eq!(tabs["ok"], true);
    assert!(tabs["value"][0].get("url").is_none());
    app.management(Management::Revoke {
        id: "demo.notes".into(),
        permission: "tabs.read".into(),
    })
    .unwrap();
    assert!(!app.state.borrow().views.contains_key(&panel));
    assert!(!app
        .extensions
        .borrow()
        .as_ref()
        .unwrap()
        .broker
        .bindings
        .contains_key(&panel));
    app.management(Management::Open {
        id: "demo.notes".into(),
    })
    .unwrap();
    let mut second = 0;
    pump_until(
        || {
            second = app
                .state
                .borrow()
                .views
                .iter()
                .find(|(_, v)| v.role == Role::Library)
                .map(|(id, _)| *id)
                .unwrap_or(0);
            second != 0 && second != panel
        },
        15,
    );
    pump_until(
        || eval(&app, second, "!!document.querySelector('textarea')") == json!(true),
        10,
    );
    assert_eq!(
        rpc(&app, second, "storage.get", json!({"key":"note"}))["value"],
        "跨实例保存的中文笔记"
    );
    assert_eq!(
        rpc(&app, second, "tabs.list", json!({}))["code"],
        "E_PERMISSION_DENIED"
    );
    let source = dir.join("isolated-source");
    std::fs::create_dir_all(&source).unwrap();
    for f in [
        "manifest.json",
        "index.html",
        "main.js",
        "style.css",
        "sdk.js",
    ] {
        std::fs::copy(root.join("plugins/notes").join(f), source.join(f)).unwrap();
    }
    let mut manifest: Value =
        serde_json::from_slice(&std::fs::read(source.join("manifest.json")).unwrap()).unwrap();
    manifest["id"] = json!("test.isolated-notes");
    std::fs::write(
        source.join("manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    install(&app, source, "test.isolated-notes");
    registry_fixture_enable(&app, "test.isolated-notes");
    let origin1 = app.extensions.borrow().as_ref().unwrap().broker.bindings[&second]
        .source
        .clone();
    app.management(Management::Open {
        id: "test.isolated-notes".into(),
    })
    .unwrap();
    let mut third = 0;
    pump_until(
        || {
            third = app
                .state
                .borrow()
                .views
                .iter()
                .find(|(_, v)| v.role == Role::Library)
                .map(|(id, _)| *id)
                .unwrap_or(0);
            third != 0 && third != second
        },
        15,
    );
    pump_until(
        || eval(&app, third, "!!document.querySelector('textarea')") == json!(true),
        10,
    );
    assert_ne!(
        app.extensions.borrow().as_ref().unwrap().broker.bindings[&third].source,
        origin1
    );
    assert_eq!(
        rpc(&app, third, "storage.get", json!({"key":"note"}))["value"],
        Value::Null
    );
    app.management(Management::Disable {
        id: "test.isolated-notes".into(),
    })
    .unwrap();
    assert!(!app.state.borrow().views.contains_key(&third));
    app.management(Management::Disable {
        id: "demo.compact-shell".into(),
    })
    .unwrap();
    pump_until(
        || {
            app.active_shell_view().is_some()
                && app
                    .extensions
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .registry
                    .active_shell
                    == BUILTIN
        },
        15,
    );
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(eval(&app, page, "window.testMarker"), json!("保留网页"));
    assert_eq!(
        eval(&app, page, "document.querySelector('textarea').value"),
        json!("未提交的中文")
    );
    // A failed startup shell has no previous live shell: use the same fallback path.
    let shell = app.active_shell_view().unwrap();
    app.revoke_role(Role::Shell);
    let removed = app.state.borrow_mut().views.remove(&shell);
    drop(removed);
    {
        let mut ext = app.extensions.borrow_mut();
        let e = ext.as_mut().unwrap();
        e.active = None;
        e.registry.active_shell = "test.broken-shell".into();
    }
    app.create(Role::Shell).unwrap();
    pump_until(
        || {
            app.active_shell_view().is_some()
                && app
                    .extensions
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .registry
                    .active_shell
                    == BUILTIN
        },
        15,
    );
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(
        app.state
            .borrow()
            .views
            .values()
            .filter(|v| v.role == Role::Shell)
            .count(),
        1
    );
    assert_eq!(
        app.extensions
            .borrow()
            .as_ref()
            .unwrap()
            .broker
            .bindings
            .len(),
        1
    );
    assert_activity_region(&app);
    let shell = app.active_shell_view().unwrap();
    assert_eq!(
        wire_rpc(&app, shell, "navigation.home", json!({}))["ok"],
        true
    );
    pump_until(
        || eval(&app, page, "location.href") == json!("about:blank"),
        10,
    );
    pump_until(
        || eval(&app, page, "document.documentElement.style.colorScheme") == json!("dark"),
        10,
    );
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    // A broken appearance preference file must not break the default browser UI.
    let storage = app
        .extensions
        .borrow()
        .as_ref()
        .unwrap()
        .registry
        .root
        .join("storage/builtin.default-shell.json");
    std::fs::write(&storage, b"broken preference JSON").unwrap();
    let old_shell = app.active_shell_view().unwrap();
    app.rebuild();
    pump_until(
        || app.active_shell_view().is_some_and(|id| id != old_shell) && !app.dark.get(),
        15,
    );
    assert_eq!(app.state.borrow().tabs[&1].view, Some(page));
    assert_eq!(std::fs::read(&storage).unwrap(), b"broken preference JSON");
    app.db.flush(app.session()).unwrap();
    let report = json!({"result":"passed","pageViewPreserved":page,"motionEnabled":app.motion_enabled(),"checks":["state-change-delivery-without-duplicate-broadcasts","worker-install-disabled","required-grant-check","dormant-no-webview","sdk-roundtrip","permission-denied","url-redaction","optional-revoke-closes-instance","storage-survives-instance","two-plugin-isolation","shell-switch","failed-handshake-keeps-old","disable-shell-fallback","startup-shell-fallback","activity-region-hit-mask","live-theme-settings","theme-survives-rebuild","panel-cannot-change-native-theme","home-current-tab","corrupt-preferences-keep-ui-usable","native-child-sidebar","sidebar-toggle-releases-view","page-width-restores","tab-row-aligns-with-page","surface-switch-keeps-dock","manager-authority-isolated","rapid-collapse-cancels-load","sidebar-keyboard-resize-persists","settings-surface-authority","live-page-zoom","history-recording-off","settings-budget-and-motion","native-confirm-cancel","web-confirm-cancel","web-prompt-chinese","web-alert-resolves","viewport-reaches-bottom","folder-picker-authority","plugin-new-tab","blank-tabs-no-extra-webview","shortcut-storage-and-navigation","newtab-history-boundary","newtab-ime-guard","sidebar-motion-interrupt","reduced-motion-immediate","newtab-search-form","tools-tray-five-actions","vertical-tabs-view-preservation","vertical-tabs-persistence","independent-tab-bar-switch-preserves-two-drafts","selection-consent-denied-never-reads","selection-consumed-once-and-saved","selection-stale-document-rejected","vertical-tabs-newtab-layout","tools-performance-budget","tools-authority-isolation","devtools-no-shell-console","pinned-tab-partition","horizontal-drag-reorder","vertical-drag-reorder","tab-order-session-roundtrip","dirty-tab-preserved-under-cache-pressure","sidebar-width-per-section","tab-organization-authority","notes-edit-autosave-ime-value","notes-title-body-search","notes-legacy-migration","notes-draft-survives-panel-close","notes-quota-preserves-previous-value","notes-single-and-all-json-markdown-export","notes-export-cancel-and-no-arbitrary-path","notes-delete-document"],"runtime":app.runtime});
    std::fs::write(
        dir.join("result.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    APP.with(|slot| *slot.borrow_mut() = None);
    drop(app);
    unsafe {
        let _ = DestroyWindow(hwnd);
        CoUninitialize();
    }
    eprintln!("M2 integration evidence: {}", dir.display());
}
