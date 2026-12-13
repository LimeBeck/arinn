// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! SQLite catalogue, resume and import state. The database is the provider's.
//! Paths and titles stay in this file's rows and are not written to logs.

use crate::{
    mounts::MountTables,
    parse::{self, Kind, Parsed},
    progress::{self, Progress},
    recognition::Rules,
    uri,
};
use arinn_protocol::{
    library::{self, Addition, Collection, Folder, FolderMember, ImportCandidate, Item, Resume},
    media::{self, PlaybackSource},
    validation::ErrorCode,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub(crate) const MAX_ROOTS: usize = 64;
const MAX_FILES: usize = 50_000;
const MAX_DEPTH: usize = 64;
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// Upper bound on ffprobe's JSON; real files stay far below it.
const PROBE_OUTPUT_LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Settings {
    pub autoscan: bool,
    pub roots: Vec<PathBuf>,
    pub probe: bool,
    pub ffprobe: PathBuf,
    /// Season and episode recognition rules (ADR-0128).
    pub recognition: Rules,
    /// Why the configured rules were rejected, if they were: the defaults
    /// apply instead and the rest of the settings still load.
    pub recognition_error: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autoscan: true,
            roots: Vec::new(),
            probe: true,
            ffprobe: PathBuf::from("ffprobe"),
            recognition: Rules::default(),
            recognition_error: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsJson {
    #[serde(default = "yes")]
    autoscan: bool,
    #[serde(default = "yes")]
    probe: bool,
    #[serde(default)]
    ffprobe: Option<String>,
    #[serde(default)]
    roots: Vec<String>,
    #[serde(default)]
    recognition: Option<serde_json::Value>,
}

fn yes() -> bool {
    true
}

impl Settings {
    /// Reads `ARINN_PROVIDER_SETTINGS`. An unset variable is `{}` (no roots).
    pub fn from_environment() -> Result<Self, ErrorCode> {
        match std::env::var("ARINN_PROVIDER_SETTINGS") {
            Ok(text) => Self::parse(&text),
            Err(std::env::VarError::NotPresent) => Self::parse("{}"),
            Err(std::env::VarError::NotUnicode(_)) => Err(ErrorCode::InvalidArgument),
        }
    }

    pub fn parse(text: &str) -> Result<Self, ErrorCode> {
        if text.len() > 64 * 1024 {
            return Err(ErrorCode::InvalidArgument);
        }
        let file: SettingsJson =
            serde_json::from_str(text).map_err(|_| ErrorCode::InvalidArgument)?;
        if file.roots.len() > MAX_ROOTS {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut roots = Vec::new();
        for root in file.roots {
            let path = normalize_root(Path::new(&root))?;
            if !roots.contains(&path) {
                roots.push(path);
            }
        }
        let ffprobe = match file.ffprobe {
            None => PathBuf::from("ffprobe"),
            Some(value) if value == "ffprobe" || Path::new(&value).is_absolute() => {
                PathBuf::from(value)
            }
            Some(_) => return Err(ErrorCode::InvalidArgument),
        };
        // Invalid rules fall back to the defaults (ADR-0128): the library
        // stays usable, and the reason is reported once at start.
        let (recognition, recognition_error) = match file.recognition.as_ref() {
            None => (Rules::default(), None),
            Some(value) => match Rules::from_value(value) {
                Ok(rules) => (rules, None),
                Err(error) => (Rules::default(), Some(error)),
            },
        };
        Ok(Self {
            autoscan: file.autoscan,
            roots,
            probe: file.probe,
            ffprobe,
            recognition,
            recognition_error,
        })
    }
}

/// The roots exactly as written in the settings JSON, each with the
/// normalized path the scan uses, for `LibraryRoots1` (ADR-0071). A text that
/// is not a valid settings path (ADR-0065), or that repeats one already
/// listed, is left out: `GetRoots` lists each written path once.
pub fn written_roots(text: &str) -> Vec<(String, PathBuf)> {
    let Ok(file) = serde_json::from_str::<SettingsJson>(text) else {
        return Vec::new();
    };
    let mut roots: Vec<(String, PathBuf)> = Vec::new();
    for root in file.roots.into_iter().take(MAX_ROOTS) {
        if !arinn_protocol::settings::path(&root) || roots.iter().any(|(text, _)| *text == root) {
            continue;
        }
        if let Ok(path) = normalize_root(Path::new(&root)) {
            roots.push((root, path));
        }
    }
    roots
}

pub struct Store {
    conn: Connection,
    /// Roots from the latest settings. Import uses this list, not every
    /// historical row in `roots`.
    configured_roots: Vec<PathBuf>,
    /// Recognition rules from the latest settings (ADR-0128), for imports
    /// between scans.
    configured_rules: Rules,
    /// Mount tables for tests; `None` reads the system's at each scan and
    /// import (ADR-0115).
    mounts: Option<MountTables>,
}

#[derive(Clone)]
struct Row {
    root_id: String,
    id: String,
    rel_path: String,
    kind: String,
    series_key: String,
    parent_id: String,
    title: String,
    has_year: bool,
    year: i32,
    has_season: bool,
    season: u32,
    has_episode: bool,
    episode: u32,
    duration_us: i64,
    audio: String,
    subtitle: String,
    poster_id: String,
    fanart_id: String,
    available: bool,
    inode: Option<i64>,
    size: Option<i64>,
    mtime_sec: Option<i64>,
    mtime_nsec: Option<i64>,
    probed: bool,
}

#[derive(Clone)]
struct DiskFile {
    rel: String,
    absolute: PathBuf,
    parsed: Parsed,
    description: String,
    inode: Option<i64>,
    size: Option<i64>,
    mtime_sec: i64,
    mtime_nsec: i64,
    has_poster: bool,
    has_fanart: bool,
    fresh_probe: Option<(i64, String, String)>,
}

struct SeriesMeta {
    title: String,
    has_year: bool,
    year: i32,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, ErrorCode> {
        if let Some(parent) = path.parent() {
            crate::paths::private_dir(parent)?;
        }
        if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(ErrorCode::PermissionDenied);
        }
        let conn = Connection::open(path).map_err(|_| ErrorCode::Internal)?;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS collections (
               kind TEXT PRIMARY KEY,
               id TEXT NOT NULL,
               title TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS roots (
               id TEXT PRIMARY KEY,
               path TEXT NOT NULL UNIQUE
             );
             CREATE TABLE IF NOT EXISTS library_folders (
               id TEXT PRIMARY KEY,
               root_id TEXT NOT NULL,
               rel_path TEXT NOT NULL,
               available INTEGER NOT NULL DEFAULT 0,
               UNIQUE(root_id, rel_path)
             );
             CREATE TABLE IF NOT EXISTS items (
               id TEXT PRIMARY KEY,
               root_id TEXT NOT NULL,
               rel_path TEXT NOT NULL,
               kind TEXT NOT NULL,
               series_key TEXT NOT NULL DEFAULT '',
               parent_id TEXT NOT NULL DEFAULT '',
               title TEXT NOT NULL,
               has_year INTEGER NOT NULL DEFAULT 0,
               year INTEGER NOT NULL DEFAULT 0,
               has_season INTEGER NOT NULL DEFAULT 0,
               season INTEGER NOT NULL DEFAULT 0,
               has_episode INTEGER NOT NULL DEFAULT 0,
               episode INTEGER NOT NULL DEFAULT 0,
               duration_us INTEGER NOT NULL DEFAULT -1,
               audio_language TEXT NOT NULL DEFAULT '',
               subtitle_language TEXT NOT NULL DEFAULT '',
               poster_id TEXT NOT NULL DEFAULT '',
               fanart_id TEXT NOT NULL DEFAULT '',
               available INTEGER NOT NULL DEFAULT 0,
               inode INTEGER,
               size INTEGER,
               mtime_sec INTEGER,
               mtime_nsec INTEGER,
               probed INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS item_descriptions (
               item_id TEXT PRIMARY KEY,
               description TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS item_additions (
               item_id TEXT PRIMARY KEY,
               added_at_us INTEGER NOT NULL CHECK (added_at_us >= 0)
             );
             INSERT OR IGNORE INTO item_additions (item_id, added_at_us)
               SELECT id, 0 FROM items WHERE kind IN ('film', 'episode');
             CREATE TABLE IF NOT EXISTS resumes (
               content_id TEXT PRIMARY KEY,
               position_us INTEGER NOT NULL,
               duration_us INTEGER NOT NULL,
               completed INTEGER NOT NULL,
               observed_at_us INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS import_ledger (
               provider_id TEXT NOT NULL,
               job_id TEXT NOT NULL,
               completion_id TEXT NOT NULL,
               item_id TEXT NOT NULL,
               PRIMARY KEY (provider_id, job_id, completion_id)
             );
             -- The old ledger keyed on the output id alone, so two jobs with
             -- the same output id shared an item (#599). Its rows carry no
             -- provider or job and are dropped; a repeated import still
             -- finds the item by its path.
             DROP TABLE IF EXISTS imports;",
        )
        .map_err(|_| ErrorCode::Internal)?;
        seed_collections(&conn)?;
        Ok(Self {
            conn,
            configured_roots: Vec::new(),
            configured_rules: Rules::default(),
            mounts: None,
        })
    }

    pub(crate) fn set_configured_rules(&mut self, rules: &Rules) {
        self.configured_rules = rules.clone();
    }

    pub(crate) fn set_configured_roots(&mut self, roots: &[PathBuf]) {
        self.configured_roots = roots.to_vec();
    }

    /// Use these mount tables instead of the system's, so a test does not
    /// depend on the host's fstab and mountinfo (ADR-0115).
    pub fn use_mount_tables(&mut self, tables: MountTables) {
        self.mounts = Some(tables);
    }

    fn mount_tables(&self) -> MountTables {
        self.mounts.clone().unwrap_or_else(MountTables::system)
    }

    pub fn scan(&mut self, settings: &Settings) -> Result<(), ErrorCode> {
        let baseline = self.scan_baseline()?;
        let mut discovered = discover(settings, &self.mount_tables());
        attach_probes(self, settings, &mut discovered)?;
        self.commit_discovered(settings, discovered, &baseline)
            .map(|_| ())
    }

    /// Resolve only a currently published local artwork id. Filesystem work is
    /// performed after releasing the catalogue lock, by AssetSource::read.
    pub(crate) fn asset_source(
        &self,
        id: &str,
        configured_roots: &[PathBuf],
    ) -> Result<crate::assets::AssetSource, ErrorCode> {
        arinn_protocol::assets::asset_id(id)?;
        let source = self
            .conn
            .query_row(
                "SELECT roots.path, items.rel_path, items.kind, items.poster_id
             FROM items JOIN roots ON roots.id = items.root_id
             WHERE items.available = 1 AND (items.poster_id = ?1 OR items.fanart_id = ?1)
             LIMIT 1",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| ErrorCode::Internal)?
            .ok_or(ErrorCode::NotFound)?;
        let root = PathBuf::from(source.0);
        if !configured_roots.contains(&root) {
            return Err(ErrorCode::NotFound);
        }
        Ok(crate::assets::AssetSource {
            root,
            relative: source.1,
            series: source.2 == "series",
            episode: source.2 == "episode",
            poster: source.3 == id,
        })
    }

    /// Descriptions are optional and bounded separately from catalogue rows.
    pub fn descriptions(&self) -> Result<HashMap<String, String>, ErrorCode> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT d.item_id, d.description FROM item_descriptions d
            JOIN items i ON i.id = d.item_id ORDER BY d.item_id",
            )
            .map_err(|_| ErrorCode::Internal)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|_| ErrorCode::Internal)?;
        let mut descriptions = HashMap::new();
        let mut bytes = 0;
        for row in rows {
            let (id, text) = row.map_err(|_| ErrorCode::Internal)?;
            let text = parse::limit_text(&text);
            bytes += id.len() + text.len();
            if bytes > library::MAX_DESCRIPTION_SNAPSHOT_BYTES {
                break;
            }
            descriptions.insert(id, text);
        }
        Ok(descriptions)
    }

    pub fn snapshot(&self) -> Result<(Vec<Collection>, Vec<Item>), ErrorCode> {
        let collections = self.collections()?;
        let mut rows = self.load_all()?;
        rows.sort_by(|a, b| {
            kind_order(&a.kind)
                .cmp(&kind_order(&b.kind))
                .then(a.title.cmp(&b.title))
                .then(a.id.cmp(&b.id))
        });
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(row_item(&row, &collections)?);
        }
        library::validate_entries(&collections, &items)?;
        Ok((collections, items))
    }

    /// Provider-owned physical folders, with memberships using existing item IDs.
    pub fn hierarchy(&self) -> Result<(Vec<Folder>, Vec<FolderMember>), ErrorCode> {
        let mut stmt = self.conn.prepare("SELECT f.id, f.root_id, f.rel_path, f.available, r.path FROM library_folders f JOIN roots r ON r.id=f.root_id ORDER BY f.root_id, f.rel_path LIMIT 100001")
            .map_err(|_| ErrorCode::Internal)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|_| ErrorCode::Internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ErrorCode::Internal)?;
        if rows.len() > 100_000 {
            return Err(ErrorCode::Unavailable);
        }
        let ids: HashMap<_, _> = rows
            .iter()
            .map(|(id, root, rel, _, _)| ((root.clone(), rel.clone()), id.clone()))
            .collect();
        let mut folders = Vec::new();
        for (id, root, rel, available, path) in rows {
            let parent = if rel.is_empty() {
                String::new()
            } else {
                let parent = Path::new(&rel)
                    .parent()
                    .and_then(Path::to_str)
                    .unwrap_or("");
                ids.get(&(root, parent.to_string()))
                    .cloned()
                    .ok_or(ErrorCode::Internal)?
            };
            let title = Path::new(if rel.is_empty() { &path } else { &rel })
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Library")
                .to_string();
            folders.push(Folder {
                id,
                parent_id: parent,
                title,
                available,
            });
        }
        let mut members = Vec::new();
        for row in self.load_all()?.into_iter().filter(|r| r.kind != "series") {
            let parent = Path::new(&row.rel_path)
                .parent()
                .and_then(Path::to_str)
                .unwrap_or("");
            if let Some(folder_id) = ids.get(&(row.root_id, parent.to_string())) {
                members.push(FolderMember {
                    folder_id: folder_id.clone(),
                    item_id: row.id,
                });
            }
        }
        members.sort_by(|a, b| (&a.folder_id, &a.item_id).cmp(&(&b.folder_id, &b.item_id)));
        library::validate_hierarchy(&folders, &members)?;
        Ok((folders, members))
    }

    fn ensure_folder(&self, root_id: &str, rel: &str, available: bool) -> Result<(), ErrorCode> {
        if !rel.is_empty() {
            let parent = Path::new(rel).parent().and_then(Path::to_str).unwrap_or("");
            self.ensure_folder(root_id, parent, available)?;
        }
        let exists: Option<bool> = self
            .conn
            .query_row(
                "SELECT available FROM library_folders WHERE root_id=?1 AND rel_path=?2",
                params![root_id, rel],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| ErrorCode::Internal)?;
        if exists.is_some_and(|current| current || !available) {
            return Ok(());
        }
        self.conn.execute("INSERT INTO library_folders(id, root_id, rel_path, available) VALUES (?1,?2,?3,?4) ON CONFLICT(root_id,rel_path) DO UPDATE SET available=MAX(available,excluded.available)", params![Uuid::new_v4().to_string(), root_id, rel, available])
            .map_err(|_| ErrorCode::Internal)?;
        Ok(())
    }

    fn sync_folders(
        &self,
        root_id: &str,
        dirs: &[String],
        truncated: bool,
    ) -> Result<(), ErrorCode> {
        if !truncated {
            self.conn
                .execute(
                    "UPDATE library_folders SET available=0 WHERE root_id=?1",
                    [root_id],
                )
                .map_err(|_| ErrorCode::Internal)?;
        }
        self.ensure_folder(root_id, "", true)?;
        for rel in dirs {
            self.ensure_folder(root_id, rel, true)?;
        }
        // Missing content retains its last folder, even after a mount or directory disappears.
        for row in self
            .load_root(root_id)?
            .into_iter()
            .filter(|r| r.kind != "series")
        {
            let parent = Path::new(&row.rel_path)
                .parent()
                .and_then(Path::to_str)
                .unwrap_or("");
            self.ensure_folder(root_id, parent, row.available)?;
        }
        Ok(())
    }

    /// Latest known discovery times; zero denotes legacy rows with unknown dates.
    pub fn additions(&self) -> Result<Vec<Addition>, ErrorCode> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT top.id, MAX(d.added_at_us) AS added
             FROM items child JOIN item_additions d ON d.item_id = child.id
             JOIN items top ON top.id = CASE WHEN child.kind = 'episode'
               THEN child.parent_id ELSE child.id END
             WHERE child.kind IN ('film', 'episode') AND d.added_at_us > 0
               AND top.parent_id = '' AND top.kind IN ('film', 'series')
               AND top.available = 1
             GROUP BY top.id ORDER BY added DESC, top.id ASC LIMIT ?1",
            )
            .map_err(|_| ErrorCode::Internal)?;
        stmt.query_map([library::MAX_ADDITIONS as i64], |row| {
            Ok(Addition {
                id: row.get(0)?,
                added_at_us: row.get::<_, i64>(1)? as u64,
            })
        })
        .map_err(|_| ErrorCode::Internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ErrorCode::Internal)
    }

    pub fn resumes(&self) -> Result<Vec<Resume>, ErrorCode> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT content_id, position_us, duration_us, completed, observed_at_us
                 FROM resumes ORDER BY content_id",
            )
            .map_err(|_| ErrorCode::Internal)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Resume {
                    content_id: row.get(0)?,
                    position_us: row.get(1)?,
                    duration_us: row.get(2)?,
                    completed: row.get::<_, i64>(3)? != 0,
                    observed_at_us: row.get::<_, i64>(4)? as u64,
                })
            })
            .map_err(|_| ErrorCode::Internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ErrorCode::Internal)?;
        library::validate_resumes(&rows)?;
        Ok(rows)
    }

    /// The source to play. Launching a completed item is a rewatch: it starts
    /// at 0 and clears completion, so a later stop can be resumed (ADR-0090).
    /// Returns whether the stored resume changed.
    pub fn launch_for_playback(&self, id: &str) -> Result<(PlaybackSource, bool), ErrorCode> {
        let source = self.launch(id)?;
        let restarted = self.resume_row(id)?.is_some_and(|resume| resume.completed);
        if restarted {
            let next = progress::restart(&self.progress_of(id)?);
            self.write_progress(id, &next)?;
        }
        Ok((source, restarted))
    }

    pub fn launch(&self, id: &str) -> Result<PlaybackSource, ErrorCode> {
        let row = self.item_row(id)?.ok_or(ErrorCode::NotFound)?;
        if !row.available || row.kind == "series" {
            return Err(ErrorCode::Unavailable);
        }
        let root = self.root_path_of(&row)?;
        let path = root.join(&row.rel_path);
        if !path.is_file() || !contained(&root, &path) {
            return Err(ErrorCode::Unavailable);
        }
        let resume = self.resume_row(id)?;
        let mut start = 0;
        if let Some(resume) = resume
            && !resume.completed
            && resume.position_us > 0
        {
            start = resume.position_us;
        }
        if row.duration_us >= 0 && start > row.duration_us {
            start = row.duration_us;
        }
        Ok(PlaybackSource {
            local_id: id.to_string(),
            uri: uri::to_file_uri(&path)?,
            start_position_us: start,
            audio_language: row.audio,
            subtitle_language: row.subtitle,
        })
    }

    pub fn set_position(
        &mut self,
        id: &str,
        position_us: i64,
        duration_us: i64,
    ) -> Result<(), ErrorCode> {
        if self.item_row(id)?.is_none() {
            return Err(ErrorCode::NotFound);
        }
        let next = progress::apply_position(&self.progress_of(id)?, position_us, duration_us)?;
        self.write_progress(id, &next)
    }

    pub fn set_progress(
        &mut self,
        id: &str,
        position_us: i64,
        duration_us: i64,
        ended: bool,
    ) -> Result<(), ErrorCode> {
        if self.item_row(id)?.is_none() {
            return Err(ErrorCode::NotFound);
        }
        let previous = self.progress_of(id)?;
        let next = progress::apply_progress(&previous, position_us, duration_us, ended)?;
        self.write_progress(id, &next)
    }

    pub fn restart(&mut self, id: &str) -> Result<(), ErrorCode> {
        if self.item_row(id)?.is_none() {
            return Err(ErrorCode::NotFound);
        }
        let next = progress::restart(&self.progress_of(id)?);
        self.write_progress(id, &next)
    }

    pub fn import(&mut self, candidates: &[ImportCandidate]) -> Result<Vec<String>, ErrorCode> {
        self.conn
            .execute_batch("SAVEPOINT arinn_import")
            .map_err(|_| ErrorCode::Internal)?;
        let result = self.import_inner(candidates);
        if result.is_ok() {
            self.conn
                .execute_batch("RELEASE SAVEPOINT arinn_import")
                .map_err(|_| ErrorCode::Internal)?;
        } else {
            let _ = self.conn.execute_batch(
                "ROLLBACK TO SAVEPOINT arinn_import; RELEASE SAVEPOINT arinn_import",
            );
        }
        result
    }

    fn import_inner(&mut self, candidates: &[ImportCandidate]) -> Result<Vec<String>, ErrorCode> {
        let mut ids = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            let path = uri::path_from_uri(&candidate.file_uri)?;
            let Some(root) = self.available_root_for(&path)? else {
                continue;
            };
            let root_id = self.root_id(&root)?;
            // A download can keep its output ID when the mapped path changes.
            // Only reuse a ledger hit if it still points at this playable row.
            let rel = relative(&root, &path).ok_or(ErrorCode::InvalidArgument)?;
            if let Some(existing) = self.completion(candidate)?
                && let Some(row) = self.item_row(&existing)?
                && row.available
                && row.kind != "series"
            {
                if row.root_id == root_id && row.rel_path == rel {
                    if ids.iter().any(|id| id == &existing) {
                        return Err(ErrorCode::InvalidArgument);
                    }
                    ids.push(existing);
                    continue;
                }
                // The replacement may be a different film. Keep its predecessor's
                // resume but stop advertising a vanished file immediately.
                let previous = self.root_path_of(&row)?.join(&row.rel_path);
                if !previous.is_file() {
                    self.conn
                        .execute("UPDATE items SET available = 0 WHERE id = ?1", [&existing])
                        .map_err(|_| ErrorCode::Internal)?;
                }
            }
            let settings = Settings {
                probe: false,
                recognition: self.configured_rules.clone(),
                ..Settings::default()
            };
            let Some(id) = self.upsert_file(&root_id, &root, &path, &settings)? else {
                continue;
            };
            if ids.iter().any(|seen| seen == &id) {
                return Err(ErrorCode::InvalidArgument);
            }
            self.conn
                .execute(
                    "INSERT INTO import_ledger (provider_id, job_id, completion_id, item_id)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(provider_id, job_id, completion_id)
                     DO UPDATE SET item_id = excluded.item_id",
                    params![
                        candidate.source.provider_id,
                        candidate.source.local_id,
                        candidate.completion_id,
                        id
                    ],
                )
                .map_err(|_| ErrorCode::Internal)?;
            ids.push(id);
        }
        Ok(ids)
    }

    fn root_id(&mut self, path: &Path) -> Result<String, ErrorCode> {
        let text = path.to_str().ok_or(ErrorCode::InvalidArgument)?;
        if let Some(id) = self
            .conn
            .query_row("SELECT id FROM roots WHERE path = ?1", [text], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|_| ErrorCode::Internal)?
        {
            return Ok(id);
        }
        let id = Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO roots (id, path) VALUES (?1, ?2)",
                params![id, text],
            )
            .map_err(|_| ErrorCode::Internal)?;
        Ok(id)
    }

    fn mark_root_unavailable(&self, root_id: &str) -> Result<(), ErrorCode> {
        self.ensure_folder(root_id, "", false)?;
        self.conn
            .execute(
                "UPDATE library_folders SET available=0 WHERE root_id=?1",
                [root_id],
            )
            .map_err(|_| ErrorCode::Internal)?;
        self.conn
            .execute(
                "UPDATE items SET available = 0 WHERE root_id = ?1",
                [root_id],
            )
            .map_err(|_| ErrorCode::Internal)?;
        // A pre-hierarchy catalogue may first reopen while its mount is offline.
        // Reconstruct its stored ancestry without consulting the filesystem.
        for row in self
            .load_root(root_id)?
            .into_iter()
            .filter(|r| r.kind != "series")
        {
            let parent = Path::new(&row.rel_path)
                .parent()
                .and_then(Path::to_str)
                .unwrap_or("");
            self.ensure_folder(root_id, parent, false)?;
        }
        Ok(())
    }

    fn commit_discovered(
        &mut self,
        settings: &Settings,
        discovered: Vec<RootScan>,
        baseline: &ScanBaseline,
    ) -> Result<Vec<(PathBuf, bool)>, ErrorCode> {
        self.conn
            .execute_batch("SAVEPOINT arinn_scan")
            .map_err(|_| ErrorCode::Internal)?;
        let result = (|| {
            self.configured_roots = settings.roots.clone();
            self.configured_rules = settings.recognition.clone();
            let stored = self
                .conn
                .prepare("SELECT id, path FROM roots")
                .map_err(|_| ErrorCode::Internal)?
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|_| ErrorCode::Internal)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| ErrorCode::Internal)?;
            for (id, path) in &stored {
                if !settings.roots.iter().any(|root| root == Path::new(path)) {
                    self.mark_root_unavailable(id)?;
                }
            }
            let mut readable = Vec::with_capacity(discovered.len());
            for mut root in discovered {
                let id = self.root_id(&root.path)?;
                if root.readable {
                    self.integrate_root(
                        &id,
                        &root.path,
                        root.truncated,
                        root.files,
                        baseline,
                        &mut root.artwork,
                    )?;
                    self.conn
                        .execute_batch("SAVEPOINT arinn_folders")
                        .map_err(|_| ErrorCode::Internal)?;
                    let result = self.sync_folders(&id, &root.dirs, root.truncated);
                    if result.is_ok() {
                        self.conn
                            .execute_batch("RELEASE SAVEPOINT arinn_folders")
                            .map_err(|_| ErrorCode::Internal)?;
                    } else {
                        let _ = self.conn.execute_batch(
                            "ROLLBACK TO SAVEPOINT arinn_folders; RELEASE SAVEPOINT arinn_folders",
                        );
                    }
                    result?;
                } else {
                    // A committed import may have observed a remount after
                    // discovery. Recheck only when we have that newer evidence.
                    root.readable = self.load_root(&id)?.iter().any(|row| {
                        row.kind != "series" && row.available && changed_during_scan(row, baseline)
                    }) && root_available(&root.path, &self.mount_tables());
                    if !root.readable {
                        self.mark_root_unavailable(&id)?;
                    }
                }
                readable.push((root.path, root.readable));
            }
            Ok(readable)
        })();
        if result.is_ok() {
            self.conn
                .execute_batch("RELEASE SAVEPOINT arinn_scan")
                .map_err(|_| ErrorCode::Internal)?;
        } else {
            let _ = self
                .conn
                .execute_batch("ROLLBACK TO SAVEPOINT arinn_scan; RELEASE SAVEPOINT arinn_scan");
        }
        result
    }

    fn integrate_root(
        &mut self,
        root_id: &str,
        root: &Path,
        truncated: bool,
        files: Vec<DiskFile>,
        baseline: &ScanBaseline,
        artwork: &mut parse::ArtworkIndex,
    ) -> Result<(), ErrorCode> {
        let existing = self.load_root(root_id)?;
        let paired = pair_files(&existing, files);
        let claimed: HashSet<String> = paired
            .iter()
            .filter_map(|(_, old)| old.as_ref().map(|row| row.id.clone()))
            .collect();
        let mut rows = Vec::new();
        let mut metas = HashMap::new();
        let mut descriptions = HashMap::new();
        for (file, old) in paired {
            // A concurrent remap can retain the UUID and fingerprint. Never
            // let an older discovery put the old path or availability back.
            if let Some(ref current) = old
                && changed_during_scan(current, baseline)
            {
                rows.push(current.clone());
                continue;
            }
            let meta = (file.parsed.kind == Kind::Episode).then(|| SeriesMeta {
                title: file.parsed.series_title.clone(),
                has_year: file.parsed.series_has_year,
                year: file.parsed.series_year,
            });
            let description = file.description.clone();
            let row = file_row(root_id, file, old);
            descriptions.insert(row.id.clone(), description);
            if let Some(meta) = meta {
                metas.insert(row.id.clone(), meta);
            }
            rows.push(row);
        }
        if !truncated {
            for row in existing.iter().filter(|row| row.kind != "series") {
                if !claimed.contains(&row.id) {
                    // An import during discovery or ffprobe is not in the
                    // discovery result. Keep that row instead of hiding it.
                    if changed_during_scan(row, baseline) {
                        rows.push(row.clone());
                        continue;
                    }
                    let mut missing = row.clone();
                    missing.available = false;
                    rows.push(missing);
                }
            }
        } else {
            for row in existing.iter().filter(|row| row.kind != "series") {
                if !claimed.contains(&row.id) {
                    rows.push(row.clone());
                }
            }
        }
        let series_existing: Vec<Row> = existing
            .into_iter()
            .filter(|row| row.kind == "series")
            .collect();
        link_series(
            root,
            &mut rows,
            series_existing,
            &metas,
            &mut descriptions,
            &self.configured_rules,
            artwork,
        );
        self.replace_root(root_id, &rows, &descriptions)
    }

    fn upsert_file(
        &mut self,
        root_id: &str,
        root: &Path,
        path: &Path,
        settings: &Settings,
    ) -> Result<Option<String>, ErrorCode> {
        if relative(root, path).is_none()
            || parse::parse_video_with(root, path, &settings.recognition).is_none()
        {
            // Subtitles, NFO files and other extras of a download are not
            // catalogue items; the scan skips them too (#598).
            return Ok(None);
        }
        // A video that vanished or became unreadable after the caller's
        // checks stays retryable instead of passing for an extra.
        let mut artwork = parse::ArtworkIndex::default();
        let Some(file) = disk_file(root, path, &settings.recognition, &mut artwork)? else {
            return Err(ErrorCode::Unavailable);
        };
        let existing = self.load_root(root_id)?;
        // Import and scan must agree when an old alias is also a known path.
        let mut pair = pair_files(&existing, vec![file])
            .pop()
            .ok_or(ErrorCode::Internal)?;
        if settings.probe && needs_probe(&pair.0, pair.1.as_ref()) {
            pair.0.fresh_probe = probe_one(&settings.ffprobe, &pair.0.absolute);
        }
        let meta = (pair.0.parsed.kind == Kind::Episode).then(|| SeriesMeta {
            title: pair.0.parsed.series_title.clone(),
            has_year: pair.0.parsed.series_has_year,
            year: pair.0.parsed.series_year,
        });
        let description = pair.0.description.clone();
        let row = file_row(root_id, pair.0, pair.1);
        let id = row.id.clone();
        let mut descriptions = HashMap::from([(id.clone(), description)]);
        let mut metas = HashMap::new();
        if let Some(meta) = meta {
            metas.insert(id.clone(), meta);
        }
        let mut rows = existing
            .into_iter()
            .filter(|item| item.id != id && item.kind != "series")
            .collect::<Vec<_>>();
        let series_existing = self
            .load_root(root_id)?
            .into_iter()
            .filter(|item| item.kind == "series")
            .collect();
        rows.push(row);
        link_series(
            root,
            &mut rows,
            series_existing,
            &metas,
            &mut descriptions,
            &self.configured_rules,
            &mut artwork,
        );
        self.replace_root(root_id, &rows, &descriptions)?;
        let parent = path
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .and_then(Path::to_str)
            .unwrap_or("");
        self.ensure_folder(root_id, parent, true)?;
        Ok(Some(id))
    }

    fn replace_root(
        &mut self,
        root_id: &str,
        rows: &[Row],
        descriptions: &HashMap<String, String>,
    ) -> Result<(), ErrorCode> {
        self.conn
            .execute_batch("SAVEPOINT arinn_replace")
            .map_err(|_| ErrorCode::Internal)?;
        let saved = (|| {
            self.write_root(root_id, rows)?;
            for (id, description) in descriptions {
                if description.is_empty() {
                    self.conn
                        .execute("DELETE FROM item_descriptions WHERE item_id = ?1", [id])
                        .map_err(|_| ErrorCode::Internal)?;
                } else {
                    self.conn
                        .execute(
                            "INSERT INTO item_descriptions (item_id, description) VALUES (?1, ?2)
                        ON CONFLICT(item_id) DO UPDATE SET description=excluded.description
                        WHERE description != excluded.description",
                            params![id, description],
                        )
                        .map_err(|_| ErrorCode::Internal)?;
                }
            }
            self.conn
                .execute_batch("RELEASE SAVEPOINT arinn_replace")
                .map_err(|_| ErrorCode::Internal)?;
            Ok(())
        })();
        if let Err(error) = saved {
            let _ = self.conn.execute_batch(
                "ROLLBACK TO SAVEPOINT arinn_replace; RELEASE SAVEPOINT arinn_replace",
            );
            return Err(error);
        }
        Ok(())
    }

    fn write_root(&self, root_id: &str, rows: &[Row]) -> Result<(), ErrorCode> {
        self.conn
            .execute("DELETE FROM items WHERE root_id = ?1", [root_id])
            .map_err(|_| ErrorCode::Internal)?;
        let discovered_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros()
            .clamp(1, i64::MAX as u128) as i64;
        for row in rows {
            if row.available && matches!(row.kind.as_str(), "film" | "episode") {
                self.conn.execute(
                    "INSERT OR IGNORE INTO item_additions (item_id, added_at_us) VALUES (?1, ?2)",
                    params![row.id, discovered_at],
                ).map_err(|_| ErrorCode::Internal)?;
            }
            self.conn.execute(
                "INSERT INTO items (
                    id, root_id, rel_path, kind, series_key, parent_id, title,
                    has_year, year, has_season, season, has_episode, episode,
                    duration_us, audio_language, subtitle_language, poster_id, fanart_id,
                    available, inode, size, mtime_sec, mtime_nsec, probed
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
                params![
                    row.id,
                    root_id,
                    row.rel_path,
                    row.kind,
                    row.series_key,
                    row.parent_id,
                    row.title,
                    flag(row.has_year),
                    row.year,
                    flag(row.has_season),
                    row.season,
                    flag(row.has_episode),
                    row.episode,
                    row.duration_us,
                    row.audio,
                    row.subtitle,
                    row.poster_id,
                    row.fanart_id,
                    flag(row.available),
                    row.inode,
                    row.size,
                    row.mtime_sec,
                    row.mtime_nsec,
                    flag(row.probed),
                ],
            )
            .map_err(|_| ErrorCode::Internal)?;
        }
        Ok(())
    }

    /// The root an imported file belongs to: the most specific configured
    /// root that contains it, as a scan would assign it (the walk of an
    /// outer root skips a nested configured root). An unavailable root never
    /// falls back to an outer one, so an import cannot catalogue a file a
    /// scan would not (review of #557).
    fn available_root_for(&self, path: &Path) -> Result<Option<PathBuf>, ErrorCode> {
        let root = self
            .configured_roots
            .iter()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count())
            .ok_or(ErrorCode::InvalidArgument)?;
        if !root_available(root, &self.mount_tables()) {
            return Err(ErrorCode::Unavailable);
        }
        if !path.is_file() {
            // A removed subtitle (possibly its entire subdirectory) must not
            // poison the batch. Validate the nearest existing ancestor. Never
            // skip a video, an unreadable entry, or a dangling symlink.
            if !parse::is_video(path) && relative(root, path).is_some() {
                let mut ancestor = path;
                while ancestor != root
                    && fs::symlink_metadata(ancestor)
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    ancestor = ancestor.parent().ok_or(ErrorCode::InvalidArgument)?;
                }
                if ancestor != path {
                    if !contained(root, ancestor) {
                        return Err(ErrorCode::InvalidArgument);
                    }
                    return Ok(None);
                }
            }
            return Err(ErrorCode::Unavailable);
        }
        if !contained(root, path) {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(Some(root.clone()))
    }

    /// The item a completed download output was imported as. ADR-0067 keys
    /// the ledger on (download provider, job id, output id).
    fn completion(&self, candidate: &ImportCandidate) -> Result<Option<String>, ErrorCode> {
        self.conn
            .query_row(
                "SELECT item_id FROM import_ledger
                 WHERE provider_id = ?1 AND job_id = ?2 AND completion_id = ?3",
                params![
                    candidate.source.provider_id,
                    candidate.source.local_id,
                    candidate.completion_id
                ],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| ErrorCode::Internal)
    }

    fn collections(&self) -> Result<Vec<Collection>, ErrorCode> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, title, kind FROM collections ORDER BY kind")
            .map_err(|_| ErrorCode::Internal)?;
        let mut rows = stmt
            .query_map([], |row| {
                Ok(Collection {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    kind: row.get(2)?,
                })
            })
            .map_err(|_| ErrorCode::Internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ErrorCode::Internal)?;
        rows.sort_by_key(|collection| match collection.kind.as_str() {
            "film" => 0,
            "series" => 1,
            _ => 2,
        });
        Ok(rows)
    }

    fn load_all(&self) -> Result<Vec<Row>, ErrorCode> {
        self.load_filtered("")
    }

    fn load_root(&self, root_id: &str) -> Result<Vec<Row>, ErrorCode> {
        self.load_filtered(root_id)
    }

    fn scan_baseline(&self) -> Result<ScanBaseline, ErrorCode> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, rel_path, available FROM items WHERE kind != 'series'")
            .map_err(|_| ErrorCode::Internal)?;
        stmt.query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))
            .map_err(|_| ErrorCode::Internal)?
            .collect::<Result<HashMap<_, _>, _>>()
            .map_err(|_| ErrorCode::Internal)
    }

    fn rows_for_path(&self, path: &Path) -> Result<Vec<Row>, ErrorCode> {
        let text = path.to_str().ok_or(ErrorCode::InvalidArgument)?;
        let id: Option<String> = self
            .conn
            .query_row("SELECT id FROM roots WHERE path = ?1", [text], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|_| ErrorCode::Internal)?;
        match id {
            Some(id) => self.load_root(&id),
            None => Ok(Vec::new()),
        }
    }

    fn load_filtered(&self, root_id: &str) -> Result<Vec<Row>, ErrorCode> {
        let (sql, one) = if root_id.is_empty() {
            (
                "SELECT id, rel_path, kind, series_key, parent_id, title, has_year, year,
                        has_season, season, has_episode, episode, duration_us, audio_language,
                        subtitle_language, poster_id, fanart_id, available, inode, size,
                        mtime_sec, mtime_nsec, probed, root_id
                 FROM items",
                false,
            )
        } else {
            (
                "SELECT id, rel_path, kind, series_key, parent_id, title, has_year, year,
                        has_season, season, has_episode, episode, duration_us, audio_language,
                        subtitle_language, poster_id, fanart_id, available, inode, size,
                        mtime_sec, mtime_nsec, probed, root_id
                 FROM items WHERE root_id = ?1",
                true,
            )
        };
        let mut stmt = self.conn.prepare(sql).map_err(|_| ErrorCode::Internal)?;
        let map = row_from;
        let collected = if one {
            stmt.query_map([root_id], map)
                .map_err(|_| ErrorCode::Internal)?
                .collect::<Result<Vec<_>, _>>()
        } else {
            stmt.query_map([], map)
                .map_err(|_| ErrorCode::Internal)?
                .collect::<Result<Vec<_>, _>>()
        };
        collected.map_err(|_| ErrorCode::Internal)
    }

    fn item_row(&self, id: &str) -> Result<Option<Row>, ErrorCode> {
        self.conn
            .query_row(
                "SELECT id, rel_path, kind, series_key, parent_id, title, has_year, year,
                        has_season, season, has_episode, episode, duration_us, audio_language,
                        subtitle_language, poster_id, fanart_id, available, inode, size,
                        mtime_sec, mtime_nsec, probed, root_id
                 FROM items WHERE id = ?1",
                [id],
                row_from,
            )
            .optional()
            .map_err(|_| ErrorCode::Internal)
    }

    fn root_path_of(&self, row: &Row) -> Result<PathBuf, ErrorCode> {
        let path: String = self
            .conn
            .query_row(
                "SELECT path FROM roots WHERE id = ?1",
                [&row.root_id],
                |row| row.get(0),
            )
            .map_err(|_| ErrorCode::NotFound)?;
        Ok(PathBuf::from(path))
    }

    fn resume_row(&self, id: &str) -> Result<Option<Resume>, ErrorCode> {
        self.conn
            .query_row(
                "SELECT content_id, position_us, duration_us, completed, observed_at_us
                 FROM resumes WHERE content_id = ?1",
                [id],
                |row| {
                    Ok(Resume {
                        content_id: row.get(0)?,
                        position_us: row.get(1)?,
                        duration_us: row.get(2)?,
                        completed: row.get::<_, i64>(3)? != 0,
                        observed_at_us: row.get::<_, i64>(4)? as u64,
                    })
                },
            )
            .optional()
            .map_err(|_| ErrorCode::Internal)
    }

    fn progress_of(&self, id: &str) -> Result<Progress, ErrorCode> {
        Ok(self
            .resume_row(id)?
            .map(|resume| Progress {
                position_us: resume.position_us,
                duration_us: resume.duration_us,
                completed: resume.completed,
            })
            .unwrap_or(Progress {
                position_us: 0,
                duration_us: -1,
                completed: false,
            }))
    }

    fn write_progress(&self, id: &str, progress: &Progress) -> Result<(), ErrorCode> {
        let observed = now_us();
        self.conn
            .execute(
                "INSERT INTO resumes (content_id, position_us, duration_us, completed, observed_at_us)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(content_id) DO UPDATE SET
                   position_us = excluded.position_us,
                   duration_us = excluded.duration_us,
                   completed = excluded.completed,
                   observed_at_us = excluded.observed_at_us",
                params![
                    id,
                    progress.position_us,
                    progress.duration_us,
                    flag(progress.completed),
                    i64::try_from(observed).unwrap_or(i64::MAX),
                ],
            )
            .map_err(|_| ErrorCode::Internal)?;
        Ok(())
    }
}

