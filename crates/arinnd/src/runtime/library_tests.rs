// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Daemon routing for `library` providers and library launch through
//! `MediaOpen1` (ADR-0058) on a private bus.
use super::*;
use arinn_protocol::{
    library::{
        Addition, Additions, Description, FEATURE_ADDITIONS, FEATURE_DESCRIPTIONS,
        FEATURE_HIERARCHY, FEATURE_ROOTS, Folder, FolderMember, HierarchyPage, LibraryApiProxy,
        RootState, Roots,
    },
    media::{PlaybackSource, Session, SessionPage},
    production::{EntityRef, ProductionDaemonProxy, ProductionOperationProxy},
};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::Mutex as StdMutex,
};

const URI: &str = "file:///srv/films/film.mkv";

/// The fake provider's roots and their revision; `None` without the feature.
type SharedRoots = Arc<StdMutex<Option<(u64, Vec<RootState>)>>>;

fn item(id: &str, available: bool) -> Item {
    Item {
        id: id.into(),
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
        duration_us: 5_400_000_000,
        poster: String::new(),
        fanart: String::new(),
        available,
    }
}

#[derive(Clone)]
struct FakeLibrary {
    generation: String,
    resume: bool,
    calls: Arc<StdMutex<Vec<String>>>,
    /// `Some` serves `LibraryRoots1` with these roots (ADR-0071).
    roots: SharedRoots,
    additions: Arc<StdMutex<Option<Additions>>>,
    hierarchy: Arc<StdMutex<Option<HierarchyPage>>>,
    library_delay: Arc<StdMutex<Duration>>,
    additions_delay: Arc<StdMutex<Duration>>,
    description: Arc<StdMutex<Option<Description>>>,
    description_delay: Arc<StdMutex<Duration>>,
}
#[zbus::interface(name = "org.arinn.LibraryProvider1")]
impl FakeLibrary {
    async fn get_library(&self, _token: &str) -> production::Result<(LibraryPage,)> {
        let delay = *self.library_delay.lock().unwrap();
        tokio::time::sleep(delay).await;
        Ok((LibraryPage {
            generation: self.generation.clone(),
            revision: 1,
            collections: vec![Collection {
                id: "films".into(),
                title: "Films".into(),
                kind: "film".into(),
            }],
            items: vec![item("film-1", true), item("film-2", false)],
            next_token: String::new(),
        },))
    }
    fn backend_state(&self) -> String {
        "available".into()
    }
    fn features(&self) -> Vec<String> {
        let mut features = Vec::new();
        if self.description.lock().unwrap().is_some() {
            features.push(FEATURE_DESCRIPTIONS.into());
        }
        if self.hierarchy.lock().unwrap().is_some() {
            features.push(FEATURE_HIERARCHY.into());
        }
        if self.additions.lock().unwrap().is_some() {
            features.push(FEATURE_ADDITIONS.into());
        }
        if self.resume {
            features.push(FEATURE_RESUME.into());
        }
        if self.roots.lock().unwrap().is_some() {
            features.push(FEATURE_ROOTS.into());
        }
        features
    }
    fn launch(&self, _generation: &str, id: &str) -> production::Result<(PlaybackSource,)> {
        self.calls.lock().unwrap().push(format!("launch {id}"));
        Ok((PlaybackSource {
            local_id: id.into(),
            uri: URI.into(),
            start_position_us: 60_000_000,
            audio_language: "ru".into(),
            subtitle_language: String::new(),
        },))
    }
    #[zbus(signal)]
    async fn state_changed(
        emitter: &SignalEmitter<'_>,
        generation: &str,
        revision: u64,
    ) -> zbus::Result<()>;
}
#[derive(Clone)]
struct FakeHierarchy(FakeLibrary);
#[zbus::interface(name = "org.arinn.LibraryHierarchy1")]
impl FakeHierarchy {
    fn get_hierarchy(
        &self,
        _generation: &str,
        _revision: u64,
        _token: &str,
    ) -> production::Result<(HierarchyPage,)> {
        Ok((self
            .0
            .hierarchy
            .lock()
            .unwrap()
            .clone()
            .ok_or(ErrorCode::Unsupported)?,))
    }
}
#[derive(Clone)]
struct FakeAdditions(FakeLibrary);
#[zbus::interface(name = "org.arinn.LibraryAdditions1")]
impl FakeAdditions {
    async fn get_additions(
        &self,
        _generation: &str,
        _revision: u64,
    ) -> production::Result<(Additions,)> {
        let delay = *self.0.additions_delay.lock().unwrap();
        tokio::time::sleep(delay).await;
        Ok((self
            .0
            .additions
            .lock()
            .unwrap()
            .clone()
            .ok_or(ErrorCode::Unsupported)?,))
    }
}
#[derive(Clone)]
struct FakeRoots(FakeLibrary);
#[zbus::interface(name = "org.arinn.LibraryRoots1")]
impl FakeRoots {
    fn get_roots(&self, generation: &str) -> production::Result<(Roots,)> {
        if generation != self.0.generation {
            return Err(ErrorCode::Conflict.into());
        }
        let (revision, roots) = self
            .0
            .roots
            .lock()
            .unwrap()
            .clone()
            .ok_or(ErrorCode::Unsupported)?;
        Ok((Roots {
            generation: self.0.generation.clone(),
            revision,
            roots,
        },))
    }
    #[zbus(signal)]
    async fn state_changed(
        emitter: &SignalEmitter<'_>,
        generation: &str,
        revision: u64,
    ) -> zbus::Result<()>;
}
#[derive(Clone)]
struct FakeResume {
    generation: String,
    calls: Arc<StdMutex<Vec<String>>>,
}
#[zbus::interface(name = "org.arinn.LibraryResume1")]
impl FakeResume {
    fn get_resumes(&self, _token: &str) -> production::Result<(ResumePage,)> {
        Ok((ResumePage {
            generation: self.generation.clone(),
            revision: 1,
            resumes: vec![Resume {
                content_id: "film-1".into(),
                position_us: 60_000_000,
                duration_us: 5_400_000_000,
                completed: false,
                observed_at_us: 1,
            }],
            next_token: String::new(),
        },))
    }
    fn restart_from_beginning(&self, _generation: &str, id: &str) -> production::Result<()> {
        self.calls.lock().unwrap().push(format!("restart {id}"));
        Ok(())
    }
}

