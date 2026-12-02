//! Diagnostic reference using the production page adapter and viewport geometry.
#![windows_subsystem = "windows"]
use browser_core::tabbed_workbench_layout;
use engine_webview2::{create_environment, runtime_version, EventKind, Sink, View, ViewOptions};
use serde_json::json;
use std::{cell::RefCell, fs::File, io::Write, path::PathBuf, rc::Rc};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

thread_local! {
    static CONTEXT: RefCell<Option<Rc<Reference>>> = const { RefCell::new(None) };
}

struct Reference {
    hwnd: HWND,
    view: RefCell<Option<View>>,
    events: RefCell<File>,
}

impl Reference {
    fn record(&self, event: &str, data: serde_json::Value) {
        let _ = writeln!(
            self.events.borrow_mut(),
            "{}",
            json!({"event":event,"data":data})
        );
    }

    fn resize(&self) {
        unsafe {
            let mut client = RECT::default();
            if GetClientRect(self.hwnd, &mut client).is_ok() {
                let page = tabbed_workbench_layout(
                    client.right,
                    client.bottom,
                    GetDpiForWindow(self.hwnd).max(96),
                    true,
                    false,
                    320,
                    false,
                )
                .page;
                if let Some(view) = self.view.borrow().as_ref() {
                    let _ = view.bounds(page.x, page.y, page.width, page.height);
                }
            }
        }
    }
}

fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let data = PathBuf::from(
        std::env::var_os("LIGHT_BROWSER_DATA")
            .ok_or("Set LIGHT_BROWSER_DATA to an isolated directory")?,
    );
    std::fs::create_dir_all(&data)?;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let hwnd = unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: w!("LightWindowReference"),
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut _),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("LightWindowReference"),
            w!("WebView2 reference · Alt+F4 to close"),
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
    let reference = Rc::new(Reference {
        hwnd,
        view: RefCell::new(None),
        events: RefCell::new(File::create(data.join("latest-events.jsonl"))?),
    });
    CONTEXT.with(|slot| *slot.borrow_mut() = Some(reference.clone()));
    reference.record("startup", json!({"hostPid":std::process::id(),"runtime":runtime_version()?,"dpi":unsafe{GetDpiForWindow(hwnd)},"adapter":"engine-webview2","viewport":"same browser-core layout as horizontal default shell"}));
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
        let _ = ShowWindow(hwnd, SW_MAXIMIZE);
    }
    let weak = Rc::downgrade(&reference);
    let sink: Sink = Rc::new(move |event| {
        let Some(reference) = weak.upgrade() else {
            return;
        };
        match event.kind {
            EventKind::Completed(ok, error) => {
                reference.record("navigation_completed", json!({"ok":ok,"error":error}));
                if ok {
                    if let Some(view) = reference.view.borrow().as_ref() {
                        let _ = view.evaluate("({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,visible:document.visibilityState})", "viewport");
                    }
                }
            }
            EventKind::Script { tag, result, .. } if tag == "viewport" => {
                reference.record(
                    "viewport",
                    serde_json::from_str(&result).unwrap_or_default(),
                );
            }
            _ => {}
        }
    });
    let weak = Rc::downgrade(&reference);
    create_environment(&data.join("profiles/web"), move |result| {
        let Some(reference) = weak.upgrade() else {
            return;
        };
        let result: Result<()> = (|| {
            let environment = result?;
            let weak = Rc::downgrade(&reference);
            View::create(
                &environment,
                reference.hwnd,
                1,
                "https://browserbench.org/Speedometer3.0/".into(),
                ViewOptions {
                    trusted: false,
                    private: false,
                },
                sink,
                move |result| {
                    if let Some(reference) = weak.upgrade() {
                        match result {
                            Ok(view) => {
                                reference.record("view_created", json!({"id":1,"role":"Page(1)","pid":view.pid(),"messagingEnabled":view.messaging_enabled().unwrap_or(true)}));
                                *reference.view.borrow_mut() = Some(view);
                                reference.resize();
                            }
                            Err(error) => {
                                reference.record("error", json!({"message":error.to_string()}))
                            }
                        }
                    }
                },
            )
        })();
        if let Err(error) = result {
            reference.record("error", json!({"message":error.to_string()}));
        }
    })?;
    unsafe {
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let view = reference.view.borrow_mut().take();
    drop(view);
    CONTEXT.with(|slot| *slot.borrow_mut() = None);
    drop(reference);
    unsafe {
        CoUninitialize();
    }
    Ok(())
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_NCCALCSIZE if wp.0 != 0 => return LRESULT(0),
        WM_SIZE => {
            CONTEXT.with(|slot| {
                if let Some(reference) = slot.borrow().as_ref() {
                    reference.resize();
                }
            });
            return LRESULT(0);
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lp.0 as *mut MINMAXINFO);
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut details = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut details).as_bool() {
                info.ptMaxPosition = POINT {
                    x: details.rcWork.left - details.rcMonitor.left,
                    y: details.rcWork.top - details.rcMonitor.top,
                };
                info.ptMaxSize = POINT {
                    x: details.rcWork.right - details.rcWork.left,
                    y: details.rcWork.bottom - details.rcWork.top,
                };
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, wp, lp)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Reference startup failed: {error}");
        std::process::exit(1);
    }
}