fn seed_collections(conn: &Connection) -> Result<(), ErrorCode> {
    for (kind, title) in [("film", "Films"), ("series", "Series"), ("other", "Other")] {
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM collections WHERE kind = ?1",
                [kind],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| ErrorCode::Internal)?;
        if exists.is_none() {
            conn.execute(
                "INSERT INTO collections (kind, id, title) VALUES (?1, ?2, ?3)",
                params![kind, Uuid::new_v4().to_string(), title],
            )
            .map_err(|_| ErrorCode::Internal)?;
        }
    }
    Ok(())
}

fn row_item(row: &Row, collections: &[Collection]) -> Result<Item, ErrorCode> {
    let collection_kind = match row.kind.as_str() {
        "film" => "film",
        "series" | "episode" => "series",
        _ => "other",
    };
    let collection_id = collections
        .iter()
        .find(|collection| collection.kind == collection_kind)
        .map(|collection| collection.id.clone())
        .ok_or(ErrorCode::Internal)?;
    Ok(Item {
        id: row.id.clone(),
        collection_id,
        parent_id: row.parent_id.clone(),
        title: row.title.clone(),
        kind: row.kind.clone(),
        has_year: row.has_year,
        year: if row.has_year { row.year } else { 0 },
        has_season: row.has_season,
        season: if row.has_season { row.season } else { 0 },
        has_episode: row.has_episode,
        episode: if row.has_episode { row.episode } else { 0 },
        duration_us: row.duration_us,
        poster: row.poster_id.clone(),
        fanart: row.fanart_id.clone(),
        available: row.available,
    })
}

