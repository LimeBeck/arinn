// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The remote's Menu keys in the EWMH adapter (#507, ADR-0106), end to end:
//! the adapter binary runs against an isolated Xvfb with synthetic EWMH
//! metadata and a private session bus. It never uses the real `DISPLAY`, the
//! real session bus or the system bus.
//!
//! - While `org.arinn.Daemon1` has no owner the adapter grabs no global key,
//!   so the Menu keys never swallow the context-menu key while the daemon is
//!   down; it grabs them again once the daemon is back.
//! - The Menu grabs follow the shell's focus at once, not at the next 0.5 s
//!   tick.
mod support;
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};
use support::{Adapter, Desktop, Home, Media, Returns, bus};
use x11rb::{
    connection::Connection as _, protocol::xproto::*, rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

/// An application window that has the X input focus and records its key
/// presses, on its own connection.
struct App {
    c: RustConnection,
    xid: Window,
}
impl App {
    fn new(desktop: &Desktop, identity: &str) -> Result<Self> {
        let (c, _) = x11rb::connect(Some(&desktop.display))?;
        let xid = c.generate_id()?;
        c.create_window(
            0,
            xid,
            desktop.root,
            0,
            0,
            100,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS),
        )?
        .check()?;
        c.change_property8(
            PropMode::REPLACE,
            xid,
            desktop.atom("_GTK_APPLICATION_ID")?,
            desktop.atom("UTF8_STRING")?,
            identity.as_bytes(),
        )?
        .check()?;
        c.map_window(xid)?.check()?;
        c.set_input_focus(InputFocus::POINTER_ROOT, xid, x11rb::CURRENT_TIME)?
            .check()?;
        Ok(Self { c, xid })
    }
    /// Whether a press of `key` reaches this window, so nobody grabs it. The
    /// press is sent with XTest and synchronised before the window's events
    /// are read, so the answer never depends on timing.
    fn receives(&self, desktop: &Desktop, key: Keycode) -> Result<bool> {
        use x11rb::protocol::xtest::ConnectionExt as _;
        // KEY_PRESS = 2, KEY_RELEASE = 3.
        for kind in [2, 3] {
            desktop
                .c
                .xtest_fake_input(kind, key, x11rb::CURRENT_TIME, desktop.root, 0, 0, 0)?;
        }
        desktop.c.sync()?;
        self.c.get_input_focus()?.reply()?;
        let mut received = false;
        while let Some(event) = self.c.poll_for_event()? {
            if let x11rb::protocol::Event::KeyPress(e) = event {
                received |= e.detail == key;
            }
        }
        Ok(received)
    }
}

/// The adapter's attempt to grab a Menu key that the test's probe holds.
const ATTEMPT: &str = "a quick-menu key is held by another client";

