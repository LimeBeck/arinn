// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Playback progress forwarding (ADR-0054, ADR-0061): the daemon passes the
//! position of media sessions opened from a library item to that library's
//! resume interfaces (ADR-0149). The provider applies the resume rules and is
//! the only persistent store.
use super::*;
use arinn_protocol::{
    library::{
        FEATURE_RESUME, FEATURE_RESUME_POSITION, LibraryResumePositionProxy, LibraryResumeProxy,
    },
    media::{self, Session},
};
use std::collections::HashMap;

/// While playing, progress is forwarded at least this often (media-mvp.md).
pub(super) const PROGRESS_INTERVAL: Duration = Duration::from_secs(5);
/// A position this far from the extrapolated one is a seek.
const SEEK_THRESHOLD_US: u64 = 2_000_000;
const SET_PROGRESS_TIMEOUT: Duration = Duration::from_secs(2);

/// What was last forwarded for one session.
#[derive(Clone, Debug)]
pub(super) struct Sent {
    at: Instant,
    position_us: i64,
    duration_us: i64,
    playing: bool,
    /// A confirmed end of the content (ADR-0063).
    ended: bool,
    library: String,
    content: String,
}
impl Sent {
    fn expected(&self, now: Instant) -> i64 {
        if self.playing {
            clamp(
                self.position_us + now.duration_since(self.at).as_micros() as i64,
                self.duration_us,
            )
        } else {
            self.position_us
        }
    }
}
/// Last forwarded samples by session id within one media watcher.
pub(super) type Progress = HashMap<String, Sent>;

fn monotonic_us() -> u64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime only writes the timespec it is given.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
    if rc != 0 {
        return 0;
    }
    time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1_000
}
fn clamp(position: i64, duration: i64) -> i64 {
    let position = position.max(0);
    if duration >= 0 {
        position.min(duration)
    } else {
        position
    }
}
/// The session's position now: a playing session advances from its anchor.
fn current_position(session: &Session) -> i64 {
    if session.state == "playing" {
        let elapsed = monotonic_us().saturating_sub(session.anchor_us) as i64;
        clamp(session.position_us + elapsed, session.duration_us)
    } else {
        session.position_us
    }
}

impl Core {
    /// Only accepted reads reach this method, including unchanged revisions.
    pub(super) async fn forward_progress(&self, progress: &mut Progress, sessions: &[Session]) {
        let now = Instant::now();
        let mut updates = Vec::new();
        let mut linked = HashSet::new();
        for session in sessions
            .iter()
            .filter(|s| s.has_content && s.content.capability == "library")
        {
            linked.insert(session.id.as_str());
            let position = current_position(session);
            let playing = session.state == "playing";
            let ended = media::ended(&session.state);
            let previous = progress.get(&session.id).filter(|sent| {
                sent.library == session.content.provider_id
                    && sent.content == session.content.local_id
            });
            let seek = previous
                .is_some_and(|sent| position.abs_diff(sent.expected(now)) > SEEK_THRESHOLD_US);
            if seek
                || previous.is_none_or(|sent| {
                    sent.playing != playing
                        || sent.ended != ended
                        || (playing && now.duration_since(sent.at) >= PROGRESS_INTERVAL)
                })
            {
                // A first observation or a change while paused only establishes
                // an anchor. A pause after continuous playback can carry progress.
                let playback = !seek
                    && previous.is_some_and(|sent| sent.playing && position > sent.position_us);
                let sent = Sent {
                    at: now,
                    position_us: position,
                    duration_us: session.duration_us,
                    playing,
                    ended,
                    library: session.content.provider_id.clone(),
                    content: session.content.local_id.clone(),
                };
                updates.push((sent.clone(), playback));
                progress.insert(session.id.clone(), sent);
            }
        }
        // Only a disappearance between trustworthy observations implies a stop.
        for (_, mut sent) in progress.extract_if(|id, _| !linked.contains(id.as_str())) {
            let stop_position = sent.expected(now);
            let playback = sent.playing && stop_position > sent.position_us;
            sent.position_us = stop_position;
            updates.push((sent, playback));
        }
        for (sent, playback) in updates {
            self.set_progress(sent, playback).await;
        }
    }

    /// Best effort: the resume store is the library provider's; a missed
    /// update is corrected by the next one.
    async fn set_progress(&self, sent: Sent, playback: bool) {
        let target = {
            let state = self.state.lock().await;
            state
                .providers
                .get(&sent.library)
                .filter(|p| {
                    p.capability() == "library"
                        && p.info.runtime_state == "ready"
                        && !p.owner.is_empty()
                        && p.features.iter().any(|f| f == FEATURE_RESUME)
                })
                .map(|p| {
                    (
                        p.owner.clone(),
                        p.info.generation.clone(),
                        p.features.iter().any(|f| f == FEATURE_RESUME_POSITION),
                    )
                })
        };
        let Some((owner, generation, supports_position)) = target else {
            return;
        };
        if supports_position && !playback && !sent.ended {
            let Ok(builder) =
                LibraryResumePositionProxy::builder(&self.connection).destination(owner)
            else {
                return;
            };
            if let Ok(proxy) = builder.build().await {
                let _ = tokio::time::timeout(
                    SET_PROGRESS_TIMEOUT,
                    proxy.set_position(
                        &generation,
                        &sent.content,
                        sent.position_us,
                        sent.duration_us,
                    ),
                )
                .await;
            }
            // Never turn failed position delivery into evidence of playback.
            return;
        }
        let Ok(builder) = LibraryResumeProxy::builder(&self.connection).destination(owner) else {
            return;
        };
        let Ok(proxy) = builder.build().await else {
            return;
        };
        // `ended` only for a player-confirmed end of file (ADR-0063), never
        // inferred from the position.
        let _ = tokio::time::timeout(
            SET_PROGRESS_TIMEOUT,
            proxy.set_progress(
                &generation,
                &sent.content,
                sent.position_us,
                sent.duration_us,
                sent.ended,
            ),
        )
        .await;
    }
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