fn kind_order(kind: &str) -> u8 {
    match kind {
        "series" => 0,
        "episode" => 1,
        "film" => 2,
        _ => 3,
    }
}

fn flag(value: bool) -> i64 {
    i64::from(value)
}

fn row_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        root_id: row.get(23)?,
        id: row.get(0)?,
        rel_path: row.get(1)?,
        kind: row.get(2)?,
        series_key: row.get(3)?,
        parent_id: row.get(4)?,
        title: row.get(5)?,
        has_year: row.get::<_, i64>(6)? != 0,
        year: row.get(7)?,
        has_season: row.get::<_, i64>(8)? != 0,
        season: row.get(9)?,
        has_episode: row.get::<_, i64>(10)? != 0,
        episode: row.get(11)?,
        duration_us: row.get(12)?,
        audio: row.get(13)?,
        subtitle: row.get(14)?,
        poster_id: row.get(15)?,
        fanart_id: row.get(16)?,
        available: row.get::<_, i64>(17)? != 0,
        inode: row.get(18)?,
        size: row.get(19)?,
        mtime_sec: row.get(20)?,
        mtime_nsec: row.get(21)?,
        probed: row.get::<_, i64>(22)? != 0,
    })
}

fn now_us() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros(),
    )
    .unwrap_or(u64::MAX)
}

