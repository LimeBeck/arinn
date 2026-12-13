// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pre-stable library contract (ADR-0024, ADR-0054).
//!
//! File URIs are visible only to the daemon and the provider. They never
//! reach the shell and are never logged (spec §13).
use crate::{
    media::{self, PlaybackSource},
    production::EntityRef,
    validation::{self, ErrorCode, MAX_BODY_BYTES, MAX_PAGE_ENTRIES},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use zbus::zvariant::{LE, OwnedObjectPath, Type, serialized::Context, to_bytes};

pub const PROVIDER_INTERFACE: &str = "org.arinn.LibraryProvider1";
pub const INTERFACE: &str = "org.arinn.Library1";
pub const RESUME_INTERFACE: &str = "org.arinn.LibraryResume1";
pub const RESUME_POSITION_INTERFACE: &str = "org.arinn.LibraryResumePosition1";
pub const IMPORT_INTERFACE: &str = "org.arinn.LibraryImport1";
pub const ROOTS_INTERFACE: &str = "org.arinn.LibraryRoots1";

pub const FEATURE_ADDITIONS: &str = "LibraryAdditions1";
pub const MAX_ADDITIONS: usize = 64;

pub const FEATURE_RESUME: &str = "LibraryResume1";
pub const FEATURE_RESUME_POSITION: &str = "LibraryResumePosition1";
pub const FEATURE_IMPORT: &str = "LibraryImport1";
pub const FEATURE_ROOTS: &str = "LibraryRoots1";

pub const COLLECTION_KINDS: &[&str] = &["film", "series", "other"];
pub const ITEM_KINDS: &[&str] = &["film", "episode", "series", "other"];
pub const MAX_IMPORTS: usize = 32;
const MAX_TOKEN: usize = 32;

/// Unknown kinds are valid on the wire and display as `other`.
pub fn display_collection_kind(value: &str) -> &'static str {
    COLLECTION_KINDS
        .iter()
        .copied()
        .find(|kind| *kind == value)
        .unwrap_or("other")
}

pub fn display_item_kind(value: &str) -> &'static str {
    ITEM_KINDS
        .iter()
        .copied()
        .find(|kind| *kind == value)
        .unwrap_or("other")
}

fn token(value: &str) -> Result<(), ErrorCode> {
    if value.is_empty()
        || value.len() > MAX_TOKEN
        || !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        Err(ErrorCode::InvalidArgument)
    } else {
        Ok(())
    }
}

fn optional_year(has: bool, year: i32) -> Result<(), ErrorCode> {
    let valid = if has {
        (1..=9999).contains(&year)
    } else {
        year == 0
    };
    if valid {
        Ok(())
    } else {
        Err(ErrorCode::InvalidArgument)
    }
}

fn optional_index(has: bool, value: u32) -> Result<(), ErrorCode> {
    let valid = if has {
        (1..10_000).contains(&value)
    } else {
        value == 0
    };
    if valid {
        Ok(())
    } else {
        Err(ErrorCode::InvalidArgument)
    }
}

fn asset_ref(value: &str) -> Result<(), ErrorCode> {
    if value.is_empty() {
        Ok(())
    } else {
        validation::id(value)
    }
}

/// A catalogue tab. `kind` is a short token; known values are film, series
/// and other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Collection {
    pub id: String,
    pub title: String,
    pub kind: String,
}

/// One library entry. `parent_id` is empty or another item in the same
/// snapshot (an episode points at its series). Missing files stay in the
/// catalogue with `available` false. Artwork fields are asset ids or empty.
/// Year, season and episode use an explicit has-value flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[allow(clippy::struct_excessive_bools)]
pub struct Item {
    pub id: String,
    pub collection_id: String,
    pub parent_id: String,
    pub title: String,
    pub kind: String,
    pub has_year: bool,
    pub year: i32,
    pub has_season: bool,
    pub season: u32,
    pub has_episode: bool,
    pub episode: u32,
    pub duration_us: i64,
    pub poster: String,
    pub fanart: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LibraryPage {
    pub generation: String,
    pub revision: u64,
    pub collections: Vec<Collection>,
    pub items: Vec<Item>,
    pub next_token: String,
}

/// Optional filesystem-independent folder tree. Root folders have no parent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Folder {
    pub id: String,
    pub parent_id: String,
    pub title: String,
    pub available: bool,
}

/// An existing catalogue item shown in a folder, not a second content identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FolderMember {
    pub folder_id: String,
    pub item_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct HierarchyPage {
    pub generation: String,
    pub revision: u64,
    pub folders: Vec<Folder>,
    pub members: Vec<FolderMember>,
    pub next_token: String,
}

