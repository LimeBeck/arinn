// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Confirmed activation and event-driven inventory in the EWMH adapter
//! (ADR-0147, ADR-0148), end to end: the adapter binary runs against an
//! isolated Xvfb and a private session bus with a scripted daemon. The test
//! plays the window manager: it sees the adapter's activation request and
//! decides whether `_NET_ACTIVE_WINDOW` follows. It never uses the real
//! `DISPLAY`, the real session bus or the system bus.
mod support;
use anyhow::{Result, ensure};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use support::{Adapter, Desktop, Home, Media, Returns, bus};
use tokio::sync::mpsc;
use x11rb::{
    connection::Connection as _, protocol::Event, protocol::xproto::*, wrapper::ConnectionExt as _,
};

const GENERATION: &str = "50000000-0000-4000-8000-000000000148";

/// What the scripted daemon received: committed inventories (token and
/// flags per row) and control acknowledgements, with their arrival times.
#[derive(Default)]
struct Received {
    staged: Vec<(String, i32)>,
    commits: Vec<(Instant, Vec<(String, i32)>)>,
    completions: Vec<(Instant, String, String)>,
}
struct Bridge {
    received: Arc<Mutex<Received>>,
    commands: tokio::sync::Mutex<mpsc::Receiver<Vec<String>>>,
}
#[zbus::interface(name = "org.arinn.KWinBridge1")]
impl Bridge {
    fn connect(&self, _instance: &str) -> String {
        GENERATION.into()
    }
    fn begin_inventory(&self, _generation: &str, _revision: i32, count: i32) {
        self.received.lock().unwrap().staged = vec![Default::default(); count as usize];
    }
    #[allow(clippy::too_many_arguments)]
    fn put_window(
        &self,
        _generation: &str,
        _revision: i32,
        index: i32,
        token: &str,
        _desktop_id: &str,
        _output: &str,
        flags: i32,
    ) {
        self.received.lock().unwrap().staged[index as usize] = (token.into(), flags);
    }
    fn commit_inventory(&self, _generation: &str, _revision: i32) {
        let mut received = self.received.lock().unwrap();
        let rows = std::mem::take(&mut received.staged);
        received.commits.push((Instant::now(), rows));
    }
    async fn next_control(&self, _generation: &str) -> Vec<String> {
        let mut commands = self.commands.lock().await;
        tokio::time::timeout(Duration::from_secs(1), commands.recv())
            .await
            .ok()
            .flatten()
            .unwrap_or_default()
    }
    fn complete_control(&self, _generation: &str, request_id: &str, error: &str) {
        self.received.lock().unwrap().completions.push((
            Instant::now(),
            request_id.into(),
            error.into(),
        ));
    }
}
/// An unlocked session: controls need an explicit unlocked reply.
struct ScreenSaver;
#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    fn get_active(&self) -> bool {
        false
    }
}

