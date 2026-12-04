// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tells a provider's music publisher that its state may have changed, so
//! every change is published with a new revision (ADR-0147, SY-01). The
//! SDK compares content, so a notification without a change costs one read.
use arinn_plugin_sdk::runtime::MusicPublisher;
use std::sync::{Arc, OnceLock};
use tokio::sync::{Mutex, MutexGuard};

/// A shared change hook; clones notify the same publisher.
#[derive(Clone, Default)]
pub struct Changes(Arc<OnceLock<Arc<dyn Fn() + Send + Sync>>>);
impl Changes {
    pub fn attach(&self, publisher: MusicPublisher) {
        self.on_change(move || publisher.notify());
    }
    /// Sets the hook once; later calls are ignored.
    pub fn on_change(&self, changes: impl Fn() + Send + Sync + 'static) {
        let _ = self.0.set(Arc::new(changes));
    }
    pub fn notify(&self) {
        if let Some(changes) = self.0.get() {
            changes();
        }
    }
    /// Locks `data`; a mutable access notifies when the guard is dropped.
    /// A state read must take only shared access, or every read would
    /// schedule another one.
    pub async fn lock<'a, T>(&'a self, data: &'a Mutex<T>) -> Tracked<'a, T> {
        Tracked {
            data: data.lock().await,
            changes: self,
            changed: false,
        }
    }
}
pub struct Tracked<'a, T> {
    data: MutexGuard<'a, T>,
    changes: &'a Changes,
    changed: bool,
}
impl<T> std::ops::Deref for Tracked<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.data
    }
}
impl<T> std::ops::DerefMut for Tracked<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.changed = true;
        &mut self.data
    }
}
impl<T> Drop for Tracked<'_, T> {
    fn drop(&mut self) {
        if self.changed {
            self.changes.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn only_a_mutable_access_notifies_and_only_once_per_guard() {
        let changes = Changes::default();
        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        changes.clone().on_change(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        let data = Mutex::new(0);
        {
            let read = changes.lock(&data).await;
            assert_eq!(*read, 0);
        }
        assert_eq!(count.load(Ordering::SeqCst), 0);
        {
            let mut write = changes.lock(&data).await;
            *write += 1;
            *write += 1;
            assert_eq!(count.load(Ordering::SeqCst), 0, "notified after release");
        }
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert_eq!(*data.lock().await, 2);
    }
}
