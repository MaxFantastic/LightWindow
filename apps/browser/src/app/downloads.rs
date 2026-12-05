use super::*;
use serde_json::json;

impl App {
    pub(super) fn download_start(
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
                s.resumes
                    .iter()
                    .map(|(id, at)| {
                        json!({
                            "id": id,
                            "elapsedMs": at.elapsed().as_millis(),
                            "urlMatches": s.library.downloads.iter().any(|d| d.id == *id && d.url == persistent_url(&uri, &self.servers.fixture)),
                            "owner": s.operations.get(id).map(|t| t.0)
                        })
                    })
                    .collect()
            };
            self.journal.record(
                "download_new_operation",
                json!({"role":format!("{role:?}"),"suggestedName":safe_filename(&proposed),"resumeAttempts":attempts}),
            );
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
                s.library_ver = s.library_ver.wrapping_add(1);
                id
            };
            self.watch_download(id, &op)?;
            self.download_progress(id)?;
            self.state.borrow_mut().message = "下载已开始，可在下载列表中查看".into();
            self.journal.record("download_started", json!({"id":id}));
            Ok(())
        }
    }

    pub(super) fn watch_download(
        self: &Rc<Self>,
        id: u64,
        op: &ICoreWebView2DownloadOperation,
    ) -> Result<()> {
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

    pub(super) fn download_progress(&self, id: u64) -> Result<()> {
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
            let cloned = d.clone();
            s.library_ver = s.library_ver.wrapping_add(1);
            cloned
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
            s.library_ver = s.library_ver.wrapping_add(1);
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

    pub(super) fn download_action(self: &Rc<Self>, id: u64, kind: &str) -> Result<()> {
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
                        let mut s = self.state.borrow_mut();
                        if let Some(d) = s.library.downloads.iter_mut().find(|d| d.id == id) {
                            d.status = "paused".into();
                        }
                        s.library_ver = s.library_ver.wrapping_add(1);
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
                        let mut s = self.state.borrow_mut();
                        if let Some(d) = s.library.downloads.iter_mut().find(|d| d.id == id) {
                            d.status = "running".into();
                        }
                        s.library_ver = s.library_ver.wrapping_add(1);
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
                        let mut s = self.state.borrow_mut();
                        if let Some(d) = s.library.downloads.iter_mut().find(|d| d.id == id) {
                            d.status = "cancelled".into();
                        }
                        s.library_ver = s.library_ver.wrapping_add(1);
                    }
                    _ => return Ok(()),
                }
            }
            self.download_progress(id)?;
        }
        Ok(())
    }
}
