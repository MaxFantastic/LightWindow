use browser_core::Session;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::mpsc::{self, SyncSender},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub time: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: u64,
    pub url: String,
    pub name: String,
    pub path: String,
    pub received: i64,
    pub total: i64,
    pub status: String,
    pub time: i64,
    pub can_resume: bool,
    pub reason: i32,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub bookmarks: Vec<Link>,
    pub history: Vec<Link>,
    pub downloads: Vec<Download>,
}
pub struct Initial {
    pub session: Session,
    pub library: Library,
    pub recovered: bool,
}
pub enum Job {
    Document {
        view: u64,
        request: String,
        plugin: String,
        permission: &'static str,
        operation: crate::documents::Operation,
    },
    Session(Session),
    Visit(String, String),
    Title(String, String),
    Bookmark(String, String),
    Rename(i64, String),
    RemoveBookmark(i64),
    RemoveHistory(i64),
    ClearHistory,
    Download(Download),
    Query,
    ClearDownloads,
    PurgePluginDocuments(String),
    Flush(Session, mpsc::Sender<Result<(), String>>),
}
pub enum Reply {
    Document {
        view: u64,
        request: String,
        plugin: String,
        permission: &'static str,
        result: Result<serde_json::Value, plugin_host::RpcError>,
    },
    Library(Library),
    Error(String),
}
pub struct Database {
    pub tx: SyncSender<Job>,
}
impl Database {
    pub fn start(
        path: &Path,
        notify: impl Fn(Reply) + Send + 'static,
    ) -> Result<(Self, Initial), String> {
        let path = path.to_owned();
        let (tx, rx) = mpsc::sync_channel(128);
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::spawn(move || {
            let result = (|| -> rusqlite::Result<(Connection, Initial)> {
                let conn = Connection::open(path)?;
                init(&conn)?;
                let session = conn
                    .query_row("SELECT value FROM meta WHERE key='session'", [], |r| {
                        r.get::<_, String>(0)
                    })
                    .ok()
                    .and_then(|s| serde_json::from_str::<Session>(&s).ok())
                    .unwrap_or_default();
                let recovered = conn
                    .query_row("SELECT value FROM meta WHERE key='clean'", [], |r| {
                        r.get::<_, String>(0)
                    })
                    .ok()
                    .is_some_and(|v| v == "0");
                conn.execute("INSERT OR REPLACE INTO meta VALUES('clean','0')", [])?;
                conn.execute("UPDATE downloads SET status='interrupted',can_resume=0 WHERE status IN('running','paused')",[])?;
                let library = read_library(&conn)?;
                Ok((
                    conn,
                    Initial {
                        session,
                        library,
                        recovered,
                    },
                ))
            })();
            let (mut conn, initial) = match result {
                Ok(v) => v,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
            };
            if ready_tx.send(Ok(initial)).is_err() {
                return;
            }
            for job in rx {
                let mut refresh = false;
                let outcome = (|| -> Result<(), String> {
                    match job {
                        Job::Document {
                            view,
                            request,
                            plugin,
                            permission,
                            operation,
                        } => {
                            let result = crate::documents::run(&mut conn, &plugin, operation);
                            notify(Reply::Document {
                                view,
                                request,
                                plugin,
                                permission,
                                result,
                            });
                        }
                        Job::Session(s) => {
                            save_session(&conn, &s, false).map_err(|e| e.to_string())?
                        }
                        Job::Visit(url, title) => {
                            conn.execute(
                                "INSERT INTO history(url,title,time)VALUES(?1,?2,?3)",
                                params![url, title, now()],
                            )
                            .map_err(|e| e.to_string())?;
                            conn.execute("DELETE FROM history WHERE id NOT IN(SELECT id FROM history ORDER BY id DESC LIMIT 5000)",[]).map_err(|e|e.to_string())?;
                            refresh = true;
                        }
                        Job::Title(url, title) => {
                            conn.execute("UPDATE history SET title=?2 WHERE id=(SELECT id FROM history WHERE url=?1 ORDER BY id DESC LIMIT 1)",params![url,title]).map_err(|e|e.to_string())?;
                        }
                        Job::Bookmark(url, title) => {
                            let found: bool = conn
                                .query_row(
                                    "SELECT EXISTS(SELECT 1 FROM bookmarks WHERE url=?1)",
                                    [&url],
                                    |r| r.get(0),
                                )
                                .map_err(|e| e.to_string())?;
                            if found {
                                conn.execute("DELETE FROM bookmarks WHERE url=?1", [url])
                                    .map_err(|e| e.to_string())?;
                            } else {
                                let count: i64 = conn
                                    .query_row("SELECT count(*) FROM bookmarks", [], |r| r.get(0))
                                    .map_err(|e| e.to_string())?;
                                if count >= 1000 {
                                    return Err("书签已达 1000 条上限，请先整理现有书签".into());
                                }
                                conn.execute(
                                    "INSERT INTO bookmarks(url,title,time)VALUES(?1,?2,?3)",
                                    params![url, title, now()],
                                )
                                .map_err(|e| e.to_string())?;
                            }
                            refresh = true;
                        }
                        Job::Rename(id, title) => {
                            conn.execute(
                                "UPDATE bookmarks SET title=?2 WHERE id=?1",
                                params![id, title],
                            )
                            .map_err(|e| e.to_string())?;
                            refresh = true;
                        }
                        Job::RemoveBookmark(id) => {
                            conn.execute("DELETE FROM bookmarks WHERE id=?1", [id])
                                .map_err(|e| e.to_string())?;
                            refresh = true;
                        }
                        Job::RemoveHistory(id) => {
                            conn.execute("DELETE FROM history WHERE id=?1", [id])
                                .map_err(|e| e.to_string())?;
                            refresh = true;
                        }
                        Job::ClearHistory => {
                            conn.execute("DELETE FROM history", [])
                                .map_err(|e| e.to_string())?;
                            refresh = true;
                        }
                        Job::Download(d) => {
                            conn.execute("INSERT OR REPLACE INTO downloads(id,url,name,path,received,total,status,time,can_resume,reason)VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![d.id as i64,d.url,d.name,d.path,d.received,d.total,d.status,d.time,d.can_resume,d.reason]).map_err(|e|e.to_string())?;
                        }
                        Job::Query => refresh = true,
                        Job::ClearDownloads => {
                            conn.execute(
                                "DELETE FROM downloads WHERE status NOT IN('running','paused')",
                                [],
                            )
                            .map_err(|e| e.to_string())?;
                            refresh = true;
                        }
                        Job::PurgePluginDocuments(plugin) => {
                            conn.execute("DELETE FROM plugin_documents WHERE plugin=?1", [plugin])
                                .map_err(|e| e.to_string())?;
                        }
                        Job::Flush(s, ack) => {
                            let result = conn
                                .transaction()
                                .and_then(|tx| {
                                    save_session(&tx, &s, true)?;
                                    tx.commit()
                                })
                                .map_err(|e| e.to_string());
                            let _ = ack.send(result.clone());
                            result?;
                        }
                    }
                    Ok(())
                })();
                if let Err(e) = outcome {
                    notify(Reply::Error(e));
                } else if refresh {
                    match read_library(&conn) {
                        Ok(s) => notify(Reply::Library(s)),
                        Err(e) => notify(Reply::Error(e.to_string())),
                    }
                }
            }
        });
        let initial = ready_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|e| e.to_string())??;
        Ok((Self { tx }, initial))
    }
    pub fn send(&self, job: Job) -> Result<(), String> {
        self.tx.try_send(job).map_err(|e| e.to_string())
    }
    pub fn flush(&self, s: Session) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.tx.send(Job::Flush(s, tx)).map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|e| e.to_string())?
    }
}
fn init(c: &Connection) -> rusqlite::Result<()> {
    crate::documents::init(c)?;
    c.busy_timeout(Duration::from_secs(2))?;
    c.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=NORMAL;PRAGMA cache_size=-512;
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS bookmarks(id INTEGER PRIMARY KEY,url TEXT UNIQUE NOT NULL,title TEXT NOT NULL,time INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY,url TEXT NOT NULL,title TEXT NOT NULL,time INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS history_url ON history(url);
CREATE TABLE IF NOT EXISTS downloads(id INTEGER PRIMARY KEY,url TEXT,name TEXT,path TEXT,received INTEGER,total INTEGER,status TEXT,time INTEGER,can_resume INTEGER,reason INTEGER);")
}
fn save_session(c: &Connection, s: &Session, clean: bool) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO meta VALUES('session',?1)",
        [serde_json::to_string(s).unwrap()],
    )?;
    c.execute(
        "INSERT OR REPLACE INTO meta VALUES('clean',?1)",
        [if clean { "1" } else { "0" }],
    )?;
    Ok(())
}
fn read_library(c: &Connection) -> rusqlite::Result<Library> {
    let links = |table: &str, limit: usize| -> rusqlite::Result<Vec<Link>> {
        let mut q = c.prepare(&format!(
            "SELECT id,url,title,time FROM {table} ORDER BY time DESC,id DESC LIMIT {limit}"
        ))?;
        let out = q
            .query_map([], |r| {
                Ok(Link {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    time: r.get(3)?,
                })
            })?
            .collect();
        out
    };
    let mut q=c.prepare("SELECT id,url,name,path,received,total,status,time,can_resume,reason FROM downloads ORDER BY id DESC LIMIT 200")?;
    let downloads = q
        .query_map([], |r| {
            Ok(Download {
                id: r.get::<_, i64>(0)? as u64,
                url: r.get(1)?,
                name: r.get(2)?,
                path: r.get(3)?,
                received: r.get(4)?,
                total: r.get(5)?,
                status: r.get(6)?,
                time: r.get(7)?,
                can_resume: r.get(8)?,
                reason: r.get(9)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Library {
        bookmarks: links("bookmarks", 1000)?,
        history: links("history", 300)?,
        downloads,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clearing_history_preserves_bookmarks_and_session() {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        save_session(&c, &Session::default(), true).unwrap();
        c.execute(
            "INSERT INTO bookmarks(url,title,time)VALUES(?1,?2,?3)",
            params!["https://x.test/?q='", "中文书签", 1],
        )
        .unwrap();
        c.execute(
            "INSERT INTO history(url,title,time)VALUES('https://x.test/','记录',1)",
            [],
        )
        .unwrap();
        c.execute("DELETE FROM history", []).unwrap();
        let l = read_library(&c).unwrap();
        assert_eq!(l.bookmarks[0].title, "中文书签");
        assert!(l.history.is_empty());
        let s: String = c
            .query_row("SELECT value FROM meta WHERE key='session'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(serde_json::from_str::<Session>(&s).unwrap().active, 1);
    }
    #[test]
    fn committed_session_survives_worker_restart() {
        let p = std::env::temp_dir().join(format!(
            "light-browser-test-{}-{}.sqlite",
            std::process::id(),
            now()
        ));
        let (db, _) = Database::start(&p, |_| {}).unwrap();
        let mut s = Session::default();
        s.tabs[0].url = "https://persist.test/".into();
        db.flush(s).unwrap();
        drop(db);
        std::thread::sleep(Duration::from_millis(20));
        let (db, initial) = Database::start(&p, |_| {}).unwrap();
        assert_eq!(initial.session.tabs[0].url, "https://persist.test/");
        assert!(!initial.recovered);
        drop(db);
        std::thread::sleep(Duration::from_millis(20));
        let _ = std::fs::remove_file(p);
    }
    #[test]
    fn interrupted_download_is_not_reported_as_running_after_restart() {
        let p = std::env::temp_dir().join(format!(
            "light-browser-download-{}-{}.sqlite",
            std::process::id(),
            now()
        ));
        let (db, _) = Database::start(&p, |_| {}).unwrap();
        db.send(Job::Download(Download {
            id: 1,
            url: "https://example.test/file".into(),
            name: "file".into(),
            path: "file".into(),
            received: 123,
            total: 1000,
            status: "paused".into(),
            time: now(),
            can_resume: true,
            reason: 0,
        }))
        .unwrap();
        // FIFO flush guarantees the download checkpoint reached disk.
        db.flush(Session::default()).unwrap();
        drop(db);
        thread::sleep(Duration::from_millis(20));
        let (db, initial) = Database::start(&p, |_| {}).unwrap();
        assert_eq!(initial.library.downloads[0].status, "interrupted");
        assert!(!initial.library.downloads[0].can_resume);
        assert_eq!(initial.library.downloads[0].received, 123);
        drop(db);
        thread::sleep(Duration::from_millis(20));
        let _ = std::fs::remove_file(p);
    }
}