pub(crate) fn normalize_root(path: &Path) -> Result<PathBuf, ErrorCode> {
    if !path.is_absolute() {
        return Err(ErrorCode::InvalidArgument);
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return Err(ErrorCode::InvalidArgument);
                }
            }
            Component::RootDir => out.push("/"),
            Component::Normal(part) => out.push(part),
            Component::Prefix(_) => return Err(ErrorCode::InvalidArgument),
        }
    }
    if out == Path::new("/") || out.as_os_str().is_empty() {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(out)
}

/// A root is available when it can be read and is not the empty mount point
/// of a share that is away (ADR-0056, ADR-0115). A folder with any entry is
/// never the empty mount point, whatever the tables say.
fn root_available(path: &Path, mounts: &MountTables) -> bool {
    let Ok(mut entries) = fs::read_dir(path) else {
        return false;
    };
    entries.next().is_some() || !mounts.away(path)
}

fn contained(root: &Path, path: &Path) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    path.starts_with(root)
}

type ScanBaseline = HashMap<String, (String, bool)>;

fn changed_during_scan(row: &Row, baseline: &ScanBaseline) -> bool {
    baseline
        .get(&row.id)
        .is_none_or(|(rel, available)| *rel != row.rel_path || *available != row.available)
}

struct RootScan {
    artwork: parse::ArtworkIndex,
    path: PathBuf,
    readable: bool,
    truncated: bool,
    files: Vec<DiskFile>,
    dirs: Vec<String>,
}

