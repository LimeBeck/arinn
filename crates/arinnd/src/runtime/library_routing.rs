// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Daemon routing for `library` providers (ADR-0054, ADR-0058, ADR-0071):
//! catalogue, resume and root-availability import, `org.arinn.Library1`, and
//! library launch through the
//! `MediaOpen1` of a media provider. The file URI of a launch goes from the
//! library provider to the media provider only; it never reaches the shell or
//! the logs.
use super::*;
use arinn_plugin_sdk::snapshots::{HierarchySnapshots, LibrarySnapshots, ResumeSnapshots};
use arinn_protocol::{
    library::{
        self, Additions, Collection, Description, FEATURE_ADDITIONS, FEATURE_DESCRIPTIONS,
        FEATURE_HIERARCHY, FEATURE_IMPORT, FEATURE_RESUME, FEATURE_RESUME_POSITION, FEATURE_ROOTS,
        Folder, FolderMember, HierarchyPage, Item, LibraryAdditionsProxy, LibraryDescriptionsProxy,
        LibraryHierarchyProxy, LibraryPage, LibraryProviderProxy, LibraryResumeProxy,
        LibraryRootsProxy, Resume, ResumePage, Roots,
    },
    media::{FEATURE_OPEN, MediaOpenProxy, MediaSource},
};

const KNOWN_FEATURES: &[&str] = &[
    FEATURE_DESCRIPTIONS,
    FEATURE_HIERARCHY,
    FEATURE_ADDITIONS,
    FEATURE_RESUME,
    FEATURE_RESUME_POSITION,
    FEATURE_IMPORT,
    FEATURE_ROOTS,
    arinn_protocol::assets::FEATURE_ASSETS,
];
/// Library launch includes starting the player: the launch timeout of spec §9.5.
const LIBRARY_LAUNCH_TIMEOUT: Duration = Duration::from_secs(30);
const RESUME_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

type LibrarySnapshot = (
    u64,
    Option<(Vec<Collection>, Vec<Item>)>,
    String,
    Vec<String>,
);

pub(super) async fn read_library(
    proxy: &LibraryProviderProxy<'_>,
    generation: &str,
    known_revision: Option<u64>,
) -> Result<LibrarySnapshot, ErrorCode> {
    let mut token = String::new();
    let mut tokens = HashSet::new();
    let mut revision = 0;
    let (mut collections, mut items) = (Vec::new(), Vec::new());
    let mut total = 0;
    loop {
        let (page,): (LibraryPage,) = proxy.get_library(&token).await.map_err(normalize_error)?;
        page.validate()?;
        total += page.encoded_len()?;
        if total > 16 * 1024 * 1024
            || collections.len() + items.len() + page.collections.len() + page.items.len() > 100_000
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if page.generation != generation || (revision != 0 && page.revision != revision) {
            return Err(ErrorCode::Conflict);
        }
        if token.is_empty() && known_revision == Some(page.revision) {
            revision = page.revision;
            break;
        }
        revision = page.revision;
        collections.extend(page.collections);
        items.extend(page.items);
        token = page.next_token;
        if token.is_empty() {
            break;
        }
        if !tokens.insert(token.clone()) {
            return Err(ErrorCode::Conflict);
        }
    }
    let data = if known_revision == Some(revision) {
        None
    } else {
        library::validate_entries(&collections, &items)?;
        Some((collections, items))
    };
    let (backend, features) = read_library_metadata(proxy).await?;
    Ok((revision, data, backend, features))
}

