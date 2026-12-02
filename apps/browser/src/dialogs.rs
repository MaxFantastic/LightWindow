//! Native modal surfaces remain usable when a shell WebView is unresponsive.
use std::cell::{Cell, RefCell};
use windows::{
    core::{w, Result, BOOL, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::*, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
        },
    },
};
thread_local! {static MODAL:Cell<bool>=const{Cell::new(false)};}
pub struct ModalGuard;
impl ModalGuard {
    pub fn enter() -> Option<Self> {
        MODAL.with(|value| {
            if value.replace(true) {
                None
            } else {
                Some(Self)
            }
        })
    }
}
impl Drop for ModalGuard {
    fn drop(&mut self) {
        MODAL.with(|value| value.set(false));
    }
}

pub struct Options<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub accept: &'a str,
    pub cancel: Option<&'a str>,
    pub input: Option<&'a str>,
}
#[derive(Debug, Default)]
pub struct Response {
    pub accepted: bool,
    pub text: String,
}
struct Dialog {
    title: String,
    message: String,
    dark: bool,
    dpi: i32,
    font: HFONT,
    heading: HFONT,
    brush: HBRUSH,
    result: RefCell<Option<Response>>,
    input: HWND,
    accept: HWND,
    cancel: HWND,
    body: HWND,
}
impl Drop for Dialog {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.font.0));
            let _ = DeleteObject(HGDIOBJ(self.heading.0));
            let _ = DeleteObject(HGDIOBJ(self.brush.0));
        }
    }
}
struct NativeWindow(HWND);
impl Drop for NativeWindow {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.0)).as_bool() {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
fn color(dark: bool, light: u32, night: u32) -> COLORREF {
    COLORREF(if dark { night } else { light })
}
fn font(dpi: i32, size: i32, weight: i32) -> HFONT {
    let mut f = LOGFONTW {
        lfHeight: -size * dpi / 96,
        lfWeight: weight,
        lfQuality: CLEARTYPE_QUALITY,
        ..Default::default()
    };
    let face = wide("Segoe UI");
    f.lfFaceName[..face.len()].copy_from_slice(&face);
    unsafe { CreateFontIndirectW(&f) }
}
pub fn set_icon(hwnd: HWND, private: bool) {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        for (kind, size) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
            if let Ok(icon) = LoadImageW(
                Some(HINSTANCE(instance.0)),
                PCWSTR((if private { 102usize } else { 101usize }) as *const u16),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR | LR_SHARED,
            ) {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
            }
        }
    }
}
pub fn show(owner: Option<HWND>, dark: bool, options: Options<'_>) -> Response {
    let Some(_guard) = ModalGuard::enter() else {
        return Response::default();
    };
    show_inner(owner, dark, options).unwrap_or_default()
}
fn show_inner(owner: Option<HWND>, dark: bool, options: Options<'_>) -> Result<Response> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(dialog_proc),
            hInstance: instance,
            lpszClassName: w!("LightWindowDialog"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let dpi = owner.map(|h| GetDpiForWindow(h).max(96)).unwrap_or(96) as i32;
        let scale = |v: i32| v * dpi / 96;
        let regular = font(dpi, 13, 400);
        let heading = font(dpi, 18, 600);
        let brush = CreateSolidBrush(color(dark, 0xffffff, 0x1f1f1f));
        let mut dialog = Box::new(Dialog {
            title: options.title.into(),
            message: options.message.chars().take(12000).collect(),
            dark,
            dpi,
            font: regular,
            heading,
            brush,
            result: RefCell::new(None),
            input: HWND::default(),
            accept: HWND::default(),
            cancel: HWND::default(),
            body: HWND::default(),
        });
        let dc = GetDC(None);
        let previous = SelectObject(dc, HGDIOBJ(regular.0));
        let mut measure = RECT {
            right: scale(432),
            ..Default::default()
        };
        let mut text = wide(&dialog.message);
        let text_length = text.len() - 1;
        DrawTextW(
            dc,
            &mut text[..text_length],
            &mut measure,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(dc, previous);
        ReleaseDC(None, dc);
        let body_height = (measure.bottom + scale(6)).clamp(scale(42), scale(350));
        let input_height = if options.input.is_some() {
            scale(50)
        } else {
            0
        };
        let width = scale(484);
        let height = scale(174) + body_height + input_height;
        let mut parent = RECT::default();
        if let Some(owner) = owner {
            GetWindowRect(owner, &mut parent)?;
        } else {
            parent.right = GetSystemMetrics(SM_CXSCREEN);
            parent.bottom = GetSystemMetrics(SM_CYSCREEN);
        }
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
            w!("LightWindowDialog"),
            w!("LightWindow"),
            WS_POPUP | WS_BORDER | WS_CLIPCHILDREN,
            parent.left + (parent.right - parent.left - width) / 2,
            parent.top + (parent.bottom - parent.top - height) / 2,
            width,
            height,
            owner,
            None,
            Some(instance),
            Some((&mut *dialog as *mut Dialog).cast()),
        )?;
        let _window = NativeWindow(hwnd);
        set_icon(hwnd, std::env::args_os().any(|arg| arg == "--private"));
        let immersive = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &immersive as *const _ as _,
            std::mem::size_of::<BOOL>() as u32,
        );
        let rounded = DWM_WINDOW_CORNER_PREFERENCE(2);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &rounded as *const _ as _,
            std::mem::size_of_val(&rounded) as u32,
        );
        dialog.body = child(
            hwnd,
            "EDIT",
            &dialog.message,
            10,
            [24, 108, 432, body_height * 96 / dpi],
            (if measure.bottom + scale(6) > scale(350) {
                WS_VSCROLL
            } else {
                WINDOW_STYLE(0)
            }) | WINDOW_STYLE(ES_MULTILINE as u32 | ES_READONLY as u32),
            (regular, dpi),
        )?;
        if let Some(value) = options.input {
            dialog.input = child(
                hwnd,
                "EDIT",
                value,
                11,
                [24, 114 + body_height * 96 / dpi, 432, 32],
                WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                (regular, dpi),
            )?;
            SendMessageW(dialog.input, EM_SETLIMITTEXT, Some(WPARAM(4096)), None);
        }
        let bottom = height * 96 / dpi - 52;
        dialog.accept = child(
            hwnd,
            "BUTTON",
            options.accept,
            1,
            [328, bottom, 132, 32],
            WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            (regular, dpi),
        )?;
        if let Some(cancel) = options.cancel {
            dialog.cancel = child(
                hwnd,
                "BUTTON",
                cancel,
                2,
                [188, bottom, 132, 32],
                WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                (regular, dpi),
            )?;
        }
        child(
            hwnd,
            "BUTTON",
            "×",
            3,
            [438, 9, 32, 30],
            WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            (regular, dpi),
        )?;
        let focus = GetFocus();
        let was_enabled = owner.is_some_and(|h| IsWindowEnabled(h).as_bool());
        if was_enabled {
            let _ = EnableWindow(owner.unwrap(), false);
        }
        #[cfg(test)]
        let test_action = TEST_ACTION.with(|action| action.take());
        #[cfg(not(test))]
        let test_action: Option<bool> = None;
        if test_action.is_none() {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(if !dialog.input.is_invalid() {
                dialog.input
            } else if !dialog.cancel.is_invalid() {
                dialog.cancel
            } else {
                dialog.accept
            }));
        }
        if let Some(accepted) = test_action {
            PostMessageW(
                Some(hwnd),
                WM_COMMAND,
                WPARAM(if accepted { 1 } else { 2 }),
                LPARAM(0),
            )
            .unwrap();
        }
        let mut msg = MSG::default();
        while dialog.result.borrow().is_none() {
            let status = GetMessageW(&mut msg, None, 0, 0);
            if status.0 <= 0 {
                if status.0 == 0 {
                    PostQuitMessage(msg.wParam.0 as i32);
                }
                break;
            }
            if msg.message == WM_KEYDOWN
                && (msg.wParam.0 == VK_ESCAPE.0 as usize || msg.wParam.0 == VK_RETURN.0 as usize)
            {
                let accepted = msg.wParam.0 == VK_RETURN.0 as usize
                    && GetFocus() != dialog.cancel
                    && GetDlgCtrlID(GetFocus()) != 3;
                finish(&dialog, accepted);
                continue;
            }
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let response = dialog.result.borrow_mut().take().unwrap_or_default();
        let _ = DestroyWindow(hwnd);
        if was_enabled {
            let _ = EnableWindow(owner.unwrap(), true);
            let _ = SetForegroundWindow(owner.unwrap());
        }
        if !focus.is_invalid() && IsWindow(Some(focus)).as_bool() {
            let _ = SetFocus(Some(focus));
        }
        Ok(response)
    }
}
unsafe fn child(
    parent: HWND,
    class: &str,
    title: &str,
    id: usize,
    b: [i32; 4],
    style: WINDOW_STYLE,
    metrics: (HFONT, i32),
) -> Result<HWND> {
    let (font, dpi) = metrics;
    let class = wide(class);
    let title = wide(title);
    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_CHILD | WS_VISIBLE | style,
            b[0] * dpi / 96,
            b[1] * dpi / 96,
            b[2] * dpi / 96,
            b[3] * dpi / 96,
            Some(parent),
            Some(HMENU(id as *mut _)),
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            None,
        )?;
        SendMessageW(
            hwnd,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
        Ok(hwnd)
    }
}
fn finish(dialog: &Dialog, accepted: bool) {
    let mut text = vec![0u16; 4097];
    if accepted && !dialog.input.is_invalid() {
        unsafe {
            let size = GetWindowTextW(dialog.input, &mut text);
            text.truncate(size as usize);
        }
    } else {
        text.clear();
    }
    *dialog.result.borrow_mut() = Some(Response {
        accepted,
        text: String::from_utf16_lossy(&text),
    });
}
unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let create = &*(lp.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog;
        if !ptr.is_null() {
            let dialog = &*ptr;
            let scale = |n: i32| n * dialog.dpi / 96;
            match msg {
                WM_CLOSE => {
                    finish(dialog, false);
                    return LRESULT(0);
                }
                WM_COMMAND if wp.0 & 0xffff <= 3 => {
                    finish(dialog, wp.0 & 0xffff == 1);
                    return LRESULT(0);
                }
                WM_NCHITTEST => {
                    let mut p = POINT {
                        x: lp.0 as u16 as i16 as i32,
                        y: (lp.0 >> 16) as u16 as i16 as i32,
                    };
                    let _ = ScreenToClient(hwnd, &mut p);
                    if p.y < scale(48) && p.x < scale(432) {
                        return LRESULT(HTCAPTION as isize);
                    }
                }
                WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                    let dc = HDC(wp.0 as *mut _);
                    SetTextColor(dc, color(dialog.dark, 0x3b3b3b, 0xcccccc));
                    SetBkColor(dc, color(dialog.dark, 0xffffff, 0x1f1f1f));
                    return LRESULT(dialog.brush.0 as isize);
                }
                WM_ERASEBKGND => return LRESULT(1),
                WM_DRAWITEM => {
                    let item = &*(lp.0 as *const DRAWITEMSTRUCT);
                    let primary = item.CtlID == 1;
                    let closing = item.CtlID == 3;
                    let fill = CreateSolidBrush(if closing {
                        color(dialog.dark, 0xffffff, 0x1f1f1f)
                    } else if primary {
                        COLORREF(0xd47800)
                    } else {
                        color(dialog.dark, 0xf3f3f3, 0x262625)
                    });
                    FillRect(item.hDC, &item.rcItem, fill);
                    let _ = DeleteObject(HGDIOBJ(fill.0));
                    SelectObject(item.hDC, HGDIOBJ(dialog.font.0));
                    SetBkMode(item.hDC, TRANSPARENT);
                    SetTextColor(
                        item.hDC,
                        if primary {
                            COLORREF(0xffffff)
                        } else {
                            color(dialog.dark, 0x3b3b3b, 0xcccccc)
                        },
                    );
                    let mut label = vec![0u16; 128];
                    let length = GetWindowTextW(item.hwndItem, &mut label);
                    let mut rect = item.rcItem;
                    DrawTextW(
                        item.hDC,
                        &mut label[..length as usize],
                        &mut rect,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    if item.itemState.0 & ODS_FOCUS.0 != 0 && !closing {
                        rect.left += scale(3);
                        rect.right -= scale(3);
                        rect.top += scale(3);
                        rect.bottom -= scale(3);
                        let _ = DrawFocusRect(item.hDC, &rect);
                    }
                    return LRESULT(1);
                }
                WM_PAINT => {
                    let mut paint = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut paint);
                    FillRect(dc, &paint.rcPaint, dialog.brush);
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, color(dialog.dark, 0x737373, 0x999999));
                    SelectObject(dc, HGDIOBJ(dialog.font.0));
                    let mut brand = wide("LightWindow");
                    let mut brand_rect = RECT {
                        left: scale(48),
                        top: scale(15),
                        right: scale(420),
                        bottom: scale(38),
                    };
                    let icon = HICON(
                        SendMessageW(hwnd, WM_GETICON, Some(WPARAM(ICON_SMALL as usize)), None).0
                            as *mut _,
                    );
                    let _ = DrawIconEx(
                        dc,
                        scale(24),
                        scale(17),
                        icon,
                        scale(16),
                        scale(16),
                        0,
                        None,
                        DI_NORMAL,
                    );
                    DrawTextW(
                        dc,
                        &mut brand[..11],
                        &mut brand_rect,
                        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                    );
                    SelectObject(dc, HGDIOBJ(dialog.heading.0));
                    SetTextColor(dc, color(dialog.dark, 0x3b3b3b, 0xcccccc));
                    let mut title = wide(&dialog.title);
                    let len = title.len() - 1;
                    let mut rect = RECT {
                        left: scale(24),
                        top: scale(64),
                        right: scale(460),
                        bottom: scale(100),
                    };
                    DrawTextW(
                        dc,
                        &mut title[..len],
                        &mut rect,
                        DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                    let _ = EndPaint(hwnd, &paint);
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}
#[cfg(test)]
thread_local! {pub static TEST_ACTION:Cell<Option<bool>>=const{Cell::new(None)};}