fn discover(settings: &Settings, mounts: &MountTables) -> Vec<RootScan> {
    settings
        .roots
        .iter()
        .map(|path| {
            let mut artwork = parse::ArtworkIndex::default();
            if !root_available(path, mounts) {
                return RootScan {
                    artwork,
                    path: path.clone(),
                    readable: false,
                    truncated: false,
                    files: Vec::new(),
                    dirs: Vec::new(),
                };
            }
            let mut truncated = false;
            let mut paths = Vec::new();
            let mut dirs = Vec::new();
            walk(
                path,
                path,
                0,
                &settings.roots,
                &mut paths,
                &mut dirs,
                &mut truncated,
            );
            let files = paths
                .iter()
                .filter_map(|file| {
                    disk_file(path, file, &settings.recognition, &mut artwork)
                        .ok()
                        .flatten()
                })
                .collect();
            RootScan {
                artwork,
                path: path.clone(),
                readable: true,
                truncated,
                files,
                dirs,
            }
        })
        .collect()
}

fn pair_files(existing: &[Row], mut files: Vec<DiskFile>) -> Vec<(DiskFile, Option<Row>)> {
    let mut paths = HashMap::new();
    let mut inodes = HashMap::<i64, Vec<&Row>>::new();
    for row in existing.iter().filter(|row| row.kind != "series") {
        if let Some(inode) = row.inode {
            inodes.entry(inode).or_default().push(row);
        }
        // The unavailable history of a displaced item can share a path
        // with the live row after the original link has disappeared.
        let entry = paths.entry(row.rel_path.as_str()).or_insert(row);
        if row.available {
            *entry = row;
        }
    }
    // Pick the representative before assigning UUIDs. If two known paths
    // become aliases, prefer the one that kept its file. Reserve path matches
    // before considering renames and break ties independently of readdir order.
    let priority = |file: &DiskFile| match paths.get(file.rel.as_str()) {
        Some(row) if row.available && same_fingerprint(row, file) => 0,
        Some(row) if row.available => 1,
        Some(_) => 2,
        None => 3,
    };
    files.sort_unstable_by(|a, b| {
        priority(a)
            .cmp(&priority(b))
            .then_with(|| a.rel.cmp(&b.rel))
    });
    let mut claimed = HashSet::new();
    let mut seen_inodes = HashSet::new();
    let mut paired = Vec::new();
    for file in files {
        if file.inode.is_some_and(|inode| !seen_inodes.insert(inode)) {
            continue;
        }
        let path = paths
            .get(file.rel.as_str())
            .copied()
            .filter(|row| !claimed.contains(&row.id));
        // A live path wins. An unavailable path may be the displaced alias,
        // so consult the surviving file's fingerprint before restoring it.
        let matched = path
            .filter(|row| row.available)
            .or_else(|| {
                inodes
                    .get(&file.inode?)?
                    .iter()
                    .copied()
                    .filter(|row| {
                        !claimed.contains(&row.id)
                            && (row.available || path.is_none() || row.rel_path == file.rel)
                            && same_fingerprint(row, &file)
                    })
                    .max_by_key(|row| (row.available, row.rel_path == file.rel))
            })
            .or(path);
        if let Some(row) = matched {
            claimed.insert(row.id.clone());
        }
        paired.push((file, matched.cloned()));
    }
    paired
}

fn attach_probes(
    store: &Store,
    settings: &Settings,
    discovered: &mut [RootScan],
) -> Result<(), ErrorCode> {
    if !settings.probe {
        return Ok(());
    }
    let mut jobs = Vec::new();
    let mut targets = Vec::new();
    for (root_index, root) in discovered.iter().enumerate() {
        if !root.readable {
            continue;
        }
        let existing = store.rows_for_path(&root.path)?;
        let paired = pair_files(&existing, root.files.clone());
        for (file, old) in &paired {
            if !needs_probe(file, old.as_ref()) {
                continue;
            }
            let Some(file_index) = root.files.iter().position(|candidate| {
                candidate.absolute == file.absolute && candidate.rel == file.rel
            }) else {
                continue;
            };
            targets.push(file.absolute.clone());
            jobs.push((root_index, file_index));
        }
    }
    let probed = probe_many(&settings.ffprobe, &targets);
    for ((root_index, file_index), result) in jobs.into_iter().zip(probed) {
        discovered[root_index].files[file_index].fresh_probe = result;
    }
    Ok(())
}

/// Walks and probes without holding `store`, then locks only to write the catalogue.
/// Paths and availability captured before the walk protect rows created or
/// remapped while the lock is released, including during ffprobe. Returns each
/// configured root with whether it could be read: an unreadable root, such as
/// an unmounted share, keeps its items as unavailable.
pub fn scan_shared(
    store: &std::sync::Mutex<Store>,
    settings: &Settings,
) -> Result<Vec<(PathBuf, bool)>, ErrorCode> {
    let (baseline, mounts) = {
        let guard = store.lock().map_err(|_| ErrorCode::Internal)?;
        (guard.scan_baseline()?, guard.mounts.clone())
    };
    let mounts = mounts.unwrap_or_else(MountTables::system);
    let mut discovered = discover(settings, &mounts);
    let probed = {
        let guard = store.lock().map_err(|_| ErrorCode::Internal)?;
        let mut jobs = Vec::new();
        if settings.probe {
            for (root_index, root) in discovered.iter().enumerate() {
                if !root.readable {
                    continue;
                }
                let existing = guard.rows_for_path(&root.path)?;
                let paired = pair_files(&existing, root.files.clone());
                for (file, old) in &paired {
                    if !needs_probe(file, old.as_ref()) {
                        continue;
                    }
                    let Some(file_index) = root.files.iter().position(|candidate| {
                        candidate.absolute == file.absolute && candidate.rel == file.rel
                    }) else {
                        continue;
                    };
                    jobs.push((root_index, file_index, file.absolute.clone()));
                }
            }
        }
        jobs
    };
    if settings.probe {
        let targets: Vec<PathBuf> = probed.iter().map(|(_, _, path)| path.clone()).collect();
        let results = probe_many(&settings.ffprobe, &targets);
        for ((root_index, file_index, _), result) in probed.into_iter().zip(results) {
            discovered[root_index].files[file_index].fresh_probe = result;
        }
    }
    let mut guard = store.lock().map_err(|_| ErrorCode::Internal)?;
    guard.commit_discovered(settings, discovered, &baseline)
}

fn walk(
    root: &Path,
    dir: &Path,
    depth: usize,
    configured: &[PathBuf],
    out: &mut Vec<PathBuf>,
    dirs: &mut Vec<String>,
    truncated: &mut bool,
) {
    if *truncated || depth > MAX_DEPTH {
        *truncated = true;
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    if let Some(rel) = relative(root, dir) {
        dirs.push(rel);
    }
    for entry in entries.flatten() {
        if out.len() >= MAX_FILES || dirs.len() >= MAX_FILES {
            *truncated = true;
            return;
        }
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            if parse::is_video(&path) && regular_file_inside(root, &path) {
                out.push(path);
            }
            continue;
        }
        if meta.is_dir() {
            if configured.iter().any(|other| other == &path) && path != root {
                continue;
            }
            walk(root, &path, depth + 1, configured, out, dirs, truncated);
        } else if meta.is_file() && parse::is_video(&path) {
            out.push(path);
        }
    }
}

fn regular_file_inside(root: &Path, path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file()) && contained(root, path)
}

fn disk_file(
    root: &Path,
    path: &Path,
    rules: &Rules,
    artwork: &mut parse::ArtworkIndex,
) -> Result<Option<DiskFile>, ErrorCode> {
    let Some(rel) = relative(root, path) else {
        return Ok(None);
    };
    let Some(mut parsed) = parse::parse_video_with(root, path, rules) else {
        return Ok(None);
    };
    let nfo_path = path.with_extension("nfo");
    let nfo = parse::read_nfo(&nfo_path, root).unwrap_or_default();
    parse::apply_nfo(&mut parsed, &nfo);
    let Ok(meta) = fs::metadata(path) else {
        return Ok(None);
    };
    if !meta.is_file() {
        return Ok(None);
    }
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    let directory = path.parent().unwrap_or(root);
    let episode = parsed.kind == parse::Kind::Episode;
    let (poster, fanart) = artwork.resolve(root, directory, stem, episode);
    Ok(Some(DiskFile {
        rel,
        absolute: path.to_path_buf(),
        parsed,
        description: nfo.description.unwrap_or_default(),
        inode: i64::try_from(meta.ino()).ok(),
        size: i64::try_from(meta.len()).ok(),
        mtime_sec: meta.mtime(),
        mtime_nsec: meta.mtime_nsec(),
        has_poster: poster.is_some(),
        has_fanart: fanart.is_some(),
        fresh_probe: None,
    }))
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_str()?;
                if text.is_empty() || text == "." || text == ".." || text.contains('\0') {
                    return None;
                }
                parts.push(text.to_string());
            }
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn same_fingerprint(row: &Row, file: &DiskFile) -> bool {
    row.inode.is_some()
        && row.inode == file.inode
        && row.size == file.size
        && row.mtime_sec == Some(file.mtime_sec)
        && row.mtime_nsec == Some(file.mtime_nsec)
}

