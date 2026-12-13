// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use arinn_protocol::music::{self, Command, Entity, Page, Query, State};
use std::collections::{HashMap, HashSet, VecDeque};

pub struct MusicCatalogue {
    pub revision: u64,
    pub entries: Vec<Entity>,
}
/// `CLOCK_MONOTONIC` in microseconds: the clock of the position anchor
/// (`State::position_at_us`), shared by every process on the machine.
pub fn monotonic_us() -> u64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is a valid, writable timespec; CLOCK_MONOTONIC is
    // always available on Linux.
    let result = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    debug_assert_eq!(result, 0);
    u64::try_from(now.tv_sec).unwrap_or(0) * 1_000_000
        + u64::try_from(now.tv_nsec).unwrap_or(0) / 1000
}
/// The SDK's side of a music provider's published state (ADR-0147), handed
/// to the handler once through [`MusicHandler::attach`].
#[derive(Clone)]
pub struct MusicPublisher {
    changes: Arc<tokio::sync::Notify>,
    data: Arc<Mutex<MusicData>>,
}
impl MusicPublisher {
    /// Something a state read would show may have changed. The SDK reads the
    /// state, and if its content changed, bumps the revision and emits
    /// `StateChanged`. Calls coalesce; a call during a read causes one more.
    pub fn notify(&self) {
        self.changes.notify_one();
    }
    /// The state most recently published, with the revision the daemon and
    /// the shell see; None before the first read of a registration.
    pub async fn published(&self) -> Option<State> {
        self.data.lock().await.latest.clone()
    }
}
/// Position differences up to this much from the anchor's line are
/// progress, not a change (ADR-0147 rule 2).
const ANCHOR_TOLERANCE_US: u64 = 500_000;
/// Whether `next` publishes the same state as `anchor`: equal apart from
/// the revision, with the position on the anchor's line.
fn same_state(anchor: &State, next: &State) -> bool {
    let content = |s: &State| State {
        revision: 0,
        position_us: 0,
        position_at_us: 0,
        ..s.clone()
    };
    content(anchor) == content(next)
        && anchor
            .position_now(next.position_at_us)
            .abs_diff(next.position_us)
            <= ANCHOR_TOLERANCE_US
}
pub trait MusicHandler: Send + Sync + 'static {
    /// Receives the publisher once, when the service is created. A handler
    /// calls [`MusicPublisher::notify`] after every change a state read
    /// would show, so the change is signalled without waiting for a read.
    fn attach(&self, _publisher: MusicPublisher) {}
    /// The provider's current state. The SDK owns `revision` and replaces
    /// the handler's value with the published revision. A handler should
    /// set the position anchor when it observes the position; otherwise
    /// the SDK stamps the read time, and a playing state advances at normal
    /// speed.
    fn state(&self) -> Pin<Box<dyn Future<Output = Result<State, ErrorCode>> + Send + '_>>;
    fn catalogue(
        &self,
        query: Query,
    ) -> Pin<Box<dyn Future<Output = Result<MusicCatalogue, ErrorCode>> + Send + '_>>;
    fn command(
        &self,
        command: Command,
    ) -> Pin<Box<dyn Future<Output = Result<State, ErrorCode>> + Send + '_>>;
    fn supports_assets(&self) -> bool {
        false
    }
    fn asset(
        &self,
        _id: String,
    ) -> Pin<Box<dyn Future<Output = Result<arinn_protocol::assets::Asset, ErrorCode>> + Send + '_>>
    {
        Box::pin(async { Err(ErrorCode::Unsupported) })
    }
    fn reset(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}
