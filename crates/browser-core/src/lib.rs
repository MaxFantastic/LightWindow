use serde::{Deserialize, Serialize};
use url::Url;
pub const NEW_TAB: &str = "about:blank";
pub const LIVE_TAB_BUDGET: usize = 3;
pub const MAX_TABS: usize = 100;
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
pub fn layout(width: i32, height: i32, dpi: u32) -> (Bounds, Bounds) {
    let border = (4 * dpi / 96) as i32;
    let header = (80 * dpi / 96) as i32;
    let bottom = height.max(0);
    let top = (border + header).min(bottom);
    (
        Bounds {
            x: border,
            y: border,
            width: (width - border * 2).max(0),
            height: (top - border).max(0),
        },
        Bounds {
            x: border,
            y: top,
            width: (width - border * 2).max(0),
            height: (bottom - top).max(0),
        },
    )
}
/// The native parent clips this shell rectangle to its header and left rail.
pub fn chrome_layout(width: i32, height: i32, dpi: u32, activity_bar: bool) -> (Bounds, Bounds) {
    let (mut shell, mut page) = layout(width, height, dpi);
    if activity_bar {
        let rail = ((48 * dpi / 96) as i32).min(page.width);
        shell.height += page.height;
        page.x += rail;
        page.width -= rail;
    }
    (shell, page)
}
#[derive(Clone, Copy, Debug)]
pub struct WorkbenchLayout {
    pub shell: Bounds,
    pub page: Bounds,
    pub sidebar: Option<Bounds>,
}
pub fn workbench_layout(
    width: i32,
    height: i32,
    dpi: u32,
    activity_bar: bool,
    sidebar_open: bool,
    sidebar_width: u32,
) -> WorkbenchLayout {
    tabbed_workbench_layout(
        width,
        height,
        dpi,
        activity_bar,
        sidebar_open,
        sidebar_width,
        false,
    )
}
pub fn tabbed_workbench_layout(
    width: i32,
    height: i32,
    dpi: u32,
    activity_bar: bool,
    sidebar_open: bool,
    sidebar_width: u32,
    vertical_tabs: bool,
) -> WorkbenchLayout {
    let (shell, mut page) = chrome_layout(width, height, dpi, activity_bar);
    let mut shell = shell;
    if vertical_tabs && activity_bar {
        let tabs = ((196 * dpi / 96) as i32).min((page.width - (240 * dpi / 96) as i32).max(0));
        let header = (40 * dpi / 96) as i32;
        page.x += tabs;
        page.width -= tabs;
        page.y -= header.min((page.y - shell.y).max(0));
        page.height = (height.max(0) - page.y).max(0);
        shell.height = (height.max(0) - shell.y).max(0);
    }
    let sidebar = if sidebar_open {
        let panel_width = ((sidebar_width.min(720) * dpi / 96) as i32)
            .min((page.width - (240 * dpi / 96) as i32).max(0));
        let y = if activity_bar {
            (shell.y + (40 * dpi / 96) as i32).min(page.y)
        } else {
            page.y
        };
        let panel = Bounds {
            x: page.x,
            y,
            width: panel_width,
            height: (page.y + page.height - y).max(0),
        };
        page.x += panel_width;
        page.width -= panel_width;
        Some(panel)
    } else {
        None
    };
    WorkbenchLayout {
        shell,
        page,
        sidebar,
    }
}
pub fn navigation_url(input: &str) -> Result<String, &'static str> {
    let input = input.trim();
    if input.is_empty() || input.len() > 8192 || input.chars().any(char::is_control) {
        return Err("地址为空或过长");
    }
    let candidate = if input.contains("://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    let u = Url::parse(&candidate).map_err(|_| "无法识别网址")?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err("仅支持不含凭据的 HTTP(S) 地址");
    }
    Ok(u.into())
}
pub fn address_url(input: &str) -> Result<String, &'static str> {
    let s = input.trim();
    if s.is_empty() || s.len() > 8192 || s.chars().any(char::is_control) {
        return Err("请输入网址或搜索内容");
    }
    if s.contains("://") || s.starts_with("localhost:") || (!s.contains(' ') && s.contains('.')) {
        return navigation_url(s);
    }
    if s.split_whitespace().next().is_some_and(|p| p.contains(':')) {
        return Err("不支持此地址协议");
    }
    let mut search = Url::parse("https://www.bing.com/search").unwrap();
    search.query_pairs_mut().append_pair("q", s);
    Ok(search.into())
}
pub fn origin(s: &str) -> String {
    Url::parse(s)
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_else(|_| "新标签页".into())
}
pub fn trusted_source(actual: &str, expected: &str) -> bool {
    match (Url::parse(actual), Url::parse(expected)) {
        (Ok(a), Ok(e)) => {
            a.origin() == e.origin()
                && a.path() == e.path()
                && a.query() == e.query()
                && a.username().is_empty()
                && a.password().is_none()
        }
        _ => false,
    }
}
pub fn persistent_url(url: &str, fixture: &str) -> String {
    if url.starts_with(&format!("{fixture}/")) {
        url.replacen(fixture, "browser-test://local", 1)
    } else {
        url.into()
    }
}
pub fn runtime_url(url: &str, fixture: &str) -> String {
    if url.starts_with("browser-test://local/") {
        url.replacen("browser-test://local", fixture, 1)
    } else {
        url.into()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabRecord {
    pub id: u64,
    #[serde(default)]
    pub pinned: bool,
    pub url: String,
    pub title: String,
    pub entries: Vec<String>,
    pub cursor: usize,
}
impl TabRecord {
    pub fn new(id: u64, url: String) -> Self {
        Self {
            id,
            pinned: false,
            title: if url == NEW_TAB {
                "新标签页".into()
            } else {
                url.clone()
            },
            entries: vec![url.clone()],
            url,
            cursor: 0,
        }
    }
    pub fn commit(&mut self, url: String, traverse: Option<usize>) {
        if let Some(i) = traverse.filter(|i| *i < self.entries.len()) {
            self.cursor = i;
            self.entries[i] = url.clone();
        } else if self.url != url {
            if self.cursor > 0 && self.entries[self.cursor - 1] == url {
                self.cursor -= 1;
            } else if self.cursor + 1 < self.entries.len() && self.entries[self.cursor + 1] == url {
                self.cursor += 1;
            } else {
                self.entries.truncate(self.cursor + 1);
                self.entries.push(url.clone());
                self.cursor = self.entries.len() - 1;
            }
        }
        self.url = url;
        if self.entries.len() > 100 {
            let n = self.entries.len() - 100;
            self.entries.drain(..n);
            self.cursor = self.cursor.saturating_sub(n);
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub version: u32,
    pub tabs: Vec<TabRecord>,
    pub active: u64,
    pub next_id: u64,
    #[serde(default)]
    pub closed: Vec<TabRecord>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            version: 1,
            tabs: vec![TabRecord::new(1, NEW_TAB.into())],
            active: 1,
            next_id: 2,
            closed: vec![],
        }
    }
}
impl Session {
    pub fn insert_tab(&mut self, tab: TabRecord) {
        let index = if tab.pinned {
            self.tabs.partition_point(|tab| tab.pinned)
        } else {
            self.tabs.len()
        };
        self.tabs.insert(index, tab);
    }

    pub fn set_tab_pinned(&mut self, id: u64, pinned: bool) -> bool {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        if self.tabs[index].pinned == pinned {
            return false;
        }
        let mut tab = self.tabs.remove(index);
        tab.pinned = pinned;
        let boundary = self.tabs.partition_point(|tab| tab.pinned);
        self.tabs.insert(boundary, tab);
        true
    }

    pub fn move_tab(&mut self, id: u64, target: u64, after: bool) -> bool {
        let (Some(from), Some(to)) = (
            self.tabs.iter().position(|tab| tab.id == id),
            self.tabs.iter().position(|tab| tab.id == target),
        ) else {
            return false;
        };
        if from == to || self.tabs[from].pinned != self.tabs[to].pinned {
            return false;
        }
        let destination = to + usize::from(after) - usize::from(from < to);
        if destination == from {
            return false;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(destination, tab);
        true
    }

    pub fn normalize(&mut self) {
        self.tabs.truncate(MAX_TABS);
        let mut ids = std::collections::HashSet::new();
        self.tabs.retain(|t| t.id > 0 && ids.insert(t.id));
        if self.tabs.is_empty() {
            *self = Self::default();
            return;
        }
        for t in &mut self.tabs {
            if t.entries.is_empty() {
                t.entries.push(t.url.clone());
            }
            t.cursor = t.cursor.min(t.entries.len() - 1);
            if t.url != NEW_TAB
                && !t.url.starts_with("browser-test://local/")
                && navigation_url(&t.url).is_err()
            {
                let pinned = t.pinned;
                *t = TabRecord::new(t.id, NEW_TAB.into());
                t.pinned = pinned;
            }
        }
        self.tabs.sort_by_key(|tab| !tab.pinned);
        if !self.tabs.iter().any(|t| t.id == self.active) {
            self.active = self.tabs[0].id;
        }
        self.next_id = self
            .next_id
            .max(self.tabs.iter().map(|t| t.id).max().unwrap_or(1) + 1);
        self.closed.truncate(10);
    }
}
pub fn safe_filename(suggested: &str) -> String {
    let last = suggested.rsplit(['\\', '/']).next().unwrap_or("download");
    let mut name: String = last
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .take(160)
        .collect();
    name = name.trim().trim_end_matches([' ', '.']).to_owned();
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if name.is_empty()
        || matches!(
            stem.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    {
        name = format!("download-{name}");
    }
    name
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_privileged_urls() {
        for s in [
            "file:///C:/secret",
            "javascript://alert(1)",
            "https://u:p@example.com",
            "https://example.com\n/path",
        ] {
            assert!(navigation_url(s).is_err());
        }
        assert_eq!(
            navigation_url("example.com").unwrap(),
            "https://example.com/"
        );
    }
    #[test]
    fn search_and_scheme() {
        assert!(address_url("中文 浏览器")
            .unwrap()
            .contains("bing.com/search?q="));
        assert!(address_url("javascript:alert(1)").is_err());
    }
    #[test]
    fn single_page_bounds() {
        for dpi in [96, 144, 192] {
            let (s, w) = layout(1280, 900, dpi);
            assert_eq!(s.y + s.height, w.y);
            assert_eq!(w.y + w.height, 900);
            assert_eq!(w.width, 1280 - (8 * dpi / 96) as i32);
        }
    }
    #[test]
    fn activity_bar_geometry_scales_and_keeps_one_page() {
        for dpi in [96, 144, 192] {
            let (shell, page) = chrome_layout(1320, 920, dpi, true);
            assert_eq!(page.x - shell.x, (48 * dpi / 96) as i32);
            assert_eq!(page.y - shell.y, (80 * dpi / 96) as i32);
            assert_eq!(shell.y + shell.height, page.y + page.height);
            assert_eq!(page.x + page.width, shell.x + shell.width);
            assert!(page.width > 0 && page.height > 0);
            let (top, wide) = chrome_layout(1320, 920, dpi, false);
            assert_eq!(top.y + top.height, wide.y);
            assert_eq!(wide.x, top.x);
        }
    }
    #[test]
    fn sidebar_resizes_page_and_aligns_with_tab_row() {
        for dpi in [96, 144, 192] {
            for activity in [false, true] {
                let closed = workbench_layout(1400, 1000, dpi, activity, false, 320);
                let open = workbench_layout(1400, 1000, dpi, activity, true, 320);
                let panel = open.sidebar.unwrap();
                assert_eq!(panel.width, (320 * dpi / 96) as i32);
                assert_eq!(panel.x, closed.page.x);
                assert_eq!(panel.x + panel.width, open.page.x);
                assert_eq!(
                    open.page.x + open.page.width,
                    closed.page.x + closed.page.width
                );
                assert_eq!(open.page.y, closed.page.y);
                assert_eq!(panel.y + panel.height, open.page.y + open.page.height);
                assert_eq!(
                    panel.y,
                    if activity {
                        open.shell.y + (40 * dpi / 96) as i32
                    } else {
                        open.page.y
                    }
                );
            }
        }
    }
    #[test]
    fn narrow_windows_clamp_sidebar_without_negative_bounds() {
        for width in [0, 200, 500, 800] {
            for dpi in [96, 144, 192] {
                let frame = workbench_layout(width, 700, dpi, true, true, 720);
                let panel = frame.sidebar.unwrap();
                assert!(panel.width >= 0 && frame.page.width >= 0 && frame.page.height >= 0);
                assert!(frame.page.x + frame.page.width <= width.max((4 * dpi / 96) as i32));
            }
        }
    }
    #[test]
    fn preferred_sidebar_width_scales_and_recovers_after_window_clamp() {
        for dpi in [96, 144, 192] {
            let wide = workbench_layout(2400, 1200, dpi, true, true, 480);
            assert_eq!(wide.sidebar.unwrap().width, (480 * dpi / 96) as i32);
            let narrow = workbench_layout(900, 700, dpi, true, true, 480);
            assert!(narrow.page.width >= (240 * dpi / 96) as i32);
            assert!(narrow.sidebar.unwrap().width <= wide.sidebar.unwrap().width);
            let restored = workbench_layout(2400, 1200, dpi, true, true, 480);
            assert_eq!(restored.sidebar.unwrap().width, wide.sidebar.unwrap().width);
        }
    }
    #[test]
    fn vertical_tabs_reclaim_header_and_keep_dock_and_page_separate() {
        for dpi in [96, 144, 192] {
            let horizontal = workbench_layout(1800, 1200, dpi, true, false, 320);
            let vertical = tabbed_workbench_layout(1800, 1200, dpi, true, false, 320, true);
            assert_eq!(vertical.page.y, horizontal.page.y - (40 * dpi / 96) as i32);
            assert_eq!(vertical.page.x, horizontal.page.x + (196 * dpi / 96) as i32);
            let docked = tabbed_workbench_layout(1800, 1200, dpi, true, true, 320, true);
            assert_eq!(docked.sidebar.unwrap().x, vertical.page.x);
            assert_eq!(docked.sidebar.unwrap().y, vertical.page.y);
            assert_eq!(
                docked.page.x,
                docked.sidebar.unwrap().x + docked.sidebar.unwrap().width
            );
            assert_eq!(docked.page.y + docked.page.height, 1200);
            for width in [0, 200, 500, 800] {
                let narrow = tabbed_workbench_layout(width, 10, dpi, true, true, 720, true);
                assert!(
                    narrow.page.width >= 0
                        && narrow.page.height >= 0
                        && narrow.sidebar.unwrap().width >= 0
                );
            }
            let other_shell = tabbed_workbench_layout(1800, 1200, dpi, false, false, 320, true);
            assert_eq!(other_shell.page.x, horizontal.shell.x);
            assert_eq!(other_shell.page.y, horizontal.page.y);
        }
    }
    #[test]
    fn exact_bridge_source() {
        let e = "http://127.0.0.1:3000/?mode=shell";
        assert!(trusted_source(e, e));
        for a in [
            "http://127.0.0.1:3001/?mode=shell",
            "http://127.0.0.1:3000/?mode=library",
            "http://127.0.0.1.evil.test:3000/?mode=shell",
        ] {
            assert!(!trusted_source(a, e));
        }
    }
    #[test]
    fn navigation_truncates_forward_and_roundtrips() {
        let mut t = TabRecord::new(1, "https://a.test/".into());
        t.commit("https://b.test/".into(), None);
        t.commit("https://a.test/".into(), Some(0));
        t.commit("https://c.test/".into(), None);
        assert_eq!(t.entries, vec!["https://a.test/", "https://c.test/"]);
        let x: TabRecord = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(x.cursor, 1);
    }
    #[test]
    fn restore_repairs_ids() {
        let mut s = Session::default();
        s.tabs.push(s.tabs[0].clone());
        s.active = 999;
        s.next_id = 1;
        s.normalize();
        assert_eq!(s.tabs.len(), 1);
        assert_eq!(s.active, 1);
        assert_eq!(s.next_id, 2);
    }
    #[test]
    fn test_urls_survive_restart() {
        let p = persistent_url("http://127.0.0.1:1234/left", "http://127.0.0.1:1234");
        assert_eq!(
            runtime_url(&p, "http://127.0.0.1:9999"),
            "http://127.0.0.1:9999/left"
        );
    }
    #[test]
    fn safe_filenames() {
        assert_eq!(safe_filename("../../test.txt"), "test.txt");
        assert_eq!(safe_filename(r"C:\dir\CON.txt"), "download-CON.txt");
        assert!(!safe_filename("a:b?.txt").contains(':'));
    }
}
