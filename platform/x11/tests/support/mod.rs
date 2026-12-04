// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The isolated desktop, private session bus and adapter process shared by
//! the end-to-end tests. Nothing here uses the real `DISPLAY`, the real
//! session bus or the system bus.
#![allow(dead_code)]
use anyhow::{Result, ensure};
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection as _, protocol::xproto::*, rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

/// A child process that is killed when the test ends.
pub struct Killed(pub Child);
impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// An isolated X server with an EWMH window manager's root properties.
pub struct Desktop {
    _server: Killed,
    pub display: String,
    pub c: RustConnection,
    pub root: Window,
}
impl Desktop {
    pub fn new() -> Result<Self> {
        let executable = std::env::var("ARINN_XVFB").unwrap_or_else(|_| "Xvfb".into());
        let mut server = Command::new(executable)
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1280x720x24",
                "-nolisten",
                "tcp",
                "-noreset",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut number = String::new();
        BufReader::new(server.stdout.take().unwrap()).read_line(&mut number)?;
        let server = Killed(server);
        ensure!(
            !number.trim().is_empty() && number.trim().bytes().all(|c| c.is_ascii_digit()),
            "isolated X server did not start"
        );
        let display = format!(":{}", number.trim());
        let (c, screen) = x11rb::connect(Some(&display))?;
        let root = c.setup().roots[screen].root;
        let desktop = Self {
            _server: server,
            display,
            c,
            root,
        };
        let wm = desktop.window()?;
        let check = desktop.atom("_NET_SUPPORTING_WM_CHECK")?;
        for window in [root, wm] {
            desktop.words(window, check, AtomEnum::WINDOW.into(), &[wm])?;
        }
        let supported: Vec<Atom> = [
            "_NET_CLIENT_LIST",
            "_NET_ACTIVE_WINDOW",
            "_NET_CLOSE_WINDOW",
            "_NET_WM_STATE",
            "_NET_WM_STATE_FULLSCREEN",
            "_NET_WM_STATE_ABOVE",
            "_NET_WM_STATE_BELOW",
            "_NET_WM_DESKTOP",
        ]
        .into_iter()
        .map(|name| desktop.atom(name))
        .collect::<Result<_>>()?;
        desktop.words(
            root,
            desktop.atom("_NET_SUPPORTED")?,
            AtomEnum::ATOM.into(),
            &supported,
        )?;
        desktop.clients(&[], 0)?;
        Ok(desktop)
    }
    pub fn atom(&self, name: &str) -> Result<Atom> {
        Ok(self.c.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }
    pub fn words(&self, window: Window, property: Atom, ty: Atom, words: &[u32]) -> Result<()> {
        self.c
            .change_property32(PropMode::REPLACE, window, property, ty, words)?
            .check()?;
        Ok(())
    }
    pub fn window(&self) -> Result<Window> {
        let xid = self.c.generate_id()?;
        self.c
            .create_window(
                0,
                xid,
                self.root,
                0,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )?
            .check()?;
        Ok(xid)
    }
    /// A client window with a desktop identity (`_GTK_APPLICATION_ID`).
    pub fn client(&self, identity: &str) -> Result<Window> {
        let xid = self.window()?;
        self.c
            .change_property8(
                PropMode::REPLACE,
                xid,
                self.atom("_GTK_APPLICATION_ID")?,
                self.atom("UTF8_STRING")?,
                identity.as_bytes(),
            )?
            .check()?;
        Ok(xid)
    }
    /// `_NET_CLIENT_LIST` and `_NET_ACTIVE_WINDOW`, as a window manager
    /// writes them.
    pub fn clients(&self, windows: &[Window], active: Window) -> Result<()> {
        self.words(
            self.root,
            self.atom("_NET_CLIENT_LIST")?,
            AtomEnum::WINDOW.into(),
            windows,
        )?;
        self.activate(active)
    }
    pub fn activate(&self, active: Window) -> Result<()> {
        self.words(
            self.root,
            self.atom("_NET_ACTIVE_WINDOW")?,
            AtomEnum::WINDOW.into(),
            &[active],
        )
    }
    /// The first keycode that carries `keysym`.
    pub fn keycode(&self, keysym: u32) -> Result<Keycode> {
        let setup = self.c.setup();
        let mapping = self
            .c
            .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)?
            .reply()?;
        mapping
            .keysyms
            .chunks(usize::from(mapping.keysyms_per_keycode))
            .position(|syms| syms.contains(&keysym))
            .map(|i| setup.min_keycode + i as u8)
            .ok_or_else(|| anyhow::anyhow!("keysym {keysym:#x} is not mapped"))
    }
}