#[derive(Clone)]
struct Lease {
    owner: String,
    query: Query,
    revision: u64,
    entries: Arc<Vec<Entity>>,
    offset: usize,
    expires: Instant,
    cached: Option<Page>,
    /// Encoded size of `cached`, counted toward the retained budget.
    cached_bytes: usize,
    bytes: usize,
}
/// A lease lives this long after it is issued; each continuation gets its
/// own full period, so slow paging does not fail 30 s after page one.
const LEASE: Duration = Duration::from_secs(30);
/// Bound reset cleanup. Commands retain ownership until a terminal receipt;
/// a transport deadline must not cancel a possible committed mutation.
const RESET_LIMIT: Duration = Duration::from_secs(10);
/// The daemon's deadline for a state query (music.md).
const STATE_LIMIT: Duration = Duration::from_secs(3);
/// Retained snapshot and cached page data across all leases.
const RETAINED: usize = 16 * 1024 * 1024;
struct MusicData {
    /// Serialize reads only within one registration. Replacing this gate
    /// invalidates both queued reads and a result still in flight.
    reads: Arc<Mutex<()>>,
    /// Includes successful reads along the same position line, even when
    /// the public revision stays unchanged.
    publications: u64,
    owner: String,
    generation: String,
    leases: HashMap<String, Lease>,
    commands: VecDeque<(String, Command, Result<String, ErrorCode>)>,
    /// The published revision of this generation; 0 before its first read.
    revision: u64,
    /// The state as of the last revision bump: later reads are compared
    /// with it, so slow drift from its position line is still a change.
    anchor: Option<State>,
    /// The state most recently returned, at `revision`.
    latest: Option<State>,
}
impl MusicData {
    /// Publish `state`: a new revision unless it is the same state as the
    /// anchor. Returns it with the published revision, and whether the
    /// revision changed.
    fn commit(&mut self, mut state: State) -> (State, bool) {
        self.publications = self.publications.wrapping_add(1);
        let changed = !self.anchor.as_ref().is_some_and(|a| same_state(a, &state));
        if changed {
            self.revision += 1;
        }
        state.revision = self.revision;
        if changed {
            self.anchor = Some(state.clone());
        }
        self.latest = Some(state.clone());
        (state, changed)
    }
    fn forget_state(&mut self) {
        self.reads = Arc::default();
        self.publications = 0;
        self.revision = 0;
        self.anchor = None;
        self.latest = None;
    }
}
#[derive(Clone)]
pub struct MusicService {
    handler: Arc<dyn MusicHandler>,
    data: Arc<Mutex<MusicData>>,
    serial: Arc<Mutex<()>>,
    changes: Arc<tokio::sync::Notify>,
    initial_pages: Arc<tokio::sync::Semaphore>,
    command_slots: Arc<tokio::sync::Semaphore>,
    registrations: tokio::sync::watch::Sender<Option<RegistrationContext>>,
    running: Arc<AtomicBool>,
    updates: tokio::sync::watch::Sender<(String, u64)>,
}
impl MusicService {
    pub fn new(handler: impl MusicHandler) -> Self {
        let service = Self {
            handler: Arc::new(handler),
            data: Arc::new(Mutex::new(MusicData {
                reads: Arc::default(),
                publications: 0,
                owner: String::new(),
                generation: String::new(),
                leases: HashMap::new(),
                commands: VecDeque::new(),
                revision: 0,
                anchor: None,
                latest: None,
            })),
            serial: Arc::new(Mutex::new(())),
            changes: Arc::new(tokio::sync::Notify::new()),
            initial_pages: Arc::new(tokio::sync::Semaphore::new(2)),
            command_slots: Arc::new(tokio::sync::Semaphore::new(32)),
            registrations: tokio::sync::watch::channel(None).0,
            running: Arc::new(AtomicBool::new(false)),
            updates: tokio::sync::watch::channel((String::new(), 0)).0,
        };
        service.handler.attach(MusicPublisher {
            changes: service.changes.clone(),
            data: service.data.clone(),
        });
        service
    }
    /// Read the handler's state and publish it (ADR-0147). A read that
    /// fails can use a command's validated result unless superseded while
    /// waiting for a turn. A changed state gets a new
    /// revision and, when `signal` is set, a `StateChanged`.
    async fn refresh(&self, fallback: Option<State>, signal: bool) -> Result<State, ErrorCode> {
        let (reads, publications) = {
            let d = self.data.lock().await;
            if d.generation.is_empty() {
                return Err(ErrorCode::Unavailable);
            }
            (d.reads.clone(), d.publications)
        };
        let deadline = tokio::time::Instant::now() + STATE_LIMIT;
        let guard = tokio::time::timeout_at(deadline, reads.lock()).await;
        let read = tokio::time::timeout_at(deadline, async {
            if guard.is_err() || !Arc::ptr_eq(&reads, &self.data.lock().await.reads) {
                return Err(ErrorCode::Unavailable);
            }
            let state = self.handler.state().await?;
            state.validate()?;
            Ok(state)
        })
        .await
        .unwrap_or(Err(ErrorCode::Unavailable));
        let mut d = self.data.lock().await;
        if !Arc::ptr_eq(&reads, &d.reads) {
            return Err(ErrorCode::Unavailable);
        }
        let mut state = match (read, fallback) {
            (Ok(state), _) => state,
            (Err(error), None) => return Err(error),
            (Err(_), Some(_)) if d.publications != publications => {
                return d.latest.clone().ok_or(ErrorCode::Unavailable);
            }
            (Err(_), Some(state)) => {
                // The mutation already committed. If we timed out waiting for
                // the reader, invalidate its result before saving the receipt.
                if guard.is_err() {
                    d.reads = Arc::default();
                }
                state
            }
        };
        if state.position_at_us == 0 {
            state.position_at_us = monotonic_us();
            state.position_rate = if state.playback == "playing" { 1000 } else { 0 };
        }
        let (state, changed) = d.commit(state);
        if changed && signal {
            self.updates
                .send_replace((d.generation.clone(), d.revision));
        }
        Ok(state)
    }
    pub fn registrations(&self) -> tokio::sync::watch::Receiver<Option<RegistrationContext>> {
        self.registrations.subscribe()
    }
    async fn ready(&self, generation: &str, h: &Header<'_>) -> production::Result<()> {
        let d = self.data.lock().await;
        if !self.running.load(Ordering::Acquire)
            || d.owner.is_empty()
            || h.sender().map(|s| s.as_str()) != Some(d.owner.as_str())
        {
            return Err(ErrorCode::PermissionDenied.into());
        }
        if d.generation.is_empty() || d.generation != generation {
            return Err(ErrorCode::Conflict.into());
        }
        Ok(())
    }
    async fn page(&self, generation: &str, client: &str, query: Query) -> Result<Page, ErrorCode> {
        let now = Instant::now();
        let lease = if query.token.is_empty() {
            let _slot = self
                .initial_pages
                .try_acquire()
                .map_err(|_| ErrorCode::Unavailable)?;
            let catalogue = self.handler.catalogue(query.without_token()).await?;
            if catalogue.revision == 0 || catalogue.entries.len() > 100_000 {
                return Err(ErrorCode::InvalidArgument);
            }
            let mut ids = HashSet::new();
            let mut bytes = 0;
            for e in &catalogue.entries {
                e.validate()?;
                if !ids.insert(&e.id) {
                    return Err(ErrorCode::InvalidArgument);
                }
                bytes += serde_json::to_vec(e)
                    .map_err(|_| ErrorCode::Internal)?
                    .len();
                if bytes > 16 * 1024 * 1024 {
                    return Err(ErrorCode::InvalidArgument);
                }
            }
            Lease {
                owner: client.into(),
                query: query.without_token(),
                revision: catalogue.revision,
                entries: Arc::new(catalogue.entries),
                offset: 0,
                expires: now + LEASE,
                cached: None,
                cached_bytes: 0,
                bytes,
            }
        } else {
            let mut d = self.data.lock().await;
            d.leases.retain(|_, v| v.expires > now);
            let lease = d.leases.get(&query.token).ok_or(ErrorCode::Conflict)?;
            if lease.owner != client || lease.query != query.without_token() {
                return Err(ErrorCode::PermissionDenied);
            }
            lease.clone()
        };
        if let Some(page) = lease.cached {
            return Ok(page);
        }
        let mut page = Page {
            generation: generation.into(),
            revision: lease.revision,
            entries: vec![],
            next_token: String::new(),
        };
        let mut offset = lease.offset;
        let mut bytes = 0;
        while offset < lease.entries.len() && page.entries.len() < 100 {
            let entity = &lease.entries[offset];
            let n = serde_json::to_vec(entity)
                .map_err(|_| ErrorCode::Internal)?
                .len();
            if bytes + n > validation::MAX_BODY_BYTES - 4096 {
                break;
            }
            page.entries.push(entity.clone());
            bytes += n;
            offset += 1;
        }
        if offset == lease.offset && offset < lease.entries.len() {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut d = self.data.lock().await;
        if d.generation != generation {
            return Err(ErrorCode::Conflict);
        }
        d.leases.retain(|_, v| v.expires > now);
        if offset < lease.entries.len() {
            // Snapshot vectors are shared by continuation leases, not copied.
            // The lease being served is never evicted: a retry of its token
            // must still return its cached page.
            loop {
                let mut seen = HashSet::new();
                let total: usize = d
                    .leases
                    .values()
                    .filter(|l| seen.insert(Arc::as_ptr(&l.entries)))
                    .map(|l| l.bytes)
                    .sum::<usize>()
                    + d.leases.values().map(|l| l.cached_bytes).sum::<usize>();
                let present = d
                    .leases
                    .values()
                    .any(|l| Arc::ptr_eq(&l.entries, &lease.entries));
                if d.leases.len() < 32 && total + if present { 0 } else { lease.bytes } <= RETAINED
                {
                    break;
                }
                let Some(key) = d
                    .leases
                    .iter()
                    .filter(|(k, _)| **k != query.token)
                    .min_by_key(|(_, v)| v.expires)
                    .map(|(k, _)| k.clone())
                else {
                    return Err(ErrorCode::InvalidArgument);
                };
                d.leases.remove(&key);
            }
            page.next_token = uuid::Uuid::new_v4().to_string();
            d.leases.insert(
                page.next_token.clone(),
                Lease {
                    offset,
                    expires: now + LEASE,
                    cached: None,
                    cached_bytes: 0,
                    ..lease.clone()
                },
            );
        }
        page.validate()?;
        let encoded = music::encode(&page)?.len();
        if let Some(saved) = d.leases.get_mut(&query.token) {
            saved.cached = Some(page.clone());
            saved.cached_bytes = encoded;
        }
        Ok(page)
    }
}
#[zbus::interface(name = "org.arinn.MusicProvider1")]
impl MusicService {
    fn features(&self) -> Vec<String> {
        if self.handler.supports_assets() {
            vec![arinn_protocol::assets::FEATURE_ASSETS.into()]
        } else {
            vec![]
        }
    }
    async fn get_state(
        &self,
        generation: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<String> {
        self.ready(generation, &h).await?;
        let state = self.refresh(None, true).await?;
        self.ready(generation, &h).await?;
        Ok(music::encode(&state)?)
    }
    async fn get_page(
        &self,
        generation: &str,
        client: &str,
        query: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<String> {
        self.ready(generation, &h).await?;
        zbus::names::UniqueName::try_from(client).map_err(|_| ErrorCode::InvalidArgument)?;
        let query: Query = music::decode(query)?;
        query.validate()?;
        let page = self.page(generation, client, query).await?;
        self.ready(generation, &h).await?;
        Ok(music::encode(&page)?)
    }
    async fn command(
        &self,
        generation: &str,
        client: &str,
        command: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<String> {
        self.ready(generation, &h).await?;
        zbus::names::UniqueName::try_from(client).map_err(|_| ErrorCode::InvalidArgument)?;
        let _slot = self
            .command_slots
            .try_acquire()
            .map_err(|_| ErrorCode::Unavailable)?;
        let command: Command = music::decode(command)?;
        command.validate()?;
        let _serial = self.serial.lock().await;
        self.ready(generation, &h).await?;
        if let Some((_, prior, result)) = self
            .data
            .lock()
            .await
            .commands
            .iter()
            .find(|(owner, c, _)| owner == client && c.request_id == command.request_id)
        {
            if *prior != command {
                return Err(ErrorCode::Conflict.into());
            }
            return result.clone().map_err(Into::into);
        }
        // Preserve the receipt across a daemon transport timeout. A local
        // commit must not be cancelled and replayed under the same identity.
        // The receipt carries a state read after the command, published
        // like any other read, so it never goes back behind a newer one.
        let result = async {
            let state = self.handler.command(command.clone()).await?;
            state.validate()?;
            music::encode(&self.refresh(Some(state), true).await?)
        }
        .await;
        self.ready(generation, &h).await?;
        let mut d = self.data.lock().await;
        d.commands
            .push_back((client.into(), command, result.clone()));
        while d.commands.len() > 32 {
            d.commands.pop_front();
        }
        result.map_err(Into::into)
    }
    #[zbus(signal)]
    async fn state_changed(
        emitter: &SignalEmitter<'_>,
        generation: &str,
        revision: u64,
    ) -> zbus::Result<()>;
}
struct MusicAssets(MusicService);
#[zbus::interface(name = "org.arinn.AssetProvider1")]
impl MusicAssets {
    async fn get_asset(
        &self,
        generation: &str,
        id: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<(arinn_protocol::assets::Asset,)> {
        self.0.ready(generation, &h).await?;
        arinn_protocol::assets::asset_id(id)?;
        let asset = self.0.handler.asset(id.into()).await?;
        asset.validate()?;
        self.0.ready(generation, &h).await?;
        Ok((asset,))
    }
}
impl Endpoint for MusicService {
    const CAPABILITY: &'static str = "music";
    fn registrations(&self) -> &tokio::sync::watch::Sender<Option<RegistrationContext>> {
        &self.registrations
    }
    fn running(&self) -> &Arc<AtomicBool> {
        &self.running
    }
    fn updates(&self) -> &tokio::sync::watch::Sender<(String, u64)> {
        &self.updates
    }
    async fn export(
        &self,
        connection: &zbus::Connection,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if !connection
            .object_server()
            .at(production::PROVIDER_PATH, self.clone())
            .await?
        {
            return Err("provider endpoint already exported".into());
        }
        if self.handler.supports_assets() {
            connection
                .object_server()
                .at(production::PROVIDER_PATH, MusicAssets(self.clone()))
                .await?;
        }
        // Publishes what the handler reports through MusicPublisher::notify.
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                service.changes.notified().await;
                if !service.running.load(Ordering::Acquire) {
                    return;
                }
                if service.data.lock().await.generation.is_empty() {
                    continue;
                }
                let _ = service.refresh(None, true).await;
            }
        });
        Ok(())
    }
    async fn clear(&self) {
        let _serial = self.serial.lock().await;
        {
            let mut d = self.data.lock().await;
            d.generation.clear();
            d.owner.clear();
            d.leases.clear();
            d.commands.clear();
            d.forget_state();
        }
        let _ = tokio::time::timeout(RESET_LIMIT, self.handler.reset()).await;
    }
    async fn daemon_owner(&self) -> String {
        self.data.lock().await.owner.clone()
    }
    async fn set_daemon_owner(&self, owner: String) {
        self.data.lock().await.owner = owner;
    }
    async fn registered(&self) -> bool {
        !self.data.lock().await.generation.is_empty()
    }
    /// Revision 1 of the new generation is its first read, which the
    /// registration announces. A failed first read leaves revision 1 to the
    /// next one.
    async fn install(&self, generation: &str) -> Result<(), ErrorCode> {
        validation::id(generation)?;
        {
            let mut d = self.data.lock().await;
            d.generation = generation.into();
            d.forget_state();
        }
        let _ = self.refresh(None, false).await;
        Ok(())
    }
    async fn emit(&self, c: &zbus::Connection, g: &str, r: u64) -> zbus::Result<()> {
        let e = SignalEmitter::new(c, production::PROVIDER_PATH)?;
        Self::state_changed(&e, g, r).await
    }
}
pub async fn run_music_on(
    connection: zbus::Connection,
    service: MusicService,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_endpoint(connection, service).await
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Catalogue;
    impl MusicHandler for Catalogue {
        fn state(&self) -> Pin<Box<dyn Future<Output = Result<State, ErrorCode>> + Send + '_>> {
            Box::pin(async { Ok(State::default()) })
        }
        fn catalogue(
            &self,
            _query: Query,
        ) -> Pin<Box<dyn Future<Output = Result<MusicCatalogue, ErrorCode>> + Send + '_>> {
            Box::pin(async {
                Ok(MusicCatalogue {
                    revision: 1,
                    entries: (0..350)
                        .map(|i| Entity {
                            id: format!("track-{i}"),
                            kind: "track".into(),
                            title: format!("Track {i}"),
                            available: true,
                            ..Entity::default()
                        })
                        .collect(),
                })
            })
        }
        fn command(
            &self,
            _command: Command,
        ) -> Pin<Box<dyn Future<Output = Result<State, ErrorCode>> + Send + '_>> {
            Box::pin(async { Err(ErrorCode::Unsupported) })
        }
        fn reset(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            Box::pin(async {})
        }
    }
    #[derive(Clone, Default)]
    struct Stalled {
        block: Arc<AtomicBool>,
        entered: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }
    impl MusicHandler for Stalled {
        fn state(&self) -> Pin<Box<dyn Future<Output = Result<State, ErrorCode>> + Send + '_>> {
            Box::pin(async {
                if self.block.swap(false, Ordering::AcqRel) {
                    self.entered.notify_one();
                    self.release.notified().await;
                    return Ok(playing(1_000_000, 1_000_000));
                }
                Ok(State::default())
            })
        }
        fn catalogue(
            &self,
            query: Query,
        ) -> Pin<Box<dyn Future<Output = Result<MusicCatalogue, ErrorCode>> + Send + '_>> {
            Catalogue.catalogue(query)
        }
        fn command(
            &self,
            command: Command,
        ) -> Pin<Box<dyn Future<Output = Result<State, ErrorCode>> + Send + '_>> {
            Catalogue.command(command)
        }
        fn reset(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            Box::pin(async {})
        }
    }

    #[tokio::test]
    async fn a_stalled_read_cannot_block_replacement_or_publish_to_the_new_generation() {
        let handler = Stalled::default();
        let service = MusicService::new(handler.clone());
        service.install("old").await.unwrap();
        let changes = service.updates.subscribe();
        handler.block.store(true, Ordering::Release);
        let old = service.clone();
        let pending = tokio::spawn(async move { old.refresh(None, true).await });
        tokio::time::timeout(Duration::from_secs(1), handler.entered.notified())
            .await
            .unwrap();
        let mut queued = std::pin::pin!(service.refresh(None, true));
        tokio::select! {
            biased;
            _ = &mut queued => panic!("second read overtook the first"),
            _ = std::future::ready(()) => {}
        }
        tokio::time::timeout(Duration::from_secs(1), async {
            service.clear().await;
            service.install("new").await.unwrap();
        })
        .await
        .expect("a stalled read delayed re-registration");
        assert_eq!(service.refresh(None, true).await.unwrap().revision, 1);
        handler.release.notify_one();
        assert!(matches!(
            pending.await.unwrap(),
            Err(ErrorCode::Unavailable)
        ));
        assert!(matches!(queued.await, Err(ErrorCode::Unavailable)));
        let data = service.data.lock().await;
        assert_eq!(data.generation, "new");
        assert_eq!(data.revision, 1);
        assert_eq!(
            data.latest.as_ref().unwrap().playback,
            State::default().playback
        );
        assert!(!changes.has_changed().unwrap());
    }

    #[tokio::test]
    async fn concurrent_successful_reads_publish_in_order() {
        let handler = Stalled::default();
        let service = MusicService::new(handler.clone());
        service.install("g").await.unwrap();
        handler.block.store(true, Ordering::Release);
        let older = service.clone();
        let first = tokio::spawn(async move { older.refresh(None, true).await });
        tokio::time::timeout(Duration::from_secs(1), handler.entered.notified())
            .await
            .unwrap();
        let mut queued = std::pin::pin!(service.refresh(None, true));
        tokio::select! {
            biased;
            _ = &mut queued => panic!("second read overtook the first"),
            _ = std::future::ready(()) => {}
        }
        handler.release.notify_one();
        assert_eq!(first.await.unwrap().unwrap().revision, 2);
        assert_eq!(queued.await.unwrap().revision, 3);
        assert_eq!(*service.updates.borrow(), ("g".to_owned(), 3));
    }

    #[tokio::test]
    async fn a_failed_command_read_cannot_supersede_a_newer_publication() {
        let handler = Stalled::default();
        let service = MusicService::new(handler.clone());
        service.install("g").await.unwrap();
        handler.block.store(true, Ordering::Release);
        let older = service.clone();
        let first = tokio::spawn(async move { older.refresh(None, true).await });
        tokio::time::timeout(Duration::from_secs(1), handler.entered.notified())
            .await
            .unwrap();
        let paused = State {
            playback: "paused".into(),
            position_at_us: 500_000,
            position_rate: 0,
            ..playing(500_000, 500_000)
        };
        let mut receipt = std::pin::pin!(service.refresh(Some(paused), true));
        tokio::select! {
            biased;
            _ = &mut receipt => panic!("command read overtook the first"),
            _ = std::future::ready(()) => {}
        }
        handler.block.store(true, Ordering::Release);
        handler.release.notify_one();
        let resumed = first.await.unwrap().unwrap();
        let changes = service.updates.subscribe();
        assert!(receipt.await.unwrap() == resumed);
        let d = service.data.lock().await;
        assert!(d.latest.as_ref() == Some(&resumed));
        assert!(d.anchor.as_ref() == Some(&resumed));
        assert!(!changes.has_changed().unwrap());
    }

    #[tokio::test]
    async fn a_committed_command_keeps_its_receipt_when_admission_times_out() {
        let service = MusicService::new(Catalogue);
        service.install("g").await.unwrap();
        let gate = service.data.lock().await.reads.clone();
        let _held = gate.lock().await;
        let receipt = service
            .refresh(Some(playing(1_000_000, 1_000_000)), true)
            .await
            .unwrap();
        assert_eq!(receipt.playback, "playing");
        assert_eq!(receipt.revision, 2);
        assert_eq!(*service.updates.borrow(), ("g".to_owned(), 2));
        let d = service.data.lock().await;
        assert!(d.latest.as_ref() == Some(&receipt));
        assert!(
            !Arc::ptr_eq(&gate, &d.reads),
            "the displaced reader can still commit"
        );
    }

    #[tokio::test]
    async fn a_stalled_read_expires_without_replacing_the_anchor() {
        let handler = Stalled::default();
        let service = MusicService::new(handler.clone());
        service.install("g").await.unwrap();
        let changes = service.updates.subscribe();
        let first = service.data.lock().await.anchor.clone();
        handler.block.store(true, Ordering::Release);
        let result = tokio::time::timeout(
            STATE_LIMIT + Duration::from_secs(1),
            service.refresh(None, true),
        )
        .await;
        assert!(matches!(
            result.expect("read did not expire"),
            Err(ErrorCode::Unavailable)
        ));
        assert!(service.data.lock().await.anchor == first);
        assert_eq!(service.refresh(None, true).await.unwrap().revision, 1);
        assert!(!changes.has_changed().unwrap());
    }

    fn query(token: &str) -> Query {
        Query {
            facet: "tracks".into(),
            parent: String::new(),
            search: String::new(),
            token: token.into(),
        }
    }
    fn playing(position_us: u64, position_at_us: u64) -> State {
        State {
            session: "session".into(),
            playback: "playing".into(),
            position_us,
            position_at_us,
            position_rate: 1000,
            ..State::default()
        }
    }
    /// ADR-0147 rules 1 and 2: the SDK owns the revision. Only a content
    /// change bumps it; progress along the anchor's line, however far, does
    /// not, and a read returns the fresh anchor point at the same revision.
    #[tokio::test]
    async fn only_a_changed_state_bumps_the_published_revision() {
        let service = MusicService::new(Catalogue);
        let mut d = service.data.lock().await;
        let (first, changed) = d.commit(State {
            revision: 41,
            ..State::default()
        });
        assert!(changed);
        assert_eq!(first.revision, 1, "the handler's revision is replaced");
        assert!(!d.commit(State::default()).1, "an equal state");

        assert!(d.commit(playing(0, 10_000_000)).1);
        for second in 1..=600 {
            let (state, changed) = d.commit(playing(
                second * 1_000_000 + 50_000,
                10_000_000 + second * 1_000_000,
            ));
            assert!(!changed, "progress at {second} s");
            assert_eq!(state.revision, 2);
        }
        assert_eq!(d.latest.as_ref().unwrap().position_us, 600_050_000);

        let seek = playing(30_000_000, 700_000_000);
        assert!(d.commit(seek).1, "a seek");
        let stalled = playing(30_000_000, 700_600_000);
        assert!(d.commit(stalled).1, "a stall beyond the tolerance");
        let paused = State {
            playback: "paused".into(),
            position_rate: 0,
            ..playing(30_000_000, 701_000_000)
        };
        assert!(d.commit(paused.clone()).1, "pausing changes the rate");
        let later = State {
            position_at_us: 900_000_000,
            ..paused.clone()
        };
        assert!(!d.commit(later).1, "a paused position stays");
        let feedback = State {
            feedback: "liked".into(),
            ..paused
        };
        let (state, changed) = d.commit(feedback);
        assert!(changed, "any other field");
        assert_eq!(state.revision, 6);
        d.forget_state();
        assert_eq!(d.commit(State::default()).0.revision, 1, "a new generation");
    }
    /// Review of #710: continuation leases copied the first page's expiry, so
    /// every cursor of a listing died 30 s after page one, however recently
    /// the previous page was read.
    #[tokio::test]
    async fn each_continuation_lease_gets_a_full_lifetime() {
        let service = MusicService::new(Catalogue);
        service.data.lock().await.generation = "g".into();
        let first = service.page("g", ":1.7", query("")).await.unwrap();
        assert_eq!(first.entries.len(), 100);
        // Page one was read 29 s ago: its lease is about to expire.
        let soon = Instant::now() + Duration::from_secs(1);
        for lease in service.data.lock().await.leases.values_mut() {
            lease.expires = soon;
        }
        let second = service
            .page("g", ":1.7", query(&first.next_token))
            .await
            .unwrap();
        let expires = service.data.lock().await.leases[&second.next_token].expires;
        assert!(expires > Instant::now() + Duration::from_secs(25));
        // A retry of the served token returns its cached page.
        let retried = service
            .page("g", ":1.7", query(&first.next_token))
            .await
            .unwrap();
        assert_eq!(retried.next_token, second.next_token);
    }
    /// Review of #710: when 32 leases were held, eviction could drop the lease
    /// being served, so a retry of that token failed with Conflict.
    #[tokio::test]
    async fn a_full_lease_table_never_evicts_the_lease_being_served() {
        let service = MusicService::new(Catalogue);
        service.data.lock().await.generation = "g".into();
        let first = service.page("g", ":1.7", query("")).await.unwrap();
        // Fill the table with leases that expire before the served one.
        {
            let mut d = service.data.lock().await;
            let template = d.leases[&first.next_token].clone();
            let earlier = Instant::now() + Duration::from_secs(5);
            d.leases.get_mut(&first.next_token).unwrap().expires = earlier;
            for i in 0..31 {
                let mut lease = template.clone();
                lease.expires = earlier + Duration::from_secs(1 + i);
                d.leases.insert(format!("other-{i}"), lease);
            }
        }
        let second = service
            .page("g", ":1.7", query(&first.next_token))
            .await
            .unwrap();
        assert!(!second.next_token.is_empty());
        let retried = service
            .page("g", ":1.7", query(&first.next_token))
            .await
            .unwrap();
        assert_eq!(retried.next_token, second.next_token);
        assert!(service.data.lock().await.leases.len() <= 32);
    }
}
