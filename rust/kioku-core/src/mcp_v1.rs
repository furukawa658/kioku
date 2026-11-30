use std::collections::HashSet;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};

use crate::markdown::NewLesson;
use crate::store::KiokuStore;

pub struct ServerPaths {
    pub project_dir: Option<PathBuf>,
    pub user_dir: PathBuf,
}

pub fn serve(project_dir: Option<PathBuf>, user_dir: PathBuf) -> Result<()> {
    let paths = ServerPaths { project_dir, user_dir };
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut output = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(error) => {
                write_json(&mut output, &json!({
                    "jsonrpc":"2.0","id":null,
                    "error":{"code":-32700,"message":format!("Parse error: {error}")}
                }))?;
                continue;
            }
        };
        if let Some(response) = handle_request(&paths, request)? {
            write_json(&mut output, &response)?;
        }
    }
    Ok(())
}

fn handle_request(paths: &ServerPaths, request: Value) -> Result<Option<Value>> {
    let id = request.get("id").cloned();
    if id.is_none() {
        return Ok(None);
    }
    let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name":"kioku-core","version":env!("CARGO_PKG_VERSION")},
            "instructions":"Search with match_context or search_lessons before risky work. Save reusable root causes with save_lesson. Memories are readable Markdown files under .kioku/lessons and ~/.kioku/lessons."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools_list()),
        "tools/call" => call_tool(paths, &params).map_err(|error| json!({"code":-32603,"message":format!("{error:#}")})),
        _ => Err(json!({"code":-32601,"message":format!("Method not found: {method}")})),
    };
    Ok(Some(match result {
        Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
        Err(error) => json!({"jsonrpc":"2.0","id":id,"error":error}),
    }))
}

fn tools_list() -> Value {
    json!({"tools":[
        tool("search_lessons", "Search English and Japanese lessons with bilingual BM25 and CJK n-gram matching across project and user Markdown memories.", json!({
            "type":"object","properties":{
                "query":{"type":"string"},"concept":{"type":"string"},"limit":{"type":"integer","minimum":1,"maximum":50}
            },"required":["query"],"additionalProperties":false
        })),
        tool("match_context", "Deterministically match lessons by active file globs, failed commands, or error text.", json!({
            "type":"object","properties":{
                "active_files":{"type":"array","items":{"type":"string"}},
                "failed_command":{"type":"string"},"error_snippet":{"type":"string"},
                "limit":{"type":"integer","minimum":1,"maximum":20}
            },"additionalProperties":false
        })),
        tool("save_lesson", "Save a durable lesson as readable Markdown in the project or user memory directory.", json!({
            "type":"object","properties":{
                "title":{"type":"string"},"outcome":{"type":"string","enum":["success","failure","mixed"]},
                "cause":{"type":"string"},"lesson":{"type":"string"},"evidence":{"type":"string"},"source":{"type":"string"},
                "triggers":{"type":"array","items":{"type":"string"}},"files":{"type":"array","items":{"type":"string"}},
                "scope":{"type":"string","enum":["project","user"]}
            },"required":["title","outcome","cause","lesson"],"additionalProperties":false
        })),
        tool("invalidate_lesson", "Archive an obsolete lesson and remove it from active search results.", json!({
            "type":"object","properties":{"id":{"type":"string"},"reason":{"type":"string"},"replaced_by":{"type":"string"}},
            "required":["id","reason"],"additionalProperties":false
        }))
    ]})
}

fn tool(name: &str, description: &str, schema: Value) -> Value {
    json!({"name":name,"description":description,"inputSchema":schema})
}

fn call_tool(paths: &ServerPaths, params: &Value) -> Result<Value> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let value = match name {
        "search_lessons" => search(paths, &arguments)?,
        "match_context" => match_context(paths, &arguments)?,
        "save_lesson" => save(paths, &arguments)?,
        "invalidate_lesson" => invalidate(paths, &arguments)?,
        _ => return Err(anyhow!("Unknown tool: {name}")),
    };
    Ok(json!({"content":[{"type":"text","text":serde_json::to_string(&value)?}],"isError":false}))
}

fn stores(paths: &ServerPaths) -> Result<Vec<(String, KiokuStore)>> {
    let mut stores = Vec::new();
    if let Some(project_dir) = &paths.project_dir {
        let mut store = KiokuStore::open(project_dir)?;
        store.sync()?;
        stores.push(("project".to_owned(), store));
    }
    let mut user = KiokuStore::open(&paths.user_dir)?;
    user.sync()?;
    stores.push(("user".to_owned(), user));
    Ok(stores)
}