fn needs_probe(file: &DiskFile, old: Option<&Row>) -> bool {
    !matches!(old, Some(old) if old.probed && same_fingerprint(old, file))
}

fn file_row(root_id: &str, file: DiskFile, old: Option<Row>) -> Row {
    let id = old
        .as_ref()
        .map(|row| row.id.clone())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let (duration, audio, subtitle, probed) =
        if let Some((duration, audio, subtitle)) = file.fresh_probe.clone() {
            (duration, audio, subtitle, true)
        } else if let Some(old) = old.as_ref() {
            if old.probed && same_fingerprint(old, &file) {
                (
                    old.duration_us,
                    old.audio.clone(),
                    old.subtitle.clone(),
                    true,
                )
            } else {
                (
                    old.duration_us,
                    old.audio.clone(),
                    old.subtitle.clone(),
                    false,
                )
            }
        } else {
            (-1, String::new(), String::new(), false)
        };
    let poster_id = if file.has_poster {
        old.as_ref()
            .map(|row| row.poster_id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string())
    } else {
        String::new()
    };
    let fanart_id = if file.has_fanart {
        old.as_ref()
            .map(|row| row.fanart_id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string())
    } else {
        String::new()
    };
    let kind = match file.parsed.kind {
        Kind::Film => "film",
        Kind::Episode => "episode",
    };
    Row {
        root_id: root_id.to_string(),
        id,
        rel_path: file.rel,
        kind: kind.to_string(),
        series_key: file.parsed.series_key,
        parent_id: String::new(),
        title: file.parsed.title,
        has_year: file.parsed.has_year,
        year: file.parsed.year,
        has_season: file.parsed.has_season,
        season: file.parsed.season,
        has_episode: file.parsed.has_episode,
        episode: file.parsed.episode,
        duration_us: duration,
        audio,
        subtitle,
        poster_id,
        fanart_id,
        available: true,
        inode: file.inode,
        size: file.size,
        mtime_sec: Some(file.mtime_sec),
        mtime_nsec: Some(file.mtime_nsec),
        probed,
    }
}

/// A name-grouped series can have local metadata without changing its identity.
/// Never choose one sibling season or borrow a mixed folder's series sidecars.
fn named_series_folders(rows: &[Row], rules: &Rules) -> HashMap<String, String> {
    let mut parents: HashMap<&str, Option<&Path>> = HashMap::new();
    let mut owners: HashMap<&Path, Option<&str>> = HashMap::new();
    for row in rows.iter().filter(|row| row.kind != "series") {
        let Some(parent) = Path::new(&row.rel_path).parent() else {
            continue;
        };
        let owner = (row.kind == "episode").then_some(row.series_key.as_str());
        owners
            .entry(parent)
            .and_modify(|known| {
                if *known != owner {
                    *known = None;
                }
            })
            .or_insert(owner);
        if row.kind == "episode" && row.series_key.starts_with("name:") {
            parents
                .entry(&row.series_key)
                .and_modify(|known| {
                    if *known != Some(parent) {
                        *known = None;
                    }
                })
                .or_insert(Some(parent));
        }
    }
    parents
        .into_iter()
        .filter_map(|(key, parent)| {
            let parent = parent?;
            if parent.as_os_str().is_empty()
                || !parent
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
                || owners.get(parent) != Some(&Some(key))
                || parse::named_season_series_key(parent.file_name()?.to_str()?, rules).as_deref()
                    != Some(key)
            {
                return None;
            }
            Some((key.to_string(), parent.to_str()?.to_string()))
        })
        .collect()
}

fn link_series(
    root: &Path,
    rows: &mut Vec<Row>,
    existing: Vec<Row>,
    metas: &HashMap<String, SeriesMeta>,
    descriptions: &mut HashMap<String, String>,
    rules: &Rules,
    artwork: &mut parse::ArtworkIndex,
) {
    let mut pool = existing;
    let named_folders = named_series_folders(rows, rules);
    // An incremental import prepares metadata only for its own episode, which
    // need not be the first existing row of the name-grouped series.
    let mut named_metas = HashMap::new();
    for row in rows.iter().filter(|row| row.kind == "episode") {
        if row.series_key.starts_with("name:")
            && let Some(meta) = metas.get(&row.id)
        {
            named_metas.entry(row.series_key.clone()).or_insert(meta);
        }
    }
    let mut created: HashMap<String, String> = HashMap::new();
    let episodes: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.kind == "episode")
        .map(|(index, _)| index)
        .collect();
    for index in episodes {
        let key = rows[index].series_key.clone();
        if key.is_empty() {
            continue;
        }
        if let Some(id) = created.get(&key) {
            rows[index].parent_id = id.clone();
            if rows[index].available
                && let Some(series) = rows.iter_mut().find(|row| row.id == *id)
            {
                series.available = true;
            }
            continue;
        }
        let dir = key.strip_prefix("dir:").unwrap_or("").to_string();
        let metadata_dir = if dir.is_empty() {
            named_folders.get(&key).map(String::as_str).unwrap_or("")
        } else {
            &dir
        };
        let inode = series_inode(root, &dir);
        let position = pool.iter().position(|row| {
            row.series_key == key || (inode.is_some() && !dir.is_empty() && row.inode == inode)
        });
        let mut series = if let Some(position) = position {
            pool.remove(position)
        } else {
            blank_series(&rows[index].root_id, &key, inode)
        };
        series.series_key = key.clone();
        series.rel_path = if metadata_dir.is_empty() {
            key.clone()
        } else {
            format!("dir:{metadata_dir}")
        };
        series.inode = inode;
        series.parent_id.clear();
        series.available = rows[index].available;
        if let Some(meta) = metas
            .get(&rows[index].id)
            .or_else(|| named_metas.get(&key).copied())
        {
            if key.starts_with("name:") {
                series.has_year = meta.has_year;
                series.year = meta.year;
            }
            if !meta.title.is_empty() {
                series.title = meta.title.clone();
            }
            if meta.has_year {
                series.has_year = true;
                series.year = meta.year;
            }
        }
        if !metadata_dir.is_empty() {
            descriptions.insert(series.id.clone(), String::new());
            if let Some(nfo) = parse::read_nfo(&root.join(metadata_dir).join("tvshow.nfo"), root) {
                descriptions.insert(series.id.clone(), nfo.description.unwrap_or_default());
                if let Some(title) = nfo.title {
                    series.title = title;
                }
                if let Some(year) = nfo.year {
                    series.has_year = true;
                    series.year = year;
                }
            }
            let (poster, fanart) = artwork.resolve(root, &root.join(metadata_dir), "*", false);
            series.poster_id = art_id(poster.is_some(), &series.poster_id);
            series.fanart_id = art_id(fanart.is_some(), &series.fanart_id);
        } else if key.starts_with("name:") {
            series.poster_id.clear();
            series.fanart_id.clear();
            descriptions.insert(series.id.clone(), String::new());
        }
        let id = series.id.clone();
        rows[index].parent_id = id.clone();
        created.insert(key, id);
        rows.push(series);
    }
    for mut series in pool {
        if created.values().any(|id| id == &series.id) {
            continue;
        }
        series.available = false;
        rows.push(series);
    }
    let live: HashSet<String> = rows
        .iter()
        .filter(|row| row.kind == "episode" && row.available)
        .map(|row| row.parent_id.clone())
        .collect();
    for row in rows.iter_mut().filter(|row| row.kind == "series") {
        row.available = live.contains(&row.id);
        // Match films/episodes: an unavailable series keeps known metadata.
        if !row.available {
            descriptions.remove(&row.id);
        }
    }
}

fn blank_series(root_id: &str, key: &str, inode: Option<i64>) -> Row {
    Row {
        root_id: root_id.to_string(),
        id: Uuid::new_v4().to_string(),
        rel_path: key.to_string(),
        kind: "series".into(),
        series_key: key.to_string(),
        parent_id: String::new(),
        title: key
            .strip_prefix("name:")
            .or_else(|| key.strip_prefix("dir:"))
            .unwrap_or(key)
            .to_string(),
        has_year: false,
        year: 0,
        has_season: false,
        season: 0,
        has_episode: false,
        episode: 0,
        duration_us: -1,
        audio: String::new(),
        subtitle: String::new(),
        poster_id: String::new(),
        fanart_id: String::new(),
        available: true,
        inode,
        size: None,
        mtime_sec: None,
        mtime_nsec: None,
        probed: false,
    }
}

fn art_id(present: bool, current: &str) -> String {
    if !present {
        String::new()
    } else if current.is_empty() {
        Uuid::new_v4().to_string()
    } else {
        current.to_string()
    }
}

fn series_inode(root: &Path, dir: &str) -> Option<i64> {
    if dir.is_empty() {
        return None;
    }
    let meta = fs::metadata(root.join(dir)).ok()?;
    i64::try_from(meta.ino()).ok()
}

fn probe_many(command: &Path, files: &[PathBuf]) -> Vec<Option<(i64, String, String)>> {
    if files.len() <= 1 {
        return files.iter().map(|path| probe_one(command, path)).collect();
    }
    let results = std::sync::Mutex::new(vec![None; files.len()]);
    let next = std::sync::atomic::AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if index >= files.len() {
                        break;
                    }
                    let probed = probe_one(command, &files[index]);
                    if let Ok(mut slot) = results.lock() {
                        slot[index] = probed;
                    }
                }
            });
        }
    });
    results
        .into_inner()
        .unwrap_or_else(|poison| poison.into_inner())
}

