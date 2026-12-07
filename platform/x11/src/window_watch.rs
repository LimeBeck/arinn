// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Wakes the adapter's loop when the window inventory or focus changes:
//! `_NET_ACTIVE_WINDOW` and `_NET_CLIENT_LIST` on the root window, and on
//! each listed client the properties its inventory row is made of. The Menu
//! grabs follow the shell's focus at once (#507, ADR-0106), and the inventory
//! is published on the change rather than at the next 0.5 s tick (ADR-0147).
//! A title change is not a row property and wakes nothing.
//!
//! The watch has its own X connection that only listens. The adapter's own
//! connection is no use for this: every snapshot makes round trips on it, so
//! waking on its readability would wake on its own replies, and x11rb may
//! read an event into its queue while it waits for a reply. A wake is only
//! a hint: the loop refreshes as on a tick, and the tick stays, so a watch
//! that fails or misses an event costs no more than the tick did.
//!
//! The watch also records which windows became active, so a confirmed
//! activation sees a target that was active only between two refreshes.
use crate::native::{Atoms, active_window};
use anyhow::Result;
use std::{
    collections::{HashSet, VecDeque},
    os::fd::AsRawFd,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Instant,
};
use tokio::sync::Notify;
use x11rb::{
    connection::Connection as _,
    protocol::{Event, xproto::*},
    rust_connection::RustConnection,
};

/// How long the watch thread blocks before it looks at its stop flag.
const POLL_MS: i32 = 250;
/// Activations kept for `Activations::seen_by`. A caller whose mark is
/// older relies on the snapshot's active window alone.
const KEPT: usize = 64;

/// Windows in the order they became active, with the time of each record.
#[derive(Default)]
pub struct Activations(Mutex<(u64, VecDeque<(Instant, Window)>)>);
impl Activations {
    fn push(&self, xid: Window) {
        let mut log = self.0.lock().unwrap();
        log.0 += 1;
        log.1.push_back((Instant::now(), xid));
        if log.1.len() > KEPT {
            log.1.pop_front();
        }
    }
    /// The position after every activation recorded so far.
    pub fn mark(&self) -> u64 {
        self.0.lock().unwrap().0
    }
    /// Whether `xid` became active after `mark` and at or before `deadline`.
    /// A record made while the deadline branch is already refreshing does not
    /// count: that activation was not observed within the wait (ADR-0148).
    pub fn seen_by(&self, mark: u64, xid: Window, deadline: Instant) -> bool {
        let log = self.0.lock().unwrap();
        let first = log.0 - log.1.len() as u64;
        log.1
            .iter()
            .enumerate()
            .any(|(i, &(at, active))| first + i as u64 >= mark && active == xid && at <= deadline)
    }
}

/// The running watch; dropping it stops the thread within `POLL_MS`.
pub struct WindowWatch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub activations: Arc<Activations>,
}
impl Drop for WindowWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Never block the async loop: the thread ends by itself.
        drop(self.thread.take());
    }
}

/// Starts watching `display` (`None`: `DISPLAY`). Each change notifies
/// `changed`; changes before the loop waits collapse into one wake.
pub fn start(display: Option<&str>, changed: Arc<Notify>) -> Result<WindowWatch> {
    let (c, screen) = x11rb::connect(display)?;
    let root = c.setup().roots[screen].root;
    let atoms = Atoms::new(&c)?.reply()?;
    // Another client's selection: each client chooses its own events on a
    // window, so neither the adapter's nor the application's mask changes.
    c.change_window_attributes(
        root,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    )?
    .check()?;
    let mut clients = HashSet::new();
    select_clients(&c, root, &atoms, &mut clients)?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let activations = Arc::new(Activations::default());
    let recorded = activations.clone();
    let thread = std::thread::spawn(move || {
        let _ = watch(&c, root, &atoms, clients, &stopped, &changed, &recorded);
    });
    Ok(WindowWatch {
        stop,
        thread: Some(thread),
        activations,
    })
}

