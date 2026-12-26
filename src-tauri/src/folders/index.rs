use super::{Grant, Listing};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use std::{io::Read, os::windows::fs::MetadataExt, path::Path};

const LIMIT: u64 = 50 * 1024 * 1024;
const ERROR: &str = "Local index unavailable.";
pub(super) const UNSUPPORTED: &str = "Unsupported format";
pub(super) const UNREADABLE: &str = "Unreadable or empty";

pub(super) struct Index(Connection);

#[derive(Serialize)]
pub struct Hit {
    pub(crate) id: String,
    pub(crate) name: String,
    modified: i64,
    pub(crate) preview: String,
    pub(crate) score: f64,
}

impl Index {
    pub(super) fn source(&self, id: &str) -> Result<Option<(String, String)>, &'static str> {
        self.0
            .query_row("SELECT path, stamp FROM files WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(|_| ERROR)
    }
    pub(super) fn new() -> Result<Self, &'static str> {
        let db = Connection::open_in_memory().map_err(|_| ERROR)?;
        db.execute_batch(
            "
            PRAGMA temp_store = MEMORY;
            CREATE VIRTUAL TABLE files USING fts5(
                path, body, id UNINDEXED, stamp UNINDEXED, modified UNINDEXED,
                tokenize='unicode61 remove_diacritics 2'
            );
            CREATE TABLE lookup(path TEXT PRIMARY KEY, row_id INTEGER, stamp TEXT);
            CREATE TEMP TABLE seen(path TEXT PRIMARY KEY);
        ",
        )
        .map_err(|_| ERROR)?;
        Ok(Self(db))
    }

    pub(super) fn refresh(&mut self, grant: &Grant) -> Result<Listing, &'static str> {
        let tx = self.0.transaction().map_err(|_| ERROR)?;
        tx.execute("DELETE FROM seen", []).map_err(|_| ERROR)?;
        let listing = grant.scan_with(Some(&tx))?;
        tx.execute_batch("
            DELETE FROM files WHERE rowid IN (SELECT row_id FROM lookup WHERE path NOT IN (SELECT path FROM seen));
            DELETE FROM lookup WHERE path NOT IN (SELECT path FROM seen);
            DELETE FROM seen;
        ").map_err(|_| ERROR)?;
        grant.active()?;
        tx.commit().map_err(|_| ERROR)?;
        Ok(listing)
    }

    pub(super) fn search(&self, query: &str) -> Result<Vec<Hit>, &'static str> {
        self.find(query, false)
    }

    pub(super) fn evidence(&self, query: &str) -> Result<Vec<Hit>, &'static str> {
        self.find(query, true)
    }

    pub(super) fn contains(&self, hit: &Hit) -> Result<bool, &'static str> {
        self.0
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM files WHERE id=?1 AND path=?2 AND instr(body,?3)>0)",
                params![hit.id, hit.name, hit.preview],
                |row| row.get(0),
            )
            .map_err(|_| ERROR)
    }

    fn find(&self, query: &str, evidence: bool) -> Result<Vec<Hit>, &'static str> {
        let terms: Vec<_> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .take(16)
            .map(|s| format!("\"{s}\"*"))
            .collect();
        if terms.is_empty() && (evidence || !query.trim().is_empty()) {
            return Ok(vec![]);
        }
        let sql = if terms.is_empty() {
            "SELECT id, path, modified, substr(body,1,1200), 0.0 FROM files ORDER BY modified DESC, path LIMIT 100"
        } else if evidence {
            "SELECT id, path, modified, snippet(files,1,'','','',42), bm25(files,2.0,1.0)
             FROM files WHERE files MATCH ?1 ORDER BY 5, modified DESC, path LIMIT 8"
        } else {
            "SELECT id, path, modified, snippet(files,1,'','',' … ',48), bm25(files,5.0,1.0)
             FROM files WHERE files MATCH ?1 ORDER BY 5, modified DESC, path LIMIT 100"
        };
        let mut stmt = self.0.prepare(sql).map_err(|_| ERROR)?;
        let expression = terms.join(if evidence { " OR " } else { " AND " });
        let mut rows = if terms.is_empty() {
            stmt.query([])
        } else {
            stmt.query([expression])
        }
        .map_err(|_| ERROR)?;
        let mut hits = Vec::new();
        while let Some(row) = rows.next().map_err(|_| ERROR)? {
            let hit = (|| -> rusqlite::Result<Hit> {
                Ok(Hit {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    modified: row.get(2)?,
                    preview: row.get(3)?,
                    score: row.get(4)?,
                })
            })()
            .map_err(|_| ERROR)?;
            hits.push(hit);
        }
        Ok(hits)
    }
}

pub(super) fn index_file(
    tx: &Transaction<'_>,
    grant: &Grant,
    path: &Path,
    name: &str,
) -> Result<Result<String, &'static str>, &'static str> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        extension.as_str(),
        "txt"
            | "md"
            | "markdown"
            | "rs"
            | "py"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "java"
            | "css"
            | "html"
            | "cpp"
            | "c"
            | "h"
            | "cs"
            | "go"
            | "pdf"
            | "docx"
    ) {
        return Ok(Err(UNSUPPORTED));
    }
    let Ok((mut file, identity)) = super::verified_handle(path, false) else {
        return Ok(Err(UNREADABLE));
    };
    let Ok(meta) = file.metadata() else {
        return Ok(Err(UNREADABLE));
    };
    if meta.len() > LIMIT {
        return Ok(Err("Larger than 50 MB"));
    }
    let stamp = format!("{identity:?}:{}:{}", meta.last_write_time(), meta.len());
    let previous: Option<(i64, String)> = tx
        .query_row(
            "SELECT row_id, stamp FROM lookup WHERE path=?1",
            [name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| ERROR)?;
    if let Some((row_id, old)) = previous {
        if old == stamp {
            let id = tx
                .query_row("SELECT id FROM files WHERE rowid=?1", [row_id], |r| {
                    r.get(0)
                })
                .map_err(|_| ERROR)?;
            tx.execute("INSERT INTO seen VALUES(?1)", [name])
                .map_err(|_| ERROR)?;
            return Ok(Ok(id));
        }
        tx.execute("DELETE FROM files WHERE rowid=?1", [row_id])
            .map_err(|_| ERROR)?;
        tx.execute("DELETE FROM lookup WHERE path=?1", [name])
            .map_err(|_| ERROR)?;
    }
    let mut bytes = Vec::new();
    if (&mut file).take(LIMIT + 1).read_to_end(&mut bytes).is_err()
        || bytes.len() as u64 != meta.len()
    {
        return Ok(Err(UNREADABLE));
    }
    grant.active()?;
    let body = match super::extract::text(&extension, bytes, grant) {
        Some(body) if !body.trim().is_empty() && !body.contains('\0') => body,
        _ => return Ok(Err(UNREADABLE)),
    };
    grant.active()?;
    let id = uuid::Uuid::new_v4().to_string();
    let modified = (meta.last_write_time() / 10_000) as i64 - 11_644_473_600_000;
    tx.execute(
        "INSERT INTO files(path,body,id,stamp,modified) VALUES(?1,?2,?3,?4,?5)",
        params![name, body, id, stamp, modified],
    )
    .map_err(|_| ERROR)?;
    let row = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO lookup VALUES(?1,?2,?3)",
        params![name, row, stamp],
    )
    .map_err(|_| ERROR)?;
    tx.execute("INSERT INTO seen VALUES(?1)", [name])
        .map_err(|_| ERROR)?;
    Ok(Ok(id))
}
