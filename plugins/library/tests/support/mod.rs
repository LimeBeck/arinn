// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Private session bus and synthetic daemon for library tests.

use arinn_protocol::production::{self, Registration, RegistrationReply};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
use zbus::{Connection, message::Header};

pub struct Bus(Child, String);
impl Bus {
    pub fn start() -> Self {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("private dbus-daemon");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self(child, address.trim().into())
    }
    pub async fn connection(&self) -> Connection {
        zbus::connection::Builder::address(self.1.as_str())
            .unwrap()
            .build()
            .await
            .unwrap()
    }
}
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Clone, Default)]
pub struct Daemon;
#[zbus::interface(name = "org.arinn.Daemon1")]
impl Daemon {
    async fn register(
        &self,
        request: Registration,
        #[zbus(header)] _header: Header<'_>,
    ) -> production::Result<(RegistrationReply,)> {
        assert_eq!(request.capabilities, vec!["library".to_string()]);
        Ok((RegistrationReply {
            epoch: "00000000-0000-4000-8000-000000000001".into(),
            generation: "00000000-0000-4000-8000-000000000002".into(),
            api_minor: 0,
            max_body_bytes: 262144,
            max_page_entries: 200,
            max_operations: 32,
        },))
    }
}

pub fn scratch() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "arinn-library-bus-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

pub fn enter(test: &str) -> bool {
    if std::env::var_os("ARINN_LIBRARY_CHILD").is_some() {
        return true;
    }
    let token = std::env::temp_dir().join(format!(
        "arinn-library-token-{}-{}",
        test,
        std::process::id()
    ));
    fs::write(&token, "fixture-token").unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("ARINN_LIBRARY_CHILD", "1")
        .env("ARINN_PROVIDER_ID", "library")
        .env("ARINN_PLUGIN_ID", "library")
        .env("ARINN_PLUGIN_VERSION", "0.0.1")
        .env("ARINN_TOKEN_FILE", &token)
        .output()
        .unwrap();
    let _ = fs::remove_file(&token);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("QuietTitle")
            && !stderr.contains("media-root")
            && !stderr.contains("films-root")
            && !stderr.contains("share-root"),
        "stderr leaked a private name"
    );
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}\n{stderr}",
        String::from_utf8_lossy(&output.stdout)
    );
    false
}
