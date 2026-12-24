use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use fs2::FileExt;
use globset::{GlobBuilder, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::markdown::{
    NewLesson, ParsedLesson, parse_lesson, render_existing, render_lesson, sanitize_slug,
};

const CACHE_VERSION: u32 = 1;

struct CacheLock {
    file: fs::File,
}

impl CacheLock {
    fn acquire(path: impl AsRef<Path>) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        for _ in 0..200 {
            if file.try_lock_exclusive().is_ok() {
                return Ok(Self { file });
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(anyhow!("timed out waiting for kioku file lock"))
    }
}

impl Drop for CacheLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FileState {
    hash: String,
    mtime_ns: u128,
    size: u64,
    lesson: ParsedLesson,
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheState {
    version: u32,
    files: HashMap<String, FileState>,
}

impl Default for CacheState {
    fn default() -> Self {
        Self {
            version: CACHE_VERSION,
            files: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SyncReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub reused: usize,
}

pub struct KiokuStore {
    root: PathBuf,
    cache: CacheState,
}

impl KiokuStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(root.join("lessons"))?;
        fs::create_dir_all(root.join("archive"))?;
        fs::create_dir_all(root.join(".cache"))?;
        let gitignore = root.join(".gitignore");
        if !gitignore.exists() {
            fs::write(gitignore, ".cache/\n")?;
        }
        let cache_path = root.join(".cache").join("index.json");
        let cache = fs::read(&cache_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(|cache: &CacheState| cache.version == CACHE_VERSION)
            .unwrap_or_default();
        Ok(Self { root, cache })
    }

    pub fn sync(&mut self) -> Result<SyncReport> {
        let cache_dir = self.root.join(".cache");
        let _lock = CacheLock::acquire(cache_dir.join("index.lock"))?;
        self.cache = fs::read(cache_dir.join("index.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(|cache: &CacheState| cache.version == CACHE_VERSION)
            .unwrap_or_default();
        let lessons_dir = self.root.join("lessons");
        let mut next = HashMap::new();
        let mut report = SyncReport::default();
        let mut seen = HashSet::new();

        for entry in WalkDir::new(&lessons_dir)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if !entry.file_type().is_file()
                || path.extension().and_then(|value| value.to_str()) != Some("md")
            {
                continue;
            }
            let rel_path = path
                .strip_prefix(&lessons_dir)?
                .to_string_lossy()
                .replace('\\', "/");
            seen.insert(rel_path.clone());
            let metadata = entry.metadata()?;
            let mtime_ns = metadata
                .modified()?
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let size = metadata.len();
            if let Some(previous) = self.cache.files.get(&rel_path)
                && previous.mtime_ns == mtime_ns
                && previous.size == size
            {
                report.reused += 1;
                next.insert(rel_path, previous.clone());
                continue;
            }

            let bytes = fs::read(path)?;
            let hash = blake3::hash(&bytes).to_hex().to_string();
            if let Some(previous) = self.cache.files.get(&rel_path)
                && previous.hash == hash
            {
                report.reused += 1;
                let mut reused = previous.clone();
                reused.mtime_ns = mtime_ns;
                reused.size = size;
                next.insert(rel_path, reused);
                continue;
            }

            let text = String::from_utf8(bytes)
                .with_context(|| format!("lesson is not UTF-8: {}", path.display()))?;
            let lesson = parse_lesson(&rel_path, &text)
                .with_context(|| format!("cannot parse lesson: {}", path.display()))?;
            if lesson.meta.status == "active" {
                if self.cache.files.contains_key(&rel_path) {
                    report.updated += 1;
                } else {
                    report.added += 1;
                }
                next.insert(
                    rel_path,
                    FileState {
                        hash,
                        mtime_ns,
                        size,
                        lesson,
                    },
                );
            }
        }
        report.removed = self
            .cache
            .files
            .keys()
            .filter(|path| !seen.contains(*path))
            .count();
        self.cache.files = next;
        self.persist_cache_unlocked()?;
        Ok(report)
    }

    pub fn save(&mut self, input: NewLesson<'_>) -> Result<ParsedLesson> {
        if !is_recallable_content(input.cause, input.lesson) {
            anyhow::bail!("lesson must contain a specific cause and actionable remedy");
        }
        let timestamp = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let date = chrono::Utc::now().format("%Y%m%d").to_string();
        let id = ulid::Ulid::new().to_string();
        let rel_path = format!("{}-{}-{}.md", date, &id[..10], sanitize_slug(input.title));
        let content = render_lesson(&input, &id, &timestamp)?;
        fs::write(self.root.join("lessons").join(&rel_path), &content)?;
        self.sync()?;
        self.cache
            .files
            .get(&rel_path)
            .map(|state| state.lesson.clone())
            .ok_or_else(|| anyhow!("saved lesson was not indexed"))
    }

    pub fn save_unique(
        &mut self,
        source: &str,
        created_at: &str,
        input: NewLesson<'_>,
    ) -> Result<(ParsedLesson, bool)> {
        if !is_recallable_content(input.cause, input.lesson) {
            anyhow::bail!("lesson must contain a specific cause and actionable remedy");
        }
        let _source_lock = CacheLock::acquire(self.root.join(".cache").join("source.lock"))?;
        self.sync()?;
        if let Some(existing) = self.find_source(source)? {
            return Ok((existing, false));
        }
        let id = ulid::Ulid::new().to_string();
        let date = chrono::DateTime::parse_from_rfc3339(created_at)
            .unwrap_or_else(|_| chrono::Utc::now().into())
            .format("%Y%m%d")
            .to_string();
        let rel_path = format!("{}-{}-{}.md", date, &id[..10], sanitize_slug(input.title));
        let meta = crate::markdown::LessonMeta {
            id: id.clone(),
            scope: input.scope.to_owned(),
            status: "active".to_owned(),
            outcome: crate::markdown::normalize_outcome(input.outcome).to_owned(),
            concepts: vec!["lesson".to_owned()],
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
            source: Some(source.to_owned()),
        };
        fs::write(
            self.root.join("lessons").join(&rel_path),
            render_existing(
                &meta,
                input.title,
                input.cause,
                input.lesson,
                input.evidence,
            )?,
        )?;
        self.sync()?;
        let saved = self
            .cache
            .files
            .get(&rel_path)
            .map(|state| state.lesson.clone())
            .ok_or_else(|| anyhow!("saved lesson was not indexed"))?;
        Ok((saved, true))
    }

    pub fn find_source(&self, source: &str) -> Result<Option<ParsedLesson>> {
        if let Some(existing) = self
            .cache
            .files
            .values()
            .find(|state| state.lesson.meta.source.as_deref() == Some(source))
        {
            return Ok(Some(existing.lesson.clone()));
        }
        for entry in WalkDir::new(self.root.join("archive"))
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if !entry.file_type().is_file()
                || path.extension().and_then(|value| value.to_str()) != Some("md")
            {
                continue;
            }
            let text = fs::read_to_string(path)
                .with_context(|| format!("archive is not readable: {}", path.display()))?;
            let rel_path = path
                .strip_prefix(self.root.join("archive"))?
                .to_string_lossy()
                .replace('\\', "/");
            let archived = crate::markdown::parse_lesson(&rel_path, &text)?;
            if archived.meta.source.as_deref() == Some(source) {
                return Ok(Some(archived));
            }
        }
        Ok(None)
    }

    pub fn list_active(&self) -> Vec<ParsedLesson> {
        let mut lessons = self
            .cache
            .files
            .values()
            .filter(|state| is_recallable(&state.lesson))
            .map(|state| state.lesson.clone())
            .collect::<Vec<_>>();
        lessons.sort_by(|left, right| right.meta.created_at.cmp(&left.meta.created_at));
        lessons
    }

    pub fn match_context(
        &self,
        active_files: &[String],
        command: Option<&str>,
        error: Option<&str>,
    ) -> Result<Vec<ParsedLesson>> {
        let command = command.unwrap_or_default().to_lowercase();
        let error = error.unwrap_or_default().to_lowercase();
        let mut results = Vec::new();
        for lesson in self.list_active() {
            let file_match = if lesson.meta.files.is_empty() {
                false
            } else {
                let mut builder = GlobSetBuilder::new();
                for pattern in &lesson.meta.files {
                    let normalized = pattern.replace('\\', "/");
                    let case_insensitive = cfg!(any(target_os = "windows", target_os = "macos"));
                    if let Ok(glob) = GlobBuilder::new(&normalized)
                        .literal_separator(true)
                        .case_insensitive(case_insensitive)
                        .build()
                    {
                        builder.add(glob);
                    }
                }
                builder
                    .build()
                    .map(|globset| {
                        active_files.iter().any(|file| {
                            let normalized = file.replace('\\', "/");
                            lesson
                                .meta
                                .files
                                .iter()
                                .any(|pattern| pattern.replace('\\', "/") == normalized)
                                || globset.is_match(normalized)
                        })
                    })
                    .unwrap_or(false)
            };
            let trigger_match = lesson.meta.triggers.iter().any(|trigger| {
                let trigger = trigger.to_lowercase();
                !trigger.is_empty() && (command.contains(&trigger) || error.contains(&trigger))
            });
            if file_match || trigger_match {
                results.push(lesson);
            }
        }
        results.truncate(10);
        Ok(results)
    }

    pub fn search(
        &self,
        query: &str,
        concept: Option<&str>,
        limit: usize,
    ) -> Vec<(f32, ParsedLesson)> {
        rank_bm25(&self.list_active(), query, concept, limit)
    }

    pub fn invalidate(
        &mut self,
        id: &str,
        reason: &str,
        replaced_by: Option<&str>,
    ) -> Result<bool> {
        let Some((rel_path, state)) = self
            .cache
            .files
            .iter()
            .find(|(_, state)| state.lesson.meta.id == id)
            .map(|(path, state)| (path.clone(), state.clone()))
        else {
            return Ok(false);
        };
        let source = self.root.join("lessons").join(&rel_path);
        let destination = self.root.join("archive").join(&rel_path);
        let mut meta = state.lesson.meta.clone();
        meta.status = "invalidated".to_owned();
        meta.updated_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        meta.invalidation_reason = (!reason.trim().is_empty()).then(|| reason.trim().to_owned());
        meta.superseded_by = replaced_by.map(str::to_owned);
        let content = render_existing(
            &meta,
            &state.lesson.title,
            &state.lesson.cause,
            &state.lesson.lesson,
            &state.lesson.evidence,
        )?;
        fs::create_dir_all(destination.parent().context("archive path has no parent")?)?;
        fs::write(&source, content)?;
        fs::rename(&source, &destination)?;
        self.sync()?;
        Ok(true)
    }

    fn persist_cache_unlocked(&self) -> Result<()> {
        let cache_dir = self.root.join(".cache");
        let target = cache_dir.join("index.json");
        let temporary = cache_dir.join(format!(
            "index-{}-{}.json.tmp",
            std::process::id(),
            ulid::Ulid::new()
        ));
        let bytes = serde_json::to_vec(&self.cache)?;
        fs::write(&temporary, bytes)?;
        if target.exists() {
            fs::remove_file(&target)?;
        }
        fs::rename(&temporary, target)?;
        Ok(())
    }
}

fn is_recallable(lesson: &ParsedLesson) -> bool {
    is_recallable_content(&lesson.cause, &lesson.lesson)
}

fn is_recallable_content(cause: &str, lesson: &str) -> bool {
    let lesson_text = lesson.to_ascii_lowercase();
    let cause_text = cause.to_ascii_lowercase();
    let generic_terminal = lesson_text.contains("inspect the reported error")
        && lesson_text.contains("verify the workspace fix")
        && lesson_text.contains("rerunning the same command");
    let generic_git_seed = cause_text
        .contains("addressed a previously failing behavior in this repository")
        && lesson_text.contains("review this fix before repeating the same approach");
    !generic_terminal && !generic_git_seed
}

pub fn rank_bm25(
    docs: &[ParsedLesson],
    query: &str,
    concept: Option<&str>,
    limit: usize,
) -> Vec<(f32, ParsedLesson)> {
    let query_tokens = unique_tokens(query);
    if query_tokens.is_empty() {
        return Vec::new();
    }
    struct Stats<'a> {
        lesson: &'a ParsedLesson,
        tf: HashMap<String, f32>,
        len: f32,
    }
    let mut stats = Vec::new();
    let mut document_frequency = HashMap::new();
    let mut total_len = 0.0;
    for lesson in docs {
        if let Some(concept) = concept
            && !lesson
                .meta
                .concepts
                .iter()
                .any(|item| item.eq_ignore_ascii_case(concept))
        {
            continue;
        }
        let mut tf = HashMap::new();
        add_weighted(&mut tf, &lesson.title, 3.0);
        add_weighted(&mut tf, &lesson.meta.triggers.join(" "), 3.5);
        add_weighted(&mut tf, &lesson.meta.files.join(" "), 2.5);
        add_weighted(&mut tf, &lesson.lesson, 2.0);
        add_weighted(&mut tf, &lesson.cause, 1.5);
        let len = tf.values().sum::<f32>();
        total_len += len;
        for term in tf.keys() {
            *document_frequency.entry(term.clone()).or_insert(0usize) += 1;
        }
        stats.push(Stats { lesson, tf, len });
    }
    if stats.is_empty() {
        return Vec::new();
    }
    let document_count = stats.len() as f32;
    let average_len = (total_len / document_count).max(1.0);
    let mut ranked = Vec::new();
    for item in stats {
        let mut score = 0.0;
        for token in &query_tokens {
            if let Some(frequency) = item.tf.get(token) {
                let df = *document_frequency.get(token).unwrap_or(&0) as f32;
                let idf = (((document_count - df + 0.5) / (df + 0.5)) + 1.0).ln();
                let denominator = frequency + 1.2 * (0.25 + 0.75 * (item.len / average_len));
                score += idf * frequency * 2.2 / denominator;
            }
        }
        let lowered_query = query.to_lowercase();
        for trigger in &item.lesson.meta.triggers {
            let trigger = trigger.to_lowercase();
            if !trigger.is_empty()
                && (lowered_query.contains(&trigger) || trigger.contains(&lowered_query))
            {
                score += 4.0;
            }
        }
        if score > 0.0 {
            ranked.push((score, item.lesson.clone()));
        }
    }
    ranked.sort_by(|left, right| {
        right
            .0
            .partial_cmp(&left.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ranked.truncate(limit.clamp(1, 100));
    ranked
}

fn add_weighted(target: &mut HashMap<String, f32>, text: &str, weight: f32) {
    for token in tokenize(text) {
        *target.entry(token).or_insert(0.0) += weight;
    }
}

fn unique_tokens(text: &str) -> HashSet<String> {
    tokenize(text).into_iter().collect()
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut ascii = String::new();
    let mut cjk = Vec::new();
    for ch in text.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            flush_cjk(&mut cjk, &mut tokens);
            ascii.push(ch);
        } else if is_cjk(ch) {
            flush_ascii(&mut ascii, &mut tokens);
            cjk.push(ch);
        } else {
            flush_ascii(&mut ascii, &mut tokens);
            flush_cjk(&mut cjk, &mut tokens);
        }
    }
    flush_ascii(&mut ascii, &mut tokens);
    flush_cjk(&mut cjk, &mut tokens);
    tokens
}

fn flush_ascii(buffer: &mut String, tokens: &mut Vec<String>) {
    let token = std::mem::take(buffer);
    let normalized = token.trim_matches(|ch| matches!(ch, '-' | '_' | '.'));
    if normalized.len() >= 2 {
        tokens.push(normalized.to_owned());
    }
}

fn flush_cjk(chars: &mut Vec<char>, tokens: &mut Vec<String>) {
    if chars.len() == 1 {
        tokens.push(chars[0].to_string());
    } else {
        for pair in chars.windows(2) {
            tokens.push(pair.iter().collect());
        }
    }
    chars.clear();
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x3040..=0x309f | 0x30a0..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_searches_and_archives_markdown_lessons() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = KiokuStore::open(temp.path().join(".kioku")).unwrap();
        let input = NewLesson {
            title: "VSIX package dependency fix",
            outcome: "failure",
            cause: "devDependencies inflated the package",
            lesson: "Always use --no-dependencies",
            evidence: "- Command: vsce package (Exit 1 -> 0)",
            triggers: &["vsce package".to_owned(), "肥大化".to_owned()],
            files: &["vscode-extension/package.json".to_owned()],
            scope: "project",
        };
        let saved = store.save(input).unwrap();
        assert_eq!(store.search("no-dependencies", Some("lesson"), 5).len(), 1);
        assert_eq!(store.search("パッケージ肥大化", None, 5).len(), 1);
        assert_eq!(
            store
                .match_context(&["vscode-extension/package.json".to_owned()], None, None)
                .unwrap()
                .len(),
            1
        );
        assert!(store.invalidate(&saved.meta.id, "replaced", None).unwrap());
        assert!(store.list_active().is_empty());
        assert!(
            temp.path()
                .join(".kioku/archive")
                .join(saved.rel_path)
                .exists()
        );
    }

    #[test]
    fn accepts_file_linked_terminal_lessons_for_recall() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = KiokuStore::open(temp.path().join(".kioku")).unwrap();
        store
            .save(NewLesson {
                title: "cargo test recovered after failure",
                outcome: "failure",
                cause: "`cargo test` exited with code 101 and succeeded after changes to `src/main.rs`.",
                lesson: "For the same failure in `cargo test`, inspect the related changes in `src/main.rs` before rerunning `cargo test`.",
                evidence: "- Failed command: `cargo test` (exit 101)",
                triggers: &["cargo test".to_owned()],
                files: &["src/main.rs".to_owned()],
                scope: "project",
            })
            .unwrap();
        assert_eq!(store.list_active().len(), 1);
        assert_eq!(store.search("cargo test", None, 10).len(), 1);
    }

    #[test]
    fn rejects_generic_lessons_at_write_time() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = KiokuStore::open(temp.path().join(".kioku")).unwrap();
        assert!(
            store
                .save(NewLesson {
                    title: "set-location recovered after failure",
                    outcome: "failure",
                    cause: "A previous run failed and the later run succeeded.",
                    lesson: "When `set-location` fails, inspect the reported error and verify the workspace fix before rerunning the same command.",
                    evidence: "- Failed command: `set-location` (exit 1)",
                    triggers: &["set-location".to_owned()],
                    files: &[],
                    scope: "project",
                })
                .is_err()
        );
    }

    #[test]
    fn excludes_non_actionable_lessons_from_recall() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(".kioku");
        let mut store = KiokuStore::open(&root).unwrap();
        let terminal = NewLesson {
            title: "set-location recovered after failure",
            outcome: "failure",
            cause: "A previous run failed and the later run succeeded.",
            lesson: "When `set-location` fails, inspect the reported error and verify the workspace fix before rerunning the same command.",
            evidence: "- Failed command: `set-location` (exit 1)",
            triggers: &["set-location".to_owned()],
            files: &[],
            scope: "project",
        };
        fs::write(
            root.join("lessons/legacy-terminal.md"),
            render_lesson(
                &terminal,
                "01LEGACYTERMINAL00000000000",
                "2026-12-01T00:00:00Z",
            )
            .unwrap(),
        )
        .unwrap();
        let git = NewLesson {
            title: "fix(setup): preserve proxy configuration",
            outcome: "success",
            cause: "Commit deadbeef addressed a previously failing behavior in this repository.",
            lesson: "When changing `tools/setup.ps1`, review this fix before repeating the same approach.",
            evidence: "- Commit: deadbeef",
            triggers: &["tools/setup.ps1".to_owned()],
            files: &["tools/setup.ps1".to_owned()],
            scope: "project",
        };
        fs::write(
            root.join("lessons/legacy-git.md"),
            render_lesson(&git, "01LEGACYGIT000000000000000", "2026-12-01T00:00:00Z").unwrap(),
        )
        .unwrap();
        store.sync().unwrap();
        assert!(store.list_active().is_empty());
        assert!(store.search("set-location", None, 10).is_empty());
        assert!(
            store
                .match_context(&["tools/setup.ps1".to_owned()], None, None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn concurrent_source_save_creates_one_lesson() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(".kioku");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let handles = (0..3)
            .map(|_| {
                let root = root.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let mut store = KiokuStore::open(&root).unwrap();
                    let input = NewLesson {
                        title: "one source",
                        outcome: "failure",
                        cause: "same resolution raced",
                        lesson: "write once",
                        evidence: "- Exit 1 -> 0",
                        triggers: &["race".to_owned()],
                        files: &[],
                        scope: "project",
                    };
                    barrier.wait();
                    store
                        .save_unique("terminal:race", "2026-11-30T00:00:00Z", input)
                        .unwrap()
                })
            })
            .collect::<Vec<_>>();
        let results = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(results.iter().filter(|(_, created)| *created).count(), 1);
        assert!(
            results
                .iter()
                .all(|(lesson, _)| lesson.meta.source.as_deref() == Some("terminal:race"))
        );
        let mut store = KiokuStore::open(&root).unwrap();
        store.sync().unwrap();
        assert_eq!(store.list_active().len(), 1);
    }

    #[test]
    fn concurrent_sync_keeps_one_valid_cache() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(".kioku");
        let input = NewLesson {
            title: "parallel cache sync",
            outcome: "failure",
            cause: "two extension windows synchronized",
            lesson: "serialize cache writes",
            evidence: "",
            triggers: &[],
            files: &[],
            scope: "project",
        };
        KiokuStore::open(&root).unwrap().save(input).unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let handles = (0..2)
            .map(|_| {
                let root = root.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let mut store = KiokuStore::open(&root).unwrap();
                    barrier.wait();
                    for _ in 0..5 {
                        store.sync().unwrap();
                    }
                })
            })
            .collect::<Vec<_>>();
        for handle in handles {
            handle.join().unwrap();
        }
        assert!(root.join(".cache/index.lock").is_file());
        let bytes = fs::read(root.join(".cache/index.json")).unwrap();
        let cache: CacheState = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(cache.files.len(), 1);
        assert_eq!(fs::read_dir(root.join(".cache")).unwrap().count(), 2);
    }

    #[test]
    fn cjk_bigram_search_handles_particle_variation() {
        let input = NewLesson {
            title: "build",
            outcome: "failure",
            cause: "package size increased",
            lesson: "パッケージ肥大化を防ぐ",
            evidence: "",
            triggers: &[],
            files: &[],
            scope: "project",
        };
        let temp = tempfile::tempdir().unwrap();
        let mut store = KiokuStore::open(temp.path()).unwrap();
        store.save(input).unwrap();
        assert_eq!(store.search("パッケージの肥大化", None, 5).len(), 1);
    }
}