fn probe_one(command: &Path, file: &Path) -> Option<(i64, String, String)> {
    let mut child = Command::new(command)
        .args([
            "-v",
            "quiet",
            // Downloaded files are untrusted; a playlist or reference file
            // must not make ffprobe open anything but local files (#600).
            "-protocol_whitelist",
            "file",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            "--",
        ])
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // The JSON of a file with many streams or attachments is larger than the
    // pipe buffer, so stdout is drained while ffprobe runs (#600).
    let stdout = child.stdout.take()?;
    let reader = thread::spawn(move || read_probe_output(stdout));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() > PROBE_TIMEOUT => break None,
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    let Some(status) = status else {
        // The reader ends once the pipe closes; it is not joined, because a
        // process the probe started may still hold the pipe open.
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    let body = reader.join().ok().flatten()?;
    if !status.success() {
        return None;
    }
    parse_probe(&body)
}

/// Reads ffprobe's stdout up to `PROBE_OUTPUT_LIMIT` and discards the rest,
/// so the child never blocks on a full pipe. Output over the limit is not
/// parsed.
fn read_probe_output(stdout: impl Read) -> Option<String> {
    let mut stdout = stdout;
    let mut body = Vec::new();
    (&mut stdout)
        .take(PROBE_OUTPUT_LIMIT + 1)
        .read_to_end(&mut body)
        .ok()?;
    if body.len() as u64 > PROBE_OUTPUT_LIMIT {
        let _ = std::io::copy(&mut stdout, &mut std::io::sink());
        return None;
    }
    String::from_utf8(body).ok()
}

fn parse_probe(body: &str) -> Option<(i64, String, String)> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let duration = value
        .get("format")
        .and_then(|format| format.get("duration"))
        .and_then(|duration| duration.as_str())
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map(|seconds| (seconds * 1_000_000.0).round())
        .filter(|micros| *micros <= i64::MAX as f64)
        .map(|micros| micros as i64)
        .unwrap_or(-1);
    let audio = stream_language(value.get("streams"), "audio");
    let subtitle = stream_language(value.get("streams"), "subtitle");
    Some((duration, audio, subtitle))
}