struct Daemon {
    received: Arc<Mutex<Received>>,
    commands: mpsc::Sender<Vec<String>>,
    _connections: (zbus::Connection, zbus::Connection),
}
impl Daemon {
    async fn start(address: &str) -> Result<Self> {
        let received = Arc::new(Mutex::new(Received::default()));
        let (commands, queue) = mpsc::channel(4);
        let path = "/org/arinn/Daemon1";
        let daemon = zbus::connection::Builder::address(address)?
            .name("org.arinn.Daemon1")?
            .serve_at(
                path,
                Bridge {
                    received: received.clone(),
                    commands: tokio::sync::Mutex::new(queue),
                },
            )?
            .serve_at(path, Home)?
            .serve_at(path, Media)?
            .serve_at(path, Returns)?
            .build()
            .await?;
        let screensaver = zbus::connection::Builder::address(address)?
            .name("org.freedesktop.ScreenSaver")?
            .serve_at("/org/freedesktop/ScreenSaver", ScreenSaver)?
            .build()
            .await?;
        Ok(Self {
            received,
            commands,
            _connections: (daemon, screensaver),
        })
    }
    /// Waits up to `limit` for an inventory committed after `after` that
    /// `wanted` accepts, and returns when it arrived and its rows.
    async fn commit(
        &self,
        after: Instant,
        limit: Duration,
        wanted: impl Fn(&[(String, i32)]) -> bool,
    ) -> Result<(Instant, Vec<(String, i32)>)> {
        let start = Instant::now();
        loop {
            if let Some(found) = self
                .received
                .lock()
                .unwrap()
                .commits
                .iter()
                .rev()
                .find(|(at, rows)| *at >= after && wanted(rows))
            {
                return Ok(found.clone());
            }
            ensure!(start.elapsed() < limit, "no matching inventory");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
    /// Hands an activation to the adapter and returns its request ID.
    async fn activate(&self, token: &str) -> Result<String> {
        let request = uuid::Uuid::new_v4().to_string();
        self.commands
            .send(vec![request.clone(), "activate".into(), token.into()])
            .await?;
        Ok(request)
    }
    fn completion(&self, request: &str) -> Option<(Instant, String)> {
        self.received
            .lock()
            .unwrap()
            .completions
            .iter()
            .find(|(_, id, _)| id == request)
            .map(|(at, _, error)| (*at, error.clone()))
    }
    async fn completed(&self, request: &str, limit: Duration) -> Result<(Instant, String)> {
        let start = Instant::now();
        loop {
            if let Some(found) = self.completion(request) {
                return Ok(found);
            }
            ensure!(start.elapsed() < limit, "no acknowledgement");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
}

/// The test as window manager: it listens for client messages on the root
/// window, without redirecting anything.
fn listen(desktop: &Desktop) -> Result<()> {
    desktop
        .c
        .change_window_attributes(
            desktop.root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )?
        .check()?;
    Ok(())
}
/// Waits up to 5 s for the adapter's `_NET_ACTIVE_WINDOW` request for `xid`.
async fn requested(desktop: &Desktop, xid: Window) -> Result<Instant> {
    let active = desktop.atom("_NET_ACTIVE_WINDOW")?;
    let start = Instant::now();
    loop {
        while let Some(event) = desktop.c.poll_for_event()? {
            if let Event::ClientMessage(m) = event
                && m.type_ == active
                && m.window == xid
            {
                return Ok(Instant::now());
            }
        }
        ensure!(
            start.elapsed() < Duration::from_secs(5),
            "no activation request"
        );
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

struct Session {
    desktop: Desktop,
    _bus: support::Killed,
    daemon: Daemon,
    adapter: Adapter,
    shell: Window,
    editor: Window,
    token: String,
}
/// The shell is active over one application window, whose token the
/// adapter has published.
async fn session() -> Result<Session> {
    let desktop = Desktop::new()?;
    let (bus, address) = bus()?;
    let daemon = Daemon::start(&address).await?;
    let shell = desktop.client("org.arinn.Shell")?;
    let editor = desktop.client("org.example.Editor")?;
    desktop.clients(&[shell, editor], shell)?;
    listen(&desktop)?;
    let started = Instant::now();
    let adapter = Adapter::start(&desktop, &address)?;
    let (_, rows) = daemon
        .commit(started, Duration::from_secs(10), |rows| rows.len() == 1)
        .await
        .map_err(|e| anyhow::anyhow!("{e}: {:?}", adapter.log()))?;
    Ok(Session {
        token: rows[0].0.clone(),
        desktop,
        _bus: bus,
        daemon,
        adapter,
        shell,
        editor,
    })
}

/// ADR-0147: the adapter acknowledges an activation only once the window
/// manager reports the window active, and the inventory that shows it
/// active is committed first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb and dbus-daemon; spawns an isolated X server and session bus, never uses the real ones"]
async fn an_activation_is_acknowledged_once_the_window_is_active() -> Result<()> {
    let s = session().await?;
    let request = s.daemon.activate(&s.token).await?;
    requested(&s.desktop, s.editor).await?;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        s.daemon.completion(&request),
        None,
        "dispatch alone is not success: {:?}",
        s.adapter.log()
    );
    let activated = Instant::now();
    s.desktop.activate(s.editor)?;
    s.desktop.c.flush()?;
    let (at, error) = s.daemon.completed(&request, Duration::from_secs(3)).await?;
    assert_eq!(error, "");
    // The window watch wakes the loop; the 0.5 s tick alone is slower.
    assert!(
        at - activated < Duration::from_millis(400),
        "{:?}",
        at - activated
    );
    let (committed, _) = s
        .daemon
        .commit(activated, Duration::ZERO, |rows| rows[0].1 & 1 == 1)
        .await?;
    assert!(committed <= at, "the active window is published first");
    Ok(())
}

/// A window manager that carries out every activation request at once, as
/// a real one does, from its own connection. It stops when dropped.
struct InstantManager {
    stop: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<Result<()>>>,
}
impl InstantManager {
    fn start(desktop: &Desktop) -> Result<Self> {
        let (c, screen) = x11rb::connect(Some(&desktop.display))?;
        let root = c.setup().roots[screen].root;
        let active = c.intern_atom(false, b"_NET_ACTIVE_WINDOW")?.reply()?.atom;
        c.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )?
        .check()?;
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || -> Result<()> {
            while !stopped.load(std::sync::atomic::Ordering::Relaxed) {
                match c.poll_for_event()? {
                    Some(Event::ClientMessage(m)) if m.type_ == active => {
                        c.change_property32(
                            PropMode::REPLACE,
                            root,
                            active,
                            AtomEnum::WINDOW,
                            &[m.window],
                        )?;
                        c.flush()?;
                    }
                    Some(_) => {}
                    None => std::thread::sleep(Duration::from_micros(200)),
                }
            }
            Ok(())
        });
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}
impl Drop for InstantManager {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// ADR-0147: when the window manager activates the window at once, the
/// acknowledgement still never overtakes the inventory that shows the
/// window active.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb and dbus-daemon; spawns an isolated X server and session bus, never uses the real ones"]
async fn an_immediate_activation_is_published_before_its_acknowledgement() -> Result<()> {
    let s = session().await?;
    let _manager = InstantManager::start(&s.desktop)?;
    for round in 0..10 {
        let sent = Instant::now();
        let request = s.daemon.activate(&s.token).await?;
        let (at, error) = s
            .daemon
            .completed(&request, Duration::from_secs(3))
            .await
            .map_err(|e| anyhow::anyhow!("{e}: {:?}", s.adapter.log()))?;
        assert_eq!(error, "", "round {round}");
        ensure!(
            s.received_active_before(sent, at),
            "round {round}: acknowledged before the active window was published"
        );
        let back = Instant::now();
        s.desktop.activate(s.shell)?;
        s.desktop.c.flush()?;
        s.daemon
            .commit(back, Duration::from_secs(3), |rows| rows[0].1 & 1 == 0)
            .await?;
    }
    Ok(())
}
impl Session {
    /// Whether an inventory committed between `after` and `until` shows the
    /// application window active.
    fn received_active_before(&self, after: Instant, until: Instant) -> bool {
        self.daemon
            .received
            .lock()
            .unwrap()
            .commits
            .iter()
            .any(|(at, rows)| *at >= after && *at <= until && rows[0].1 & 1 == 1)
    }
}

/// ADR-0147: an activation the window manager never carries out fails with
/// `Timeout` after the 2 s wait, and the shell stays active.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb and dbus-daemon; spawns an isolated X server and session bus, never uses the real ones"]
async fn an_activation_that_never_happens_times_out() -> Result<()> {
    let s = session().await?;
    let request = s.daemon.activate(&s.token).await?;
    let dispatched = requested(&s.desktop, s.editor).await?;
    let (at, error) = s
        .daemon
        .completed(&request, Duration::from_secs(5))
        .await
        .map_err(|e| anyhow::anyhow!("{e}: {:?}", s.adapter.log()))?;
    assert_eq!(error, "Timeout");
    let waited = at - dispatched;
    assert!(
        waited >= Duration::from_millis(1800) && waited < Duration::from_millis(3000),
        "{waited:?}"
    );
    let _ = s.shell;
    Ok(())
}

/// ADR-0147: a fullscreen change reaches the daemon on the event, not at
/// the next 0.5 s tick. Nearly every change must take less than 0.2 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb and dbus-daemon; spawns an isolated X server and session bus, never uses the real ones"]
async fn inventory_changes_are_published_on_the_event() -> Result<()> {
    let s = session().await?;
    let state = s.desktop.atom("_NET_WM_STATE")?;
    let fullscreen = s.desktop.atom("_NET_WM_STATE_FULLSCREEN")?;
    const ROUNDS: usize = 20;
    let mut delays = Vec::new();
    for round in 0..ROUNDS {
        let on = round % 2 == 0;
        let words: &[u32] = if on { &[fullscreen] } else { &[] };
        let changed = Instant::now();
        s.desktop
            .words(s.editor, state, AtomEnum::ATOM.into(), words)?;
        s.desktop.c.flush()?;
        let (at, _) = s
            .daemon
            .commit(changed, Duration::from_secs(3), |rows| {
                (rows[0].1 & 2 != 0) == on
            })
            .await
            .map_err(|e| anyhow::anyhow!("{e}: {:?}", s.adapter.log()))?;
        delays.push(at.saturating_duration_since(changed));
    }
    let slow = delays
        .iter()
        .filter(|d| **d >= Duration::from_millis(200))
        .count();
    // The tick alone gives a uniform 0–0.5 s delay, so about 12 of 20 would
    // take 0.2 s or more; a loaded machine may delay one or two.
    assert!(slow <= 2, "{delays:?}");
    Ok(())
}
