use std::collections::HashSet;

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LessonMeta {
    pub id: String,
    #[serde(default = "project_scope")]
    pub scope: String,
    #[serde(default = "active_status")]
    pub status: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub concepts: Vec<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub superseded_by: Option<String>,
    #[serde(default)]
    pub invalidation_reason: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

fn project_scope() -> String {
    "project".to_owned()
}

fn active_status() -> String {
    "active".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedLesson {
    pub meta: LessonMeta,
    pub rel_path: String,
    pub title: String,
    pub cause: String,
    pub lesson: String,
    pub evidence: String,
    pub raw_body: String,
}

#[derive(Debug, Clone)]
pub struct NewLesson<'a> {
    pub title: &'a str,
    pub outcome: &'a str,
    pub cause: &'a str,
    pub lesson: &'a str,
    pub evidence: &'a str,
    pub triggers: &'a [String],
    pub files: &'a [String],
    pub scope: &'a str,
}

pub fn render_lesson(input: &NewLesson<'_>, id: &str, created_at: &str) -> Result<String> {
    let mut concepts = HashSet::new();
    concepts.insert("lesson".to_owned());
    let meta = LessonMeta {
        id: id.to_owned(),
        scope: input.scope.to_owned(),
        status: "active".to_owned(),
        outcome: normalize_outcome(input.outcome).to_owned(),
        concepts: concepts.into_iter().collect(),
        triggers: input
            .triggers
            .iter()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .collect(),
        files: input
            .files
            .iter()
            .map(|value| value.replace('\\', "/"))
            .filter(|value| !value.is_empty())
            .collect(),
        created_at: created_at.to_owned(),
        updated_at: created_at.to_owned(),
        superseded_by: None,
        invalidation_reason: None,
        source: None,
    };
    render_existing(
        &meta,
        input.title,
        input.cause,
        input.lesson,
        input.evidence,
    )
}

pub fn render_existing(
    meta: &LessonMeta,
    title: &str,
    cause: &str,
    lesson: &str,
    evidence: &str,
) -> Result<String> {
    let title = title.trim();
    let cause = cause.trim();
    let lesson = lesson.trim();
    let evidence = evidence.trim();
    if title.is_empty() || cause.is_empty() || lesson.is_empty() {
        return Err(anyhow!("title, cause, and lesson are required"));
    }
    let yaml = serde_yaml::to_string(meta).context("cannot serialize lesson frontmatter")?;
    let evidence_section = if evidence.is_empty() {
        String::new()
    } else {
        format!("\n\n## Evidence (根拠)\n{evidence}")
    };
    Ok(format!(
        "---\n{}---\n\n# {}\n\n## Cause (原因)\n{}\n\n## Lesson (教訓)\n{}{}\n",
        yaml,
        title.replace('\n', " "),
        cause,
        lesson,
        evidence_section
    ))
}

pub fn parse_lesson(rel_path: &str, content: &str) -> Result<ParsedLesson> {
    let normalized = content.replace("\r\n", "\n");
    let rest = normalized
        .trim_start()
        .strip_prefix("---\n")
        .with_context(|| format!("missing YAML frontmatter in {rel_path}"))?;
    let (yaml, body) = rest
        .split_once("\n---\n")
        .with_context(|| format!("unclosed YAML frontmatter in {rel_path}"))?;
    let meta: LessonMeta = serde_yaml::from_str(yaml)
        .with_context(|| format!("invalid YAML frontmatter in {rel_path}"))?;
    if meta.id.trim().is_empty() {
        return Err(anyhow!("missing lesson id in {rel_path}"));
    }
    let (title, cause, lesson, evidence) = extract_sections(body);
    if title.is_empty() || lesson.is_empty() {
        return Err(anyhow!("missing title or lesson section in {rel_path}"));
    }
    Ok(ParsedLesson {
        meta,
        rel_path: rel_path.replace('\\', "/"),
        title,
        cause,
        lesson,
        evidence,
        raw_body: body.trim().to_owned(),
    })
}

fn extract_sections(body: &str) -> (String, String, String, String) {
    #[derive(Clone, Copy, PartialEq)]
    enum Section {
        None,
        Cause,
        Lesson,
        Evidence,
        Other,
    }

    let mut title = String::new();
    let mut cause = String::new();
    let mut lesson = String::new();
    let mut evidence = String::new();
    let mut section = Section::None;
    for line in body.lines() {
        let trimmed = line.trim();
        if title.is_empty() && trimmed.starts_with("# ") {
            title = trimmed[2..].trim().to_owned();
            continue;
        }
        if let Some(stripped) = trimmed.strip_prefix("## ") {
            let heading = stripped.to_lowercase();
            section = if heading.contains("cause") || heading.contains("原因") {
                Section::Cause
            } else if heading.contains("lesson") || heading.contains("教訓") {
                Section::Lesson
            } else if heading.contains("evidence") || heading.contains("根拠") {
                Section::Evidence
            } else {
                Section::Other
            };
            continue;
        }
        let target = match section {
            Section::Cause => Some(&mut cause),
            Section::Lesson => Some(&mut lesson),
            Section::Evidence => Some(&mut evidence),
            _ => None,
        };
        if let Some(target) = target {
            if !target.is_empty() {
                target.push('\n');
            }
            target.push_str(line);
        }
    }
    (
        title,
        cause.trim().to_owned(),
        lesson.trim().to_owned(),
        evidence.trim().to_owned(),
    )
}

pub fn normalize_outcome(value: &str) -> &str {
    match value.trim().to_ascii_lowercase().as_str() {
        "success" => "success",
        "mixed" => "mixed",
        _ => "failure",
    }
}

pub fn sanitize_slug(value: &str) -> String {
    let mut slug = String::new();
    let mut pending_dash = false;
    for ch in value.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(ch);
            pending_dash = false;
        } else {
            pending_dash = true;
        }
    }
    if slug.is_empty() {
        "lesson".to_owned()
    } else {
        slug.chars().take(48).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_and_parses_bilingual_lesson() {
        let input = NewLesson {
            title: "Fix EF Core lock / ロック解消",
            outcome: "failure",
            cause: "SQLite returned database is locked.",
            lesson: "再試行前に接続を閉じる。",
            evidence: "- Command: cargo test (Exit 1 -> 0)",
            triggers: &["database is locked".to_owned(), "EF Core".to_owned()],
            files: &["src\\Db\\Context.cs".to_owned()],
            scope: "project",
        };
        let rendered =
            render_lesson(&input, "01ABCDEF1234567890ABCDEFG", "2026-11-29T12:00:00Z").unwrap();
        let parsed = parse_lesson("sample.md", &rendered).unwrap();
        assert_eq!(parsed.title, input.title);
        assert_eq!(parsed.cause, input.cause);
        assert_eq!(parsed.lesson, input.lesson);
        assert_eq!(parsed.evidence, input.evidence);
        assert_eq!(parsed.meta.files, ["src/Db/Context.cs"]);
        assert_eq!(parsed.meta.concepts, ["lesson"]);
    }

    #[test]
    fn rejects_incomplete_lessons() {
        let error = parse_lesson(
            "bad.md",
            "---\nid: x\ncreated_at: now\nupdated_at: now\n---\n\n# x\n",
        )
        .unwrap_err();
        assert!(error.to_string().contains("lesson"));
    }
}