/// The test holds Menu, so each attempt of the adapter to grab it is logged
/// (`ATTEMPT`), however short the attempt.
fn hold_menu(desktop: &Desktop) -> Result<()> {
    let menu = desktop.keycode(0xff67)?;
    desktop
        .c
        .grab_key(
            false,
            desktop.root,
            ModMask::ANY,
            menu,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        )?
        .check()?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb and dbus-daemon; spawns an isolated X server and session bus, never uses the real ones"]
async fn no_global_key_is_grabbed_while_the_daemon_is_gone() -> Result<()> {
    let desktop = Desktop::new()?;
    let (_bus, address) = bus()?;
    hold_menu(&desktop)?;
    let adapter = Adapter::start(&desktop, &address)?;
    // The adapter starts without a daemon: it waits and grabs nothing. The
    // old adapter tried a session, with its grabs, at once and every 3 s.
    assert!(
        adapter
            .logged("selected backend ewmh", Duration::from_secs(10))
            .await
    );
    assert!(
        !adapter.logged(ATTEMPT, Duration::from_millis(1500)).await,
        "a grab without the daemon: {:?}",
        adapter.log()
    );
    // The daemon appears: the adapter connects and grabs at once. This
    // stand-in serves nothing, so the session then ends and is retried; only
    // the grab attempt matters here.
    let daemon = zbus::connection::Builder::address(address.as_str())?
        .name("org.arinn.Daemon1")?
        .build()
        .await?;
    assert!(
        adapter.logged(ATTEMPT, Duration::from_secs(5)).await,
        "no grab with the daemon: {:?}",
        adapter.log()
    );
    // The daemon goes again. A retry already past its wait may still run
    // once (the 3 s delay); after that nothing more is grabbed for longer
    // than that delay.
    drop(daemon);
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let before = adapter.count(ATTEMPT);
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(adapter.count(ATTEMPT), before, "{:?}", adapter.log());
    Ok(())
}

/// The packaged service must supervise the process, not the per-session
/// org.arinn.X11 name. The private-bus/Xvfb case below exercises the process
/// across a complete daemon loss and recovery; the unit configuration is also
/// checked by tests/ci/test_power_button_restore.py and the package smoke test.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb and dbus-daemon; uses only an isolated display and private bus"]
async fn keys_return_after_a_running_daemon_restarts() -> Result<()> {
    let desktop = Desktop::new()?;
    let (_bus, address) = bus()?;
    let daemon = start_daemon(&address).await?;
    let app = App::new(&desktop, "org.example.Player")?;
    desktop.clients(&[app.xid], app.xid)?;
    let menu = desktop.keycode(0xff67)?;
    let mut adapter = Adapter::start(&desktop, &address)?;
    until(&desktop, &app, menu, true).await?;
    // Closing the connection, rather than only releasing its well-known
    // name, makes the long polls addressed to its unique owner fail too.
    daemon.close().await?;
    until(&desktop, &app, menu, false).await?;
    tokio::time::sleep(Duration::from_millis(3500)).await;
    ensure!(adapter.child.0.try_wait()?.is_none(), "adapter exited");
    let observer = zbus::connection::Builder::address(address.as_str())?
        .build()
        .await?;
    let proxy = zbus::fdo::DBusProxy::new(&observer).await?;
    ensure!(
        !proxy.name_has_owner("org.arinn.X11".try_into()?).await?,
        "waiting adapter must release its session name for login restore"
    );
    let _daemon = start_daemon(&address).await?;
    until(&desktop, &app, menu, true).await?;
    ensure!(adapter.child.0.try_wait()?.is_none(), "adapter exited");
    Ok(())
}

/// Review of #560 (Codex P2): without a usable session bus there is no
/// daemon either. The failed wait starts no session, so nothing is grabbed,
/// and it is tried again after the 3 s retry delay.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb; spawns an isolated X server, never uses the real one or a real session bus"]
async fn no_global_key_is_grabbed_without_a_session_bus() -> Result<()> {
    let desktop = Desktop::new()?;
    hold_menu(&desktop)?;
    let adapter = Adapter::start(&desktop, "unix:path=/nonexistent/arinn-test-session")?;
    const UNAVAILABLE: &str = "session bus unavailable; retrying";
    // Two failed waits, one retry delay apart.
    let start = Instant::now();
    while adapter.count(UNAVAILABLE) < 2 {
        ensure!(
            start.elapsed() < Duration::from_secs(10),
            "no second wait: {:?}",
            adapter.log()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(adapter.count(ATTEMPT), 0, "{:?}", adapter.log());
    Ok(())
}

/// A daemon that accepts the adapter's connection and reports, and keeps
/// its long polls idle, so the adapter's session runs.
struct Daemon;
#[zbus::interface(name = "org.arinn.KWinBridge1")]
impl Daemon {
    fn connect(&self, _instance: &str) -> String {
        "50000000-0000-4000-8000-000000000005".into()
    }
    fn begin_inventory(&self, _generation: &str, _revision: i32, _count: i32) {}
    #[allow(clippy::too_many_arguments)]
    fn put_window(
        &self,
        _generation: &str,
        _revision: i32,
        _index: i32,
        _token: &str,
        _desktop_id: &str,
        _output: &str,
        _flags: i32,
    ) {
    }
    fn commit_inventory(&self, _generation: &str, _revision: i32) {}
    async fn next_control(&self, _generation: &str) -> Vec<String> {
        tokio::time::sleep(Duration::from_secs(1)).await;
        Vec::new()
    }
    fn complete_control(&self, _generation: &str, _request_id: &str, _error: &str) {}
}
async fn start_daemon(address: &str) -> Result<zbus::Connection> {
    let path = "/org/arinn/Daemon1";
    Ok(zbus::connection::Builder::address(address)?
        .name("org.arinn.Daemon1")?
        .serve_at(path, Daemon)?
        .serve_at(path, Home)?
        .serve_at(path, Media)?
        .serve_at(path, Returns)?
        .build()
        .await?)
}

/// Waits up to 5 s until `key` is grabbed (`held`) or reaches `app`, and
/// returns how long that took.
async fn until(desktop: &Desktop, app: &App, key: Keycode, held: bool) -> Result<Duration> {
    let start = Instant::now();
    while app.receives(desktop, key)? == held {
        ensure!(
            start.elapsed() < Duration::from_secs(5),
            "Menu still {} after 5 s",
            if held { "free" } else { "grabbed" }
        );
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    Ok(start.elapsed())
}

/// #507 (ADR-0106): when the shell gains focus the Menu keys are let go at
/// once, not at the adapter's next 0.5 s tick, and taken again when another
/// window gains it. Nearly every switch must take less than 0.2 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Xvfb and dbus-daemon; spawns an isolated X server and session bus, never uses the real ones"]
async fn the_menu_keys_follow_the_shell_focus_at_once() -> Result<()> {
    let desktop = Desktop::new()?;
    let (_bus, address) = bus()?;
    let path = "/org/arinn/Daemon1";
    let _daemon = zbus::connection::Builder::address(address.as_str())?
        .name("org.arinn.Daemon1")?
        .serve_at(path, Daemon)?
        .serve_at(path, Home)?
        .serve_at(path, Media)?
        .serve_at(path, Returns)?
        .build()
        .await?;
    let shell = desktop.client("org.arinn.Shell")?;
    // The application keeps the X input focus throughout, so a Menu press
    // that nobody grabs reaches it; only `_NET_ACTIVE_WINDOW` changes.
    let app = App::new(&desktop, "org.example.Player")?;
    desktop.clients(&[shell, app.xid], app.xid)?;
    let menu = desktop.keycode(0xff67)?;
    let adapter = Adapter::start(&desktop, &address)?;
    // The session runs: Menu is grabbed while the application is active.
    until(&desktop, &app, menu, true)
        .await
        .map_err(|e| anyhow::anyhow!("{e}: {:?}", adapter.log()))?;
    const ROUNDS: usize = 20;
    let mut releases = Vec::new();
    for _ in 0..ROUNDS {
        desktop.activate(shell)?;
        releases.push(until(&desktop, &app, menu, false).await?);
        desktop.activate(app.xid)?;
        until(&desktop, &app, menu, true).await?;
    }
    let slow = releases
        .iter()
        .filter(|d| **d >= Duration::from_millis(200))
        .count();
    // The tick alone: each switch waits for the next tick, and the rounds
    // fall into step with it, so nearly every release takes about 0.5 s
    // (measured: 19 of 20, three runs). The watch: a few milliseconds; a
    // loaded machine may delay one or two.
    assert!(slow <= 2, "{releases:?} {:?}", adapter.log());
    Ok(())
}