fn search(paths: &ServerPaths, arguments: &Value) -> Result<Value> {
    let query = required_string(arguments, "query")?;
    let limit = bounded(arguments, "limit", 5, 50);
    let concept = optional_string(arguments, "concept")?;
    let mut combined = Vec::new();
    for (scope, store) in stores(paths)? {
        for (score, lesson) in store.search(&query, concept.as_deref(), limit) {
            combined.push((score, json!({
                "scope": scope,
                "score": score,
                "id": lesson.meta.id,
                "title": lesson.title,
                "outcome": lesson.meta.outcome,
                "cause": lesson.cause,
                "lesson": lesson.lesson,
                "evidence": lesson.evidence,
                "triggers": lesson.meta.triggers,
                "files": lesson.meta.files,
                "path": lesson.rel_path
            })));
        }
    }
    combined.sort_by(|left, right| right.0.partial_cmp(&left.0).unwrap_or(std::cmp::Ordering::Equal));
    combined.truncate(limit);
    Ok(json!({"lessons":combined.into_iter().map(|(_, lesson)| lesson).collect::<Vec<_>>()}))
}

fn match_context(paths: &ServerPaths, arguments: &Value) -> Result<Value> {
    let files = string_array(arguments, "active_files")?;
    let command = optional_string(arguments, "failed_command")?;
    let error = optional_string(arguments, "error_snippet")?;
    let limit = bounded(arguments, "limit", 10, 20);
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for (scope, store) in stores(paths)? {
        for lesson in store.match_context(&files, command.as_deref(), error.as_deref())? {
            if seen.insert(lesson.meta.id.clone()) {
                results.push(json!({
                    "scope":scope,"id":lesson.meta.id,"title":lesson.title,"cause":lesson.cause,
                    "lesson":lesson.lesson,"evidence":lesson.evidence,"path":lesson.rel_path,"files":lesson.meta.files,
                    "triggers":lesson.meta.triggers
                }));
            }
        }
    }
    results.truncate(limit);
    Ok(json!({"lessons":results}))
}

fn save(paths: &ServerPaths, arguments: &Value) -> Result<Value> {
    let title = required_string(arguments, "title")?;
    let outcome = required_string(arguments, "outcome")?;
    let cause = required_string(arguments, "cause")?;
    let lesson = required_string(arguments, "lesson")?;
    let evidence = optional_string(arguments, "evidence")?.unwrap_or_default();
    let source = optional_string(arguments, "source")?;
    let triggers = string_array(arguments, "triggers")?;
    let files = string_array(arguments, "files")?;
    let scope = optional_string(arguments, "scope")?.unwrap_or_else(|| {
        if paths.project_dir.is_some() { "project".to_owned() } else { "user".to_owned() }
    });
    if let Some(source) = source.as_deref() {
        for (existing_scope, store) in stores(paths)? {
            if let Some(existing) = store.find_source(source)? {
                return Ok(json!({
                    "success":true,"created":false,"id":existing.meta.id,"path":existing.rel_path,
                    "scope":existing_scope
                }));
            }
        }
    }
    let target = match scope.as_str() {
        "project" if paths.project_dir.is_some() => (paths.project_dir.as_ref().unwrap(), "project"),
        "project" => anyhow::bail!("No project directory is configured"),
        "user" => (&paths.user_dir, "user"),
        _ => anyhow::bail!("scope must be project or user"),
    };
    let mut store = KiokuStore::open(target.0)?;
    let input = NewLesson {
        title: &title, outcome: &outcome, cause: &cause, lesson: &lesson, evidence: &evidence,
        triggers: &triggers, files: &files, scope: target.1,
    };
    let (saved, created) = if let Some(source) = source {
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        store.save_unique(&source, &now, input)?
    } else {
        (store.save(input)?, true)
    };
    Ok(json!({"success":true,"created":created,"id":saved.meta.id,"path":saved.rel_path,"scope":target.1}))
}

fn invalidate(paths: &ServerPaths, arguments: &Value) -> Result<Value> {
    let id = required_string(arguments, "id")?;
    let reason = required_string(arguments, "reason")?;
    let replaced_by = optional_string(arguments, "replaced_by")?;
    for (scope, mut store) in stores(paths)? {
        if store.invalidate(&id, &reason, replaced_by.as_deref())? {
            return Ok(json!({"success":true,"id":id,"scope":scope,"archived":true}));
        }
    }
    Ok(json!({"success":false,"id":id,"message":"Lesson not found"}))
}