/// A private session bus and its address.
pub fn bus() -> Result<(Killed, String)> {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut address = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut address)?;
    Ok((Killed(child), address.trim().into()))
}

/// The adapter binary on a desktop and a bus, and its log.
pub struct Adapter {
    pub child: Killed,
    lines: Arc<Mutex<Vec<String>>>,
    home: PathBuf,
}
impl Drop for Adapter {
    fn drop(&mut self) {
        // The adapter first: a running one could write into its HOME again.
        let _ = self.child.0.kill();
        let _ = self.child.0.wait();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}
impl Adapter {
    pub fn start(desktop: &Desktop, address: &str) -> Result<Self> {
        let home = std::env::temp_dir().join(format!(
            "arinn-x11-test-{}-{}",
            std::process::id(),
            desktop.display.trim_start_matches(':')
        ));
        std::fs::create_dir_all(&home)?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_arinn-platform-x11"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("DISPLAY", &desktop.display)
            .env("DBUS_SESSION_BUS_ADDRESS", address)
            .env(
                "DBUS_SYSTEM_BUS_ADDRESS",
                "unix:path=/nonexistent/arinn-test",
            )
            .env("XDG_SESSION_TYPE", "x11")
            .env("ARINN_PLATFORM_BACKEND", "ewmh")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_RUNTIME_DIR", &home)
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child.stderr.take().unwrap();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = lines.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                sink.lock().unwrap().push(line);
            }
        });
        Ok(Self {
            child: Killed(child),
            lines,
            home,
        })
    }
    pub fn count(&self, text: &str) -> usize {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.contains(text))
            .count()
    }
    /// Waits up to `limit` for a log line containing `text`.
    pub async fn logged(&self, text: &str, limit: Duration) -> bool {
        let start = Instant::now();
        while self.count(text) == 0 {
            if start.elapsed() >= limit {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        true
    }
    pub fn log(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }
}

/// The adapter's Home lane, idle.
pub struct Home;
#[zbus::interface(name = "org.arinn.Daemon1")]
impl Home {
    async fn take_command(&self) -> String {
        tokio::time::sleep(Duration::from_secs(1)).await;
        "idle".into()
    }
    fn report_window(&self, _token: &str, _desktop: &str, _fullscreen: bool, _output: &str) {}
    fn report_home(&self, _visible: bool, _target: &str, _output: &str) {}
    fn report_home_request(&self, _target: &str, _output: &str) {}
    fn report_quick_menu_request(&self, _target: &str, _output: &str) {}
    fn report_power_menu_request(&self, _target: &str, _output: &str) {}
}
/// The managed playback lane, idle.
pub struct Media;
#[zbus::interface(name = "org.arinn.KWinMedia1")]
impl Media {
    fn report(&self, _generation: &str, _revision: i32, _token: &str, _launch: &str) {}
    async fn next_control(&self, _generation: &str) -> Vec<String> {
        tokio::time::sleep(Duration::from_secs(1)).await;
        Vec::new()
    }
    fn complete_control(&self, _generation: &str, _request_id: &str, _error: &str) {}
}
/// Return association reports, accepted.
pub struct Returns;
#[zbus::interface(name = "org.arinn.KWinReturn1")]
impl Returns {
    fn report(&self, _generation: &str, _revision: i32, _target: &str, _token: &str) {}
}
