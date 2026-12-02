//! Bounded, plugin-scoped text documents. Executed on the existing database worker.
use plugin_host::RpcError;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io::Write, path::PathBuf};

pub const QUOTA: usize = 8 * 1024 * 1024;
pub const MAX_COUNT: usize = 2000;
pub const MAX_DOCUMENT: usize = 28 * 1024;
const PAGE_SIZE: usize = 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub text: String,
    pub created: i64,
    pub updated: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Put {
    id: String,
    title: String,
    text: String,
    #[serde(default)]
    created: Option<i64>,
    #[serde(default, rename = "ifAbsent")]
    if_absent: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    #[serde(default)]
    query: String,
    #[serde(default)]
    offset: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    id: String,
}
#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Markdown,
    Json,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Json => "json",
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub format: Format,
    #[serde(default)]
    pub id: Option<String>,
}
pub enum Operation {
    Info,
    List(List),
    Get(String),
    Put(Put),
    Remove(String),
    Export { options: Export, path: PathBuf },
}
fn error(code: &'static str, message: impl ToString) -> RpcError {
    RpcError::new(code, message.to_string())
}
fn host(error: impl ToString) -> RpcError {
    self::error("E_HOST", error)
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
pub fn parse(method: &str, value: &Value) -> Result<Operation, RpcError> {
    let invalid = |e| error("E_SCHEMA", e);
    match method {
        "storage.documents.info" if value.as_object().is_some_and(|p| p.is_empty()) => {
            Ok(Operation::Info)
        }
        "storage.documents.list" => {
            let p: List = serde_json::from_value(value.clone()).map_err(invalid)?;
            if p.query.chars().count() > 128 || p.offset > MAX_COUNT {
                return Err(error("E_SCHEMA", "搜索词最多 128 字，分页超出范围"));
            }
            Ok(Operation::List(p))
        }
        "storage.documents.put" => {
            let p: Put = serde_json::from_value(value.clone()).map_err(invalid)?;
            if !valid_id(&p.id)
                || p.title.chars().count() > 128
                || p.title.chars().any(char::is_control)
            {
                return Err(error("E_SCHEMA", "文档 ID 或标题无效"));
            }
            if p.text.len() > 24 * 1024 {
                return Err(error("E_QUOTA", "单篇正文最多 24 KiB"));
            }
            Ok(Operation::Put(p))
        }
        "storage.documents.get" | "storage.documents.remove" => {
            let p: Id = serde_json::from_value(value.clone()).map_err(invalid)?;
            if !valid_id(&p.id) {
                return Err(error("E_SCHEMA", "文档 ID 无效"));
            }
            Ok(if method.ends_with(".get") {
                Operation::Get(p.id)
            } else {
                Operation::Remove(p.id)
            })
        }
        _ => Err(error("E_SCHEMA", "文档请求参数无效")),
    }
}
pub fn parse_export(value: &Value) -> Result<Export, RpcError> {
    let p: Export = serde_json::from_value(value.clone()).map_err(|e| error("E_SCHEMA", e))?;
    if p.id.as_deref().is_some_and(|id| !valid_id(id)) {
        return Err(error("E_SCHEMA", "文档 ID 无效"));
    }
    Ok(p)
}
pub fn init(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS plugin_documents(
        plugin TEXT NOT NULL,id TEXT NOT NULL,title TEXT NOT NULL,text TEXT NOT NULL,
        created INTEGER NOT NULL,updated INTEGER NOT NULL,bytes INTEGER NOT NULL,
        PRIMARY KEY(plugin,id));
        CREATE INDEX IF NOT EXISTS plugin_documents_order ON plugin_documents(plugin,updated DESC,id);")
}
fn get(c: &Connection, plugin: &str, id: &str) -> Result<Option<Document>, RpcError> {
    c.query_row(
        "SELECT id,title,text,created,updated FROM plugin_documents WHERE plugin=?1 AND id=?2",
        params![plugin, id],
        row_document,
    )
    .optional()
    .map_err(host)
}
fn row_document(r: &rusqlite::Row<'_>) -> rusqlite::Result<Document> {
    Ok(Document {
        id: r.get(0)?,
        title: r.get(1)?,
        text: r.get(2)?,
        created: r.get(3)?,
        updated: r.get(4)?,
    })
}
fn usage(c: &Connection, plugin: &str) -> Result<(usize, usize), RpcError> {
    c.query_row(
        "SELECT count(*),coalesce(sum(bytes),0) FROM plugin_documents WHERE plugin=?1",
        [plugin],
        |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)),
    )
    .map_err(host)
}
pub fn run(c: &mut Connection, plugin: &str, operation: Operation) -> Result<Value, RpcError> {
    match operation {
        Operation::Info => {
            let (count, used) = usage(c, plugin)?;
            Ok(
                json!({"count":count,"usedBytes":used,"quotaBytes":QUOTA,"maxCount":MAX_COUNT,
                "maxTextBytes":24*1024,"maxDocumentBytes":MAX_DOCUMENT}),
            )
        }
        Operation::Get(id) => Ok(serde_json::to_value(get(c, plugin, &id)?).map_err(host)?),
        Operation::List(p) => {
            let total: usize = c
                .query_row(
                    "SELECT count(*) FROM plugin_documents WHERE plugin=?1
                AND instr(lower(title || char(10) || text),lower(?2))>0",
                    params![plugin, p.query],
                    |r| Ok(r.get::<_, i64>(0)? as usize),
                )
                .map_err(host)?;
            let mut q = c
                .prepare(
                    "SELECT id,title,substr(text,1,160),created,updated FROM plugin_documents
                WHERE plugin=?1 AND instr(lower(title || char(10) || text),lower(?2))>0
                ORDER BY updated DESC,id LIMIT ?3 OFFSET ?4",
                )
                .map_err(host)?;
            let items = q
                .query_map(
                    params![plugin, p.query, PAGE_SIZE as i64, p.offset as i64],
                    row_document,
                )
                .map_err(host)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(host)?;
            Ok(json!({"items":items,"total":total,"offset":p.offset,"pageSize":PAGE_SIZE}))
        }
        Operation::Put(p) => {
            let tx = c.transaction().map_err(host)?;
            let existing = get(&tx, plugin, &p.id)?;
            if p.if_absent {
                if let Some(doc) = existing {
                    return Ok(json!(doc));
                }
            }
            let now = crate::data::now();
            let doc = Document {
                id: p.id,
                title: p.title,
                text: p.text,
                created: existing
                    .as_ref()
                    .map(|d| d.created)
                    .unwrap_or(p.created.unwrap_or(now).clamp(0, now)),
                updated: now,
            };
            let size = serde_json::to_vec(&doc).map_err(host)?.len();
            if size > MAX_DOCUMENT {
                return Err(error("E_QUOTA", "单篇编码后超过 28 KiB，请缩短正文"));
            }
            let (count, used) = usage(&tx, plugin)?;
            let previous: usize = tx
                .query_row(
                    "SELECT bytes FROM plugin_documents WHERE plugin=?1 AND id=?2",
                    params![plugin, doc.id],
                    |r| Ok(r.get::<_, i64>(0)? as usize),
                )
                .optional()
                .map_err(host)?
                .unwrap_or(0);
            if (existing.is_none() && count >= MAX_COUNT) || used - previous + size > QUOTA {
                return Err(error(
                    "E_QUOTA",
                    "文档已达到 8 MiB 或 2000 篇上限，请先导出并整理",
                ));
            }
            tx.execute("INSERT INTO plugin_documents(plugin,id,title,text,created,updated,bytes) VALUES(?1,?2,?3,?4,?5,?6,?7)
                ON CONFLICT(plugin,id) DO UPDATE SET title=excluded.title,text=excluded.text,updated=excluded.updated,bytes=excluded.bytes",
                params![plugin,doc.id,doc.title,doc.text,doc.created,doc.updated,size as i64]).map_err(host)?;
            tx.commit().map_err(host)?;
            Ok(json!(doc))
        }
        Operation::Remove(id) => {
            let removed = c
                .execute(
                    "DELETE FROM plugin_documents WHERE plugin=?1 AND id=?2",
                    params![plugin, id],
                )
                .map_err(host)?;
            Ok(json!({"removed":removed>0}))
        }
        Operation::Export { options, path } => {
            let mut q = c
                .prepare(
                    "SELECT id,title,text,created,updated FROM plugin_documents
                WHERE plugin=?1 AND (?2 IS NULL OR id=?2) ORDER BY updated DESC,id",
                )
                .map_err(host)?;
            let docs = q
                .query_map(params![plugin, options.id], row_document)
                .map_err(host)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(host)?;
            if docs.is_empty() {
                return Err(error("E_SCHEMA", "没有可导出的文档"));
            }
            let bytes = match options.format {
                Format::Json => serde_json::to_vec_pretty(
                    &json!({"format":"lightwindow.documents","version":1,"documents":docs}),
                )
                .map_err(host)?,
                Format::Markdown => docs
                    .iter()
                    .map(|d| {
                        format!(
                            "# {}\n\n{}\n",
                            if d.title.trim().is_empty() {
                                "未命名笔记"
                            } else {
                                &d.title
                            },
                            d.text
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n---\n\n")
                    .into_bytes(),
            };
            atomic_export(&path, &bytes).map_err(host)?;
            Ok(json!({"count":docs.len(),"bytes":bytes.len()}))
        }
    }
}
fn atomic_export(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("导出位置无效")?;
    let temp = parent.join(format!(
        ".lightwindow-export-{}-{}.tmp",
        std::process::id(),
        crate::data::now()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(c: &mut Connection, p: &str, method: &str, value: Value) -> Result<Value, RpcError> {
        run(c, p, parse(method, &value)?)
    }
    #[test]
    fn isolated_search_update_migration_and_limits() {
        let mut c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        let doc = json!({"id":"old-note","title":"中文 Alpha","text":"待办：周末整理","created":123,"ifAbsent":true});
        call(&mut c, "a", "storage.documents.put", doc.clone()).unwrap();
        assert_eq!(
            call(
                &mut c,
                "b",
                "storage.documents.get",
                json!({"id":"old-note"})
            )
            .unwrap(),
            Value::Null
        );
        assert_eq!(
            call(&mut c, "b", "storage.documents.list", json!({})).unwrap()["total"],
            0
        );
        assert_eq!(
            call(
                &mut c,
                "a",
                "storage.documents.list",
                json!({"query":"alpha"})
            )
            .unwrap()["total"],
            1
        );
        assert_eq!(
            call(
                &mut c,
                "a",
                "storage.documents.list",
                json!({"query":"周末"})
            )
            .unwrap()["total"],
            1
        );
        call(
            &mut c,
            "a",
            "storage.documents.put",
            json!({"id":"old-note","title":"修改","text":"已编辑"}),
        )
        .unwrap();
        call(&mut c, "a", "storage.documents.put", doc).unwrap();
        let saved = call(
            &mut c,
            "a",
            "storage.documents.get",
            json!({"id":"old-note"}),
        )
        .unwrap();
        assert_eq!(saved["text"], "已编辑");
        assert_eq!(saved["created"], 123);
        assert_eq!(
            call(
                &mut c,
                "a",
                "storage.documents.put",
                json!({"id":"old-note","title":"","text":"x".repeat(24*1024+1)})
            )
            .unwrap_err()
            .code,
            "E_QUOTA"
        );
        assert!(parse("storage.documents.get", &json!({"id":"../b"})).is_err());
        assert!(parse_export(&json!({"format":"json","path":"C:/arbitrary"})).is_err());
        assert_eq!(
            call(
                &mut c,
                "a",
                "storage.documents.get",
                json!({"id":"old-note"})
            )
            .unwrap()["text"],
            "已编辑"
        );
    }
    #[test]
    fn quota_rejection_is_atomic_and_pages_are_bounded() {
        let mut c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        for i in 0..25 {
            call(
                &mut c,
                "a",
                "storage.documents.put",
                json!({"id":format!("n{i}"),"title":"","text":"你好".repeat(1000)}),
            )
            .unwrap();
        }
        let page = call(&mut c, "a", "storage.documents.list", json!({})).unwrap();
        assert!(usage(&c, "a").unwrap().1 > 64 * 1024);
        assert_eq!(page["total"], 25);
        assert_eq!(page["items"].as_array().unwrap().len(), 20);
        assert_eq!(
            call(&mut c, "a", "storage.documents.list", json!({"offset":20})).unwrap()["items"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        c.execute(
            "UPDATE plugin_documents SET bytes=?1 WHERE id='n0'",
            [QUOTA as i64],
        )
        .unwrap();
        assert_eq!(
            call(
                &mut c,
                "a",
                "storage.documents.put",
                json!({"id":"extra","title":"","text":"x"})
            )
            .unwrap_err()
            .code,
            "E_QUOTA"
        );
        assert_eq!(
            call(&mut c, "a", "storage.documents.get", json!({"id":"extra"})).unwrap(),
            Value::Null
        );
    }
    #[test]
    fn export_is_complete_utf8_and_survives_reopen() {
        let root = std::env::temp_dir().join(format!(
            "lightwindow-documents-{}-{}",
            std::process::id(),
            crate::data::now()
        ));
        std::fs::create_dir(&root).unwrap();
        {
            let mut c = Connection::open(root.join("test.db")).unwrap();
            init(&c).unwrap();
            call(
                &mut c,
                "a",
                "storage.documents.put",
                json!({"id":"n1","title":"中文标题","text":"<script>安全文本</script>\n第二行"}),
            )
            .unwrap();
        }
        let mut c = Connection::open(root.join("test.db")).unwrap();
        init(&c).unwrap();
        for format in [Format::Json, Format::Markdown] {
            let path = root.join(format!("export.{}", format.extension()));
            run(
                &mut c,
                "a",
                Operation::Export {
                    options: Export { format, id: None },
                    path: path.clone(),
                },
            )
            .unwrap();
            let content = std::fs::read_to_string(path).unwrap();
            assert!(content.contains("中文标题"));
            assert!(content.contains("安全文本"));
            if format == Format::Json {
                assert_eq!(
                    serde_json::from_str::<Value>(&content).unwrap()["documents"][0]["text"],
                    "<script>安全文本</script>\n第二行"
                );
            }
        }
        assert_eq!(
            call(&mut c, "a", "storage.documents.info", json!({})).unwrap()["count"],
            1
        );
    }
}