#[derive(Clone)]
struct FakePlayer {
    generation: String,
    open: bool,
}
#[zbus::interface(name = "org.arinn.MediaProvider1")]
impl FakePlayer {
    fn get_sessions(&self, _token: &str) -> production::Result<(SessionPage,)> {
        Ok((SessionPage {
            generation: self.generation.clone(),
            revision: 1,
            sessions: Vec::<Session>::new(),
            next_token: String::new(),
        },))
    }
    fn backend_state(&self) -> String {
        "available".into()
    }
    fn features(&self) -> Vec<String> {
        if self.open {
            vec![FEATURE_OPEN.into()]
        } else {
            Vec::new()
        }
    }
    #[zbus(signal)]
    async fn state_changed(
        emitter: &SignalEmitter<'_>,
        generation: &str,
        revision: u64,
    ) -> zbus::Result<()>;
}
#[derive(Clone)]
struct FakeOpen {
    opened: Arc<StdMutex<Vec<MediaSource>>>,
}
#[zbus::interface(name = "org.arinn.MediaOpen1")]
impl FakeOpen {
    fn open(&self, _generation: &str, source: MediaSource) -> production::Result<String> {
        self.opened.lock().unwrap().push(source);
        Ok("session-7".into())
    }
}

#[derive(Clone)]
struct FakeDescriptions(FakeLibrary);
#[zbus::interface(name = "org.arinn.LibraryDescriptions1")]
impl FakeDescriptions {
    async fn get_description(
        &self,
        _generation: &str,
        _revision: u64,
        _id: &str,
    ) -> production::Result<(Description,)> {
        let delay = *self.0.description_delay.lock().unwrap();
        tokio::time::sleep(delay).await;
        Ok((self
            .0
            .description
            .lock()
            .unwrap()
            .clone()
            .ok_or(ErrorCode::Unsupported)?,))
    }
}