fn stream_language(streams: Option<&serde_json::Value>, kind: &str) -> String {
    let Some(streams) = streams.and_then(|value| value.as_array()) else {
        return String::new();
    };
    for stream in streams {
        if stream.get("codec_type").and_then(|value| value.as_str()) != Some(kind) {
            continue;
        }
        let Some(language) = stream
            .get("tags")
            .and_then(|tags| tags.get("language"))
            .and_then(|value| value.as_str())
        else {
            continue;
        };
        let tag = language.trim().to_ascii_lowercase().replace('_', "-");
        if media::language_tag(&tag).is_ok() {
            return tag;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{LazyLock, Mutex};

    static PROGRESS_SQL: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));

    #[test]
    fn artwork_reads_are_per_directory_and_expire_between_scans() {
        let dir = std::env::temp_dir().join(format!("arinn-artwork-{}", Uuid::new_v4()));
        let root = dir.join("media");
        fs::create_dir_all(&root).unwrap();
        let settings = Settings {
            roots: vec![root.clone(), dir.join("offline")],
            probe: false,
            ..Settings::default()
        };
        let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
        store.use_mount_tables(MountTables::default());
        for count in [1, 32, 128] {
            for number in 0..count {
                fs::write(root.join(format!("Film{number}.mkv")), b"video").unwrap();
            }
            if count == 32 {
                fs::write(root.join("pOsTeR.Jpg"), b"art").unwrap();
            } else if count == 128 {
                fs::remove_file(root.join("pOsTeR.Jpg")).unwrap();
            }
            parse::ARTWORK_READS.set(0);
            store.scan(&settings).unwrap();
            assert_eq!(parse::ARTWORK_READS.get(), 1, "{count} films");
            let items = store.snapshot().unwrap().1;
            assert_eq!(items.len(), count);
            assert!(
                items
                    .iter()
                    .all(|row| row.poster.is_empty() == (count != 32))
            );
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn named_season_sidecars_refresh_without_changing_series_identity() {
        let dir = std::env::temp_dir().join(format!("arinn-season-art-{}", Uuid::new_v4()));
        let root = dir.join("media");
        let season = root.join("Show 2nd Season");
        fs::create_dir_all(&season).unwrap();
        for number in 1..=2 {
            fs::write(
                season.join(format!("Show 2nd Season - {number:02}.mkv")),
                b"video",
            )
            .unwrap();
        }
        let settings = Settings {
            roots: vec![root.clone()],
            probe: false,
            ..Settings::default()
        };
        let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
        store.use_mount_tables(MountTables::default());
        store.scan(&settings).unwrap();
        let before = store.snapshot().unwrap().1;
        let id = before
            .iter()
            .find(|i| i.kind == "series")
            .unwrap()
            .id
            .clone();
        let episode = before.iter().find(|i| i.kind == "episode").unwrap();
        store
            .set_progress(&episode.id, 12_000_000, 120_000_000, false)
            .unwrap();
        let resumes = store.resumes().unwrap();
        let additions = store.additions().unwrap();
        fs::write(season.join("tvshow.nfo"), "<tvshow><title>Локальное название</title><year>2026</year><plot>Описание сериала.</plot></tvshow>").unwrap();
        let jpeg = b"\xff\xd8\xff\xe0fixture";
        let png = b"\x89PNG\r\n\x1a\nfixture";
        fs::write(season.join("poster.jpg"), jpeg).unwrap();
        fs::write(season.join("fanart.png"), png).unwrap();
        store.scan(&settings).unwrap();
        let after = store.snapshot().unwrap().1;
        let series = after.iter().find(|i| i.kind == "series").unwrap();
        assert_eq!(series.id, id);
        assert_eq!(series.title, "Локальное название");
        assert!(series.has_year && series.year == 2026);
        assert_eq!(store.descriptions().unwrap()[&id], "Описание сериала.");
        for (asset, bytes) in [
            (&series.poster, jpeg.as_slice()),
            (&series.fanart, png.as_slice()),
        ] {
            assert!(!asset.is_empty());
            assert_eq!(
                store
                    .asset_source(asset, &settings.roots)
                    .unwrap()
                    .read()
                    .unwrap()
                    .data,
                bytes
            );
        }
        assert_eq!(store.resumes().unwrap(), resumes);
        assert_eq!(store.additions().unwrap(), additions);
        assert!(before.iter().all(|old| {
            after
                .iter()
                .any(|new| new.id == old.id && new.parent_id == old.parent_id)
        }));
        assert_eq!(
            store
                .load_all()
                .unwrap()
                .iter()
                .find(|r| r.id == id)
                .unwrap()
                .series_key,
            "name:show"
        );
        store.scan(&settings).unwrap();
        assert_eq!(store.snapshot().unwrap().1, after);
        assert_eq!(store.resumes().unwrap(), resumes);
        let root_id = store.root_id(&root).unwrap();
        fs::remove_file(season.join("tvshow.nfo")).unwrap();
        store
            .upsert_file(
                &root_id,
                &root,
                &season.join("Show 2nd Season - 02.mkv"),
                &settings,
            )
            .unwrap();
        let refreshed = store.snapshot().unwrap().1;
        let refreshed = refreshed.iter().find(|i| i.kind == "series").unwrap();
        assert_eq!(refreshed.title, "Show");
        assert!(!refreshed.has_year);
        fs::write(season.join("tvshow.nfo"), "<tvshow><title>Локальное название</title><year>2026</year><plot>Описание сериала.</plot></tvshow>").unwrap();
        store.scan(&settings).unwrap();
        // A second season must still join the same series, without choosing
        // one of two sibling folders as the source of series-wide metadata.
        let other = root.join("Show 3rd Season");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("Show 3rd Season - 01.mkv"), b"video").unwrap();
        store
            .upsert_file(
                &root_id,
                &root,
                &other.join("Show 3rd Season - 01.mkv"),
                &settings,
            )
            .unwrap();
        let items = store.snapshot().unwrap().1;
        let grouped: Vec<_> = items.iter().filter(|i| i.kind == "series").collect();
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].id, id);
        assert_eq!(grouped[0].title, "Show");
        assert!(!grouped[0].has_year);
        assert!(grouped[0].poster.is_empty() && grouped[0].fanart.is_empty());
        assert!(!store.descriptions().unwrap().contains_key(&id));
        assert!(
            items
                .iter()
                .filter(|i| i.kind == "episode")
                .all(|i| i.parent_id == id)
        );
        assert_eq!(store.resumes().unwrap(), resumes);
        store.scan(&settings).unwrap();
        assert_eq!(store.snapshot().unwrap().1, items);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn named_series_do_not_borrow_root_or_mixed_folder_sidecars() {
        for folder in ["", "Season 2"] {
            let dir = std::env::temp_dir().join(format!("arinn-season-mixed-{}", Uuid::new_v4()));
            let root = dir.join("media");
            let parent = root.join(folder);
            fs::create_dir_all(&parent).unwrap();
            for title in ["Alpha", "Beta"] {
                fs::write(parent.join(format!("{title} S02E01.mkv")), b"video").unwrap();
            }
            fs::write(
                parent.join("tvshow.nfo"),
                "<tvshow><title>Wrong series</title><plot>Wrong plot</plot></tvshow>",
            )
            .unwrap();
            fs::write(parent.join("poster.jpg"), b"\xff\xd8\xff\xe0fixture").unwrap();
            let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
            store.use_mount_tables(MountTables::default());
            let settings = Settings {
                roots: vec![root],
                probe: false,
                ..Settings::default()
            };
            store.scan(&settings).unwrap();
            let items = store.snapshot().unwrap().1;
            let series: Vec<_> = items.iter().filter(|i| i.kind == "series").collect();
            assert_eq!(series.len(), 2);
            for item in series {
                assert!(["Alpha", "Beta"].contains(&item.title.as_str()));
                assert!(item.poster.is_empty() && item.fanart.is_empty());
                assert!(!store.descriptions().unwrap().contains_key(&item.id));
            }
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn named_season_sidecars_cannot_escape_the_root() {
        let dir = std::env::temp_dir().join(format!("arinn-season-boundary-{}", Uuid::new_v4()));
        let root = dir.join("media");
        let parent = root.join("Show TV2");
        fs::create_dir_all(&parent).unwrap();
        fs::write(parent.join("01.mkv"), b"video").unwrap();
        fs::write(
            dir.join("outside.nfo"),
            "<tvshow><title>Outside</title><plot>Outside plot</plot></tvshow>",
        )
        .unwrap();
        fs::write(dir.join("outside.jpg"), b"\xff\xd8\xff\xe0fixture").unwrap();
        std::os::unix::fs::symlink(dir.join("outside.nfo"), parent.join("tvshow.nfo")).unwrap();
        std::os::unix::fs::symlink(dir.join("outside.jpg"), parent.join("poster.jpg")).unwrap();
        let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
        store.use_mount_tables(MountTables::default());
        store
            .scan(&Settings {
                roots: vec![root],
                probe: false,
                ..Settings::default()
            })
            .unwrap();
        let items = store.snapshot().unwrap().1;
        let series = items.iter().find(|i| i.kind == "series").unwrap();
        assert_eq!(series.title, "Show");
        assert!(series.poster.is_empty());
        assert!(!store.descriptions().unwrap().contains_key(&series.id));
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn partial_import_does_not_make_a_generic_season_folder_exclusive() {
        let dir = std::env::temp_dir().join(format!("arinn-season-partial-{}", Uuid::new_v4()));
        let root = dir.join("media");
        let parent = root.join("Season 2");
        fs::create_dir_all(&parent).unwrap();
        let settings = Settings {
            roots: vec![root.clone()],
            probe: false,
            ..Settings::default()
        };
        let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
        store.use_mount_tables(MountTables::default());
        store.scan(&settings).unwrap();
        let root_id = store.root_id(&root).unwrap();
        for name in ["Alpha S02E01.mkv", "Beta S02E01.mkv"] {
            fs::write(parent.join(name), b"video").unwrap();
        }
        fs::write(
            parent.join("tvshow.nfo"),
            "<tvshow><title>Wrong series</title><plot>Wrong plot</plot></tvshow>",
        )
        .unwrap();
        fs::write(parent.join("poster.jpg"), b"\xff\xd8\xff\xe0fixture").unwrap();
        // Only Alpha has reached the catalogue, as during an individual import
        // or a truncated scan. The bare season folder does not identify a show.
        store
            .upsert_file(&root_id, &root, &parent.join("Alpha S02E01.mkv"), &settings)
            .unwrap();
        let items = store.snapshot().unwrap().1;
        let series = items.iter().find(|i| i.kind == "series").unwrap();
        assert_eq!(series.title, "Alpha");
        assert!(series.poster.is_empty() && series.fanart.is_empty());
        assert!(!store.descriptions().unwrap().contains_key(&series.id));
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    fn capture_progress_sql(event: rusqlite::trace::TraceEvent<'_>) {
        if let rusqlite::trace::TraceEvent::Stmt(_, sql) = event {
            PROGRESS_SQL.lock().unwrap().push(sql.to_string());
        }
    }

    #[test]
    fn legacy_dates_stay_unknown_and_recent_results_are_bounded_and_tie_sorted() {
        let dir = std::env::temp_dir().join(format!("arinn-additions-{}", Uuid::new_v4()));
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        let database = dir.join("library.sqlite3");
        fs::write(root.join("Legacy.mkv"), b"old").unwrap();
        let settings = Settings {
            roots: vec![root.clone()],
            probe: false,
            ..Settings::default()
        };
        let mut store = Store::open(&database).unwrap();
        store.use_mount_tables(MountTables::default());
        store.scan(&settings).unwrap();
        let legacy = store.additions().unwrap()[0].id.clone();
        // Simulate upgrading a pre-additions database.
        store
            .conn
            .execute_batch("DROP TABLE item_additions")
            .unwrap();
        drop(store);
        let mut store = Store::open(&database).unwrap();
        store.use_mount_tables(MountTables::default());
        store.scan(&settings).unwrap();
        assert!(store.additions().unwrap().is_empty());
        for i in 0..70 {
            fs::write(root.join(format!("New{i:02}.mkv")), b"new").unwrap();
        }
        store.scan(&settings).unwrap();
        store
            .conn
            .execute(
                "UPDATE item_additions SET added_at_us = 42 WHERE item_id != ?1",
                [&legacy],
            )
            .unwrap();
        let recent = store.additions().unwrap();
        assert_eq!(recent.len(), library::MAX_ADDITIONS);
        assert!(!recent.iter().any(|entry| entry.id == legacy));
        assert!(recent.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert!(recent.iter().all(|entry| entry.added_at_us == 42));
        library::validate_addition_items(&recent, &store.snapshot().unwrap().1).unwrap();
        drop(store);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn written_roots_keep_the_text_of_each_valid_root() {
        let written = written_roots(
            r#"{"roots":["/srv/films/","/srv/films","/srv/films/","films","/srv/./x"],"probe":false}"#,
        );
        assert_eq!(
            written,
            vec![
                ("/srv/films/".to_string(), PathBuf::from("/srv/films")),
                ("/srv/films".to_string(), PathBuf::from("/srv/films")),
            ]
        );
        assert!(written_roots("{}").is_empty());
        assert!(written_roots("not json").is_empty());
        assert!(written_roots(r#"{"roots":["/"]}"#).is_empty());
    }

    #[test]
    fn settings_json_reads_roots_and_rejects_the_filesystem_root() {
        let settings = Settings::parse(r#"{"roots":["/srv/films"]}"#).unwrap();
        assert_eq!(settings.roots, vec![PathBuf::from("/srv/films")]);
        assert!(settings.autoscan);
        assert!(settings.probe);
        assert_eq!(settings.ffprobe, PathBuf::from("ffprobe"));
        assert!(Settings::parse("{}").unwrap().roots.is_empty());
        assert!(Settings::parse(r#"{"roots":["/"]}"#).is_err());
        assert!(Settings::parse(r#"{"roots":["films"]}"#).is_err());
        assert!(Settings::parse(r#"{"extra":true}"#).is_err());
        // ADR-0128: valid rules load; invalid ones fall back to the defaults
        // with a reason, and the roots still load.
        let custom =
            Settings::parse(r#"{"roots":["/srv/films"],"recognition":{"season":["Part {n}"]}}"#)
                .unwrap();
        assert!(custom.recognition_error.is_none());
        assert_eq!(custom.recognition.season_rules()[0].template, "Part {n}");
        let invalid =
            Settings::parse(r#"{"roots":["/srv/films"],"recognition":{"season":["{n}"]}}"#)
                .unwrap();
        assert_eq!(invalid.roots, vec![PathBuf::from("/srv/films")]);
        assert_eq!(invalid.recognition, Rules::default());
        let reason = invalid.recognition_error.unwrap();
        assert!(
            reason.contains("season:1") && !reason.contains("/srv"),
            "{reason}"
        );
        let shape = Settings::parse(r#"{"recognition":["not a table"]}"#).unwrap();
        assert!(shape.recognition_error.is_some());
    }

    #[test]
    fn a_file_that_vanishes_before_stat_does_not_fail_the_scan() {
        let dir = std::env::temp_dir().join(format!(
            "arinn-library-vanish-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(dir.join("root")).unwrap();
        let root = dir.join("root");
        let gone = root.join("Gone (2001).mkv");
        fs::write(&gone, b"gone").unwrap();
        fs::remove_file(&gone).unwrap();
        assert!(
            disk_file(
                &root,
                &gone,
                &Rules::default(),
                &mut parse::ArtworkIndex::default()
            )
            .unwrap()
            .is_none()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remapped_completion_survives_a_scan_started_before_the_move() {
        let dir = std::env::temp_dir().join(format!("arinn-remap-{}", Uuid::new_v4()));
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        let settings = Settings {
            roots: vec![root.clone()],
            probe: false,
            ..Settings::default()
        };
        let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
        store.use_mount_tables(MountTables::default());
        store.scan(&settings).unwrap();
        let original = root.join("Original.mkv");
        let moved = root.join("Moved.mkv");
        fs::write(&original, b"video").unwrap();
        let mut candidate = ImportCandidate {
            source: arinn_protocol::production::EntityRef {
                provider_id: "downloads".into(),
                capability: "download".into(),
                local_id: "job".into(),
            },
            file_uri: uri::to_file_uri(&original).unwrap(),
            completion_id: "output".into(),
        };
        let ids = store.import(std::slice::from_ref(&candidate)).unwrap();
        store.set_progress(&ids[0], 12_000_000, -1, false).unwrap();
        // Pause scan_shared exactly between discovery and commit.
        let baseline = store.scan_baseline().unwrap();
        let discovered = discover(&settings, &MountTables::default());
        fs::rename(&original, &moved).unwrap();
        candidate.file_uri = uri::to_file_uri(&moved).unwrap();
        assert_eq!(store.import(std::slice::from_ref(&candidate)).unwrap(), ids);
        store
            .commit_discovered(&settings, discovered, &baseline)
            .unwrap();
        let source = store.launch(&ids[0]).unwrap();
        assert_eq!(source.uri, candidate.file_uri);
        assert_eq!(source.start_position_us, 12_000_000);
        assert_eq!(store.snapshot().unwrap().1.len(), 1);

        // The entire root can disappear during discovery and return before
        // an import updates the same UUID under a new path.
        let offline = dir.join("offline");
        fs::rename(&root, &offline).unwrap();
        let baseline = store.scan_baseline().unwrap();
        let discovered = discover(&settings, &MountTables::default());
        assert!(!discovered[0].readable);
        fs::rename(&offline, &root).unwrap();
        fs::rename(&moved, &original).unwrap();
        candidate.file_uri = uri::to_file_uri(&original).unwrap();
        assert_eq!(store.import(std::slice::from_ref(&candidate)).unwrap(), ids);
        let states = store
            .commit_discovered(&settings, discovered, &baseline)
            .unwrap();
        assert_eq!(states, [(root, true)]);
        let source = store.launch(&ids[0]).unwrap();
        assert_eq!(source.uri, candidate.file_uri);
        assert_eq!(source.start_position_us, 12_000_000);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_import_video_that_vanishes_before_stat_stays_retryable() {
        let dir = std::env::temp_dir().join(format!(
            "arinn-library-import-vanish-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(dir.join("root")).unwrap();
        let root = dir.join("root");
        let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
        let root_id = store.root_id(&root).unwrap();
        let settings = Settings {
            autoscan: false,
            roots: vec![root.clone()],
            probe: false,
            ffprobe: PathBuf::from("ffprobe"),
            ..Settings::default()
        };
        // The import checked the path, then the video disappeared: it must
        // not be skipped like an extra (#598).
        let video = root.join("Gone (2001).mkv");
        assert_eq!(
            store.upsert_file(&root_id, &root, &video, &settings),
            Err(ErrorCode::Unavailable)
        );
        let subtitles = root.join("Gone (2001).srt");
        assert_eq!(
            store.upsert_file(&root_id, &root, &subtitles, &settings),
            Ok(None)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_progress_does_not_load_every_row() {
        let dir = std::env::temp_dir().join(format!(
            "arinn-library-progress-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(dir.join("root")).unwrap();
        let root = dir.join("root");
        fs::write(root.join("One (2001).mkv"), b"a").unwrap();
        fs::write(root.join("Two (2002).mkv"), b"b").unwrap();
        let mut store = Store::open(&dir.join("library.sqlite3")).unwrap();
        store.use_mount_tables(crate::mounts::MountTables::default());
        store
            .scan(&Settings {
                autoscan: false,
                roots: vec![root],
                probe: false,
                ffprobe: PathBuf::from("ffprobe"),
                ..Settings::default()
            })
            .unwrap();
        let id = store
            .snapshot()
            .unwrap()
            .1
            .into_iter()
            .find(|item| item.kind == "film")
            .unwrap()
            .id;
        PROGRESS_SQL.lock().unwrap().clear();
        store
            .conn
            .trace_v2(
                rusqlite::trace::TraceEventCodes::SQLITE_TRACE_STMT,
                Some(capture_progress_sql),
            )
            .unwrap();
        store.set_progress(&id, 1_000, -1, false).unwrap();
        let queries = PROGRESS_SQL.lock().unwrap();
        assert!(
            queries
                .iter()
                .any(|sql| sql.contains("FROM items") && sql.contains("WHERE id"))
        );
        assert!(
            queries
                .iter()
                .any(|sql| sql.contains("FROM resumes") && sql.contains("WHERE content_id"))
        );
        assert!(
            queries
                .iter()
                .all(|sql| !sql.contains("FROM items") || sql.contains("WHERE")),
            "{queries:?}"
        );
        assert!(
            queries
                .iter()
                .all(|sql| !sql.contains("FROM resumes") || sql.contains("WHERE")),
            "{queries:?}"
        );
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o755));
        let _ = fs::remove_dir_all(&dir);
    }
}