pub const FEATURE_HIERARCHY: &str = "LibraryHierarchy1";

pub const FEATURE_DESCRIPTIONS: &str = "LibraryDescriptions1";
pub const MAX_DESCRIPTION_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;

/// Optional plain text for one item at an exact catalogue revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Description {
    pub generation: String,
    pub revision: u64,
    pub id: String,
    pub text: String,
}

impl Description {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        uuid::Uuid::parse_str(&self.generation).map_err(|_| ErrorCode::InvalidArgument)?;
        if self.revision == 0 {
            return Err(ErrorCode::InvalidArgument);
        }
        validation::id(&self.id)?;
        validation::text(&self.text)
    }
}

/// Publication is bounded independently of the base catalogue.
pub fn validate_descriptions(
    descriptions: &HashMap<String, String>,
    items: &[Item],
) -> Result<(), ErrorCode> {
    let ids: HashSet<_> = items.iter().map(|i| i.id.as_str()).collect();
    let mut bytes = 0usize;
    for (id, text) in descriptions {
        validation::id(id)?;
        validation::text(text)?;
        bytes = bytes.saturating_add(id.len()).saturating_add(text.len());
        if !ids.contains(id.as_str()) || bytes > MAX_DESCRIPTION_SNAPSHOT_BYTES {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    Ok(())
}

pub mod descriptions {
    use super::Description;
    #[zbus::proxy(
        interface = "org.arinn.LibraryDescriptions1",
        default_path = "/org/arinn/Provider1"
    )]
    pub trait LibraryDescriptions {
        fn get_description(
            &self,
            generation: &str,
            revision: u64,
            id: &str,
        ) -> zbus::Result<(Description,)>;
    }
}
pub use descriptions::LibraryDescriptionsProxy;

impl HierarchyPage {
    pub fn encoded_len(&self) -> Result<usize, ErrorCode> {
        to_bytes(Context::new_dbus(LE, 0), &(self,))
            .map(|b| b.len())
            .map_err(|_| ErrorCode::InvalidArgument)
    }
    pub fn validate(&self) -> Result<(), ErrorCode> {
        uuid::Uuid::parse_str(&self.generation).map_err(|_| ErrorCode::InvalidArgument)?;
        if self.revision == 0
            || self.folders.len() + self.members.len() > MAX_PAGE_ENTRIES
            || self.encoded_len()? > MAX_BODY_BYTES
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if !self.next_token.is_empty() {
            validation::id(&self.next_token)?;
        }
        validate_hierarchy_rows(&self.folders, &self.members)
    }
}

fn validate_hierarchy_rows(folders: &[Folder], members: &[FolderMember]) -> Result<(), ErrorCode> {
    for folder in folders {
        validation::id(&folder.id)?;
        if !folder.parent_id.is_empty() {
            validation::id(&folder.parent_id)?;
        }
        validation::text(&folder.title)?;
    }
    for member in members {
        validation::id(&member.folder_id)?;
        validation::id(&member.item_id)?;
    }
    Ok(())
}

/// Validate the fully assembled hierarchy, not an individual page.
pub fn validate_hierarchy(folders: &[Folder], members: &[FolderMember]) -> Result<(), ErrorCode> {
    validate_hierarchy_rows(folders, members)?;
    let by_id: HashMap<_, _> = folders.iter().map(|f| (f.id.as_str(), f)).collect();
    if by_id.len() != folders.len() {
        return Err(ErrorCode::InvalidArgument);
    }
    // Bounded depth also bounds malicious validation cost for long chains.
    for folder in folders {
        let mut parent = folder.parent_id.as_str();
        let mut depth = 0;
        while !parent.is_empty() {
            depth += 1;
            if depth > 64 || parent == folder.id {
                return Err(ErrorCode::InvalidArgument);
            }
            parent = by_id
                .get(parent)
                .ok_or(ErrorCode::InvalidArgument)?
                .parent_id
                .as_str();
        }
    }
    let mut pairs = HashSet::new();
    for member in members {
        if !by_id.contains_key(member.folder_id.as_str())
            || !pairs.insert((member.folder_id.as_str(), member.item_id.as_str()))
        {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    Ok(())
}

pub fn validate_hierarchy_items(
    folders: &[Folder],
    members: &[FolderMember],
    items: &[Item],
) -> Result<(), ErrorCode> {
    validate_hierarchy(folders, members)?;
    let ids: HashSet<_> = items.iter().map(|i| i.id.as_str()).collect();
    if members.iter().any(|m| !ids.contains(m.item_id.as_str())) {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}

pub mod hierarchy {
    use super::HierarchyPage;
    #[zbus::proxy(
        interface = "org.arinn.LibraryHierarchy1",
        default_path = "/org/arinn/Provider1"
    )]
    pub trait LibraryHierarchy {
        fn get_hierarchy(
            &self,
            generation: &str,
            revision: u64,
            token: &str,
        ) -> zbus::Result<(HierarchyPage,)>;
    }
}
pub use hierarchy::LibraryHierarchyProxy;

/// A provider-owned top-level discovery time, in Unix microseconds. For a
/// series this is the latest discovery of an episode, not a metadata edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Addition {
    pub id: String,
    pub added_at_us: u64,
}

