// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `org.arinn.Browse1` (ADR-0066): typed addresses and searches, recent
//! entries and the packaged search engines. Typed text, URLs and queries are
//! never logged (spec §11, §13).
use super::*;
use crate::browse::{Engine, selected};
use arinn_protocol::browse::{KIND_INVALID, KIND_SEARCH, Target, resolve_input};

impl Core {
    /// The packaged search engines (`crate::browse::load_engines`).
    pub fn with_search_engines(mut self, engines: Vec<Engine>) -> Self {
        self.search_engines = Arc::new(engines);
        self
    }
    pub async fn export_browse(&self) -> Result<(), ErrorCode> {
        self.connection
            .object_server()
            .at(production::PATH, BrowseEndpoint { core: self.clone() })
            .await
            .map(|_| ())
            .map_err(|_| ErrorCode::Internal)
    }

    async fn resolve_text(&self, text: &str) -> Target {
        let Some(first) = self.search_engines.first() else {
            return resolve_input(text, "", "");
        };
        // Classify once with the packaged default. Only a search with a
        // choice of engines needs the current setting.
        let fallback = resolve_input(text, &first.template, &first.title);
        if fallback.kind != KIND_SEARCH || self.search_engines.len() == 1 {
            return fallback;
        }
        let directory = self.paths.config.clone();
        let Ok(Ok(configured)) = tokio::task::spawn_blocking(move || {
            Config::load(&directory).map(|config| config.search_engine)
        })
        .await
        else {
            return fallback;
        };
        match selected(&self.search_engines, &configured) {
            Some(engine) if engine.id != first.id => {
                resolve_input(text, &engine.template, &engine.title)
            }
            _ => fallback,
        }
    }

    async fn recent_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, ErrorCode> + Send + 'static,
    ) -> Result<T, ErrorCode> {
        let state = self.paths.state.clone();
        tokio::task::spawn_blocking(move || work(&mut Store::open(&state)?))
            .await
            .map_err(|_| ErrorCode::Internal)?
    }

    async fn recent_changed(&self) {
        if let Ok(emitter) = SignalEmitter::new(&self.connection, production::PATH) {
            let _ = BrowseEndpoint::recent_changed(&emitter).await;
        }
    }

    async fn open_text(
        &self,
        text: &str,
        request_id: &str,
        caller: &str,
    ) -> Result<OwnedObjectPath, ErrorCode> {
        let target = self.resolve_text(text).await;
        if target.kind == KIND_INVALID {
            return Err(ErrorCode::InvalidArgument);
        }
        let fingerprint = format!("browse-open\0{}", target.url);
        let (path, operation, fresh) = self
            .operations
            .admit(
                &self.connection,
                caller,
                request_id,
                &fingerprint,
                "",
                Label::new("browse.open"),
            )
            .await?;
        if !fresh {
            return Ok(path);
        }
        // Recorded without its query and fragment, and not at all for a
        // loopback address (ADR-0139).
        let entry = text.trim().to_owned();
        if let Ok(true) = self
            .recent_store(move |store| store.push_browse_recent(&entry))
            .await
        {
            self.recent_changed().await;
        }
        let core = self.clone();
        let object = path.clone();
        tokio::spawn(async move {
            {
                let mut value = operation.value.lock().await;
                if value.state != "queued" {
                    return;
                }
                value.state = "running".into();
                value.started_at = now();
            }
            let result = core
                .open_browser_url(&target.url, &operation, BrowserOpen::Navigate)
                .await;
            operation
                .finish(&core.connection, &object, result.map(|_| Vec::new()))
                .await;
        });
        Ok(path)
    }
}

pub(super) struct BrowseEndpoint {
    core: Core,
}
#[zbus::interface(name = "org.arinn.Browse1")]
impl BrowseEndpoint {
    async fn resolve(&self, text: &str) -> (Target,) {
        (self.core.resolve_text(text).await,)
    }
    async fn open(
        &self,
        text: &str,
        request_id: &str,
        #[zbus(header)] h: Header<'_>,
    ) -> production::Result<OwnedObjectPath> {
        Ok(self.core.open_text(text, request_id, &sender(&h)?).await?)
    }
    async fn get_recent(&self) -> production::Result<Vec<String>> {
        Ok(self
            .core
            .recent_store(|store| store.browse_recent())
            .await?)
    }
    async fn clear_recent(&self) -> production::Result<()> {
        self.core
            .recent_store(|store| store.clear_browse_recent())
            .await?;
        self.core.recent_changed().await;
        Ok(())
    }
    #[zbus(signal)]
    async fn recent_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

#[cfg(test)]
#[path = "browse_tests.rs"]
mod tests;
