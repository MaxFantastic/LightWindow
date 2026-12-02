//! All WebView2 COM objects stay on the owning STA thread.
use std::{cell::Cell, path::Path, rc::Rc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{w, Interface, Result, BOOL, PCWSTR, PWSTR},
    Win32::{
        Foundation::{E_POINTER, HWND, RECT},
        UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT},
    },
};

#[derive(Debug)]
pub enum EventKind {
    Started(String),
    Source(String),
    Title(String),
    Completed(bool, i32),
    Focus,
    Message {
        source: String,
        json: String,
    },
    Popup(String),
    Failed(i32),
    History(bool, bool),
    DownloadRequested(
        ICoreWebView2DownloadStartingEventArgs,
        ICoreWebView2Deferral,
    ),
    ScriptDialog(
        ICoreWebView2ScriptDialogOpeningEventArgs,
        ICoreWebView2Deferral,
    ),
    Shortcut(&'static str),
    SelectionCommand(SelectionInvocation),
    Script {
        tag: String,
        ok: bool,
        result: String,
    },
}
#[derive(Debug)]
pub struct ViewEvent {
    pub id: u64,
    pub kind: EventKind,
}
pub type Sink = Rc<dyn Fn(ViewEvent)>;

#[derive(Clone, Debug)]
pub struct MenuCommand {
    pub plugin: String,
    pub id: String,
    pub title: String,
}

#[derive(Debug)]
pub struct SelectionInvocation {
    pub command: MenuCommand,
    pub generation: u64,
    pub source: String,
    pub target: ICoreWebView2ContextMenuTarget,
}

pub fn text(read: impl FnOnce(*mut PWSTR) -> Result<()>) -> Result<String> {
    let mut ptr = PWSTR::null();
    read(&mut ptr)?;
    Ok(CoTaskMemPWSTR::from(ptr).to_string())
}

pub fn runtime_version() -> Result<String> {
    text(|p| unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), p) })
}

pub fn create_environment(
    path: &Path,
    done: impl FnOnce(Result<ICoreWebView2Environment>) + 'static,
) -> Result<()> {
    let wide: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let callback =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
            done(status.and_then(|_| env.ok_or_else(|| E_POINTER.into())));
            Ok(())
        }));
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(wide.as_ptr()),
            None::<&ICoreWebView2EnvironmentOptions>,
            &callback,
        )
    }
}

pub struct View {
    pub id: u64,
    pub controller: ICoreWebView2Controller,
    pub web: ICoreWebView2,
    pub expected_source: Option<String>,
    sink: Sink,
    generation: Rc<Cell<u64>>,
}
pub struct ViewOptions {
    pub trusted: bool,
    pub private: bool,
}
impl Drop for View {
    fn drop(&mut self) {
        let _ = unsafe { self.controller.Close() };
    }
}