struct Fixture {
    bus: Child,
    address: String,
    folder: PathBuf,
    core: Core,
    client: Connection,
    _providers: Vec<Connection>,
    calls: Arc<StdMutex<Vec<String>>>,
    opened: Arc<StdMutex<Vec<MediaSource>>>,
    generation: String,
    path: OwnedObjectPath,
    roots: SharedRoots,
    additions: Arc<StdMutex<Option<Additions>>>,
    hierarchy: Arc<StdMutex<Option<HierarchyPage>>>,
    library_delay: Arc<StdMutex<Duration>>,
    additions_delay: Arc<StdMutex<Duration>>,
    description: Arc<StdMutex<Option<Description>>>,
    description_delay: Arc<StdMutex<Duration>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.bus.kill();
        let _ = self.bus.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
async fn connect(address: &str) -> Connection {
    zbus::connection::Builder::address(address.trim())
        .unwrap()
        .build()
        .await
        .unwrap()
}
fn provider(
    id: &str,
    capability: &str,
    owner: &Connection,
    generation: &str,
    path: &OwnedObjectPath,
    folder: &std::path::Path,
) -> Provider {
    Provider {
        info: ProviderInfo {
            id: id.into(),
            plugin_id: id.into(),
            source_path: String::new(),
            name: id.into(),
            version: "0.0.1".into(),
            path: path.clone(),
            capabilities: vec![capability.into()],
            runtime_state: "starting".into(),
            backend_state: "unavailable".into(),
            generation: generation.into(),
            revision: 0,
            last_error: String::new(),
            error_at: 0,
            recovered_at: 0,
            restarts_since_daemon_start: 0,
            cumulative_restart_count: 0,
        },
        manifest: None,
        unit: format!("{id}.service"),
        token_file: folder.join(format!("{id}.token")),
        token: String::new(),
        owner: owner.unique_name().unwrap().to_string(),
        cache: None,
        applications: Vec::new(),
        running: Vec::new(),
        tab_cache: None,
        session_cache: None,
        sessions: Vec::new(),
        features: Vec::new(),
        library_cache: None,
        collections: Vec::new(),
        items: Vec::new(),
        resume_cache: None,
        resumes: Vec::new(),
        settings_schema: None,
        windows: Vec::new(),
        tabs: Vec::new(),
        started: Instant::now(),
        enabled: true,
    }
}
impl Fixture {
    async fn new(resume: bool, player_can_open: bool) -> Self {
        Self::build(resume, player_can_open, None).await
    }
    async fn build(resume: bool, player_can_open: bool, roots: Option<Vec<RootState>>) -> Self {
        let roots = Arc::new(StdMutex::new(roots.map(|r| (1, r))));
        let additions = Arc::new(StdMutex::new(None));
        let hierarchy = Arc::new(StdMutex::new(None));
        let library_delay = Arc::new(StdMutex::new(Duration::ZERO));
        let additions_delay = Arc::new(StdMutex::new(Duration::ZERO));
        let description = Arc::new(StdMutex::new(None));
        let description_delay = Arc::new(StdMutex::new(Duration::ZERO));
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let server = connect(&address).await;
        let library = connect(&address).await;
        let player = connect(&address).await;
        let client = connect(&address).await;
        server.request_name(production::SERVICE).await.unwrap();
        let folder = std::env::temp_dir().join(format!("arinn-library-{}", Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let core = Core::new(
            &server,
            Paths {
                config: folder.join("config"),
                data: folder.join("data"),
                state: folder.join("state"),
            },
            folder.clone(),
        );
        let generation = Uuid::new_v4().to_string();
        let player_generation = Uuid::new_v4().to_string();
        let calls: Arc<StdMutex<Vec<String>>> = Arc::default();
        let opened: Arc<StdMutex<Vec<MediaSource>>> = Arc::default();
        let objects = library.object_server();
        let fake = FakeLibrary {
            generation: generation.clone(),
            resume,
            calls: calls.clone(),
            roots: roots.clone(),
            additions: additions.clone(),
            hierarchy: hierarchy.clone(),
            library_delay: library_delay.clone(),
            additions_delay: additions_delay.clone(),
            description: description.clone(),
            description_delay: description_delay.clone(),
        };
        objects
            .at(production::PROVIDER_PATH, fake.clone())
            .await
            .unwrap();
        objects
            .at(production::PROVIDER_PATH, FakeRoots(fake.clone()))
            .await
            .unwrap();
        objects
            .at(production::PROVIDER_PATH, FakeAdditions(fake.clone()))
            .await
            .unwrap();
        objects
            .at(production::PROVIDER_PATH, FakeDescriptions(fake.clone()))
            .await
            .unwrap();
        objects
            .at(production::PROVIDER_PATH, FakeHierarchy(fake))
            .await
            .unwrap();
        objects
            .at(
                production::PROVIDER_PATH,
                FakeResume {
                    generation: generation.clone(),
                    calls: calls.clone(),
                },
            )
            .await
            .unwrap();
        player
            .object_server()
            .at(
                production::PROVIDER_PATH,
                FakePlayer {
                    generation: player_generation.clone(),
                    open: player_can_open,
                },
            )
            .await
            .unwrap();
        player
            .object_server()
            .at(
                production::PROVIDER_PATH,
                FakeOpen {
                    opened: opened.clone(),
                },
            )
            .await
            .unwrap();
        let path: OwnedObjectPath = "/org/arinn/Daemon1/providers/p_library".try_into().unwrap();
        let player_path: OwnedObjectPath =
            "/org/arinn/Daemon1/providers/p_player".try_into().unwrap();
        server
            .object_server()
            .at(
                path.clone(),
                LibraryEndpoint {
                    core: core.clone(),
                    id: "library".into(),
                },
            )
            .await
            .unwrap();
        server
            .object_server()
            .at(
                path.clone(),
                super::super::assets::AssetsEndpoint {
                    core: core.clone(),
                    id: "library".into(),
                },
            )
            .await
            .unwrap();
        {
            let mut state = core.state.lock().await;
            state.providers.insert(
                "library".into(),
                provider("library", "library", &library, &generation, &path, &folder),
            );
            state.providers.insert(
                "player".into(),
                provider(
                    "player",
                    "media",
                    &player,
                    &player_generation,
                    &player_path,
                    &folder,
                ),
            );
        }
        for (id, conn, generation) in [
            ("library", &library, generation.clone()),
            ("player", &player, player_generation.clone()),
        ] {
            let watcher = core.clone();
            let owner = conn.unique_name().unwrap().to_string();
            tokio::spawn(async move { watcher.watch_provider(id.into(), owner, generation).await });
        }
        let f = Self {
            bus,
            address,
            folder,
            core,
            client,
            _providers: vec![library, player],
            calls,
            opened,
            generation,
            path,
            roots,
            additions,
            hierarchy,
            library_delay,
            additions_delay,
            description,
            description_delay,
        };
        for _ in 0..150 {
            {
                let state = f.core.state.lock().await;
                if state.providers["library"].items.len() == 2
                    && state.providers["player"].info.runtime_state == "ready"
                {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        f
    }
    async fn api(&self) -> LibraryApiProxy<'static> {
        LibraryApiProxy::builder(&self.client)
            .path(self.path.clone())
            .unwrap()
            .build()
            .await
            .unwrap()
    }
    async fn wait(&self, path: OwnedObjectPath) -> Result<Vec<EntityRef>, String> {
        let operation = ProductionOperationProxy::builder(&self.client)
            .path(path)
            .unwrap()
            .build()
            .await
            .unwrap();
        for _ in 0..150 {
            let info = operation.get().await.unwrap().0;
            match info.state.as_str() {
                "succeeded" => return Ok(info.results),
                "failed" | "cancelled" => return Err(info.error),
                _ => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        }
        panic!("operation did not finish");
    }
}
fn rid() -> String {
    Uuid::new_v4().to_string()
}
fn error_name<T: std::fmt::Debug>(result: zbus::Result<T>) -> String {
    match result {
        Err(zbus::Error::MethodError(name, _, _)) => name.to_string(),
        other => format!("{other:?}"),
    }
}

#[tokio::test]
async fn the_catalogue_and_resumes_are_served() {
    let f = Fixture::new(true, true).await;
    let api = f.api().await;
    let (page,) = api.get_library("").await.unwrap();
    assert_eq!((page.collections.len(), page.items.len()), (1, 2));
    assert_eq!(api.features().await.unwrap(), vec![FEATURE_RESUME]);
    let (one,) = api.get_item(&f.generation, "film-2").await.unwrap();
    assert!(!one.available);
    let (resumes,) = api.get_resumes("").await.unwrap();
    assert_eq!(resumes.resumes[0].content_id, "film-1");
    let path = api
        .restart_from_beginning(&f.generation, "film-1", &rid())
        .await
        .unwrap();
    f.wait(path).await.unwrap();
    assert_eq!(*f.calls.lock().unwrap(), ["restart film-1"]);
}

#[tokio::test]
async fn a_launch_opens_the_item_in_the_media_provider() {
    let f = Fixture::new(false, true).await;
    let api = f.api().await;
    let path = api.launch(&f.generation, "film-1", &rid()).await.unwrap();
    let results = f.wait(path).await.unwrap();
    // The shell gets the new media session, never the file URI.
    assert_eq!(
        results,
        [EntityRef {
            provider_id: "player".into(),
            capability: "media".into(),
            local_id: "session-7".into(),
        }]
    );
    assert!(!format!("{results:?}").contains("file://"));
    let opened = f.opened.lock().unwrap().clone();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].uri, URI);
    assert_eq!(opened[0].start_position_us, 60_000_000);
    assert_eq!(opened[0].audio_language, "ru");
    assert_eq!(
        opened[0].content,
        EntityRef {
            provider_id: "library".into(),
            capability: "library".into(),
            local_id: "film-1".into(),
        }
    );
}

#[tokio::test]
async fn launch_and_resume_are_checked_before_any_provider_call() {
    let f = Fixture::new(false, true).await;
    let api = f.api().await;
    let g = f.generation.as_str();
    assert_eq!(
        error_name(api.launch(g, "film-2", &rid()).await),
        "org.arinn.Error1.Unavailable"
    );
    assert_eq!(
        error_name(api.launch(g, "film-404", &rid()).await),
        "org.arinn.Error1.NotFound"
    );
    assert_eq!(
        error_name(api.launch("stale", "film-1", &rid()).await),
        "org.arinn.Error1.Conflict"
    );
    // No LibraryResume1.
    assert_eq!(
        error_name(api.get_resumes("").await),
        "org.arinn.Error1.Unsupported"
    );
    assert_eq!(
        error_name(api.restart_from_beginning(g, "film-1", &rid()).await),
        "org.arinn.Error1.Unsupported"
    );
    assert!(f.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_launch_without_a_player_that_can_open_fails_unavailable() {
    let f = Fixture::new(false, false).await;
    let api = f.api().await;
    let path = api.launch(&f.generation, "film-1", &rid()).await.unwrap();
    assert_eq!(f.wait(path).await, Err("Unavailable".into()));
    assert!(f.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_daemon_export_matches_the_published_library1_xml() {
    let f = Fixture::new(true, true).await;
    let live = zbus::fdo::IntrospectableProxy::builder(&f.client)
        .destination(production::SERVICE)
        .unwrap()
        .path(f.path.clone())
        .unwrap()
        .build()
        .await
        .unwrap()
        .introspect()
        .await
        .unwrap();
    let file = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/plugin-api/library1.xml"
    ))
    .unwrap();
    let mut live = super::super::media_routing::tests::methods(&live, "org.arinn.Library1");
    let mut file = super::super::media_routing::tests::methods(&file, "org.arinn.Library1");
    live.sort();
    file.sort();
    assert_eq!(live, file);
    assert!(file.len() >= 6);
}

#[tokio::test]
async fn assets_are_unsupported_without_the_flag() {
    let f = Fixture::new(true, true).await;
    let assets = arinn_protocol::assets::AssetsApiProxy::builder(&f.client)
        .path(f.path.clone())
        .unwrap()
        .build()
        .await
        .unwrap();
    assert_eq!(
        error_name(assets.get_asset(&f.generation, "poster-1").await),
        "org.arinn.Error1.Unsupported"
    );
}

// ADR-0071: the daemon reads LibraryRoots1, serves Library1.GetRoots and
// announces a change with its StateChanged for the library capability.
#[tokio::test]
async fn roots_are_read_served_and_announced() {
    let root = |path: &str, available| RootState {
        path: path.into(),
        available,
    };
    let f = Fixture::build(false, true, Some(vec![root("/srv/films", true)])).await;
    let api = f.api().await;
    assert_eq!(api.features().await.unwrap(), vec![FEATURE_ROOTS]);
    let mut first = None;
    for _ in 0..150 {
        if let Ok((roots,)) = api.get_roots().await {
            first = Some(roots);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let first = first.expect("roots were read");
    assert_eq!(first.generation, f.generation);
    assert_eq!(first.roots, vec![root("/srv/films", true)]);

    let daemon = ProductionDaemonProxy::new(&f.client).await.unwrap();
    let mut changes = daemon.receive_state_changed().await.unwrap();
    *f.roots.lock().unwrap() = Some((
        2,
        vec![
            root("/srv/films", true),
            root("/run/media/fixture/Disk", false),
        ],
    ));
    let emitter = SignalEmitter::new(&f._providers[0], production::PROVIDER_PATH).unwrap();
    FakeRoots::state_changed(&emitter, &f.generation, 2)
        .await
        .unwrap();
    let signal = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let signal = changes.next().await.unwrap();
            let args = signal.args().unwrap();
            if args.provider_id == "library" && args.capability == "library" {
                return args.generation.to_string();
            }
        }
    })
    .await
    .expect("the daemon announces the change");
    assert_eq!(signal, f.generation);
    let (second,) = api.get_roots().await.unwrap();
    assert_eq!(second.revision, 2);
    assert_eq!(second.roots[1], root("/run/media/fixture/Disk", false));
}

#[tokio::test]
async fn roots_are_unsupported_without_the_flag() {
    let f = Fixture::new(true, true).await;
    assert_eq!(
        error_name(f.api().await.get_roots().await),
        "org.arinn.Error1.Unsupported"
    );
}

#[tokio::test]
async fn additions_are_optional_fenced_and_cannot_poison_the_library() {
    let f = Fixture::new(false, false).await;
    let api = f.api().await;
    assert!(error_name(api.get_additions(&f.generation, 1).await).ends_with("Unsupported"));
    let valid = Additions {
        generation: f.generation.clone(),
        revision: 1,
        entries: vec![Addition {
            id: "film-1".into(),
            added_at_us: 100,
        }],
    };
    *f.additions.lock().unwrap() = Some(valid.clone());
    let mut read = None;
    for _ in 0..150 {
        if let Ok((value,)) = api.get_additions(&f.generation, 1).await {
            read = Some(value);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(read, Some(valid.clone()));
    assert!(error_name(api.get_additions(&f.generation, 2).await).ends_with("Conflict"));
    assert!(error_name(api.get_additions("stale", 1).await).ends_with("Conflict"));
    for broken in [
        Additions {
            revision: 2,
            ..valid.clone()
        },
        Additions {
            generation: Uuid::new_v4().to_string(),
            ..valid.clone()
        },
        Additions {
            entries: vec![Addition {
                id: "film-2".into(),
                added_at_us: 100,
            }],
            ..valid.clone()
        },
    ] {
        *f.additions.lock().unwrap() = Some(valid.clone());
        let mut restored = false;
        for _ in 0..150 {
            if api.get_additions(&f.generation, 1).await.is_ok() {
                restored = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(restored);
        *f.additions.lock().unwrap() = Some(broken);
        let mut dropped = false;
        for _ in 0..150 {
            if api.get_additions(&f.generation, 1).await.is_err() {
                dropped = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(dropped);
        assert_eq!(api.get_library("").await.unwrap().0.items.len(), 2);
    }
    *f.additions.lock().unwrap() = Some(valid.clone());
    for _ in 0..150 {
        if api.get_additions(&f.generation, 1).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // An invalid response must not erase the revision's immutability guard.
    let mut invalid = valid.clone();
    invalid.entries[0].id = "film-2".into();
    *f.additions.lock().unwrap() = Some(invalid);
    for _ in 0..150 {
        if api.get_additions(&f.generation, 1).await.is_err() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut changed = valid.clone();
    changed.entries[0].added_at_us = 200;
    *f.additions.lock().unwrap() = Some(changed);
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(api.get_additions(&f.generation, 1).await.is_err());
    *f.additions.lock().unwrap() = Some(valid.clone());
    let mut restored = false;
    for _ in 0..150 {
        if api.get_additions(&f.generation, 1).await.is_ok() {
            restored = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(restored);
    // The base read fits its 3 s deadline. A hanging optional extension
    // must not consume the last 250 ms and fail that valid base read.
    *f.library_delay.lock().unwrap() = Duration::from_millis(2750);
    *f.additions_delay.lock().unwrap() = Duration::from_secs(1);
    let mut optional_dropped = false;
    for _ in 0..300 {
        if api.get_additions(&f.generation, 1).await.is_err() {
            optional_dropped = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(optional_dropped);
    assert!(
        f.core.state.lock().await.providers["library"]
            .info
            .last_error
            .is_empty()
    );
    assert_eq!(api.get_library("").await.unwrap().0.items.len(), 2);
    f.core
        .unavailable("library", f._providers[0].unique_name().unwrap().as_str())
        .await;
    assert!(api.get_additions(&f.generation, 1).await.is_err());
}

#[tokio::test]
async fn hierarchy_is_optional_validated_fenced_and_recovers_without_poisoning_base() {
    let f = Fixture::new(false, false).await;
    let api = f.api().await;
    assert!(error_name(api.get_hierarchy(&f.generation, 1, "").await).ends_with("Unsupported"));
    let valid = HierarchyPage {
        generation: f.generation.clone(),
        revision: 1,
        folders: vec![Folder {
            id: "root".into(),
            parent_id: String::new(),
            title: "Media".into(),
            available: true,
        }],
        members: vec![FolderMember {
            folder_id: "root".into(),
            item_id: "film-1".into(),
        }],
        next_token: String::new(),
    };
    *f.hierarchy.lock().unwrap() = Some(valid.clone());
    for _ in 0..150 {
        if api.get_hierarchy(&f.generation, 1, "").await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        api.get_hierarchy(&f.generation, 1, "").await.unwrap().0,
        valid
    );
    assert!(error_name(api.get_hierarchy("stale", 1, "").await).ends_with("Conflict"));
    assert!(error_name(api.get_hierarchy(&f.generation, 2, "").await).ends_with("Conflict"));
    // Drop the feature so the next import is complete rather than a revision-only poll.
    *f.hierarchy.lock().unwrap() = None;
    for _ in 0..150 {
        if error_name(api.get_hierarchy(&f.generation, 1, "").await).ends_with("Unsupported") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut invalid = valid.clone();
    invalid.members[0].item_id = "missing".into();
    *f.hierarchy.lock().unwrap() = Some(invalid);
    for _ in 0..150 {
        if error_name(api.get_hierarchy(&f.generation, 1, "").await).ends_with("Unavailable") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(error_name(api.get_hierarchy(&f.generation, 1, "").await).ends_with("Unavailable"));
    assert!(!api.get_library("").await.unwrap().0.items.is_empty());
    // The provider cannot rewrite a previously accepted revision.
    let mut rewrite = valid.clone();
    rewrite.folders[0].title = "Different".into();
    *f.hierarchy.lock().unwrap() = Some(rewrite);
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(api.get_hierarchy(&f.generation, 1, "").await.is_err());
    *f.hierarchy.lock().unwrap() = Some(valid.clone());
    for _ in 0..150 {
        if api.get_hierarchy(&f.generation, 1, "").await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        api.get_hierarchy(&f.generation, 1, "").await.unwrap().0,
        valid
    );
}

#[tokio::test]
async fn disconnected_hierarchy_readers_release_all_paging_leases() {
    use arinn_plugin_sdk::snapshots::HierarchySnapshots;
    let f = Fixture::new(false, false).await;
    let (ready, listening) = tokio::sync::oneshot::channel();
    let monitor_core = f.core.clone();
    let monitor = tokio::spawn(async move { monitor_core.monitor(ready).await });
    listening.await.unwrap();
    let reader = connect(&f.address).await;
    let owner = reader.unique_name().unwrap().to_string();
    let mut cache = HierarchySnapshots::new(&f.generation).unwrap();
    cache
        .import(
            1,
            (0..450)
                .map(|i| Folder {
                    id: format!("folder-{i}"),
                    parent_id: String::new(),
                    title: "Folder".into(),
                    available: true,
                })
                .collect(),
            Vec::new(),
        )
        .unwrap();
    for _ in 0..32 {
        assert!(
            !cache
                .page(&owner, "", Instant::now())
                .unwrap()
                .next_token
                .is_empty()
        );
    }
    assert!(cache.page(":1.999", "", Instant::now()).is_err());
    f.core
        .state
        .lock()
        .await
        .library_hierarchy
        .insert("lease-test".into(), cache);
    reader.close().await.unwrap();
    let mut recovered = false;
    for _ in 0..100 {
        let mut state = f.core.state.lock().await;
        if state
            .library_hierarchy
            .get_mut("lease-test")
            .unwrap()
            .page(":1.999", "", Instant::now())
            .is_ok()
        {
            recovered = true;
            break;
        }
        drop(state);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    monitor.abort();
    assert!(
        recovered,
        "disconnected reader's leases must be freed before the 30s TTL"
    );
}

#[tokio::test]
async fn lazy_descriptions_are_optional_bounded_and_revision_fenced() {
    let f = Fixture::new(false, false).await;
    let api = f.api().await;
    assert!(
        error_name(api.get_description(&f.generation, 1, "film-1").await).ends_with("Unsupported")
    );
    let valid = Description {
        generation: f.generation.clone(),
        revision: 1,
        id: "film-1".into(),
        text: "Local plain <b>plot</b>".into(),
    };
    *f.description.lock().unwrap() = Some(valid.clone());
    // Publish the newly advertised optional feature through the normal poll.
    for _ in 0..150 {
        if api
            .features()
            .await
            .unwrap()
            .iter()
            .any(|name| name == FEATURE_DESCRIPTIONS)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        api.get_description(&f.generation, 1, "film-1")
            .await
            .unwrap()
            .0,
        valid
    );
    assert!(
        error_name(api.get_description(&f.generation, 2, "film-1").await).ends_with("Conflict")
    );
    assert!(
        error_name(api.get_description(&f.generation, 1, "missing").await).ends_with("NotFound")
    );
    f.description.lock().unwrap().as_mut().unwrap().id = "film-2".into();
    assert!(
        error_name(api.get_description(&f.generation, 1, "film-1").await).ends_with("Internal")
    );
    *f.description.lock().unwrap() = Some(Description {
        text: "x".repeat(8193),
        ..valid.clone()
    });
    assert!(
        error_name(api.get_description(&f.generation, 1, "film-1").await).ends_with("Internal")
    );
    *f.description.lock().unwrap() = Some(valid);
    *f.description_delay.lock().unwrap() = Duration::from_millis(800);
    assert!(error_name(api.get_description(&f.generation, 1, "film-1").await).ends_with("Timeout"));
    assert_eq!(api.get_library("").await.unwrap().0.items.len(), 2);
    *f.description_delay.lock().unwrap() = Duration::from_millis(100);
    let change = async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        f.core
            .state
            .lock()
            .await
            .providers
            .get_mut("library")
            .unwrap()
            .info
            .revision = 2;
    };
    let (result, ()) = tokio::join!(api.get_description(&f.generation, 1, "film-1"), change);
    assert!(error_name(result).ends_with("Conflict"));
}

#[tokio::test]
async fn invalid_config_does_not_pick_the_first_ready_player() {
    let f = Fixture::new(false, true).await;
    assert_eq!(f.core.media_opener().await.unwrap().0, "player");
    std::fs::write(f.core.paths.config.join("config.toml"), "[").unwrap();
    assert_eq!(f.core.media_opener().await, Err(ErrorCode::InvalidArgument));
}
