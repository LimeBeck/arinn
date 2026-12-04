// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use std::{
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::PathBuf,
};

struct Fixture {
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("arinn-file-store-{}", uuid::Uuid::new_v4()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        Self { root }
    }
    fn directory(&self) -> PathBuf {
        self.root.join("oauth-credentials")
    }
    fn state(&self) -> PathBuf {
        self.directory().join("state.json")
    }
    fn store(&self) -> FileStore {
        FileStore::new(&self.directory()).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn credentials() -> Credentials {
    Credentials::decode(
        &serde_json::to_vec(&serde_json::json!({
            "nonce": uuid::Uuid::new_v4().to_string(),
            "access_token": "synthetic-access-token",
            "expires_at": null,
            "client_id": "synthetic-client"
        }))
        .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn committed_credentials_roundtrip_in_a_private_file_and_clear_removes_the_token() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let token = credentials();
    store.save(&token).await.unwrap();
    assert!(store.load().await.unwrap().is_none());
    store.commit(&token).unwrap();
    assert_eq!(
        store.load().await.unwrap().unwrap().encode().unwrap(),
        token.encode().unwrap()
    );

    let contents = std::fs::read_to_string(fixture.state()).unwrap();
    assert!(contents.contains("synthetic-access-token"));
    assert!(contents.contains("\"approved\":true"));
    assert_eq!(
        std::fs::metadata(fixture.state()).unwrap().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(fixture.directory()).unwrap().mode() & 0o777,
        0o700
    );

    drop(store);
    let store = fixture.store();
    assert_eq!(
        store.load().await.unwrap().unwrap().encode().unwrap(),
        token.encode().unwrap()
    );
    store.clear().await.unwrap();
    assert!(store.load().await.unwrap().is_none());
    assert!(
        !std::fs::read_to_string(fixture.state())
            .unwrap()
            .contains("synthetic-access-token")
    );
}

#[tokio::test]
async fn an_uncommitted_or_revoked_attempt_cannot_restore_after_restart() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let token = credentials();
    store.save(&token).await.unwrap();
    drop(store);
    let store = fixture.store();
    assert!(store.load().await.unwrap().is_none());

    store.revoke(None).unwrap();
    assert_eq!(store.commit(&token), Err(Error::Cancelled));
    assert!(store.load().await.unwrap().is_none());
    assert!(
        !std::fs::read_to_string(fixture.state())
            .unwrap()
            .contains("synthetic-access-token")
    );
}

#[tokio::test]
async fn stale_revocation_preserves_the_newer_attempt() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let old = credentials();
    let newer = credentials();
    store.save(&old).await.unwrap();
    store.save(&newer).await.unwrap();
    store.revoke(Some(old.nonce())).unwrap();
    store.commit(&newer).unwrap();
    assert_eq!(
        store.load().await.unwrap().unwrap().nonce(),
        newer.nonce()
    );
}

#[tokio::test]
async fn saving_a_new_attempt_hides_the_previous_approved_credentials() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let old = credentials();
    store.save(&old).await.unwrap();
    store.commit(&old).unwrap();
    store.save(&credentials()).await.unwrap();
    assert!(store.load().await.unwrap().is_none());
    drop(store);
    assert!(fixture.store().load().await.unwrap().is_none());
}

#[tokio::test]
async fn corrupt_state_fails_closed_instead_of_being_replaced() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let token = credentials();
    store.save(&token).await.unwrap();
    store.commit(&token).unwrap();
    drop(store);
    std::fs::write(fixture.state(), b"{not-json").unwrap();
    assert!(matches!(
        FileStore::new(&fixture.directory()),
        Err(Error::Storage)
    ));
    assert_eq!(std::fs::read(fixture.state()).unwrap(), b"{not-json");
}
