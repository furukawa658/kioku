use std::collections::HashSet;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

use crate::markdown::NewLesson;
use crate::store::KiokuStore;

pub struct ServerPaths {
    pub project_dir: Option<PathBuf>,
    pub user_dir: PathBuf,
}

pub fn serve(project_dir: Option<PathBuf>, user_dir: PathBuf) -> Result<()> {
    let paths = ServerPaths {
        project_dir,
        user_dir,
    };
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
                write_json(
                    &mut output,
                    &json!({
                        "jsonrpc":"2.0","id":null,
                        "error":{"code":-32700,"message":format!("Parse error: {error}")}
                    }),
                )?;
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
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name":"fixstash-core","version":env!("CARGO_PKG_VERSION")},
            "instructions":"Before changing files or retrying a failure, call match_context with active files and the failed command or error, then apply any relevant lesson. After a successful fix, call save_lesson only for verified, specific root causes and remedies with evidence. Always provide a stable source value so repeated saves are idempotent across project and user scopes. Memories are readable Markdown files under .kioku/lessons and ~/.kioku/lessons."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools_list()),
        "tools/call" => call_tool(paths, &params)
            .map_err(|error| json!({"code":-32603,"message":format!("{error:#}")})),
        _ => Err(json!({"code":-32601,"message":format!("Method not found: {method}")})),
    };
    Ok(Some(match result {
        Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
        Err(error) => json!({"jsonrpc":"2.0","id":id,"error":error}),
    }))
}

fn tools_list() -> Value {
    json!({"tools":[
        tool("search_lessons", "Search English and Japanese lessons with bilingual BM25 and CJK n-gram matching across project and user Markdown memories. Use this before planning risky work when no exact file or command context is available.", json!({
            "type":"object","properties":{
                "query":{"type":"string"},"concept":{"type":"string"},"limit":{"type":"integer","minimum":1,"maximum":50}
            },"required":["query"],"additionalProperties":false
        })),
        tool("match_context", "Deterministically match lessons by active files, failed commands, or error text. Call this before changing files and immediately after a command or diagnostic failure.", json!({
            "type":"object","properties":{
                "active_files":{"type":"array","items":{"type":"string"}},
                "failed_command":{"type":"string"},"error_snippet":{"type":"string"},
                "limit":{"type":"integer","minimum":1,"maximum":20}
            },"additionalProperties":false
        })),
        tool("save_lesson", "Save a durable lesson as readable Markdown only after a fix is verified. Provide a specific root cause, concrete remedy, evidence, source, triggers, and affected files; do not save generic retry advice.", json!({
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
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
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
            combined.push((
                score,
                json!({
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
                }),
            ));
        }
    }
    combined.sort_by(|left, right| {
        right
            .0
            .partial_cmp(&left.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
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
        if paths.project_dir.is_some() {
            "project".to_owned()
        } else {
            "user".to_owned()
        }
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
        "project" => (
            paths
                .project_dir
                .as_ref()
                .context("No project directory is configured")?,
            "project",
        ),
        "user" => (&paths.user_dir, "user"),
        _ => anyhow::bail!("scope must be project or user"),
    };
    let mut store = KiokuStore::open(target.0)?;
    let input = NewLesson {
        title: &title,
        outcome: &outcome,
        cause: &cause,
        lesson: &lesson,
        evidence: &evidence,
        triggers: &triggers,
        files: &files,
        scope: target.1,
    };
    let (saved, created) = if let Some(source) = source {
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        store.save_unique(&source, &now, input)?
    } else {
        (store.save(input)?, true)
    };
    Ok(
        json!({"success":true,"created":created,"id":saved.meta.id,"path":saved.rel_path,"scope":target.1}),
    )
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
    optional_string(arguments, key)?
        .filter(|value| !value.trim().is_empty())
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
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| anyhow!("{key} must contain strings"))
            })
            .collect(),
        Some(_) => Err(anyhow!("{key} must be an array of strings")),
    }
}

fn bounded(arguments: &Value, key: &str, default: usize, maximum: usize) -> usize {
    arguments
        .get(key)
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(default)
        .clamp(1, maximum)
}

fn write_json(writer: &mut impl Write, value: &Value) -> Result<()> {
    serde_json::to_writer(&mut *writer, value)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_the_v1_protocol() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ServerPaths {
            project_dir: Some(temp.path().join("project/.kioku")),
            user_dir: temp.path().join("user/.kioku"),
        };
        let response = handle_request(&paths, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap().unwrap();
        assert_eq!(response["result"]["serverInfo"]["name"], "fixstash-core");
        assert_eq!(response["result"]["serverInfo"]["version"], "1.2.2");
        let instructions = response["result"]["instructions"]
            .as_str()
            .unwrap()
            .to_ascii_lowercase();
        assert!(instructions.contains("before changing files"));
        assert!(instructions.contains("verified, specific"));
        assert!(instructions.contains("stable source value"));
    }

    #[test]
    fn exposes_four_tools_only() {
        let tools = tools_list()["tools"].as_array().unwrap().clone();
        assert_eq!(tools.len(), 4);
        assert_eq!(tools[0]["name"], "search_lessons");
        assert!(tools[1]["description"].as_str().unwrap().contains("before"));
        assert!(
            tools[2]["description"]
                .as_str()
                .unwrap()
                .contains("verified")
        );
    }

    #[test]
    fn save_lesson_deduplicates_by_source() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ServerPaths {
            project_dir: Some(temp.path().join("project/.kioku")),
            user_dir: temp.path().join("user/.kioku"),
        };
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
        let first_body: Value =
            serde_json::from_str(first["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        let second_body: Value =
            serde_json::from_str(second["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(first_body["created"], true);
        assert_eq!(second_body["created"], false);
        assert_eq!(first_body["id"], second_body["id"]);
    }

    #[test]
    fn save_lesson_returns_an_error_without_a_project_directory() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ServerPaths {
            project_dir: None,
            user_dir: temp.path().join("user/.kioku"),
        };
        let request = json!({
            "jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"save_lesson","arguments":{
                "title":"project fix","outcome":"failure","cause":"missing directory",
                "lesson":"configure a workspace","scope":"project"
            }}
        });
        let response = handle_request(&paths, request).unwrap().unwrap();
        assert_eq!(response["error"]["code"], -32603);
        assert!(
            response["error"]["message"]
                .as_str()
                .unwrap()
                .contains("No project directory is configured")
        );
    }
}
