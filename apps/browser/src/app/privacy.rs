use super::*;
use plugin_host::RpcError;
use serde_json::json;

impl App {
    pub(super) fn clear_site_data(self: &Rc<Self>, view: u64, request_id: String) {
        if !confirm(
            self.hwnd,
            "清除网站 Cookie、缓存和站点存储？\r\n\r\n这会退出已登录的网站，书签、历史记录和插件设置将保留。",
        ) {
            self.post_rpc(view, &request_id, Ok(json!({"cleared": false})));
            return;
        }
        let existing_page = {
            let s = self.state.borrow();
            s.views
                .iter()
                .find(|(_, v)| matches!(v.role, Role::Page(_)))
                .map(|(id, _)| *id)
        };
        if let Some(page_id) = existing_page {
            let call = {
                let s = self.state.borrow();
                s.views.get(&page_id).map(|slot| {
                    let weak = Rc::downgrade(self);
                    let req = request_id.clone();
                    slot.view.clear_browsing_data(move |result| {
                        if let Some(app) = weak.upgrade() {
                            app.finish_clear_site_data(view, req, None, result);
                        }
                    })
                })
            };
            if let Some(Err(error)) = call {
                self.post_rpc(
                    view,
                    &request_id,
                    Err(RpcError::new("E_HOST", error.to_string())),
                );
            }
            return;
        }

        let env = self.state.borrow().env_web.clone();
        let Some(env) = env else {
            self.post_rpc(
                view,
                &request_id,
                Err(RpcError::new("E_HOST", "网页引擎尚未就绪")),
            );
            return;
        };
        let temp_id = {
            let mut s = self.state.borrow_mut();
            let id = s.next_view;
            s.next_view += 1;
            id
        };
        let weak = Rc::downgrade(self);
        let req = request_id.clone();
        if let Err(error) = View::create(
            &env,
            self.hwnd,
            temp_id,
            NEW_TAB.into(),
            ViewOptions {
                trusted: false,
                private: self.private,
            },
            Rc::new(|_| {}),
            move |result| {
                let Some(app) = weak.upgrade() else {
                    return;
                };
                match result {
                    Ok(temp_view) => {
                        let _ = temp_view.bounds(0, 0, 0, 0);
                        let holder = Rc::new(RefCell::new(Some(temp_view)));
                        let holder_cb = holder.clone();
                        let weak2 = Rc::downgrade(&app);
                        let req2 = req.clone();
                        let call =
                            holder
                                .borrow()
                                .as_ref()
                                .unwrap()
                                .clear_browsing_data(move |status| {
                                    if let Some(app) = weak2.upgrade() {
                                        app.finish_clear_site_data(
                                            view,
                                            req2,
                                            Some(holder_cb),
                                            status,
                                        );
                                    }
                                });
                        if let Err(error) = call {
                            drop(holder.borrow_mut().take());
                            app.post_rpc(
                                view,
                                &req,
                                Err(RpcError::new("E_HOST", error.to_string())),
                            );
                        }
                    }
                    Err(error) => {
                        app.post_rpc(view, &req, Err(RpcError::new("E_HOST", error.to_string())));
                    }
                }
            },
        ) {
            self.post_rpc(
                view,
                &request_id,
                Err(RpcError::new("E_HOST", error.to_string())),
            );
        }
    }

    fn finish_clear_site_data(
        &self,
        view: u64,
        request_id: String,
        temp: Option<Rc<RefCell<Option<View>>>>,
        result: Result<()>,
    ) {
        if let Some(holder) = temp {
            drop(holder.borrow_mut().take());
        }
        let valid = self
            .extensions
            .borrow()
            .as_ref()
            .is_some_and(|e| e.broker.bindings.contains_key(&view));
        if !valid {
            return;
        }
        match result {
            Ok(()) => {
                self.journal.record("site_data_cleared", json!({}));
                self.state.borrow_mut().message = "网站 Cookie 与缓存已清除".into();
                self.post_rpc(view, &request_id, Ok(json!({"cleared": true})));
                self.publish();
            }
            Err(error) => {
                self.post_rpc(
                    view,
                    &request_id,
                    Err(RpcError::new("E_HOST", error.to_string())),
                );
            }
        }
    }
}
