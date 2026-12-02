use super::*;
use serde_json::Value;
pub(super) struct SidebarDrag {
    section: String,
    start: i32,
    initial_width: u32,
    preview: Option<u32>,
}

pub(super) struct SidebarMotion {
    pub from: u32,
    pub to: u32,
    pub current: u32,
    pub started: Instant,
    pub closing: bool,
}
impl SidebarMotion {
    fn sample(&self, elapsed: Duration) -> u32 {
        let t = (elapsed.as_secs_f64() / 0.18).clamp(0.0, 1.0);
        (self.from as f64 + (self.to as f64 - self.from as f64) * (1.0 - (1.0 - t).powi(3))).round()
            as u32
    }
}

impl App {
    fn sidebar_transition_event(&self, from: u32, to: u32, closing: bool) {
        if let Some(id) = self.active_shell_view() {
            let payload=json!({"protocolVersion":1,"event":"layout.transition","data":{"from":from,"to":to,"closing":closing,"startedAt":data::now(),"duration":180}}).to_string();
            if let Some(slot) = self.state.borrow().views.get(&id) {
                let _ = slot.view.post(&payload);
            }
        }
    }
    pub(super) fn motion_enabled(&self) -> bool {
        if self.settings.borrow().value.reduced_motion {
            return false;
        }
        let mut enabled = BOOL::from(true);
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut enabled as *mut BOOL).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
        enabled.as_bool()
    }
    pub(super) fn sidebar_closing(&self) -> bool {
        self.sidebar_motion
            .borrow()
            .as_ref()
            .is_some_and(|m| m.closing)
    }
    pub(super) fn begin_sidebar_open(&self, from: u32) {
        let current = self.current_layout();
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) } as f64;
        let maximum = ((current.page.width + current.sidebar.map(|p| p.width).unwrap_or(0)) as f64
            * 96.0
            / dpi
            - 240.0)
            .max(0.0)
            .round() as u32;
        let to = self.sidebar_preferred_width().min(maximum);
        if !self.motion_enabled() || (from == to && self.sidebar_motion.borrow().is_none()) {
            self.sidebar_motion.borrow_mut().take();
            let _ = unsafe { KillTimer(Some(self.hwnd), SIDEBAR_TIMER) };
            return;
        }
        if self
            .sidebar_motion
            .borrow()
            .as_ref()
            .is_some_and(|motion| !motion.closing && motion.to == to)
        {
            return;
        }
        *self.sidebar_motion.borrow_mut() = Some(SidebarMotion {
            from,
            to,
            current: from,
            started: Instant::now(),
            closing: false,
        });
        self.sidebar_transition_event(from, to, false);
        unsafe {
            SetTimer(Some(self.hwnd), SIDEBAR_TIMER, 16, None);
        }
    }
    pub(super) fn begin_sidebar_close(&self) -> bool {
        if self.state.borrow().sidebar.is_none() || !self.motion_enabled() {
            return false;
        }
        if self.sidebar_closing() {
            return true;
        }
        let from = self.sidebar_width().round() as u32;
        if from == 0 {
            return false;
        }
        *self.sidebar_motion.borrow_mut() = Some(SidebarMotion {
            from,
            to: 0,
            current: from,
            started: Instant::now(),
            closing: true,
        });
        self.sidebar_transition_event(from, 0, true);
        unsafe {
            SetTimer(Some(self.hwnd), SIDEBAR_TIMER, 16, None);
        }
        true
    }
    pub(super) fn tick_sidebar(&self) {
        let closing_done = {
            let mut motion = self.sidebar_motion.borrow_mut();
            let Some(m) = motion.as_mut() else {
                let _ = unsafe { KillTimer(Some(self.hwnd), SIDEBAR_TIMER) };
                return;
            };
            let elapsed = m.started.elapsed();
            m.current = m.sample(elapsed);
            if elapsed >= Duration::from_millis(180) {
                let closing = m.closing;
                motion.take();
                Some(closing)
            } else {
                None
            }
        };
        if let Some(closing) = closing_done {
            let _ = unsafe { KillTimer(Some(self.hwnd), SIDEBAR_TIMER) };
            if closing {
                self.close_library_now();
                return;
            }
            self.resize();
            self.publish();
            return;
        }
        self.resize();
        if let Some(id) = self.active_shell_view() {
            let payload=json!({"protocolVersion":1,"event":"layout.changed","data":{"sidebarWidth":self.sidebar_width(),"sidebarClosing":self.sidebar_closing()}}).to_string();
            if let Some(slot) = self.state.borrow().views.get(&id) {
                let _ = slot.view.post(&payload);
            }
        }
    }
    pub(super) fn choose_download_folder(&self) -> std::result::Result<Option<Value>, String> {
        use windows::Win32::UI::Shell::*;
        let _guard = crate::dialogs::ModalGuard::enter().ok_or("已有对话框打开")?;
        unsafe {
            let picker: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| e.to_string())?;
            picker
                .SetOptions(
                    picker.GetOptions().map_err(|e| e.to_string())?
                        | FOS_PICKFOLDERS
                        | FOS_FORCEFILESYSTEM
                        | FOS_PATHMUSTEXIST
                        | FOS_DONTADDTORECENT,
                )
                .map_err(|e| e.to_string())?;
            picker
                .SetTitle(w!("LightWindow · 选择下载文件夹"))
                .map_err(|e| e.to_string())?;
            picker
                .SetOkButtonLabel(w!("选择文件夹"))
                .map_err(|e| e.to_string())?;
            let folder: Vec<u16> = self
                .download_directory()
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .chain(Some(0))
                .collect();
            if let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(folder.as_ptr()), None)
            {
                let _ = picker.SetFolder(&item);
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
            let path = webview2_com::CoTaskMemPWSTR::from(ptr).to_string();
            self.update_host_settings(json!({"downloadDirectory":path}))
                .map(Some)
        }
    }
    pub(super) fn download_directory(&self) -> PathBuf {
        let configured = self.settings.borrow().value.download_directory.clone();
        if configured.is_empty() {
            self.downloads.clone()
        } else {
            PathBuf::from(configured)
        }
    }
    pub(super) fn settings_event(&self) {
        let ext = self.extensions.borrow();
        let Some(ext) = ext.as_ref() else { return };
        let state = self.state.borrow();
        for (id, binding) in &ext.broker.bindings {
            if binding.plugin == plugin_host::BUILTIN {
                if let Some(slot) = state.views.get(id) {
                    let _ = slot
                        .view
                        .post(r#"{"protocolVersion":1,"event":"settings.changed","data":{}}"#);
                }
            }
        }
    }
    pub(super) fn host_settings(&self) -> Value {
        json!({"config":self.settings.borrow().value,"runtime":self.runtime,
            "version":env!("CARGO_PKG_VERSION"),"downloadsFolder":self.download_directory().to_string_lossy()})
    }
    pub(super) fn update_host_settings(&self, patch: Value) -> std::result::Result<Value, String> {
        self.settings.borrow_mut().update(patch)?;
        self.finish_sidebar_drag(true);
        let closing = self.sidebar_closing();
        self.sidebar_motion.borrow_mut().take();
        let _ = unsafe { KillTimer(Some(self.hwnd), SIDEBAR_TIMER) };
        if closing {
            self.close_library_now();
        }
        let zoom = self.settings.borrow().value.zoom_percent as f64 / 100.0;
        for slot in self
            .state
            .borrow()
            .views
            .values()
            .filter(|s| matches!(s.role, Role::Page(_)))
        {
            let _ = unsafe { slot.view.controller.SetZoomFactor(zoom) };
        }
        self.trim_cache();
        self.resize();
        self.publish();
        self.settings_event();
        Ok(self.host_settings())
    }
    pub(super) fn apply_page_settings(&self, view: &View) {
        let zoom = self.settings.borrow().value.zoom_percent as f64 / 100.0;
        let _ = unsafe { view.controller.SetZoomFactor(zoom) };
    }
    pub(super) fn sidebar_preferred_width(&self) -> u32 {
        let section = self.active_surface();
        if let Some(drag) = self.sidebar_drag.borrow().as_ref() {
            if section.as_deref() == Some(&drag.section) {
                if let Some(width) = drag.preview {
                    return width;
                }
            }
        }
        self.settings
            .borrow()
            .value
            .sidebar_width_for(section.as_deref())
    }

    fn save_sidebar_width(&self, section: &str, width: Option<u32>) {
        let mut widths = self.settings.borrow().value.sidebar_widths.clone();
        if let Some(width) = width {
            widths.insert(section.to_string(), width);
        } else {
            widths.remove(section);
        }
        let result = self
            .settings
            .borrow_mut()
            .update(json!({"sidebarWidths":widths}));
        self.resize();
        self.publish();
        if let Err(error) = result {
            self.fail(&error);
            return;
        }
        self.journal.record("sidebar_resized",json!({"section":section,"preferredWidth":self.sidebar_preferred_width(),"actualWidth":self.sidebar_width()}));
        self.settings_event();
    }
    pub(super) fn position_splitter(&self, panel: Option<browser_core::Bounds>, dpi: u32) {
        unsafe {
            let Some(panel) =
                panel.filter(|p| p.width > 0 && self.sidebar_motion.borrow().is_none())
            else {
                if !self.splitter.get().is_invalid() {
                    let _ = ShowWindow(self.splitter.get(), SW_HIDE);
                }
                return;
            };
            if self.splitter.get().is_invalid() {
                let instance = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
                let class = WNDCLASSW {
                    lpfnWndProc: Some(splitter_proc),
                    hInstance: instance,
                    lpszClassName: w!("LightBrowserSidebarSash"),
                    hCursor: LoadCursorW(None, IDC_SIZEWE).unwrap_or_default(),
                    style: CS_DBLCLKS,
                    ..Default::default()
                };
                RegisterClassW(&class);
                if let Ok(hwnd) = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("LightBrowserSidebarSash"),
                    w!("调整侧边栏宽度，左右方向键调整，双击恢复默认"),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    0,
                    0,
                    1,
                    1,
                    Some(self.hwnd),
                    None,
                    Some(instance),
                    None,
                ) {
                    self.splitter.set(hwnd);
                }
            }
            let span = (5 * dpi / 96).max(4) as i32;
            let _ = SetWindowPos(
                self.splitter.get(),
                Some(HWND_TOP),
                panel.x + panel.width - span / 2,
                panel.y,
                span,
                panel.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
    fn update_sidebar_drag(&self, x: i32) {
        let initial = self
            .sidebar_drag
            .borrow()
            .as_ref()
            .map(|drag| (drag.start, drag.initial_width, drag.preview));
        let Some((start, width, previous)) = initial else {
            return;
        };
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) } as i64;
        let delta = (x - start) as i64 * 96 / dpi;
        let preview = (delta != 0).then(|| self.clamp_sidebar_width(width as i64 + delta));
        if preview == previous {
            return;
        }
        if let Some(drag) = self.sidebar_drag.borrow_mut().as_mut() {
            drag.preview = preview;
        }
        self.resize();
        self.publish();
    }
    fn clamp_sidebar_width(&self, width: i64) -> u32 {
        let current = self.current_layout();
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) } as i32;
        let available = current.page.width + current.sidebar.map(|p| p.width).unwrap_or(0);
        let maximum = (available * 96 / dpi - 240).clamp(240, 720) as i64;
        width.clamp(240, maximum) as u32
    }
    pub(super) fn finish_sidebar_drag(&self, cancel: bool) {
        let Some(drag) = self.sidebar_drag.take() else {
            return;
        };
        unsafe {
            let _ = ReleaseCapture();
        }
        if !cancel && self.active_surface().as_deref() == Some(&drag.section) {
            if let Some(width) = drag.preview {
                self.save_sidebar_width(&drag.section, Some(width));
                return;
            }
        }
        self.resize();
        self.publish();
    }
}
unsafe extern "system" fn splitter_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    APP.try_with(|cell| {
        let app = cell.borrow().clone();
        if let Some(app) = app {
            match msg {
                WM_LBUTTONDOWN => {
                    let Some(section) = app.active_surface() else {
                        return LRESULT(0);
                    };
                    let initial_width = app.sidebar_width().round() as u32;
                    app.sidebar_drag.replace(Some(SidebarDrag {
                        section,
                        start: unsafe { GetMessagePos() } as i16 as i32,
                        initial_width,
                        preview: None,
                    }));
                    unsafe {
                        SetCapture(hwnd);
                        let _ = SetFocus(Some(hwnd));
                    }
                    return LRESULT(0);
                }
                WM_MOUSEMOVE => {
                    app.update_sidebar_drag(unsafe { GetMessagePos() } as i16 as i32);
                    return LRESULT(0);
                }
                WM_LBUTTONUP => {
                    app.update_sidebar_drag(unsafe { GetMessagePos() } as i16 as i32);
                    app.finish_sidebar_drag(false);
                    return LRESULT(0);
                }
                WM_CAPTURECHANGED => {
                    app.finish_sidebar_drag(false);
                    return LRESULT(0);
                }
                WM_LBUTTONDBLCLK => {
                    app.finish_sidebar_drag(true);
                    if let Some(section) = app.active_surface() {
                        app.save_sidebar_width(&section, None);
                    }
                    return LRESULT(0);
                }
                WM_KEYDOWN => {
                    if wp.0 == VK_ESCAPE.0 as usize {
                        if app.sidebar_drag.borrow().is_some() {
                            app.finish_sidebar_drag(true);
                        } else {
                            app.close_library();
                        }
                        return LRESULT(0);
                    }
                    let step = if wp.0 == VK_LEFT.0 as usize {
                        -16
                    } else if wp.0 == VK_RIGHT.0 as usize {
                        16
                    } else {
                        0
                    };
                    if step != 0 {
                        app.finish_sidebar_drag(true);
                        if let Some(section) = app.active_surface() {
                            let width =
                                app.clamp_sidebar_width(app.sidebar_width().round() as i64 + step);
                            app.save_sidebar_width(&section, Some(width));
                        }
                        return LRESULT(0);
                    }
                }
                WM_GETDLGCODE => return LRESULT(DLGC_WANTARROWS as isize),
                WM_ERASEBKGND => return LRESULT(1),
                WM_PAINT => {
                    unsafe {
                        let mut paint = PAINTSTRUCT::default();
                        let dc = BeginPaint(hwnd, &mut paint);
                        let brush = CreateSolidBrush(COLORREF(if app.dark.get() {
                            0x1f1f1f
                        } else {
                            0xffffff
                        }));
                        FillRect(dc, &paint.rcPaint, brush);
                        let _ = DeleteObject(HGDIOBJ(brush.0));
                        let mut rect = RECT::default();
                        let _ = GetClientRect(hwnd, &mut rect);
                        rect.left = rect.right / 2;
                        rect.right = rect.left + 1;
                        let line =
                            CreateSolidBrush(COLORREF(if app.sidebar_drag.borrow().is_some() {
                                0xd47800
                            } else if app.dark.get() {
                                0x2b2b2b
                            } else {
                                0xe3e3e3
                            }));
                        FillRect(dc, &rect, line);
                        let _ = DeleteObject(HGDIOBJ(line.0));
                        let _ = EndPaint(hwnd, &paint);
                    }
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    })
    .unwrap_or_else(|_| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sidebar_easing_is_bounded_monotone_and_reversible() {
        for (from, to) in [(0, 420), (420, 0), (180, 420)] {
            let motion = SidebarMotion {
                from,
                to,
                current: from,
                started: Instant::now(),
                closing: to == 0,
            };
            let samples: Vec<_> = (0..=18)
                .map(|n| motion.sample(Duration::from_millis(n * 10)))
                .collect();
            assert_eq!(samples[0], from);
            assert_eq!(samples[18], to);
            assert!(samples.windows(2).all(|s| if from < to {
                s[0] <= s[1]
            } else {
                s[0] >= s[1]
            }));
        }
    }
}