/// Bounded latest additions for exactly one catalogue snapshot. Older or
/// unknown discovery times may be omitted; this is not the complete library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Additions {
    pub generation: String,
    pub revision: u64,
    pub entries: Vec<Addition>,
}

impl Additions {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        uuid::Uuid::parse_str(&self.generation).map_err(|_| ErrorCode::InvalidArgument)?;
        if self.revision == 0 {
            return Err(ErrorCode::InvalidArgument);
        }
        validate_additions(&self.entries)?;
        if to_bytes(Context::new_dbus(LE, 0), &(self,))
            .map_err(|_| ErrorCode::InvalidArgument)?
            .len()
            > MAX_BODY_BYTES
        {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }
}

pub fn validate_additions(entries: &[Addition]) -> Result<(), ErrorCode> {
    if entries.len() > MAX_ADDITIONS {
        return Err(ErrorCode::InvalidArgument);
    }
    if entries.windows(2).any(|pair| {
        pair[0].added_at_us < pair[1].added_at_us
            || (pair[0].added_at_us == pair[1].added_at_us && pair[0].id >= pair[1].id)
    }) {
        return Err(ErrorCode::InvalidArgument);
    }
    let mut ids = HashSet::new();
    for entry in entries {
        validation::id(&entry.id)?;
        if entry.added_at_us == 0 || entry.added_at_us > i64::MAX as u64 || !ids.insert(&entry.id) {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    Ok(())
}

/// Additions refer only to available top-level films or series in this snapshot.
pub fn validate_addition_items(entries: &[Addition], items: &[Item]) -> Result<(), ErrorCode> {
    validate_additions(entries)?;
    for entry in entries {
        if !items.iter().any(|item| {
            item.id == entry.id
                && item.parent_id.is_empty()
                && item.available
                && matches!(item.kind.as_str(), "film" | "series")
        }) {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    Ok(())
}

/// Optional, read-only provider metadata. The daemon exposes its validated
/// snapshot on Library1. Uses the catalogue revision and its existing StateChanged.
pub mod additions {
    use super::Additions;
    #[zbus::proxy(interface = "org.arinn.LibraryAdditions1")]
    pub trait LibraryAdditions {
        fn get_additions(&self, generation: &str, revision: u64) -> zbus::Result<(Additions,)>;
    }
}
pub use additions::LibraryAdditionsProxy;

/// Resume owned by the library. `observed_at_us` is Unix time in microseconds,
/// not the monotonic media anchor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Resume {
    pub content_id: String,
    pub position_us: i64,
    pub duration_us: i64,
    pub completed: bool,
    pub observed_at_us: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ResumePage {
    pub generation: String,
    pub revision: u64,
    pub resumes: Vec<Resume>,
    pub next_token: String,
}

/// Whether one configured library root can be read now (ADR-0071). `path`
/// is the root exactly as configured in the provider's `path` setting, so
/// the shell can match it to the value it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct RootState {
    pub path: String,
    pub available: bool,
}

/// All configured roots of a provider with their availability. Small and
/// bounded by `settings::MAX_PATHS`, so it is not paged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Roots {
    pub generation: String,
    pub revision: u64,
    pub roots: Vec<RootState>,
}

/// One completed download output mapped onto a local file. Repeating an
/// import with the same completion identity must not create a second item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ImportCandidate {
    pub source: EntityRef,
    pub file_uri: String,
    pub completion_id: String,
}

impl Collection {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        validation::id(&self.id)?;
        validation::text(&self.title)?;
        token(&self.kind)
    }
}

impl Item {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        validation::id(&self.id)?;
        validation::id(&self.collection_id)?;
        if !self.parent_id.is_empty() {
            validation::id(&self.parent_id)?;
        }
        validation::text(&self.title)?;
        token(&self.kind)?;
        optional_year(self.has_year, self.year)?;
        optional_index(self.has_season, self.season)?;
        optional_index(self.has_episode, self.episode)?;
        media::duration_us(self.duration_us)?;
        asset_ref(&self.poster)?;
        asset_ref(&self.fanart)
    }
}

