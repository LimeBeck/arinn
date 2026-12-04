// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pre-stable native music contract (ADR-0134). JSON contains metadata only.
use crate::validation::{self, ErrorCode};
use serde::{Deserialize, Serialize};

pub const INTERFACE: &str = "org.arinn.Music1";
pub const PROVIDER_INTERFACE: &str = "org.arinn.MusicProvider1";
pub const FACETS: &[&str] = &["tracks", "albums", "artists", "playlists", "selections"];
pub const ACTIONS: &[&str] = &[
    "play",
    "pause",
    "resume",
    "stop",
    "previous",
    "next",
    "seek",
    "remove",
    "like",
    "dislike",
    "radio",
    "retry",
    "pin",
    "connect",
    "unlock",
    "authorize",
    "cancel",
    "disconnect",
    "scan",
    "save_playlist",
    "delete_playlist",
];

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entity {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artwork: String,
    pub duration_us: u64,
    pub available: bool,
    /// When the entry joined the user's library, in Unix seconds; 0 when
    /// the provider does not know. Optional on the wire (ADR-0142 MH-9):
    /// shared shelves order ordinary entries by it, newest first.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub added_at: u64,
    /// A station the shell may store and start later (ADR-0142 MH-6): its
    /// `id` stays valid across provider restarts and generations, is never
    /// reused for another station, and `radio` with it starts this station.
    /// Only stations carry it. Optional on the wire, omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinnable: bool,
}
fn is_zero(value: &u64) -> bool {
    *value == 0
}
fn is_false(value: &bool) -> bool {
    !*value
}
/// 9999-12-31T23:59:59Z: a later date is a provider bug, not a library date.
pub const MAX_ADDED_AT: u64 = 253_402_300_799;
impl Entity {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        validation::id(&self.id)?;
        if !["track", "album", "artist", "playlist", "station"].contains(&self.kind.as_str()) {
            return Err(ErrorCode::InvalidArgument);
        }
        for value in [&self.title, &self.artist, &self.album] {
            validation::text(value)?;
        }
        // An opaque asset ID: never a filesystem path or a URL the shell
        // could load (music.md). No slash, so neither `/path` nor `scheme://`.
        if !self.artwork.is_empty()
            && (self.artwork.len() > 256
                || !self
                    .artwork
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b)))
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if self.duration_us > 31_536_000_000_000 || self.added_at > MAX_ADDED_AT {
            return Err(ErrorCode::InvalidArgument);
        }
        if self.pinnable && self.kind != "station" {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueEntry {
    pub occurrence: String,
    pub track: Entity,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub verification_url: String,
    pub user_code: String,
    pub expires_in: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub revision: u64,
    pub catalogue_revision: u64,
    pub backend: String,
    pub account: String,
    pub prompt: Option<Prompt>,
    pub facets: Vec<String>,
    pub actions: Vec<String>,
    pub session: String,
    pub playback: String,
    /// The position anchor (ADR-0147 rule 2): `position_us` was observed at
    /// `position_at_us` and advances at `position_rate`. Progress along that
    /// line does not bump `revision`; see [`State::position_now`].
    pub position_us: u64,
    /// `CLOCK_MONOTONIC` time in microseconds at which `position_us` was
    /// observed; 0 when unknown. Optional on the wire.
    #[serde(default)]
    pub position_at_us: u64,
    /// Thousandths of real time that `position_us` advances per second of
    /// `CLOCK_MONOTONIC`: 1000 while playing at normal speed, 0 when the
    /// position does not advance. Only a playing state advances. Optional on
    /// the wire.
    #[serde(default)]
    pub position_rate: u32,
    pub current: Option<QueueEntry>,
    pub history: Vec<QueueEntry>,
    pub upcoming: Vec<QueueEntry>,
    pub continuous: bool,
    pub refill: String,
    pub error: Option<ErrorCode>,
    #[serde(default)]
    pub station: Option<Entity>,
    #[serde(default)]
    pub catalogue_loading: bool,
    #[serde(default)]
    pub feedback: String,
    #[serde(default)]
    pub pinned: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            revision: 1,
            catalogue_revision: 1,
            backend: "unavailable".into(),
            account: "disconnected".into(),
            prompt: None,
            facets: vec![],
            actions: vec![],
            session: String::new(),
            playback: "stopped".into(),
            position_us: 0,
            position_at_us: 0,
            position_rate: 0,
            current: None,
            history: vec![],
            upcoming: vec![],
            continuous: false,
            refill: "idle".into(),
            error: None,
            station: None,
            catalogue_loading: false,
            feedback: String::new(),
            pinned: false,
        }
    }
}
impl State {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        if self.revision == 0
            || self.catalogue_revision == 0
            || !["available", "degraded", "unavailable"].contains(&self.backend.as_str())
            || ![
                "local",
                "disconnected",
                "connecting",
                "connected",
                "restricted",
                "unavailable",
                "expired",
                "unconfigured",
            ]
            .contains(&self.account.as_str())
            || !["stopped", "loading", "playing", "paused", "ended"]
                .contains(&self.playback.as_str())
            || !["idle", "loading", "failed", "exhausted"].contains(&self.refill.as_str())
            || self.history.len() > 32
            || self.upcoming.len() > 64
            || self.position_us > 31_536_000_000_000
            || self.position_rate > MAX_POSITION_RATE
            || (self.position_rate > 0 && (self.playback != "playing" || self.position_at_us == 0))
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if !["", "liked", "disliked"].contains(&self.feedback.as_str()) {
            return Err(ErrorCode::InvalidArgument);
        }
        if let Some(station) = &self.station {
            station.validate()?;
            if station.kind != "station" || !self.continuous {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        known(&self.facets, FACETS)?;
        known(&self.actions, ACTIONS)?;
        if !self.session.is_empty() {
            validation::id(&self.session)?;
        }
        if self.current.is_some() && self.session.is_empty() {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut occurrences = std::collections::HashSet::new();
        for entry in self
            .history
            .iter()
            .chain(self.current.iter())
            .chain(&self.upcoming)
        {
            validation::id(&entry.occurrence)?;
            entry.track.validate()?;
            if entry.track.kind != "track" || !occurrences.insert(&entry.occurrence) {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        if let Some(prompt) = &self.prompt {
            if self.account != "connecting"
                || prompt.user_code.is_empty()
                || prompt.user_code.len() > 64
                || prompt.user_code.chars().any(char::is_control)
                || !(1..=1800).contains(&prompt.expires_in)
            {
                return Err(ErrorCode::InvalidArgument);
            }
            crate::web::open_url(&prompt.verification_url)?;
            if !prompt.verification_url.starts_with("https://") {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        if serde_json::to_vec(self)
            .map_err(|_| ErrorCode::Internal)?
            .len()
            > validation::MAX_BODY_BYTES - 4096
        {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }
    /// The position at `now_us` (`CLOCK_MONOTONIC` microseconds) on the
    /// anchor's line, never before the anchor and never past the current
    /// track's known duration.
    pub fn position_now(&self, now_us: u64) -> u64 {
        let elapsed = now_us.saturating_sub(self.position_at_us);
        let advanced = if self.position_at_us == 0 {
            0
        } else {
            u64::try_from(u128::from(elapsed) * u128::from(self.position_rate) / 1000)
                .unwrap_or(u64::MAX)
        };
        let position = self.position_us.saturating_add(advanced);
        match self.current.as_ref().map(|c| c.track.duration_us) {
            Some(duration) if duration > 0 => position.min(duration.max(self.position_us)),
            _ => position,
        }
    }
}
/// Four times normal speed.
pub const MAX_POSITION_RATE: u32 = 4000;
fn known(values: &[String], allowed: &[&str]) -> Result<(), ErrorCode> {
    let mut seen = std::collections::HashSet::new();
    if values.len() > allowed.len()
        || values
            .iter()
            .any(|v| !allowed.contains(&v.as_str()) || !seen.insert(v))
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub facet: String,
    pub parent: String,
    pub search: String,
    pub token: String,
}
impl Query {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        if !FACETS.contains(&self.facet.as_str())
            || self.search.len() > 1024
            || self.search.chars().any(char::is_control)
            || self.token.len() > 256
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if !self.parent.is_empty() {
            validation::id(&self.parent)?;
        }
        Ok(())
    }
    pub fn without_token(&self) -> Self {
        Self {
            token: String::new(),
            ..self.clone()
        }
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub generation: String,
    pub revision: u64,
    pub entries: Vec<Entity>,
    pub next_token: String,
}
impl Page {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        validation::id(&self.generation)?;
        if self.revision == 0 || self.entries.len() > 100 || self.next_token.len() > 256 {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut ids = std::collections::HashSet::new();
        for entry in &self.entries {
            entry.validate()?;
            if !ids.insert(&entry.id) {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        Ok(())
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub request_id: String,
    pub action: String,
    pub session: String,
    pub entity: String,
    pub occurrence: String,
    pub position_us: u64,
    #[serde(default)]
    pub replaces_provider: String,
    #[serde(default)]
    pub replaces_session: String,
    #[serde(default)]
    pub text: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Active {
    pub provider_id: String,
    pub generation: String,
    pub state: State,
}
impl Command {
    pub fn validate(&self) -> Result<(), ErrorCode> {
        if self.text.len() > 1024
            || self.text.chars().any(char::is_control)
            || (self.action == "save_playlist" && self.text.trim().is_empty())
        {
            return Err(ErrorCode::InvalidArgument);
        }
        uuid::Uuid::parse_str(&self.request_id).map_err(|_| ErrorCode::InvalidArgument)?;
        if !ACTIONS.contains(&self.action.as_str()) || self.position_us > 31_536_000_000_000 {
            return Err(ErrorCode::InvalidArgument);
        }
        for id in [
            &self.session,
            &self.entity,
            &self.occurrence,
            &self.replaces_provider,
            &self.replaces_session,
        ] {
            if !id.is_empty() {
                validation::id(id)?;
            }
        }
        if ["play", "radio", "pin"].contains(&self.action.as_str()) && self.entity.is_empty() {
            return Err(ErrorCode::InvalidArgument);
        }
        if ![
            "play",
            "radio",
            "pin",
            "connect",
            "unlock",
            "authorize",
            "cancel",
            "disconnect",
            "scan",
            "save_playlist",
            "delete_playlist",
        ]
        .contains(&self.action.as_str())
            && self.session.is_empty()
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if self.action == "remove" && self.occurrence.is_empty() {
            return Err(ErrorCode::InvalidArgument);
        }
        if self.action == "unlock"
            && (self.position_us != 0
                || [
                    &self.session,
                    &self.entity,
                    &self.occurrence,
                    &self.replaces_provider,
                    &self.replaces_session,
                    &self.text,
                ]
                .iter()
                .any(|value| !value.is_empty()))
        {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }
}
pub fn decode<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, ErrorCode> {
    if json.len() > validation::MAX_BODY_BYTES {
        return Err(ErrorCode::InvalidArgument);
    }
    serde_json::from_str(json).map_err(|_| ErrorCode::InvalidArgument)
}
pub fn encode<T: Serialize>(value: &T) -> Result<String, ErrorCode> {
    let json = serde_json::to_string(value).map_err(|_| ErrorCode::Internal)?;
    if json.len() > validation::MAX_BODY_BYTES {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(json)
}

#[zbus::proxy(
    interface = "org.arinn.MusicProvider1",
    default_path = "/org/arinn/Provider1"
)]
pub trait MusicProvider {
    fn features(&self) -> zbus::Result<Vec<String>>;
    fn get_state(&self, generation: &str) -> zbus::Result<String>;
    fn get_page(&self, generation: &str, client: &str, query: &str) -> zbus::Result<String>;
    fn command(&self, generation: &str, client: &str, command: &str) -> zbus::Result<String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unlock_is_a_sessionless_account_action() {
        let mut command = Command {
            request_id: uuid::Uuid::new_v4().to_string(),
            action: "unlock".into(),
            session: String::new(),
            entity: String::new(),
            occurrence: String::new(),
            position_us: 0,
            replaces_provider: String::new(),
            replaces_session: String::new(),
            text: String::new(),
        };
        assert_eq!(command.validate(), Ok(()));
        command.replaces_provider = "other-source".into();
        assert_eq!(command.validate(), Err(ErrorCode::InvalidArgument));
    }
    #[test]
    fn state_rejects_secret_fields_duplicate_occurrences_and_unsafe_prompts() {
        let state = State::default();
        assert!(state.validate().is_ok());
        let mut v = serde_json::to_value(&state).unwrap();
        v["access_token"] = serde_json::json!("synthetic");
        assert!(decode::<State>(&v.to_string()).is_err());
        let entry = QueueEntry {
            occurrence: "same".into(),
            track: Entity {
                id: "track".into(),
                kind: "track".into(),
                ..Entity::default()
            },
        };
        let mut state = State {
            session: "session".into(),
            current: Some(entry.clone()),
            upcoming: vec![entry],
            ..State::default()
        };
        assert!(state.validate().is_err());
        state.upcoming.clear();
        assert!(state.validate().is_ok());
        state.account = "connecting".into();
        state.prompt = Some(Prompt {
            verification_url: "file:///synthetic".into(),
            user_code: "ABCD".into(),
            expires_in: 60,
        });
        assert!(state.validate().is_err());
    }
    /// Review of #710: artwork accepted any ID, including paths and URLs.
    #[test]
    fn artwork_is_an_opaque_asset_id_never_a_path_or_url() {
        let entity = |artwork: &str| Entity {
            id: "track".into(),
            kind: "track".into(),
            artwork: artwork.into(),
            ..Entity::default()
        };
        assert!(entity("").validate().is_ok());
        assert!(entity("art:3f2a9c").validate().is_ok());
        for bad in [
            "/home/user/cover.jpg",
            "file:///cover.jpg",
            "https://cdn.example/cover.jpg",
            "../cover",
            "a b",
            &"x".repeat(257),
        ] {
            assert!(entity(bad).validate().is_err(), "{bad}");
        }
    }
    /// #806: the date is optional on the wire, so JSON without it stays
    /// valid, an unknown date is not sent, and an absurd one is rejected.
    #[test]
    fn added_at_is_optional_and_bounded() {
        let old = r#"{"id":"track","kind":"track","title":"","artist":"","album":"","artwork":"","duration_us":0,"available":true}"#;
        let entity: Entity = decode(old).unwrap();
        assert_eq!(entity.added_at, 0);
        assert!(!serde_json::to_string(&entity).unwrap().contains("added_at"));
        let dated = Entity {
            added_at: 1_762_400_000,
            ..entity.clone()
        };
        let json = serde_json::to_string(&dated).unwrap();
        assert!(json.contains(r#""added_at":1762400000"#));
        assert!(decode::<Entity>(&json).unwrap() == dated);
        assert!(dated.validate().is_ok());
        let max = Entity {
            added_at: MAX_ADDED_AT,
            ..entity.clone()
        };
        assert!(max.validate().is_ok());
        let late = Entity {
            added_at: MAX_ADDED_AT + 1,
            ..entity
        };
        assert!(late.validate().is_err());
    }
    /// ADR-0147 rule 2: the position anchor is optional on the wire, only a
    /// playing state advances, and the position follows the anchor's line
    /// up to the track's duration.
    #[test]
    fn the_position_anchor_is_optional_and_advances_only_while_playing() {
        let mut json = serde_json::to_value(State::default()).unwrap();
        let object = json.as_object_mut().unwrap();
        object.remove("position_at_us");
        object.remove("position_rate");
        let state: State = decode(&json.to_string()).unwrap();
        assert_eq!((state.position_at_us, state.position_rate), (0, 0));
        assert_eq!(state.position_now(5_000_000), 0);

        let track = Entity {
            id: "track".into(),
            kind: "track".into(),
            duration_us: 10_000_000,
            ..Entity::default()
        };
        let playing = State {
            session: "session".into(),
            playback: "playing".into(),
            current: Some(QueueEntry {
                occurrence: "1".into(),
                track,
            }),
            position_us: 4_000_000,
            position_at_us: 100_000_000,
            position_rate: 1000,
            ..State::default()
        };
        assert!(playing.validate().is_ok());
        assert_eq!(playing.position_now(99_000_000), 4_000_000);
        assert_eq!(playing.position_now(102_500_000), 6_500_000);
        assert_eq!(playing.position_now(200_000_000), 10_000_000);
        let double = State {
            position_rate: 2000,
            ..playing.clone()
        };
        assert_eq!(double.position_now(101_000_000), 6_000_000);
        for invalid in [
            State {
                playback: "paused".into(),
                ..playing.clone()
            },
            State {
                position_at_us: 0,
                ..playing.clone()
            },
            State {
                position_rate: MAX_POSITION_RATE + 1,
                ..playing.clone()
            },
        ] {
            assert_eq!(invalid.validate(), Err(ErrorCode::InvalidArgument));
        }
        let paused = State {
            playback: "paused".into(),
            position_rate: 0,
            ..playing
        };
        assert!(paused.validate().is_ok());
        assert_eq!(paused.position_now(150_000_000), 4_000_000);
    }
    /// #811: the pinnable mark is optional on the wire, omitted when false,
    /// and only a station may carry it.
    #[test]
    fn pinnable_is_optional_and_only_for_stations() {
        let old = r#"{"id":"station:x","kind":"station","title":"","artist":"","album":"","artwork":"","duration_us":0,"available":true}"#;
        let station: Entity = decode(old).unwrap();
        assert!(!station.pinnable);
        assert!(
            !serde_json::to_string(&station)
                .unwrap()
                .contains("pinnable")
        );
        let pinnable = Entity {
            pinnable: true,
            ..station.clone()
        };
        let json = serde_json::to_string(&pinnable).unwrap();
        assert!(json.contains(r#""pinnable":true"#));
        assert!(decode::<Entity>(&json).unwrap() == pinnable);
        assert!(pinnable.validate().is_ok());
        for kind in ["track", "album", "artist", "playlist"] {
            let other = Entity {
                kind: kind.into(),
                ..pinnable.clone()
            };
            assert_eq!(other.validate(), Err(ErrorCode::InvalidArgument), "{kind}");
        }
    }
}
