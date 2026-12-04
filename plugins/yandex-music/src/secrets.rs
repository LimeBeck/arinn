// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Selectable provider-private file and Secret Service credential storage.
use crate::{
    auth::{CredentialStore, Credentials, Error},
    secret_service::SecretService,
};
use arinn_music_common::storage::Storage;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Mutex};

const LIMIT: usize = 64 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileState {
    version: u32,
    approved: bool,
    credentials: Option<Credentials>,
}
impl Default for FileState {
    fn default() -> Self {
        Self {
            version: 1,
            approved: false,
            credentials: None,
        }
    }
}

pub enum Store {
    File(FileStore),
    SecretService(SecretService),
}

pub struct FileStore {
    storage: Storage,
    state: Mutex<FileState>,
}
impl FileStore {
    pub fn new(directory: &Path) -> Result<Self, Error> {
        let storage = Storage::open_bounded(directory, LIMIT).map_err(|_| Error::Storage)?;
        let state = match storage.read().map_err(|_| Error::Storage)? {
            Some(bytes) => decode_state(&bytes)?,
            None => FileState::default(),
        };
        Ok(Self {
            storage,
            state: Mutex::new(state),
        })
    }

    fn write(storage: &Storage, state: &FileState) -> Result<(), Error> {
        let bytes = serde_json::to_vec(state).map_err(|_| Error::Storage)?;
        storage.write(&bytes).map_err(|_| Error::Storage)
    }

    fn replace(&self, next: FileState) -> Result<(), Error> {
        let mut state = self.state.lock().map_err(|_| Error::Storage)?;
        Self::write(&self.storage, &next)?;
        *state = next;
        Ok(())
    }
}

fn decode_state(bytes: &[u8]) -> Result<FileState, Error> {
    let mut state: FileState = serde_json::from_slice(bytes).map_err(|_| Error::Storage)?;
    if state.version != 1 || (state.approved && state.credentials.is_none()) {
        return Err(Error::Storage);
    }
    // Deserialize does not itself apply the credential bounds and validation.
    state.credentials = state
        .credentials
        .take()
        .map(|credentials| Credentials::decode(&credentials.encode()?))
        .transpose()?;
    Ok(state)
}

impl CredentialStore for FileStore {
    async fn load(&self) -> Result<Option<Credentials>, Error> {
        let state = self.state.lock().map_err(|_| Error::Storage)?;
        if !state.approved {
            return Ok(None);
        }
        state
            .credentials
            .as_ref()
            .map(|credentials| Credentials::decode(&credentials.encode()?))
            .transpose()
    }

    async fn save(&self, credentials: &Credentials) -> Result<(), Error> {
        // A completed write is only staged. It cannot restore after a restart
        // until commit approves this exact authorization attempt.
        let credentials = Credentials::decode(&credentials.encode()?)?;
        self.replace(FileState {
            version: 1,
            approved: false,
            credentials: Some(credentials),
        })
    }

    fn commit(&self, credentials: &Credentials) -> Result<(), Error> {
        let mut state = self.state.lock().map_err(|_| Error::Storage)?;
        if state.approved
            || state
                .credentials
                .as_ref()
                .is_none_or(|saved| saved.nonce() != credentials.nonce())
        {
            return Err(Error::Cancelled);
        }
        state.approved = true;
        if let Err(error) = Self::write(&self.storage, &state) {
            state.approved = false;
            return Err(error);
        }
        Ok(())
    }

    fn revoke(&self, nonce: Option<&str>) -> Result<(), Error> {
        let mut state = self.state.lock().map_err(|_| Error::Storage)?;
        let should_clear = nonce.is_none_or(|nonce| {
            state
                .credentials
                .as_ref()
                .is_some_and(|saved| saved.nonce() == nonce)
        });
        if !should_clear {
            return Ok(());
        }
        // Stale cleanup must not remove credentials from a newer attempt.
        let next = FileState::default();
        Self::write(&self.storage, &next)?;
        *state = next;
        Ok(())
    }

    async fn clear(&self) -> Result<(), Error> {
        self.revoke(None)
    }
}

impl CredentialStore for Store {
    async fn load(&self) -> Result<Option<Credentials>, Error> {
        match self {
            Self::File(store) => store.load().await,
            Self::SecretService(store) => store.load().await,
        }
    }

    async fn save(&self, credentials: &Credentials) -> Result<(), Error> {
        match self {
            Self::File(store) => store.save(credentials).await,
            Self::SecretService(store) => store.save(credentials).await,
        }
    }

    async fn clear(&self) -> Result<(), Error> {
        match self {
            Self::File(store) => store.clear().await,
            Self::SecretService(store) => store.clear().await,
        }
    }

    async fn application_secret(&self, client_id: &str) -> Result<Option<String>, Error> {
        match self {
            Self::File(store) => store.application_secret(client_id).await,
            Self::SecretService(store) => store.application_secret(client_id).await,
        }
    }

    async fn unlock(&self, client_id: Option<&str>) -> Result<(), Error> {
        match self {
            Self::File(store) => store.unlock(client_id).await,
            Self::SecretService(store) => store.unlock(client_id).await,
        }
    }

    fn commit(&self, credentials: &Credentials) -> Result<(), Error> {
        match self {
            Self::File(store) => store.commit(credentials),
            Self::SecretService(store) => store.commit(credentials),
        }
    }

    fn revoke(&self, nonce: Option<&str>) -> Result<(), Error> {
        match self {
            Self::File(store) => store.revoke(nonce),
            Self::SecretService(store) => store.revoke(nonce),
        }
    }
}

#[cfg(test)]
mod tests;