impl LibraryPage {
    pub fn encoded_len(&self) -> Result<usize, ErrorCode> {
        to_bytes(Context::new_dbus(LE, 0), &(self,))
            .map(|bytes| bytes.len())
            .map_err(|_| ErrorCode::InvalidArgument)
    }

    pub fn validate(&self) -> Result<(), ErrorCode> {
        uuid::Uuid::parse_str(&self.generation).map_err(|_| ErrorCode::InvalidArgument)?;
        if !self.next_token.is_empty() {
            validation::id(&self.next_token)?;
        }
        if self.revision == 0 || self.collections.len() + self.items.len() > MAX_PAGE_ENTRIES {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut collections = HashSet::new();
        for collection in &self.collections {
            collection.validate()?;
            if !collections.insert(collection.id.as_str()) {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        let mut items = HashSet::new();
        for item in &self.items {
            item.validate()?;
            if !items.insert(item.id.as_str()) {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        if self.encoded_len()? > MAX_BODY_BYTES {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }
}

/// Unique ids, every item in a listed collection, and acyclic parents.
pub fn validate_entries(collections: &[Collection], items: &[Item]) -> Result<(), ErrorCode> {
    let mut collection_ids = HashSet::new();
    for collection in collections {
        collection.validate()?;
        if !collection_ids.insert(collection.id.as_str()) {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    let mut by_id = HashMap::new();
    for item in items {
        item.validate()?;
        if !collection_ids.contains(item.collection_id.as_str())
            || by_id.insert(item.id.as_str(), item).is_some()
        {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    for item in items {
        if item.parent_id.is_empty() {
            continue;
        }
        if item.parent_id == item.id || !by_id.contains_key(item.parent_id.as_str()) {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut seen = HashSet::new();
        let mut current = item.parent_id.as_str();
        loop {
            if !seen.insert(current) {
                return Err(ErrorCode::InvalidArgument);
            }
            let parent = by_id[current];
            if parent.parent_id.is_empty() {
                break;
            }
            current = parent.parent_id.as_str();
        }
    }
    Ok(())
}

impl Resume {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        validation::id(&self.content_id)?;
        media::position_us(self.position_us, self.duration_us)
    }
}

impl ResumePage {
    pub fn encoded_len(&self) -> Result<usize, ErrorCode> {
        to_bytes(Context::new_dbus(LE, 0), &(self,))
            .map(|bytes| bytes.len())
            .map_err(|_| ErrorCode::InvalidArgument)
    }

    pub fn validate(&self) -> Result<(), ErrorCode> {
        uuid::Uuid::parse_str(&self.generation).map_err(|_| ErrorCode::InvalidArgument)?;
        if !self.next_token.is_empty() {
            validation::id(&self.next_token)?;
        }
        if self.revision == 0 || self.resumes.len() > MAX_PAGE_ENTRIES {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut ids = HashSet::new();
        for resume in &self.resumes {
            resume.validate()?;
            if !ids.insert(resume.content_id.as_str()) {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        if self.encoded_len()? > MAX_BODY_BYTES {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }
}

impl Roots {
    pub fn encoded_len(&self) -> Result<usize, ErrorCode> {
        to_bytes(Context::new_dbus(LE, 0), &(self,))
            .map(|bytes| bytes.len())
            .map_err(|_| ErrorCode::InvalidArgument)
    }

    /// A `GetRoots` reply: a generation UUID, a revision from 1, valid
    /// roots, and a body within `MAX_BODY_BYTES`.
    pub fn validate(&self) -> Result<(), ErrorCode> {
        uuid::Uuid::parse_str(&self.generation).map_err(|_| ErrorCode::InvalidArgument)?;
        if self.revision == 0 {
            return Err(ErrorCode::InvalidArgument);
        }
        validate_roots(&self.roots)
    }
}

/// At most `settings::MAX_PATHS` roots, each an absolute normal path, no
/// path twice, and small enough that the `GetRoots` reply carrying them
/// stays within `MAX_BODY_BYTES` (spec §9.7).
pub fn validate_roots(roots: &[RootState]) -> Result<(), ErrorCode> {
    let mut paths = HashSet::new();
    let ok = roots.len() as u64 <= crate::settings::MAX_PATHS
        && roots
            .iter()
            .all(|root| crate::settings::path(&root.path) && paths.insert(root.path.as_str()));
    if !ok {
        return Err(ErrorCode::InvalidArgument);
    }
    // The generation is a UUID, so its text length is fixed.
    let reply = Roots {
        generation: uuid::Uuid::nil().to_string(),
        revision: u64::MAX,
        roots: roots.to_vec(),
    };
    if reply.encoded_len()? > MAX_BODY_BYTES {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}

pub fn validate_resumes(resumes: &[Resume]) -> Result<(), ErrorCode> {
    let mut ids = HashSet::new();
    for resume in resumes {
        resume.validate()?;
        if !ids.insert(resume.content_id.as_str()) {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    Ok(())
}

impl ImportCandidate {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        validation::id(&self.source.provider_id)?;
        validation::capability(&self.source.capability)?;
        validation::id(&self.source.local_id)?;
        media::file_uri(&self.file_uri)?;
        validation::id(&self.completion_id)
    }
}

pub fn validate_imports(candidates: &[ImportCandidate]) -> Result<(), ErrorCode> {
    if candidates.is_empty() || candidates.len() > MAX_IMPORTS {
        return Err(ErrorCode::InvalidArgument);
    }
    let mut ids = HashSet::new();
    for candidate in candidates {
        candidate.validate()?;
        if !ids.insert(candidate.completion_id.as_str()) {
            return Err(ErrorCode::InvalidArgument);
        }
    }
    Ok(())
}

/// `Launch` returns a [`PlaybackSource`] the daemon keeps off the shell.
pub mod provider {
    use super::{LibraryPage, PlaybackSource};
    #[zbus::proxy(
        interface = "org.arinn.LibraryProvider1",
        default_path = "/org/arinn/Provider1"
    )]
    pub trait LibraryProvider {
        fn get_library(&self, token: &str) -> zbus::Result<(LibraryPage,)>;
        fn get_item(&self, generation: &str, id: &str) -> zbus::Result<(super::Item,)>;
        fn backend_state(&self) -> zbus::Result<String>;
        fn features(&self) -> zbus::Result<Vec<String>>;
        fn launch(&self, generation: &str, id: &str) -> zbus::Result<(PlaybackSource,)>;
        #[zbus(signal, name = "StateChanged")]
        fn provider_state_changed(&self, generation: &str, revision: u64) -> zbus::Result<()>;
    }
}
pub use provider::LibraryProviderProxy;

pub mod resume {
    use super::ResumePage;
    #[zbus::proxy(
        interface = "org.arinn.LibraryResume1",
        default_path = "/org/arinn/Provider1"
    )]
    pub trait LibraryResume {
        fn get_resumes(&self, token: &str) -> zbus::Result<(ResumePage,)>;
        fn set_progress(
            &self,
            generation: &str,
            content_id: &str,
            position_us: i64,
            duration_us: i64,
            ended: bool,
        ) -> zbus::Result<()>;
        fn restart_from_beginning(&self, generation: &str, content_id: &str) -> zbus::Result<()>;
        #[zbus(signal, name = "StateChanged")]
        fn resume_state_changed(&self, generation: &str, revision: u64) -> zbus::Result<()>;
    }
}
pub use resume::LibraryResumeProxy;

/// Optional companion to LibraryResume1 for samples without evidence of playback.
pub mod resume_position {
    #[zbus::proxy(
        interface = "org.arinn.LibraryResumePosition1",
        default_path = "/org/arinn/Provider1"
    )]
    pub trait LibraryResumePosition {
        fn set_position(
            &self,
            generation: &str,
            content_id: &str,
            position_us: i64,
            duration_us: i64,
        ) -> zbus::Result<()>;
    }
}
pub use resume_position::LibraryResumePositionProxy;

pub mod import {
    use super::ImportCandidate;
    #[zbus::proxy(
        interface = "org.arinn.LibraryImport1",
        default_path = "/org/arinn/Provider1"
    )]
    pub trait LibraryImport {
        fn import_completed(
            &self,
            generation: &str,
            candidates: Vec<ImportCandidate>,
        ) -> zbus::Result<Vec<String>>;
    }
}
pub use import::LibraryImportProxy;

/// Optional provider extension (feature `LibraryRoots1`): the availability
/// of the configured roots, for example a disconnected drive. The provider
/// emits `StateChanged` with a new revision when any root changes.
pub mod roots {
    use super::Roots;
    #[zbus::proxy(
        interface = "org.arinn.LibraryRoots1",
        default_path = "/org/arinn/Provider1"
    )]
    pub trait LibraryRoots {
        fn get_roots(&self, generation: &str) -> zbus::Result<(Roots,)>;
        #[zbus(signal, name = "StateChanged")]
        fn roots_state_changed(&self, generation: &str, revision: u64) -> zbus::Result<()>;
    }
}
pub use roots::LibraryRootsProxy;

/// Shell-facing library API. `GetResumes` and `RestartFromBeginning` return
/// `Unsupported` unless `Features` lists `LibraryResume1`, and `GetRoots`
/// unless it lists `LibraryRoots1`. Import and
/// `SetProgress` are not on this interface: the daemon calls the provider.
#[zbus::proxy(
    interface = "org.arinn.Library1",
    default_service = "org.arinn.Daemon1"
)]
pub trait LibraryApi {
    fn get_description(
        &self,
        generation: &str,
        revision: u64,
        id: &str,
    ) -> zbus::Result<(Description,)>;
    fn get_hierarchy(
        &self,
        generation: &str,
        revision: u64,
        token: &str,
    ) -> zbus::Result<(HierarchyPage,)>;
    fn get_library(&self, token: &str) -> zbus::Result<(LibraryPage,)>;
    fn get_item(&self, generation: &str, id: &str) -> zbus::Result<(Item,)>;
    fn features(&self) -> zbus::Result<Vec<String>>;
    fn launch(&self, generation: &str, id: &str, request_id: &str)
    -> zbus::Result<OwnedObjectPath>;
    fn get_resumes(&self, token: &str) -> zbus::Result<(ResumePage,)>;
    fn restart_from_beginning(
        &self,
        generation: &str,
        id: &str,
        request_id: &str,
    ) -> zbus::Result<OwnedObjectPath>;
    /// Configured roots and their availability (ADR-0071). `Unsupported`
    /// unless `Features` lists `LibraryRoots1`, `Unavailable` until the
    /// daemon has read them. A change is announced with the daemon's
    /// `StateChanged` for the provider's `library` capability.
    fn get_roots(&self) -> zbus::Result<(Roots,)>;
    /// Optional discovery metadata, matching the requested catalogue snapshot.
    fn get_additions(&self, generation: &str, revision: u64) -> zbus::Result<(Additions,)>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection() -> Collection {
        Collection {
            id: "films".into(),
            title: "Films".into(),
            kind: "film".into(),
        }
    }

    fn film() -> Item {
        Item {
            id: "film-1".into(),
            collection_id: "films".into(),
            parent_id: String::new(),
            title: "Film".into(),
            kind: "film".into(),
            has_year: true,
            year: 2024,
            has_season: false,
            season: 0,
            has_episode: false,
            episode: 0,
            duration_us: 90 * 60 * 1_000_000,
            poster: "poster-1".into(),
            fanart: String::new(),
            available: true,
        }
    }

    #[test]
    fn hierarchy_checks_cycles_orphans_members_and_wire_bounds() {
        let folder = Folder {
            id: "root".into(),
            parent_id: String::new(),
            title: "Media".into(),
            available: true,
        };
        let child = Folder {
            id: "child".into(),
            parent_id: "root".into(),
            title: "Films".into(),
            available: false,
        };
        let member = FolderMember {
            folder_id: "child".into(),
            item_id: "film-1".into(),
        };
        validate_hierarchy_items(
            &[folder.clone(), child.clone()],
            std::slice::from_ref(&member),
            &[film()],
        )
        .unwrap();
        assert!(validate_hierarchy(std::slice::from_ref(&child), &[]).is_err());
        assert!(validate_hierarchy(&[folder.clone(), folder.clone()], &[]).is_err());
        let mut cycle = folder.clone();
        cycle.parent_id = "child".into();
        assert!(validate_hierarchy(&[cycle, child.clone()], &[]).is_err());
        assert!(
            validate_hierarchy(
                &[folder.clone(), child.clone()],
                &[member.clone(), member.clone()]
            )
            .is_err()
        );
        assert!(
            validate_hierarchy_items(
                &[folder.clone(), child.clone()],
                std::slice::from_ref(&member),
                &[]
            )
            .is_err()
        );
        let page = HierarchyPage {
            generation: uuid::Uuid::new_v4().to_string(),
            revision: 1,
            folders: vec![folder, child],
            members: vec![member],
            next_token: String::new(),
        };
        page.validate().unwrap();
        assert_eq!(HierarchyPage::SIGNATURE.to_string(), "(sta(sssb)a(ss)s)");
        let encoded = to_bytes(Context::new_dbus(LE, 0), &(page.clone(),)).unwrap();
        let (decoded,): (HierarchyPage,) = encoded.deserialize().unwrap().0;
        assert_eq!(decoded, page);
        let mut bad = page;
        bad.revision = 0;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn wire_signatures_round_trip() {
        assert_eq!(Collection::SIGNATURE.to_string(), "(sss)");
        assert_eq!(Item::SIGNATURE.to_string(), "(sssssbibubuxssb)");
        assert_eq!(
            LibraryPage::SIGNATURE.to_string(),
            "(sta(sss)a(sssssbibubuxssb)s)"
        );
        assert_eq!(Resume::SIGNATURE.to_string(), "(sxxbt)");
        assert_eq!(RootState::SIGNATURE.to_string(), "(sb)");
        assert_eq!(Roots::SIGNATURE.to_string(), "(sta(sb))");
        assert_eq!(ResumePage::SIGNATURE.to_string(), "(sta(sxxbt)s)");
        assert_eq!(ImportCandidate::SIGNATURE.to_string(), "((sss)ss)");
        assert_eq!(PlaybackSource::SIGNATURE.to_string(), "(ssxss)");
        let page = LibraryPage {
            generation: uuid::Uuid::new_v4().to_string(),
            revision: 1,
            collections: vec![collection()],
            items: vec![film()],
            next_token: String::new(),
        };
        page.validate().unwrap();
        let bytes = to_bytes(Context::new_dbus(LE, 0), &(&page,)).unwrap();
        let (decoded,): (LibraryPage,) = bytes.deserialize().unwrap().0;
        assert_eq!(decoded, page);
        assert_eq!(display_collection_kind("nope"), "other");
        assert_eq!(display_item_kind("episode"), "episode");
    }

    #[test]
    fn additions_require_descending_times_and_ascending_tie_ids() {
        let first = Addition {
            id: "a".into(),
            added_at_us: 2,
        };
        let tied = Addition {
            id: "b".into(),
            added_at_us: 2,
        };
        let older = Addition {
            id: "c".into(),
            added_at_us: 1,
        };
        validate_additions(&[first.clone(), tied.clone(), older.clone()]).unwrap();
        assert!(validate_additions(&[older, first.clone()]).is_err());
        assert!(validate_additions(&[tied, first]).is_err());
    }

    #[test]
    fn additions_are_bounded_unique_and_linked_to_available_top_level_items() {
        let generation = uuid::Uuid::new_v4().to_string();
        let addition = Addition {
            id: "film-1".into(),
            added_at_us: 1,
        };
        let mut snapshot = Additions {
            generation,
            revision: 1,
            entries: vec![addition.clone()],
        };
        assert_eq!(Addition::SIGNATURE.to_string(), "(st)");
        assert_eq!(Additions::SIGNATURE.to_string(), "(sta(st))");
        snapshot.validate().unwrap();
        let bytes = to_bytes(Context::new_dbus(LE, 0), &(&snapshot,)).unwrap();
        let (decoded,): (Additions,) = bytes.deserialize().unwrap().0;
        assert_eq!(decoded, snapshot);
        validate_addition_items(&snapshot.entries, &[film()]).unwrap();
        let mut missing = film();
        missing.available = false;
        assert!(validate_addition_items(&snapshot.entries, &[missing]).is_err());
        assert!(validate_addition_items(&snapshot.entries, &[]).is_err());
        snapshot.entries.push(addition.clone());
        assert!(snapshot.validate().is_err());
        snapshot.entries = vec![Addition {
            added_at_us: 0,
            ..addition.clone()
        }];
        assert!(snapshot.validate().is_err());
        snapshot.entries = (0..=MAX_ADDITIONS)
            .map(|i| Addition {
                id: format!("film-{i}"),
                added_at_us: 1,
            })
            .collect();
        assert!(snapshot.validate().is_err());
        snapshot.entries.clear();
        snapshot.revision = 0;
        assert!(snapshot.validate().is_err());
    }

    #[test]
    fn entries_link_collections_and_reject_cycles() {
        let mut episode = film();
        episode.id = "ep".into();
        episode.kind = "episode".into();
        episode.parent_id = "film-1".into();
        episode.has_season = true;
        episode.season = 1;
        episode.has_episode = true;
        episode.episode = 2;
        episode.has_year = false;
        episode.year = 0;
        assert_eq!(
            validate_entries(&[collection()], &[film(), episode.clone()]),
            Ok(())
        );
        episode.parent_id = "missing".into();
        assert_eq!(
            validate_entries(&[collection()], &[film(), episode.clone()]),
            Err(ErrorCode::InvalidArgument)
        );
        let mut a = film();
        a.parent_id = "b".into();
        let mut b = film();
        b.id = "b".into();
        b.parent_id = "film-1".into();
        assert_eq!(
            validate_entries(&[collection()], &[a, b]),
            Err(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn optional_numbers_use_flags_and_imports_are_bounded() {
        let mut item = film();
        item.has_year = false;
        assert_eq!(item.validate(), Err(ErrorCode::InvalidArgument));
        item.year = 0;
        assert_eq!(item.validate(), Ok(()));
        let candidate = ImportCandidate {
            source: EntityRef {
                provider_id: "downloads".into(),
                capability: "download".into(),
                local_id: "job-1".into(),
            },
            file_uri: "file:///media/film.mkv".into(),
            completion_id: "done-1".into(),
        };
        validate_imports(std::slice::from_ref(&candidate)).unwrap();
        assert_eq!(
            validate_imports(&[candidate.clone(), candidate]),
            Err(ErrorCode::InvalidArgument)
        );
        assert_eq!(validate_imports(&[]), Err(ErrorCode::InvalidArgument));
    }

    // ADR-0071: configured roots and whether each can be read now.
    #[test]
    fn roots_are_bounded_unique_absolute_paths() {
        let root = |path: &str, available| RootState {
            path: path.into(),
            available,
        };
        assert_eq!(
            validate_roots(&[
                root("/srv/films", true),
                root("/run/media/fixture/Disk", false)
            ]),
            Ok(())
        );
        assert_eq!(validate_roots(&[]), Ok(()));
        for bad in [
            vec![root("relative", true)],
            vec![root("/srv/../etc", true)],
            vec![root("/srv", true), root("/srv", false)],
        ] {
            assert_eq!(
                validate_roots(&bad),
                Err(ErrorCode::InvalidArgument),
                "{bad:?}"
            );
        }
        let many: Vec<_> = (0..=crate::settings::MAX_PATHS)
            .map(|i| root(&format!("/srv/{i}"), true))
            .collect();
        assert_eq!(validate_roots(&many), Err(ErrorCode::InvalidArgument));
        assert_eq!(validate_roots(&many[1..]), Ok(()));

        // 64 roots of 4096 bytes each are valid one by one, but their
        // GetRoots reply would exceed the body limit (review of #266).
        let long: Vec<_> = (0..crate::settings::MAX_PATHS)
            .map(|i| root(&format!("/{i:02}{}", "x".repeat(4093)), true))
            .collect();
        assert!(
            long.iter()
                .all(|r| crate::settings::path(&r.path) && r.path.len() == 4096)
        );
        assert_eq!(validate_roots(&long), Err(ErrorCode::InvalidArgument));
        let fits: Vec<_> = (0..60)
            .map(|i| root(&format!("/{i:02}{}", "x".repeat(4093)), true))
            .collect();
        assert_eq!(validate_roots(&fits), Ok(()));
    }

    #[test]
    fn roots_reply_validates_generation_revision_and_roots() {
        let reply = |generation: &str, revision| Roots {
            generation: generation.into(),
            revision,
            roots: vec![RootState {
                path: "/srv/films".into(),
                available: false,
            }],
        };
        let generation = uuid::Uuid::new_v4().to_string();
        assert_eq!(reply(&generation, 1).validate(), Ok(()));
        assert_eq!(
            reply("not-a-uuid", 1).validate(),
            Err(ErrorCode::InvalidArgument)
        );
        assert_eq!(
            reply(&generation, 0).validate(),
            Err(ErrorCode::InvalidArgument)
        );
    }
}

#[cfg(test)]
mod description_tests {
    use super::*;
    #[test]
    fn description_wire_roundtrip_and_bounds() {
        let mut value = Description {
            generation: uuid::Uuid::new_v4().to_string(),
            revision: 1,
            id: "film".into(),
            text: "Русский <b>текст</b>".into(),
        };
        value.validate().unwrap();
        assert_eq!(Description::SIGNATURE.to_string(), "(stss)");
        let encoded = to_bytes(Context::new_dbus(LE, 0), &value).unwrap();
        let (decoded, _): (Description, _) = encoded.deserialize().unwrap();
        assert_eq!(decoded, value);
        value.text = "x".repeat(validation::MAX_TEXT_BYTES + 1);
        assert_eq!(value.validate(), Err(ErrorCode::InvalidArgument));
        value.text = "bad\0text".into();
        assert!(value.validate().is_err());
        value.text.clear();
        value.revision = 0;
        assert!(value.validate().is_err());
        assert!(
            validate_descriptions(&HashMap::from([("missing".into(), "plot".into())]), &[])
                .is_err()
        );
    }
}