fn required_string(arguments: &Value, key: &str) -> Result<String> {
    optional_string(arguments, key)?.filter(|value| !value.trim().is_empty())
        .with_context(|| format!("{key} is required"))
}

fn optional_string(arguments: &Value, key: &str) -> Result<Option<String>> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.trim().to_owned())),
        Some(_) => Err(anyhow!("{key} must be a string")),
    }
}

fn string_array(arguments: &Value, key: &str) -> Result<Vec<String>> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(values)) => values.iter().map(|value| value.as_str().map(str::to_owned).ok_or_else(|| anyhow!("{key} must contain strings"))).collect(),
        Some(_) => Err(anyhow!("{key} must be an array of strings")),
    }
}

fn bounded(arguments: &Value, key: &str, default: usize, maximum: usize) -> usize {
    arguments.get(key).and_then(Value::as_u64).map(|value| value as usize).unwrap_or(default).clamp(1, maximum)
}

fn write_json(writer: &mut impl Write, value: &Value) -> Result<()> {
    serde_json::to_writer(&mut *writer, value)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

pub fn import_legacy_database(database: &Path, target_dir: &Path) -> Result<usize> {
    let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let canonical_database = database.canonicalize()?.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    let canonical_database = canonical_database.to_lowercase();
    let database_namespace = blake3::hash(canonical_database.as_bytes()).to_hex();
    let table_exists: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='observations'",
        [], |row| row.get(0)
    )?;
    if table_exists == 0 {
        return Err(anyhow!("observations table not found in {}", database.display()));
    }
    let columns: HashSet<String> = {
        let mut statement = connection.prepare("PRAGMA table_info(observations)")?;
        statement.query_map([], |row| row.get::<_, String>(1))?.collect::<std::result::Result<_, _>>()?
    };
    let select = ["id", "title", "subtitle", "narrative", "text", "facts", "project", "created_at_epoch"]
        .iter().filter(|column| columns.contains(**column)).copied().collect::<Vec<_>>();
    if !select.contains(&"id") {
        return Err(anyhow!("observations.id column not found"));
    }
    let invalidated: HashSet<i64> = if connection.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='invalidated_observations'",
        [], |row| row.get::<_, i64>(0),
    )? > 0 {
        let mut statement = connection.prepare("SELECT observation_id FROM invalidated_observations")?;
        statement.query_map([], |row| row.get(0))?.collect::<std::result::Result<_, _>>()?
    } else {
        HashSet::new()
    };
    let sql = format!("SELECT {} FROM observations ORDER BY id", select.join(","));
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map([], |row| {
        let get = |name: &str| -> String {
            let index = select.iter().position(|column| *column == name);
            index.and_then(|index| row.get::<_, Option<String>>(index).ok().flatten()).unwrap_or_default()
        };
        let id: i64 = row.get(select.iter().position(|column| *column == "id").unwrap())?;
        let created_at_epoch = select.iter().position(|column| *column == "created_at_epoch")
            .and_then(|index| row.get::<_, Option<i64>>(index).ok().flatten());
        Ok((id, get("title"), get("subtitle"), get("narrative"), get("text"), get("facts"), get("project"), created_at_epoch))
    })?;
    let mut store = KiokuStore::open(target_dir)?;
    let mut imported = 0;
    for row in rows {
        let (id, title, subtitle, narrative, text, facts, project, created_at_epoch) = row?;
        if invalidated.contains(&id) {
            continue;
        }
        let cause = if !narrative.trim().is_empty() { narrative } else { subtitle };
        let lesson = if !text.trim().is_empty() { text } else if !facts.trim().is_empty() { facts } else { cause.clone() };
        let title = if title.trim().is_empty() { format!("Imported observation {id}") } else { title };
        let triggers = if project.trim().is_empty() { Vec::new() } else { vec![project.clone()] };
        let created_at = created_at_epoch
            .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
            .map(|value| value.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .unwrap_or_else(|| chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        if store.save_unique(
            &format!("legacy-observation:{}:{id}", &database_namespace[..12]),
            &created_at,
            NewLesson {
                title: &title, outcome: "mixed", cause: &cause, lesson: &lesson, evidence: "",
                triggers: &triggers, files: &[], scope: "user",
            },
        )?.1 {
            imported += 1;
        }
    }
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_the_v1_protocol() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ServerPaths { project_dir: Some(temp.path().join("project/.kioku")), user_dir: temp.path().join("user/.kioku") };
        let response = handle_request(&paths, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap().unwrap();
        assert_eq!(response["result"]["serverInfo"]["name"], "kioku-core");
    }

    #[test]
    fn exposes_four_tools_only() {
        let tools = tools_list()["tools"].as_array().unwrap().clone();
        assert_eq!(tools.len(), 4);
        assert_eq!(tools[0]["name"], "search_lessons");
    }

    #[test]
    fn save_lesson_deduplicates_by_source() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ServerPaths { project_dir: Some(temp.path().join("project/.kioku")), user_dir: temp.path().join("user/.kioku") };
        let request = json!({
            "jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"save_lesson","arguments":{
                "title":"package fix","outcome":"failure","cause":"missing flag","lesson":"pass flag",
                "evidence":"- Command: package (Exit 1 -> 0)","source":"terminal:package-fix"
            }}
        });
        let first = handle_request(&paths, request.clone()).unwrap().unwrap();
        let mut second_request = request.clone();
        second_request["params"]["arguments"]["scope"] = json!("user");
        let second = handle_request(&paths, second_request).unwrap().unwrap();
        let first_body: Value = serde_json::from_str(first["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        let second_body: Value = serde_json::from_str(second["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(first_body["created"], true);
        assert_eq!(second_body["created"], false);
        assert_eq!(first_body["id"], second_body["id"]);
    }

    #[test]
    fn imports_same_observation_id_from_distinct_databases() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join(".kioku");
        for (name, title) in [("first.db", "First source"), ("second.db", "Second source")] {
            let database = temp.path().join(name);
            Connection::open(&database).unwrap().execute_batch(&format!(r#"
                CREATE TABLE observations (
                    id INTEGER PRIMARY KEY, title TEXT, subtitle TEXT, narrative TEXT,
                    text TEXT, facts TEXT, project TEXT, created_at_epoch INTEGER
                );
                INSERT INTO observations VALUES (
                    7, '{title}', '', 'cause', 'lesson', '[]', 'demo', 1700000000000
                );
            "#)).unwrap();
            assert_eq!(import_legacy_database(&database, &target).unwrap(), 1);
        }
        let mut store = KiokuStore::open(&target).unwrap();
        store.sync().unwrap();
        assert_eq!(store.list_active().len(), 2);
    }

    #[test]
    fn imports_legacy_sqlite_as_user_markdown_without_modifying_source() {
        let temp = tempfile::tempdir().unwrap();
        let database = temp.path().join("claude-mem.db");
        let connection = Connection::open(&database).unwrap();
        connection.execute_batch(r#"
            CREATE TABLE observations (
                id INTEGER PRIMARY KEY,
                title TEXT,
                subtitle TEXT,
                narrative TEXT,
                text TEXT,
                facts TEXT,
                project TEXT,
                created_at_epoch INTEGER
            );
            INSERT INTO observations VALUES (
                7, 'Legacy packaging fix', 'subtitle', 'Missing flag',
                'Use --no-dependencies', '[]', 'demo', 1700000000000
            );
            INSERT INTO observations VALUES (
                8, 'Retired lesson', 'subtitle', 'Old cause',
                'Old lesson', '[]', 'demo', 1700000001000
            );
            CREATE TABLE invalidated_observations (
                observation_id INTEGER PRIMARY KEY,
                reason TEXT,
                replaced_by INTEGER,
                created_at_epoch INTEGER
            );
            INSERT INTO invalidated_observations VALUES (8, 'replaced', NULL, 1700000002000);
        "#).unwrap();
        drop(connection);
        let target = temp.path().join(".kioku");
        assert_eq!(import_legacy_database(&database, &target).unwrap(), 1);
        assert_eq!(import_legacy_database(&database, &target).unwrap(), 0);
        let mut store = KiokuStore::open(&target).unwrap();
        store.sync().unwrap();
        let lessons = store.list_active();
        assert_eq!(lessons.len(), 1);
        assert_eq!(lessons[0].title, "Legacy packaging fix");
        assert_eq!(lessons[0].lesson, "Use --no-dependencies");
        assert!(lessons[0].meta.source.as_deref().is_some_and(|value| value.starts_with("legacy-observation:") && value.ends_with(":7")));
        assert_eq!(lessons[0].meta.created_at, "2023-11-14T22:13:20Z");
        assert!(store.invalidate(&lessons[0].meta.id, "test archive", None).unwrap());
        assert_eq!(import_legacy_database(&database, &target).unwrap(), 0);
        let flags = Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(flags.query_row("SELECT count(*) FROM observations", [], |row| row.get::<_, i64>(0)).unwrap(), 2);
    }
}