async fn read_hierarchy(
    proxy: &LibraryHierarchyProxy<'_>,
    generation: &str,
    revision: u64,
    cached: bool,
) -> Result<Option<(Vec<Folder>, Vec<FolderMember>)>, ErrorCode> {
    let mut token = String::new();
    let mut tokens = HashSet::new();
    let (mut folders, mut members) = (Vec::new(), Vec::new());
    let mut total = 0;
    loop {
        let (page,) = proxy
            .get_hierarchy(generation, revision, &token)
            .await
            .map_err(normalize_error)?;
        page.validate()?;
        total += page.encoded_len()?;
        if total > 16 * 1024 * 1024
            || folders.len() + members.len() + page.folders.len() + page.members.len() > 100_000
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if page.generation != generation || page.revision != revision {
            return Err(ErrorCode::Conflict);
        }
        if token.is_empty() && cached {
            return Ok(None);
        }
        folders.extend(page.folders);
        members.extend(page.members);
        token = page.next_token;
        if token.is_empty() {
            break;
        }
        if !tokens.insert(token.clone()) {
            return Err(ErrorCode::Conflict);
        }
    }
    library::validate_hierarchy(&folders, &members)?;
    Ok(Some((folders, members)))
}

async fn read_library_metadata(
    proxy: &LibraryProviderProxy<'_>,
) -> Result<(String, Vec<String>), ErrorCode> {
    let backend = proxy.backend_state().await.map_err(normalize_error)?;
    if !["available", "unavailable", "degraded"].contains(&backend.as_str()) {
        return Err(ErrorCode::Unsupported);
    }
    let features = proxy
        .features()
        .await
        .map_err(normalize_error)?
        .into_iter()
        .filter(|f| KNOWN_FEATURES.contains(&f.as_str()))
        .collect();
    Ok((backend, features))
}

pub(super) async fn read_resumes(
    proxy: &LibraryResumeProxy<'_>,
    generation: &str,
    known_revision: Option<u64>,
) -> Result<(u64, Option<Vec<Resume>>), ErrorCode> {
    let mut token = String::new();
    let mut tokens = HashSet::new();
    let mut revision = 0;
    let mut resumes = Vec::new();
    loop {
        let (page,): (ResumePage,) = proxy.get_resumes(&token).await.map_err(normalize_error)?;
        page.validate()?;
        if resumes.len() + page.resumes.len() > 100_000 {
            return Err(ErrorCode::InvalidArgument);
        }
        if page.generation != generation || (revision != 0 && page.revision != revision) {
            return Err(ErrorCode::Conflict);
        }
        if token.is_empty() && known_revision == Some(page.revision) {
            revision = page.revision;
            break;
        }
        revision = page.revision;
        resumes.extend(page.resumes);
        token = page.next_token;
        if token.is_empty() {
            break;
        }
        if !tokens.insert(token.clone()) {
            return Err(ErrorCode::Conflict);
        }
    }
    let data = if known_revision == Some(revision) {
        None
    } else {
        library::validate_resumes(&resumes)?;
        Some(resumes)
    };
    Ok((revision, data))
}

pub(super) async fn read_roots(
    proxy: &LibraryRootsProxy<'_>,
    generation: &str,
) -> Result<Roots, ErrorCode> {
    let (roots,): (Roots,) = proxy.get_roots(generation).await.map_err(normalize_error)?;
    roots.validate()?;
    if roots.generation != generation {
        return Err(ErrorCode::Conflict);
    }
    Ok(roots)
}

impl Core {
    pub(super) async fn watch_library(&self, id: String, owner: String, generation: String) {
        self.watch_library_with_period(id, owner, generation, Duration::from_secs(1))
            .await;
    }

