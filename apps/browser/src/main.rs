#![windows_subsystem = "windows"]
mod app;
mod data;
mod dialogs;
mod documents;
mod server;
mod settings;

fn main() {
    if let Err(error) = app::run() {
        let text = format!(
            "浏览器启动失败：{error}\n请检查 WebView2 Runtime，以及 .runtime/latest-events.jsonl。"
        );
        dialogs::show(
            None,
            false,
            dialogs::Options {
                title: "LightWindow 启动失败",
                message: &text,
                accept: "知道了",
                cancel: None,
                input: None,
            },
        );
    }
}
