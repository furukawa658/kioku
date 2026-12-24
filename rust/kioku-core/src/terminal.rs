use std::io::Read;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::markdown::NewLesson;
use crate::store::KiokuStore;

const IGNORED_COMMANDS: &[&str] = &[
    "cd",
    "ls",
    "dir",
    "pwd",
    "clear",
    "cls",
    "exit",
    "echo",
    "cat",
    "type",
    "git status",
    "git diff",
    "git log",
];
const ERROR_TERMS: &[&str] = &[
    "error",
    "failed",
    "exception",
    "cannot",
    "could not",
    "not found",
    "undefined",
    "refused",
    "失敗",
    "エラー",
    "例外",
];
const SECRET_WORDS: &[&str] = &[
    "password",
    "passwd",
    "token",
    "secret",
    "api_key",
    "api-key",
    "authorization",
    "client_secret",
    "client-secret",
    "access_key",
    "access-key",
    "credential",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalEventInput {
    pub command_line: String,
    pub exit_code: i32,
    #[serde(default)]
    pub output: String,
    #[serde(default = "full_confidence")]
    pub confidence: i32,
    #[serde(default)]
    pub cwd: String,
}

fn full_confidence() -> i32 {
    2
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalEvent {
    pub capture: bool,
    pub key: String,
    pub command_line: String,
    pub base: String,
    pub error_line: String,
    pub exit_code: i32,
    pub cwd: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalLessonInput {
    pub failure: TerminalEvent,
    pub success: TerminalEvent,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalLesson {
    pub title: String,
    pub cause: String,
    pub lesson: String,
    pub evidence: String,
    pub source: String,
    pub triggers: Vec<String>,
    pub files: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SeedReport {
    pub seeded: usize,
    pub skipped: usize,
}

pub fn read_json<T: for<'de> Deserialize<'de>>() -> Result<T> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    Ok(serde_json::from_str(&input)?)
}

pub fn analyze_event(input: TerminalEventInput) -> TerminalEvent {
    let command_line = short_text(&input.command_line, 500);
    let base = command_base(&command_line);
    let capture = input.confidence != 0
        && !command_line.trim().is_empty()
        && !input.cwd.trim().is_empty()
        && !base.is_empty()
        && !IGNORED_COMMANDS.contains(&normalize_command(&base).as_str())
        && !is_sensitive(&command_line);
    TerminalEvent {
        capture,
        key: format!("{}\0{}", input.cwd, normalize_command(&command_line)),
        command_line,
        base,
        error_line: if capture {
            extract_error_line(&input.output)
        } else {
            String::new()
        },
        exit_code: input.exit_code,
        cwd: input.cwd,
    }
}

pub fn prepare_lesson(input: TerminalLessonInput) -> TerminalLesson {
    let context = git_context(Path::new(&input.failure.cwd)).unwrap_or_default();
    let failed_base = input.failure.base.clone();
    let success_base = input.success.base.clone();
    let command_name = if failed_base.is_empty() {
        "Terminal command"
    } else {
        failed_base.as_str()
    };
    let title = format!("{command_name} recovered after failure");
    let detail = if input.failure.error_line.is_empty() {
        String::new()
    } else {
        format!(" The last error contained: {}", input.failure.error_line)
    };
    let cause = if context.changed_files.is_empty() {
        format!(
            "A previous run of `{failed_base}` exited with code {} and the later run succeeded.{detail}",
            input.failure.exit_code,
        )
    } else {
        format!(
            "`{failed_base}` exited with code {}. A later run succeeded after changes to: {}.{detail}",
            input.failure.exit_code,
            context
                .changed_files
                .iter()
                .take(5)
                .map(|file| format!("`{file}`"))
                .collect::<Vec<_>>()
                .join(", "),
        )
    };
    let lesson = if context.changed_files.is_empty() {
        format!(
            "When `{failed_base}` fails, inspect the reported error and verify the workspace fix before rerunning the same command."
        )
    } else {
        let affected = context
            .changed_files
            .iter()
            .take(5)
            .map(|file| format!("`{file}`"))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "For the same failure in `{failed_base}`, inspect the related changes in {affected} before rerunning `{success_base}`."
        )
    };
    let mut evidence = vec![
        format!(
            "- Failed command: `{}` (exit {})",
            input.failure.command_line, input.failure.exit_code
        ),
        format!(
            "- Resolved command: `{}` (exit 0)",
            input.success.command_line
        ),
    ];
    if !context.changed_files.is_empty() {
        evidence.push(format!(
            "- Modified files: {}",
            context
                .changed_files
                .iter()
                .map(|file| format!("`{file}`"))
                .collect::<Vec<_>>()
                .join(", "),
        ));
    }
    if !context.diff_snippet.is_empty() {
        evidence.push(String::new());
        evidence.push("```diff".to_owned());
        evidence.push(context.diff_snippet);
        evidence.push("```".to_owned());
    }
    let source_value = [
        input.failure.cwd.as_str(),
        normalize_command(&failed_base).as_str(),
        input.failure.error_line.trim(),
    ]
    .into_iter()
    .collect::<Vec<_>>()
    .join("\0");
    let source = format!(
        "terminal:{}",
        blake3::hash(source_value.as_bytes()).to_hex()
    );
    let mut triggers = vec![failed_base];
    if !input.failure.error_line.is_empty() {
        triggers.push(input.failure.error_line.clone());
    }
    TerminalLesson {
        title: short_text(&title, 120),
        cause: short_text(&cause, 700),
        lesson: short_text(&lesson, 700),
        evidence: evidence.join("\n"),
        source,
        triggers,
        files: context.changed_files,
    }
}

pub fn seed_git(workspace_dir: &Path, target_dir: &Path) -> Result<SeedReport> {
    let output = Command::new("git")
        .args(["log", "--no-merges", "-n", "80", "--format=%H%x1f%s%x1e"])
        .current_dir(workspace_dir)
        .output()
        .with_context(|| format!("cannot read Git history from {}", workspace_dir.display()))?;
    if !output.status.success() {
        return Ok(SeedReport {
            seeded: 0,
            skipped: 0,
        });
    }
    let records = String::from_utf8_lossy(&output.stdout);
    let commits = records
        .split('\u{1e}')
        .filter_map(|record| {
            let (sha, subject) = record.trim().split_once('\u{1f}')?;
            let subject = subject.trim();
            (sha.len() == 40
                && sha.chars().all(|ch| ch.is_ascii_hexdigit())
                && is_fix_commit(subject))
            .then(|| (sha.to_owned(), subject.to_owned()))
        })
        .take(10)
        .collect::<Vec<_>>();
    let mut store = KiokuStore::open(target_dir)?;
    let mut seeded = 0;
    let mut skipped = 0;
    for (sha, subject) in commits {
        let show = Command::new("git")
            .args(["show", "--format=", "--name-only", &sha])
            .current_dir(workspace_dir)
            .output();
        let Ok(show) = show else {
            skipped += 1;
            continue;
        };
        if !show.status.success() {
            skipped += 1;
            continue;
        }
        let files = relevant_git_files(&String::from_utf8_lossy(&show.stdout));
        if files.is_empty() || files.len() > 20 {
            skipped += 1;
            continue;
        }
        let message = Command::new("git")
            .args(["show", "-s", "--format=%B", &sha])
            .current_dir(workspace_dir)
            .output();
        let Ok(message) = message else {
            skipped += 1;
            continue;
        };
        if !message.status.success() {
            skipped += 1;
            continue;
        }
        let body = String::from_utf8_lossy(&message.stdout)
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if body.chars().count() < 40 {
            skipped += 1;
            continue;
        }
        let affected = files
            .iter()
            .map(|file| format!("`{file}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let evidence = std::iter::once(format!("- Commit: {sha}"))
            .chain([format!("- Modified files: {}", files.join(", "))])
            .collect::<Vec<_>>()
            .join("\n");
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let input = NewLesson {
            title: &subject,
            outcome: "success",
            cause: &short_text(&body, 1400),
            lesson: &format!(
                "When the same issue occurs near {affected}, inspect commit {sha} and apply its documented safeguards: {body}"
            ),
            evidence: &evidence,
            triggers: &[&subject, &files.join(" ")][..]
                .iter()
                .flat_map(|value| value.split_ascii_whitespace())
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            files: &files,
            scope: "project",
        };
        let (_, created) = store.save_unique(&format!("git-commit:{sha}"), &now, input)?;
        seeded += usize::from(created);
    }
    Ok(SeedReport { seeded, skipped })
}

#[derive(Default)]
struct GitContext {
    changed_files: Vec<String>,
    diff_snippet: String,
}

fn git_context(cwd: &Path) -> Result<GitContext> {
    let status = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .output()?;
    if !status.status.success() {
        anyhow::bail!("git status failed");
    }
    let changed_files = String::from_utf8_lossy(&status.stdout)
        .lines()
        .filter(|line| line.chars().count() > 3)
        .filter_map(|line| line.get(3..))
        .map(str::trim)
        .map(|line| line.trim_matches('"').replace('\\', "/"))
        .filter(|file| !file.starts_with(".kioku/"))
        .take(100)
        .collect();
    let diff = Command::new("git")
        .args(["diff", "--unified=2"])
        .current_dir(cwd)
        .output()?;
    let diff = String::from_utf8_lossy(&diff.stdout).to_string();
    let diff_snippet = if is_sensitive(&diff) {
        String::new()
    } else {
        short_bytes(&diff, 4000)
    };
    Ok(GitContext {
        changed_files,
        diff_snippet,
    })
}

fn command_base(command_line: &str) -> String {
    let tokens = command_tokens(command_line);
    let Some(first) = tokens.first() else {
        return String::new();
    };
    let executable = first
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or(first)
        .trim_end_matches(".exe")
        .to_ascii_lowercase();
    if ["npm", "pnpm", "yarn", "bun"].contains(&executable.as_str()) {
        let count = if executable == "yarn" { 2 } else { 3 };
        let mut selected = tokens.iter().take(count).cloned().collect::<Vec<_>>();
        if let Some(first) = selected.first_mut() {
            *first = executable;
        }
        return selected.join(" ");
    }
    if ["dotnet", "cargo", "git", "go", "pytest", "python", "node"].contains(&executable.as_str()) {
        return tokens
            .get(1)
            .map(|next| format!("{executable} {next}"))
            .unwrap_or(executable);
    }
    executable
}

fn command_tokens(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    for ch in value.chars() {
        if quote == Some(ch) {
            quote = None;
        } else if matches!(ch, '\'' | '"') && quote.is_none() {
            quote = Some(ch);
        } else if ch.is_whitespace() && quote.is_none() {
            if !token.is_empty() {
                tokens.push(std::mem::take(&mut token));
            }
        } else {
            token.push(ch);
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    tokens
}

fn normalize_command(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn extract_error_line(output: &str) -> String {
    strip_ansi(output)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rev()
        .find(|line| {
            ERROR_TERMS.iter().any(|term| {
                line.to_ascii_lowercase()
                    .contains(&term.to_ascii_lowercase())
            }) && !is_sensitive(line)
        })
        .map(|line| short_text(line, 300))
        .unwrap_or_default()
}

fn strip_ansi(value: &str) -> String {
    let mut result = String::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.next_if_eq(&'[').is_some() {
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            } else if chars.next_if_eq(&']').is_some() {
                while let Some(next) = chars.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' && chars.next_if_eq(&'\\').is_some() {
                        break;
                    }
                }
            }
            continue;
        }
        result.push(ch);
    }
    result
}

fn is_sensitive(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    if lower.contains("eyj") && lower.matches('.').count() >= 2 {
        return true;
    }
    if let Some(index) = lower.find("://") {
        let before_at = &lower[index + 3..];
        if let (Some(colon), Some(at)) = (before_at.find(':'), before_at.find('@'))
            && colon < at
        {
            return true;
        }
    }
    SECRET_WORDS.iter().any(|word| {
        lower.contains(word)
            && lower[word_start(&lower, word)..]
                .chars()
                .skip(word.len())
                .any(|ch| matches!(ch, '=' | ':' | ' ' | '\t'))
    })
}

fn word_start(value: &str, word: &str) -> usize {
    value.find(word).unwrap_or(0)
}

fn relevant_git_files(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| line.replace('\\', "/"))
        .filter(|file| {
            let lower = file.to_ascii_lowercase();
            !lower.starts_with(".kioku/")
                && !lower.starts_with(".fixstash/")
                && !lower.starts_with(".vscode/")
                && !lower.starts_with("target/")
                && !lower.starts_with("node_modules/")
                && !lower.starts_with("dist/")
                && !lower.starts_with("coverage/")
        })
        .take(100)
        .collect()
}

fn is_fix_commit(subject: &str) -> bool {
    let lower = subject.to_ascii_lowercase();
    [
        "fix",
        "fixed",
        "bug",
        "revert",
        "hotfix",
        "修正",
        "不具合",
        "障害",
    ]
    .iter()
    .any(|term| contains_word(&lower, term))
}

fn contains_word(value: &str, needle: &str) -> bool {
    if !needle.is_ascii() {
        return value.contains(needle);
    }
    value
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .any(|word| word == needle)
}

fn short_text(value: &str, limit: usize) -> String {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    short_bytes(&normalized, limit)
}

fn short_bytes(value: &str, limit: usize) -> String {
    let characters = value.chars().collect::<Vec<_>>();
    if characters.len() <= limit {
        value.to_owned()
    } else {
        format!(
            "{}…",
            characters[..limit.saturating_sub(1)]
                .iter()
                .collect::<String>()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_bases_preserve_the_build_task() {
        assert_eq!(command_base("npm run build -- --watch"), "npm run build");
        assert_eq!(
            command_base("dotnet test ./Demo.Tests --no-restore"),
            "dotnet test"
        );
        assert_eq!(
            command_base(r"C:\Tools\cargo.exe check --all"),
            "cargo check"
        );
    }

    #[test]
    fn extracts_last_safe_error_line() {
        assert_eq!(
            extract_error_line(
                "normal\r\nerror: token=abc123\r\nError: Cannot find module typescript"
            ),
            "Error: Cannot find module typescript"
        );
    }

    #[test]
    fn strips_terminal_operating_system_controls_from_errors() {
        assert_eq!(
            extract_error_line("\u{1b}]0;C:\\repo\u{7}Error: unresolved import"),
            "Error: unresolved import"
        );
    }

    #[test]
    fn rejects_sensitive_commands() {
        assert!(is_sensitive(
            "curl --token deadbeef https://localhost.invalid"
        ));
        assert!(is_sensitive("OPENAI_API_KEY=deadbeef npm test"));
        assert!(!is_sensitive("npm run test"));
    }

    #[test]
    fn routine_commands_are_not_captured() {
        let event = analyze_event(TerminalEventInput {
            command_line: "git status".to_owned(),
            exit_code: 1,
            output: "failed".to_owned(),
            confidence: 2,
            cwd: "/work".to_owned(),
        });
        assert!(!event.capture);
    }

    #[test]
    fn git_seed_files_exclude_fixstash_memory_and_generated_noise() {
        assert_eq!(
            relevant_git_files(
                ".kioku/lessons/old.md\n.vscode/mcp.json\nsrc/main.rs\ntarget/debug/app.exe\n",
            ),
            vec!["src/main.rs".to_owned()]
        );
    }

    #[test]
    fn fix_commit_filter_is_bounded_and_multilingual() {
        assert!(is_fix_commit("fix(core): preserve source"));
        assert!(is_fix_commit("修正: 記録漏れ"));
        assert!(!is_fix_commit("feat: add screen"));
    }
}