    pub(super) async fn watch_library_with_period(
        &self,
        id: String,
        owner: String,
        generation: String,
        period: Duration,
    ) {
        let build = |path| {
            LibraryProviderProxy::builder(&self.connection)
                .destination(owner.clone())
                .and_then(|b| b.path(path))
        };
        let Ok(proxy) = build(production::PROVIDER_PATH).unwrap().build().await else {
            return;
        };
        let Ok(resume) = LibraryResumeProxy::builder(&self.connection)
            .destination(owner.as_str())
            .and_then(|b| b.path(production::PROVIDER_PATH))
            .unwrap()
            .build()
            .await
        else {
            return;
        };
        let Ok(mut changes) = proxy.receive_provider_state_changed().await else {
            return;
        };
        // Resume changes have their own signal; a provider without
        // LibraryResume1 simply never sends it.
        let Ok(mut resume_changes) = resume.receive_resume_state_changed().await else {
            return;
        };
        let Ok(roots) = LibraryRootsProxy::builder(&self.connection)
            .destination(owner.as_str())
            .and_then(|b| b.path(production::PROVIDER_PATH))
            .unwrap()
            .build()
            .await
        else {
            return;
        };
        // Likewise for LibraryRoots1 (ADR-0071).
        let Ok(mut root_changes) = roots.receive_roots_state_changed().await else {
            return;
        };
        let mut known_revision = None;
        let mut resume_revision = None;
        let mut tick = tokio::time::interval(period);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            let (poll_catalogue, poll_resumes) = tokio::select! {
                _=tick.tick() => (true, true),
                event=changes.next()=>{
                    let Some(event) = event else { return; };
                    let Ok(args) = event.args() else { continue; };
                    if !new_revision_hint(&generation, known_revision, args.generation, args.revision) { continue; }
                    (true, false)
                },
                event=resume_changes.next()=>{
                    let Some(event) = event else { return; };
                    let Ok(args) = event.args() else { continue; };
                    if !new_revision_hint(&generation, resume_revision, args.generation, args.revision) { continue; }
                    (false, true)
                },
                event=root_changes.next()=>{if event.is_none(){return;} (false, false)},
            };
            if !self
                .state
                .lock()
                .await
                .providers
                .get(&id)
                .is_some_and(|p| p.owner == owner && p.info.generation == generation)
            {
                return;
            }
            let result = tokio::time::timeout(Duration::from_secs(3), async {
                let snapshot = match (poll_catalogue, known_revision) {
                    (false, Some(revision)) => {
                        let (backend, features) = read_library_metadata(&proxy).await?;
                        (revision, None, backend, features)
                    }
                    _ => read_library(&proxy, &generation, known_revision).await?,
                };
                let resumes = if snapshot.3.iter().any(|f| f == FEATURE_RESUME) {
                    Some(match (poll_resumes, resume_revision) {
                        (false, Some(revision)) => (revision, None),
                        _ => read_resumes(&resume, &generation, resume_revision).await?,
                    })
                } else {
                    None
                };
                let roots = if snapshot.3.iter().any(|f| f == FEATURE_ROOTS) {
                    Some(read_roots(&roots, &generation).await?)
                } else {
                    None
                };
                Ok::<_, ErrorCode>((snapshot, resumes, roots))
            })
            .await
            .unwrap_or(Err(ErrorCode::Timeout));
            let result = match result {
                Ok((snapshot, resumes, roots)) => {
                    // Optional metadata has its own deadline, outside the base
                    // catalogue budget, including proxy construction.
                    let additions = if snapshot.3.iter().any(|f| f == FEATURE_ADDITIONS) {
                        tokio::time::timeout(Duration::from_millis(500), async {
                            let proxy = LibraryAdditionsProxy::builder(&self.connection)
                                .destination(owner.as_str())
                                .and_then(|b| b.path(production::PROVIDER_PATH))
                                .unwrap()
                                .build()
                                .await
                                .map_err(normalize_error)?;
                            let (added,) = proxy
                                .get_additions(&generation, snapshot.0)
                                .await
                                .map_err(normalize_error)?;
                            added.validate()?;
                            if let Some((_, items)) = &snapshot.1 {
                                library::validate_addition_items(&added.entries, items)?;
                            } else {
                                let state = self.state.lock().await;
                                let p = state
                                    .providers
                                    .get(&id)
                                    .filter(|p| p.owner == owner && p.info.generation == generation)
                                    .ok_or(ErrorCode::Unavailable)?;
                                library::validate_addition_items(&added.entries, &p.items)?;
                            }
                            if added.generation != generation || added.revision != snapshot.0 {
                                return Err(ErrorCode::Conflict);
                            }
                            Ok::<_, ErrorCode>(added)
                        })
                        .await
                        .ok()
                        .and_then(Result::ok)
                    } else {
                        None
                    };
                    let hierarchy = if snapshot.3.iter().any(|f| f == FEATURE_HIERARCHY) {
                        tokio::time::timeout(Duration::from_millis(500), async {
                            let proxy = LibraryHierarchyProxy::builder(&self.connection)
                                .destination(owner.as_str())
                                .and_then(|b| b.path(production::PROVIDER_PATH))
                                .map_err(normalize_error)?
                                .build()
                                .await
                                .map_err(normalize_error)?;
                            let cached = {
                                let state = self.state.lock().await;
                                state.library_hierarchy_ready.contains(&id)
                                    && state.providers.get(&id).is_some_and(|p| {
                                        p.owner == owner
                                            && p.info.generation == generation
                                            && p.info.revision == snapshot.0
                                    })
                            };
                            let h = read_hierarchy(&proxy, &generation, snapshot.0, cached).await?;
                            if let Some(h) = &h {
                                if let Some((_, items)) = &snapshot.1 {
                                    library::validate_hierarchy_items(&h.0, &h.1, items)?;
                                } else {
                                    let state = self.state.lock().await;
                                    let p = state
                                        .providers
                                        .get(&id)
                                        .filter(|p| {
                                            p.owner == owner && p.info.generation == generation
                                        })
                                        .ok_or(ErrorCode::Unavailable)?;
                                    library::validate_hierarchy_items(&h.0, &h.1, &p.items)?;
                                }
                            }
                            Ok::<_, ErrorCode>(h)
                        })
                        .await
                        .ok()
                        .and_then(Result::ok)
                    } else {
                        None
                    };
                    Ok((snapshot, resumes, roots, additions, hierarchy))
                }
                Err(error) => Err(error),
            };
            let mut state = self.state.lock().await;
            let State {
                providers,
                library_roots,
                library_additions,
                library_additions_seen,
                library_hierarchy,
                library_hierarchy_ready,
                ..
            } = &mut *state;
            let Some(p) = providers.get_mut(&id) else {
                return;
            };
            if p.owner != owner || p.info.generation != generation {
                return;
            }
            let before = (observed(&p.info), p.features.clone());
            let mut signal = None;
            match result {
                Ok(((revision, data, backend, features), resumes, roots, additions, hierarchy)) => {
                    let cache = p
                        .library_cache
                        .get_or_insert_with(|| LibrarySnapshots::new(&generation).unwrap());
                    let imported = data
                        .as_ref()
                        .map_or(Ok(()), |(collections, items)| {
                            cache.import(revision, collections.clone(), items.clone())
                        })
                        .and_then(|()| match &resumes {
                            Some((revision, Some(list))) => p
                                .resume_cache
                                .get_or_insert_with(|| ResumeSnapshots::new(&generation).unwrap())
                                .import(*revision, list.clone()),
                            Some((_, None)) => Ok(()),
                            None => {
                                p.resume_cache = None;
                                Ok(())
                            }
                        });
                    match imported {
                        Ok(()) => {
                            let resumes_changed = match &resumes {
                                Some((_, Some(list))) => list != &p.resumes,
                                Some((_, None)) => false,
                                None => !p.resumes.is_empty(),
                            };
                            // The shell reads roots with Library1.GetRoots; a
                            // change is announced with the library's StateChanged.
                            let roots_changed = roots.as_ref().map(|r| &r.roots)
                                != library_roots.get(&id).map(|r| &r.roots);
                            // Metadata belongs to the catalogue revision. A
                            // provider must not rewrite an already published pair.
                            let additions = additions.filter(|added| {
                                library_additions_seen.get(&id).is_none_or(|previous| {
                                    previous.generation != added.generation
                                        || previous.revision != added.revision
                                        || previous == added
                                })
                            });
                            if let Some(added) = &additions {
                                library_additions_seen.insert(id.clone(), added.clone());
                            }
                            let was_ready = library_hierarchy_ready.contains(&id);
                            let hierarchy_ok = hierarchy.is_some_and(|h| {
                                let Some((folders, members)) = h else {
                                    return was_ready;
                                };
                                let cache =
                                    library_hierarchy.entry(id.clone()).or_insert_with(|| {
                                        HierarchySnapshots::new(&generation).unwrap()
                                    });
                                cache.import(revision, folders, members).is_ok()
                            });
                            if hierarchy_ok {
                                library_hierarchy_ready.insert(id.clone());
                            } else {
                                library_hierarchy_ready.remove(&id);
                            }
                            let additions_changed =
                                additions.as_ref() != library_additions.get(&id);
                            if revision != p.info.revision
                                || resumes_changed
                                || roots_changed
                                || was_ready != hierarchy_ok
                                || additions_changed
                            {
                                signal = Some(revision);
                            }
                            match roots {
                                Some(roots) => {
                                    library_roots.insert(id.clone(), roots);
                                }
                                None => {
                                    library_roots.remove(&id);
                                }
                            }
                            match additions {
                                Some(additions) => {
                                    library_additions.insert(id.clone(), additions);
                                }
                                None => {
                                    library_additions.remove(&id);
                                }
                            }
                            if let Some((collections, items)) = data {
                                p.collections = collections;
                                p.items = items;
                            }
                            known_revision = Some(revision);
                            match resumes {
                                Some((revision, list)) => {
                                    resume_revision = Some(revision);
                                    if let Some(list) = list {
                                        p.resumes = list;
                                    }
                                }
                                None => {
                                    resume_revision = None;
                                    p.resumes.clear();
                                }
                            }
                            p.features = features;
                            p.info.revision = revision;
                            p.info.backend_state = backend;
                            p.info.runtime_state = "ready".into();
                            if !p.info.last_error.is_empty() && p.info.recovered_at == 0 {
                                p.info.recovered_at = now();
                            }
                        }
                        Err(error) => {
                            // A failure in either substream requires a full
                            // reconciliation, even on a metadata-only wakeup.
                            library_hierarchy_ready.remove(&id);
                            known_revision = None;
                            resume_revision = None;
                            failed(&mut p.info, error);
                        }
                    }
                }
                Err(error) => {
                    // A failure in either substream requires a full
                    // reconciliation, even on a metadata-only wakeup.
                    library_hierarchy_ready.remove(&id);
                    known_revision = None;
                    resume_revision = None;
                    failed(&mut p.info, error);
                }
            }
            let announce = (observed(&p.info), p.features.clone()) != before;
            drop(state);
            if let Some(revision) = signal
                && let Ok(emitter) = SignalEmitter::new(&self.connection, production::PATH)
            {
                let _ =
                    Daemon::state_changed(&emitter, &id, "library", &generation, revision).await;
            }
            if signal.is_some() || announce {
                self.changed().await;
            }
        }
    }

    /// The media provider that opens library content: the configured default
    /// for `media` when it declares `MediaOpen1`, otherwise the first ready
    /// media provider that does. Returns (id, owner, generation).
    async fn media_opener(&self) -> Result<(String, String, String), ErrorCode> {
        let preferred = Config::load(&self.paths.config)
            .ok()
            .and_then(|c| c.defaults.get("media").cloned());
        let state = self.state.lock().await;
        let usable = |p: &Provider| {
            p.capability() == "media"
                && p.info.runtime_state == "ready"
                && p.info.backend_state != "unavailable"
                && !p.owner.is_empty()
                && p.features.iter().any(|f| f == FEATURE_OPEN)
        };
        let chosen = preferred
            .as_ref()
            .and_then(|id| state.providers.get_key_value(id))
            .filter(|(_, p)| usable(p))
            .or_else(|| state.providers.iter().find(|(_, p)| usable(p)))
            .ok_or(ErrorCode::Unavailable)?;
        Ok((
            chosen.0.clone(),
            chosen.1.owner.clone(),
            chosen.1.info.generation.clone(),
        ))
    }

    /// Library1 commands as operations. `launch` asks the library for the
    /// playback source and opens it in the chosen media provider; its result
    /// is the new media session. `restart` needs LibraryResume1.
    pub(super) async fn library_command(
        &self,
        id: &str,
        action: &'static str,
        generation: &str,
        item: &str,
        request_id: &str,
        caller: &str,
    ) -> Result<OwnedObjectPath, ErrorCode> {
        validation::id(item)?;
        let fingerprint = serde_json::to_string(&(id, action, generation, item))
            .map_err(|_| ErrorCode::Internal)?;
        if let Some(path) = self
            .operations
            .existing(caller, request_id, &fingerprint)
            .await?
        {
            return Ok(path);
        }
        let state = self.state.lock().await;
        let p = state.providers.get(id).ok_or(ErrorCode::NotFound)?;
        if p.capability() != "library" {
            return Err(ErrorCode::Unsupported);
        }
        if p.info.generation != generation {
            return Err(ErrorCode::Conflict);
        }
        if p.info.runtime_state != "ready" || p.info.backend_state == "unavailable" {
            return Err(ErrorCode::Unavailable);
        }
        if action == "restart" && !p.features.iter().any(|f| f == FEATURE_RESUME) {
            return Err(ErrorCode::Unsupported);
        }
        let entry = p
            .items
            .iter()
            .find(|i| i.id == item)
            .ok_or(ErrorCode::NotFound)?;
        if action == "launch" && !entry.available {
            return Err(ErrorCode::Unavailable);
        }
        let kind = if action == "restart" {
            "library.restart"
        } else {
            "library.launch"
        };
        let label = Label::new(kind).provider("library", &p.info.plugin_id);
        let owner = p.owner.clone();
        let (path, op, fresh) = self
            .operations
            .admit(
                &self.connection,
                caller,
                request_id,
                &fingerprint,
                id,
                label,
            )
            .await?;
        drop(state);
        if !fresh {
            return Ok(path);
        }
        let core = self.clone();
        let (id, generation, item) = (id.to_owned(), generation.to_owned(), item.to_owned());
        let path_copy = path.clone();
        tokio::spawn(async move {
            {
                let mut value = op.value.lock().await;
                if value.state != "queued" {
                    return;
                }
                value.state = "running".into();
                value.started_at = now();
            }
            let work = async {
                if action == "restart" {
                    op.phase("provider.call", "library.restart", async {
                        LibraryResumeProxy::builder(&core.connection)
                            .destination(owner.as_str())
                            .map_err(|_| ErrorCode::Internal)?
                            .build()
                            .await
                            .map_err(|_| ErrorCode::Unavailable)?
                            .restart_from_beginning(&generation, &item)
                            .await
                            .map_err(normalize_error)
                    })
                    .await?;
                    return Ok(EntityRef {
                        provider_id: id.clone(),
                        capability: "library".into(),
                        local_id: item.clone(),
                    });
                }
                let (source,) = op
                    .phase("provider.call", "library.launch", async {
                        LibraryProviderProxy::builder(&core.connection)
                            .destination(owner.as_str())
                            .map_err(|_| ErrorCode::Internal)?
                            .build()
                            .await
                            .map_err(|_| ErrorCode::Unavailable)?
                            .launch(&generation, &item)
                            .await
                            .map_err(normalize_error)
                    })
                    .await?;
                source.validate()?;
                if source.local_id != item {
                    return Err(ErrorCode::InvalidArgument);
                }
                let (media_id, media_owner, media_generation) = core.media_opener().await?;
                // Losing the media provider also ends the launch.
                op.depends_on(&media_id);
                let session = op
                    .phase("provider.call", "media.open", async {
                        MediaOpenProxy::builder(&core.connection)
                            .destination(media_owner.as_str())
                            .map_err(|_| ErrorCode::Internal)?
                            .build()
                            .await
                            .map_err(|_| ErrorCode::Unavailable)?
                            .open(
                                &media_generation,
                                MediaSource {
                                    content: EntityRef {
                                        provider_id: id.clone(),
                                        capability: "library".into(),
                                        local_id: item.clone(),
                                    },
                                    uri: source.uri,
                                    start_position_us: source.start_position_us,
                                    audio_language: source.audio_language,
                                    subtitle_language: source.subtitle_language,
                                },
                            )
                            .await
                            .map_err(normalize_error)
                    })
                    .await?;
                validation::id(&session)?;
                Ok(EntityRef {
                    provider_id: media_id,
                    capability: "media".into(),
                    local_id: session,
                })
            };
            let timeout = if action == "launch" {
                LIBRARY_LAUNCH_TIMEOUT
            } else {
                RESUME_COMMAND_TIMEOUT
            };
            let result = tokio::time::timeout(timeout, work)
                .await
                .unwrap_or(Err(ErrorCode::Timeout));
            let valid = core
                .state
                .lock()
                .await
                .providers
                .get(&id)
                .is_some_and(|p| p.owner == owner && p.info.generation == generation);
            let result = if valid {
                result
            } else {
                op.reason("provider_changed");
                Err(ErrorCode::Unavailable)
            };
            op.finish(&core.connection, &path_copy, result.map(|r| vec![r]))
                .await;
        });
        Ok(path)
    }
}