impl View {
    pub fn create(
        env: &ICoreWebView2Environment,
        parent: HWND,
        id: u64,
        url: String,
        options: ViewOptions,
        sink: Sink,
        done: impl FnOnce(Result<Self>) + 'static,
    ) -> Result<()> {
        let callback = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |status, controller| {
                let result = status.and_then(|_| {
                    let controller =
                        controller.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
                    let web = unsafe { controller.CoreWebView2()? };
                    let view = Self {
                        id,
                        controller,
                        web,
                        expected_source: options.trusted.then(|| url.clone()),
                        sink,
                        generation: Rc::new(Cell::new(0)),
                    };
                    view.configure()?;
                    view.navigate(&url)?;
                    Ok(view)
                });
                done(result);
                Ok(())
            },
        ));
        unsafe {
            if options.private {
                let environment = env.cast::<ICoreWebView2Environment10>()?;
                let controller_options = environment.CreateCoreWebView2ControllerOptions()?;
                controller_options.SetIsInPrivateModeEnabled(true)?;
                environment.CreateCoreWebView2ControllerWithOptions(
                    parent,
                    &controller_options,
                    &callback,
                )
            } else {
                env.CreateCoreWebView2Controller(parent, &callback)
            }
        }
    }

    fn configure(&self) -> Result<()> {
        let trusted = self.expected_source.is_some();
        let id = self.id;
        unsafe {
            let settings = self.web.Settings()?;
            settings.SetAreHostObjectsAllowed(false)?;
            settings.SetIsWebMessageEnabled(trusted)?;
            settings.SetAreDevToolsEnabled(!trusted)?;
            settings.SetAreDefaultScriptDialogsEnabled(false)?;
            if !trusted {
                let sink = self.sink.clone();
                let mut token = 0;
                self.web.add_ScriptDialogOpening(
                    &ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let deferral = args.GetDeferral()?;
                            sink(ViewEvent {
                                id,
                                kind: EventKind::ScriptDialog(args, deferral),
                            });
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }
            if trusted {
                settings.SetAreDefaultContextMenusEnabled(false)?;
                if self
                    .expected_source
                    .as_ref()
                    .is_some_and(|s| s.ends_with("?mode=shell"))
                {
                    settings
                        .cast::<ICoreWebView2Settings9>()?
                        .SetIsNonClientRegionSupportEnabled(true)?;
                }
                let allowed_origin = self
                    .expected_source
                    .as_ref()
                    .unwrap()
                    .split('/')
                    .take(3)
                    .collect::<Vec<_>>()
                    .join("/")
                    + "/";
                let env = self.web.cast::<ICoreWebView2_2>()?.Environment()?;
                self.web.AddWebResourceRequestedFilter(
                    w!("*"),
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                )?;
                let mut resource_token = 0;
                self.web.add_WebResourceRequested(
                    &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let url = text(|p| args.Request()?.Uri(p))?;
                            if !url.starts_with(&allowed_origin) && !url.starts_with("data:image/")
                            {
                                let response = env.CreateWebResourceResponse(
                                    None::<&windows::Win32::System::Com::IStream>,
                                    403,
                                    w!("Forbidden"),
                                    w!("Content-Type: text/plain\r\n"),
                                )?;
                                args.SetResponse(&response)?;
                            }
                        }
                        Ok(())
                    })),
                    &mut resource_token,
                )?;
                self.web.add_PermissionRequested(
                    &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                        }
                        Ok(())
                    })),
                    &mut resource_token,
                )?;
                self.web.add_NewWindowRequested(
                    &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetHandled(true)?;
                        }
                        Ok(())
                    })),
                    &mut resource_token,
                )?;
                self.web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetCancel(true)?;
                            args.SetHandled(true)?;
                        }
                        Ok(())
                    })),
                    &mut resource_token,
                )?;
            }
            self.controller.SetIsVisible(true)?;
            let mut token = 0;
            let sink = self.sink.clone();
            let allowed = self.expected_source.clone();
            let generation = self.generation.clone();
            self.web.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let url = text(|p| a.Uri(p))?;
                        if allowed.as_ref().is_some_and(|e| *e != url) {
                            a.SetCancel(true)?;
                            return Ok(());
                        }
                        generation.set(generation.get().wrapping_add(1));
                        sink(ViewEvent {
                            id,
                            kind: EventKind::Started(url),
                        });
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let sink = self.sink.clone();
            let generation = self.generation.clone();
            self.web.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |web, _| {
                    if let Some(web) = web {
                        generation.set(generation.get().wrapping_add(1));
                        sink(ViewEvent {
                            id,
                            kind: EventKind::Source(text(|p| web.Source(p))?),
                        });
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let sink = self.sink.clone();
            self.web.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |web, _| {
                    if let Some(web) = web {
                        sink(ViewEvent {
                            id,
                            kind: EventKind::Title(text(|p| web.DocumentTitle(p))?),
                        });
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let sink = self.sink.clone();
            self.web.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut ok = BOOL::default();
                        let mut error = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
                        a.IsSuccess(&mut ok)?;
                        a.WebErrorStatus(&mut error)?;
                        sink(ViewEvent {
                            id,
                            kind: EventKind::Completed(ok.as_bool(), error.0),
                        });
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let sink = self.sink.clone();
            self.web.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |web, _| {
                    if let Some(web) = web {
                        let mut back = BOOL::default();
                        let mut forward = BOOL::default();
                        web.CanGoBack(&mut back)?;
                        web.CanGoForward(&mut forward)?;
                        sink(ViewEvent {
                            id,
                            kind: EventKind::History(back.as_bool(), forward.as_bool()),
                        });
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let sink = self.sink.clone();
            self.controller.add_GotFocus(
                &FocusChangedEventHandler::create(Box::new(move |_, _| {
                    sink(ViewEvent {
                        id,
                        kind: EventKind::Focus,
                    });
                    Ok(())
                })),
                &mut token,
            )?;
            let sink = self.sink.clone();
            let palette = self.expected_source.as_ref().is_some_and(|s| {
                s.ends_with("?mode=library")
                    || s.ends_with("?mode=plugins")
                    || s.ends_with("?mode=panel")
            });
            self.controller.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        let mut key = 0;
                        a.KeyEventKind(&mut kind)?;
                        a.VirtualKey(&mut key)?;
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                        {
                            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
                            let action = match (ctrl, key) {
                                (_, 123) => Some("recovery"),
                                (_, 117) => Some("cycle_focus"),
                                (false, 27) if shift && !alt => Some("task_manager"),
                                (_, 27) if palette => Some("close_overlay"),
                                (true, 75) => Some("address"),
                                (true, 76) => Some("address"),
                                (true, 84) if shift => Some("reopen_tab"),
                                (true, 84) => Some("new_tab"),
                                (true, 78) if shift && !alt => Some("private_window"),
                                (true, 87) => Some("close_tab"),
                                (true, 9) if shift => Some("previous_tab"),
                                (true, 9) => Some("next_tab"),
                                (true, 68) => Some("bookmark"),
                                (true, 72) => Some("history"),
                                (true, 74) => Some("downloads"),
                                (true, 88) if shift => Some("plugins"),
                                (true, 66) if shift => Some("bookmarks"),
                                (true, 73) if shift && !alt => Some("devtools"),
                                (true, 82) | (_, 116) => Some("reload"),
                                (_, 37) if alt => Some("back"),
                                (_, 39) if alt => Some("forward"),
                                _ => None,
                            };
                            if let Some(action) = action {
                                a.SetHandled(true)?;
                                sink(ViewEvent {
                                    id,
                                    kind: EventKind::Shortcut(action),
                                });
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let sink = self.sink.clone();
            self.web.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
                        a.ProcessFailedKind(&mut kind)?;
                        sink(ViewEvent {
                            id,
                            kind: EventKind::Failed(kind.0),
                        });
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            if trusted {
                let sink = self.sink.clone();
                self.web.add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                        if let Some(a) = args {
                            let source = text(|p| a.Source(p))?;
                            let json = text(|p| a.WebMessageAsJson(p))?;
                            if json.len() <= 65536 {
                                sink(ViewEvent {
                                    id,
                                    kind: EventKind::Message { source, json },
                                });
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            } else {
                let sink = self.sink.clone();
                self.web.add_NewWindowRequested(
                    &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                        if let Some(a) = args {
                            a.SetHandled(true)?;
                            sink(ViewEvent {
                                id,
                                kind: EventKind::Popup(text(|p| a.Uri(p))?),
                            });
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
                let sink = self.sink.clone();
                self.web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let deferral = args.GetDeferral()?;
                            sink(ViewEvent {
                                id,
                                kind: EventKind::DownloadRequested(args, deferral),
                            });
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }
        }
        Ok(())
    }

    pub fn navigate(&self, url: &str) -> Result<()> {
        let s = CoTaskMemPWSTR::from(url);
        unsafe { self.web.Navigate(*s.as_ref().as_pcwstr()) }
    }
    pub fn bounds(&self, x: i32, y: i32, width: i32, height: i32) -> Result<()> {
        unsafe {
            self.controller.SetBounds(RECT {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            })?;
            self.controller.SetIsVisible(width > 0 && height > 0)
        }
    }
    pub fn focus(&self) -> Result<()> {
        unsafe {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
        }
    }
    pub fn post(&self, json: &str) -> Result<()> {
        let s = CoTaskMemPWSTR::from(json);
        unsafe { self.web.PostWebMessageAsJson(*s.as_ref().as_pcwstr()) }
    }
    pub fn back(&self) -> Result<()> {
        unsafe { self.web.GoBack() }
    }
    pub fn forward(&self) -> Result<()> {
        unsafe { self.web.GoForward() }
    }
    pub fn stop(&self) -> Result<()> {
        unsafe { self.web.Stop() }
    }
    pub fn background(&self) -> Result<()> {
        unsafe {
            self.controller.SetIsVisible(false)?;
            if let Ok(low) = self.web.cast::<ICoreWebView2_19>() {
                let _ = low.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
            if let Ok(view) = self.web.cast::<ICoreWebView2_3>() {
                let sink = self.sink.clone();
                let id = self.id;
                view.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(
                    move |status, success| {
                        sink(ViewEvent {
                            id,
                            kind: EventKind::Script {
                                tag: "suspend".into(),
                                ok: status.is_ok(),
                                result: success.to_string(),
                            },
                        });
                        Ok(())
                    },
                )))?;
            }
            Ok(())
        }
    }
    pub fn resume(&self) -> Result<()> {
        unsafe {
            if let Ok(low) = self.web.cast::<ICoreWebView2_19>() {
                let _ =
                    low.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
            }
            if let Ok(view) = self.web.cast::<ICoreWebView2_3>() {
                view.Resume()?;
            }
            Ok(())
        }
    }
    pub fn reload(&self) -> Result<()> {
        unsafe { self.web.Reload() }
    }
    pub fn pid(&self) -> u32 {
        let mut pid = 0;
        let _ = unsafe { self.web.BrowserProcessId(&mut pid) };
        pid
    }
    pub fn messaging_enabled(&self) -> Result<bool> {
        let mut enabled = BOOL::default();
        unsafe {
            self.web.Settings()?.IsWebMessageEnabled(&mut enabled)?;
        }
        Ok(enabled.as_bool())
    }
    pub fn document_generation(&self) -> u64 {
        self.generation.get()
    }
    pub fn matches_document(&self, generation: u64, source: &str) -> bool {
        self.document_generation() == generation
            && text(|out| unsafe { self.web.Source(out) })
                .is_ok_and(|url| url == source && self.document_generation() == generation)
    }
    pub fn add_selection_menu(
        &self,
        commands: impl Fn() -> Vec<MenuCommand> + 'static,
    ) -> Result<()> {
        let Ok(web) = self.web.cast::<ICoreWebView2_11>() else {
            return Ok(());
        };
        let env = unsafe { self.web.cast::<ICoreWebView2_2>()?.Environment()? }
            .cast::<ICoreWebView2Environment9>()?;
        let sink = self.sink.clone();
        let document = self.generation.clone();
        let id = self.id;
        unsafe {
            web.add_ContextMenuRequested(
                &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let target = args.ContextMenuTarget()?;
                    let (mut has_selection, mut main_frame, mut editable) =
                        (BOOL(0), BOOL(0), BOOL(0));
                    target.HasSelection(&mut has_selection)?;
                    target.IsRequestedForMainFrame(&mut main_frame)?;
                    target.IsEditable(&mut editable)?;
                    if !has_selection.as_bool() || editable.as_bool() {
                        return Ok(());
                    }
                    let source = text(|out| target.PageUri(out))?;
                    // The runtime can report false for the main-frame flag on a matching URI.
                    if !main_frame.as_bool() && text(|out| target.FrameUri(out))? != source {
                        return Ok(());
                    }
                    let generation = document.get();
                    let menu = args.MenuItems()?;
                    for (index, command) in commands().into_iter().enumerate() {
                        let title = CoTaskMemPWSTR::from(command.title.as_str());
                        let item = env.CreateContextMenuItem(
                            *title.as_ref().as_pcwstr(),
                            None::<&windows::Win32::System::Com::IStream>,
                            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                        )?;
                        let (click_sink, source, target) =
                            (sink.clone(), source.clone(), target.clone());
                        item.add_CustomItemSelected(
                            &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                                click_sink(ViewEvent {
                                    id,
                                    kind: EventKind::SelectionCommand(SelectionInvocation {
                                        command: command.clone(),
                                        generation,
                                        source: source.clone(),
                                        target: target.clone(),
                                    }),
                                });
                                Ok(())
                            })),
                            &mut 0,
                        )?;
                        menu.InsertValueAtIndex(index as u32, &item)?;
                    }
                    Ok(())
                })),
                &mut 0,
            )
        }
    }
    pub fn evaluate(&self, script: &str, tag: &str) -> Result<()> {
        let sink = self.sink.clone();
        let id = self.id;
        let tag = tag.to_owned();
        let callback = ExecuteScriptCompletedHandler::create(Box::new(move |status, result| {
            sink(ViewEvent {
                id,
                kind: EventKind::Script {
                    tag,
                    ok: status.is_ok(),
                    result,
                },
            });
            Ok(())
        }));
        let s = CoTaskMemPWSTR::from(script);
        unsafe { self.web.ExecuteScript(*s.as_ref().as_pcwstr(), &callback) }
    }
}