/// Selects property changes on every client newly in `_NET_CLIENT_LIST`.
fn select_clients(
    c: &RustConnection,
    root: Window,
    atoms: &Atoms,
    selected: &mut HashSet<Window>,
) -> Result<()> {
    let listed = c
        .get_property(
            false,
            root,
            atoms._NET_CLIENT_LIST,
            AtomEnum::WINDOW,
            0,
            4096,
        )?
        .reply()?;
    let listed = listed
        .value32()
        .into_iter()
        .flatten()
        .collect::<HashSet<_>>();
    for &xid in listed.difference(selected) {
        // A client that is already gone only answers with an error.
        c.change_window_attributes(
            xid,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?
        .ignore_error();
    }
    *selected = listed;
    c.flush()?;
    Ok(())
}

/// The client properties `Native::snapshot` builds a row from.
fn row_property(atoms: &Atoms, atom: Atom) -> bool {
    [
        atoms._NET_WM_STATE,
        atoms._NET_WM_WINDOW_TYPE,
        atoms.WM_CLASS,
        atoms._NET_WM_DESKTOP_FILE,
        atoms._KDE_NET_WM_DESKTOP_FILE,
        atoms._GTK_APPLICATION_ID,
    ]
    .contains(&atom)
}

fn watch(
    c: &RustConnection,
    root: Window,
    atoms: &Atoms,
    mut clients: HashSet<Window>,
    stop: &AtomicBool,
    changed: &Notify,
    activations: &Activations,
) -> Result<()> {
    let fd = c.stream().as_raw_fd();
    while !stop.load(Ordering::SeqCst) {
        // Drain first: the selection's reply may have queued an event.
        while let Some(event) = c.poll_for_event()? {
            let Event::PropertyNotify(e) = event else {
                continue;
            };
            if e.window == root && e.atom == atoms._NET_ACTIVE_WINDOW {
                if let Ok(Some(active)) = active_window(c, root, atoms._NET_ACTIVE_WINDOW) {
                    activations.push(active);
                }
                changed.notify_one();
            } else if e.window == root && e.atom == atoms._NET_CLIENT_LIST {
                select_clients(c, root, atoms, &mut clients)?;
                changed.notify_one();
            } else if clients.contains(&e.window) && row_property(atoms, e.atom) {
                changed.notify_one();
            }
        }
        let mut poll = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd for the connection's open socket, which
        // `c` keeps open for the whole call.
        let ready = unsafe { libc::poll(&mut poll, 1, POLL_MS) };
        if ready < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            anyhow::bail!("window watch poll failed");
        }
        if poll.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            anyhow::bail!("window watch connection closed");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::fixture::Desktop;
    use std::time::{Duration, Instant};
    use x11rb::wrapper::ConnectionExt as _;

    async fn wakes(changed: &Notify) -> bool {
        tokio::time::timeout(Duration::from_millis(300), changed.notified())
            .await
            .is_ok()
    }

    /// #507: a change of `_NET_ACTIVE_WINDOW` wakes the loop at once, other
    /// root property changes do not, and the watch ends with its handle.
    #[tokio::test]
    #[ignore = "requires Xvfb; spawns an isolated X server, never uses the real DISPLAY"]
    async fn a_focus_change_wakes_the_loop_at_once() -> Result<()> {
        let desktop = Desktop::new()?;
        let window = desktop.client("org.example.Player.desktop", "")?;
        let changed = Arc::new(Notify::new());
        let watch = start(Some(&desktop.display), changed.clone())?;
        desktop.inventory(&[window], 0)?;
        assert!(wakes(&changed).await);
        while wakes(&changed).await {}
        // Another root property: no wake.
        desktop.c.change_property32(
            PropMode::REPLACE,
            desktop.root,
            desktop.atoms._NET_SUPPORTED,
            AtomEnum::ATOM,
            &[desktop.atoms._NET_ACTIVE_WINDOW],
        )?;
        desktop.c.sync()?;
        assert!(!wakes(&changed).await);
        let start = Instant::now();
        desktop.set_net_active_window(&[window])?;
        tokio::time::timeout(Duration::from_secs(5), changed.notified()).await?;
        // Far below the 0.5 s tick it replaces for focus changes.
        assert!(
            start.elapsed() < Duration::from_millis(400),
            "{:?}",
            start.elapsed()
        );
        let stop = watch.stop.clone();
        drop(watch);
        assert!(stop.load(Ordering::SeqCst));
        Ok(())
    }

    /// ADR-0147: a mapped window, a fullscreen change and a new identity of a
    /// listed client wake the loop; a title change and an unlisted window's
    /// state do not.
    #[tokio::test]
    #[ignore = "requires Xvfb; spawns an isolated X server, never uses the real DISPLAY"]
    async fn inventory_changes_wake_the_loop() -> Result<()> {
        let desktop = Desktop::new()?;
        let listed = desktop.client("org.example.Player.desktop", "")?;
        let unlisted = desktop.client("org.example.Other.desktop", "")?;
        let changed = Arc::new(Notify::new());
        let _watch = start(Some(&desktop.display), changed.clone())?;
        desktop.c.change_property32(
            PropMode::REPLACE,
            desktop.root,
            desktop.atoms._NET_CLIENT_LIST,
            AtomEnum::WINDOW,
            &[listed],
        )?;
        desktop.c.sync()?;
        assert!(wakes(&changed).await, "a mapped window");
        while wakes(&changed).await {}
        let state = |xid| {
            desktop.c.change_property32(
                PropMode::REPLACE,
                xid,
                desktop.atoms._NET_WM_STATE,
                AtomEnum::ATOM,
                &[desktop.atoms._NET_WM_STATE_FULLSCREEN],
            )?;
            desktop.c.sync()
        };
        state(listed)?;
        assert!(wakes(&changed).await, "a fullscreen change");
        state(unlisted)?;
        assert!(!wakes(&changed).await, "an unlisted window");
        desktop.c.change_property8(
            PropMode::REPLACE,
            listed,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"synthetic title",
        )?;
        desktop.c.sync()?;
        assert!(!wakes(&changed).await, "a title change");
        desktop.c.change_property8(
            PropMode::REPLACE,
            listed,
            desktop.atoms._GTK_APPLICATION_ID,
            desktop.atoms.UTF8_STRING,
            b"org.example.Renamed",
        )?;
        desktop.c.sync()?;
        assert!(wakes(&changed).await, "a new identity");
        Ok(())
    }

    /// ADR-0147: a window that was active after a mark stays recorded after
    /// another one became active.
    #[tokio::test]
    #[ignore = "requires Xvfb; spawns an isolated X server, never uses the real DISPLAY"]
    async fn activations_after_a_mark_are_recorded() -> Result<()> {
        let desktop = Desktop::new()?;
        let first = desktop.client("org.example.Player.desktop", "")?;
        let second = desktop.client("org.example.Other.desktop", "")?;
        let watch = start(Some(&desktop.display), Arc::new(Notify::new()))?;
        let until = async |seen: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !seen() && Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            seen()
        };
        desktop.inventory(&[first, second], second)?;
        let now = || Instant::now();
        assert!(until(&|| watch.activations.seen_by(0, second, now())).await);
        let mark = watch.activations.mark();
        assert!(!watch.activations.seen_by(mark, second, now()));
        desktop.set_net_active_window(&[first])?;
        desktop.c.sync()?;
        assert!(until(&|| watch.activations.seen_by(mark, first, now())).await);
        desktop.set_net_active_window(&[second])?;
        desktop.c.sync()?;
        assert!(until(&|| watch.activations.seen_by(mark, second, now())).await);
        assert!(watch.activations.seen_by(mark, first, now()));
        assert!(
            !watch
                .activations
                .seen_by(watch.activations.mark(), first, now())
        );
        Ok(())
    }

    #[test]
    fn the_activation_log_is_bounded() {
        let log = Activations::default();
        let mark = log.mark();
        log.push(7);
        for xid in 0..KEPT as u32 {
            log.push(100 + xid);
        }
        assert_eq!(log.mark(), mark + KEPT as u64 + 1);
        let now = Instant::now();
        assert!(!log.seen_by(mark, 7, now), "dropped from the log");
        assert!(log.seen_by(mark, 100, now));
        assert!(!log.seen_by(log.mark(), 100, now));
    }

    /// ADR-0148: an activation recorded after the deadline is not an
    /// observation within the wait.
    #[test]
    fn an_activation_recorded_after_the_deadline_does_not_count() {
        let log = Activations::default();
        let mark = log.mark();
        let before = Instant::now() - std::time::Duration::from_secs(1);
        log.push(7);
        assert!(!log.seen_by(mark, 7, before));
        assert!(log.seen_by(mark, 7, Instant::now()));
    }
}