pub(super) struct LibraryEndpoint {
    pub(super) core: Core,
    pub(super) id: String,
}
#[zbus::interface(name = "org.arinn.Library1")]
impl LibraryEndpoint {
    async fn get_description(
        &self,
        generation: &str,
        revision: u64,
        id: &str,
    ) -> production::Result<(Description,)> {
        validation::id(id)?;
        let owner = {
            let state = self.core.state.lock().await;
            let p = state.providers.get(&self.id).ok_or(ErrorCode::NotFound)?;
            if !p.features.iter().any(|f| f == FEATURE_DESCRIPTIONS) {
                return Err(ErrorCode::Unsupported.into());
            }
            if p.info.generation != generation || p.info.revision != revision {
                return Err(ErrorCode::Conflict.into());
            }
            if p.info.runtime_state != "ready" || p.info.backend_state == "unavailable" {
                return Err(ErrorCode::Unavailable.into());
            }
            if !p.items.iter().any(|item| item.id == id) {
                return Err(ErrorCode::NotFound.into());
            }
            p.owner.clone()
        };
        let work = async {
            let proxy = LibraryDescriptionsProxy::builder(&self.core.connection)
                .destination(owner.as_str())
                .map_err(|_| ErrorCode::Internal)?
                .build()
                .await
                .map_err(|_| ErrorCode::Unavailable)?;
            let (description,) = proxy
                .get_description(generation, revision, id)
                .await
                .map_err(normalize_error)?;
            description.validate().map_err(|_| ErrorCode::Internal)?;
            if description.generation != generation || description.revision != revision {
                return Err(ErrorCode::Conflict);
            }
            if description.id != id {
                return Err(ErrorCode::Internal);
            }
            Ok(description)
        };
        let description = tokio::time::timeout(Duration::from_millis(500), work)
            .await
            .map_err(|_| ErrorCode::Timeout)??;
        let state = self.core.state.lock().await;
        let p = state
            .providers
            .get(&self.id)
            .ok_or(ErrorCode::Unavailable)?;
        if p.owner != owner || p.info.generation != generation {
            return Err(ErrorCode::Unavailable.into());
        }
        if p.info.revision != revision {
            return Err(ErrorCode::Conflict.into());
        }
        Ok((description,))
    }
    async fn get_library(
        &self,
        token: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<(LibraryPage,)> {
        let owner = sender(&h)?;
        let mut state = self.core.state.lock().await;
        let p = state
            .providers
            .get_mut(&self.id)
            .ok_or(ErrorCode::NotFound)?;
        Ok((p
            .library_cache
            .as_mut()
            .ok_or(ErrorCode::Unavailable)?
            .page(&owner, token, Instant::now())?,))
    }
    async fn get_item(&self, generation: &str, id: &str) -> production::Result<(Item,)> {
        let state = self.core.state.lock().await;
        let p = state.providers.get(&self.id).ok_or(ErrorCode::NotFound)?;
        if p.info.generation != generation {
            return Err(ErrorCode::Conflict.into());
        }
        Ok((p
            .items
            .iter()
            .find(|i| i.id == id)
            .cloned()
            .ok_or(ErrorCode::NotFound)?,))
    }
    async fn features(&self) -> production::Result<Vec<String>> {
        let state = self.core.state.lock().await;
        let p = state.providers.get(&self.id).ok_or(ErrorCode::NotFound)?;
        Ok(p.features.clone())
    }
    async fn launch(
        &self,
        generation: &str,
        id: &str,
        request_id: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<OwnedObjectPath> {
        Ok(self
            .core
            .library_command(&self.id, "launch", generation, id, request_id, &sender(&h)?)
            .await?)
    }
    async fn get_resumes(
        &self,
        token: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<(ResumePage,)> {
        let owner = sender(&h)?;
        let mut state = self.core.state.lock().await;
        let p = state
            .providers
            .get_mut(&self.id)
            .ok_or(ErrorCode::NotFound)?;
        if !p.features.iter().any(|f| f == FEATURE_RESUME) {
            return Err(ErrorCode::Unsupported.into());
        }
        Ok((p
            .resume_cache
            .as_mut()
            .ok_or(ErrorCode::Unavailable)?
            .page(&owner, token, Instant::now())?,))
    }
    /// Configured roots and their availability (ADR-0071). `Unsupported`
    /// unless `Features` lists `LibraryRoots1`; `Unavailable` until the
    /// first read.
    async fn get_hierarchy(
        &self,
        generation: &str,
        revision: u64,
        token: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> production::Result<(HierarchyPage,)> {
        let owner = header.sender().ok_or(ErrorCode::PermissionDenied)?.as_str();
        let mut state = self.core.state.lock().await;
        let p = state.providers.get(&self.id).ok_or(ErrorCode::NotFound)?;
        if !p.features.iter().any(|f| f == FEATURE_HIERARCHY) {
            return Err(ErrorCode::Unsupported.into());
        }
        if p.info.generation != generation || p.info.revision != revision {
            return Err(ErrorCode::Conflict.into());
        }
        if !state.library_hierarchy_ready.contains(&self.id) {
            return Err(ErrorCode::Unavailable.into());
        }
        let page = state
            .library_hierarchy
            .get_mut(&self.id)
            .ok_or(ErrorCode::Unavailable)?
            .page(owner, token, Instant::now())?;
        if page.generation != generation || page.revision != revision {
            return Err(ErrorCode::Conflict.into());
        }
        Ok((page,))
    }
    async fn get_additions(
        &self,
        generation: &str,
        revision: u64,
    ) -> production::Result<(Additions,)> {
        let state = self.core.state.lock().await;
        let p = state.providers.get(&self.id).ok_or(ErrorCode::NotFound)?;
        if !p.features.iter().any(|f| f == FEATURE_ADDITIONS) {
            return Err(ErrorCode::Unsupported.into());
        }
        if p.info.generation != generation || p.info.revision != revision {
            return Err(ErrorCode::Conflict.into());
        }
        let additions = state
            .library_additions
            .get(&self.id)
            .ok_or(ErrorCode::Unavailable)?;
        if additions.generation != generation || additions.revision != revision {
            return Err(ErrorCode::Unavailable.into());
        }
        Ok((additions.clone(),))
    }
    async fn get_roots(&self) -> production::Result<(Roots,)> {
        let state = self.core.state.lock().await;
        let p = state.providers.get(&self.id).ok_or(ErrorCode::NotFound)?;
        if !p.features.iter().any(|f| f == FEATURE_ROOTS) {
            return Err(ErrorCode::Unsupported.into());
        }
        let roots = state
            .library_roots
            .get(&self.id)
            .ok_or(ErrorCode::Unavailable)?;
        if roots.generation != p.info.generation {
            return Err(ErrorCode::Unavailable.into());
        }
        Ok((roots.clone(),))
    }
    async fn restart_from_beginning(
        &self,
        generation: &str,
        id: &str,
        request_id: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<OwnedObjectPath> {
        Ok(self
            .core
            .library_command(
                &self.id,
                "restart",
                generation,
                id,
                request_id,
                &sender(&h)?,
            )
            .await?)
    }
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
