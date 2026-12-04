// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//! Provider-owned settings persisted through the existing settings API.
use crate::runtime::Runtime;
use arinn_plugin_sdk::runtime::SettingsHandler;
use arinn_protocol::{
    settings::{Setting, Text, Translations},
    validation::ErrorCode,
};
use serde_json::{Map, Value, json};
use std::{future::Future, pin::Pin, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CredentialStorage {
    File,
    SecretService,
}

pub(crate) fn schema() -> Vec<Setting> {
    vec![
        Setting {
            id: "prefetch_tracks".into(),
            category: "playback".into(),
            title: "Preloaded tracks".into(),
            description: "Prepare upcoming tracks as soon as the current track loads. Audio stays in RAM; 0 disables preloading. Applies without interrupting playback.".into(),
            kind: "integer".into(),
            value: "5".into(),
            constraints: r#"{"min":0,"max":5}"#.into(),
            enabled: true,
        },
        Setting {
            id: "credential_storage".into(),
            category: "network".into(),
            title: "Credential storage".into(),
            description: "Store Yandex authorization in a private file or the system's Secret Service. A change applies after the provider restarts; tokens are not copied between backends.".into(),
            kind: "enum".into(),
            value: json!("file").to_string(),
            constraints: json!({"options": [
                {"value": "file", "title": "Private file"},
                {"value": "secret-service", "title": "Secret Service / KDE Wallet"}
            ]})
            .to_string(),
            enabled: true,
        },
    ]
}

pub(crate) fn count(values: &Map<String, Value>) -> Result<usize, ErrorCode> {
    values
        .get("prefetch_tracks")
        .and_then(Value::as_u64)
        .filter(|v| *v <= 5)
        .map(|v| v as usize)
        .ok_or(ErrorCode::InvalidArgument)
}

pub(crate) fn credential_storage(
    values: &Map<String, Value>,
) -> Result<CredentialStorage, ErrorCode> {
    match values.get("credential_storage").and_then(Value::as_str) {
        Some("file") => Ok(CredentialStorage::File),
        Some("secret-service") => Ok(CredentialStorage::SecretService),
        _ => Err(ErrorCode::InvalidArgument),
    }
}

fn plan(
    current: CredentialStorage,
    values: &Map<String, Value>,
) -> Result<(usize, bool), ErrorCode> {
    let prefetch = count(values)?;
    let restart = credential_storage(values)? != current;
    Ok((prefetch, restart))
}

fn translations() -> Translations {
    Translations::default()
        .with(
            "ru",
            "prefetch_tracks",
            Text {
                title: Some("Треков в предзагрузке".into()),
                description: Some("Готовить следующие треки сразу после загрузки текущего. Аудио хранится в оперативной памяти; 0 отключает предзагрузку. Изменение не прерывает воспроизведение.".into()),
                ..Text::default()
            },
        )
        .with(
            "ru",
            "credential_storage",
            Text {
                title: Some("Хранилище авторизации".into()),
                description: Some("Хранить авторизацию Яндекса в приватном файле или системном Secret Service. Изменение применяется после перезапуска провайдера; токены не копируются между хранилищами.".into()),
                options: [
                    ("file".to_owned(), "Приватный файл".to_owned()),
                    ("secret-service".to_owned(), "Secret Service / KDE Wallet".to_owned()),
                ]
                .into(),
                ..Text::default()
            },
        )
}

pub(crate) struct Settings {
    pub(crate) runtime: Arc<Runtime>,
    pub(crate) credential_storage: CredentialStorage,
}
impl SettingsHandler for Settings {
    fn schema(&self) -> Vec<Setting> {
        schema()
    }

    fn translations(&self) -> Translations {
        translations()
    }

    fn apply(
        &self,
        values: Map<String, Value>,
    ) -> Pin<Box<dyn Future<Output = Result<(), ErrorCode>> + Send + '_>> {
        Box::pin(async move {
            let (prefetch, restart) = plan(self.credential_storage, &values)?;
            self.runtime.set_prefetch_tracks(prefetch).await?;
            if restart {
                Err(ErrorCode::Unsupported)
            } else {
                Ok(())
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arinn_plugin_sdk::runtime::settings_from_json;
    use arinn_protocol::settings::validate_schema;

    #[test]
    fn prefetch_setting_defaults_to_five_and_rejects_out_of_range_or_malformed_values() {
        let setting = schema().remove(0);
        setting.validate().unwrap();
        assert_eq!(setting.value, "5");
        for value in [
            serde_json::json!(0),
            serde_json::json!(1),
            serde_json::json!(5),
        ] {
            let values = Map::from_iter([("prefetch_tracks".into(), value.clone())]);
            assert_eq!(count(&values).unwrap(), value.as_u64().unwrap() as usize);
        }
        for value in [
            serde_json::json!(-1),
            serde_json::json!(6),
            serde_json::json!(1.5),
            serde_json::json!("5"),
            Value::Null,
        ] {
            assert_eq!(
                count(&Map::from_iter([("prefetch_tracks".into(), value)])),
                Err(ErrorCode::InvalidArgument)
            );
        }
    }

    #[test]
    fn credential_storage_defaults_to_file_and_only_accepts_known_backends() {
        let schema = schema();
        validate_schema(&schema).unwrap();
        assert_eq!(
            credential_storage(&settings_from_json(&schema, "{}")),
            Ok(CredentialStorage::File)
        );
        for (configured, expected) in [
            ("file", CredentialStorage::File),
            ("secret-service", CredentialStorage::SecretService),
        ] {
            let stored = format!(r#"{{"credential_storage":"{configured}"}}"#);
            assert_eq!(
                credential_storage(&settings_from_json(&schema, &stored)),
                Ok(expected)
            );
        }
        for stored in [
            "not-json",
            r#"{"credential_storage":"arbitrary-backend"}"#,
            r#"{"credential_storage":true}"#,
        ] {
            assert_eq!(
                credential_storage(&settings_from_json(&schema, stored)),
                Ok(CredentialStorage::File)
            );
        }
        assert_eq!(
            credential_storage(&Map::new()),
            Err(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn a_storage_change_requires_restart_but_live_settings_still_apply() {
        let values = |storage: &str| {
            Map::from_iter([
                ("credential_storage".into(), json!(storage)),
                ("prefetch_tracks".into(), json!(3)),
            ])
        };
        assert_eq!(
            plan(CredentialStorage::File, &values("secret-service")),
            Ok((3, true))
        );
        assert_eq!(
            plan(CredentialStorage::SecretService, &values("secret-service")),
            Ok((3, false))
        );
        assert_eq!(
            plan(CredentialStorage::File, &values("invalid")),
            Err(ErrorCode::InvalidArgument)
        );
        assert_eq!(
            plan(
                CredentialStorage::File,
                &Map::from_iter([("credential_storage".into(), json!("file"))])
            ),
            Err(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn translated_settings_fit_the_schema() {
        let schema = schema();
        assert_eq!(translations().validate(&schema), Ok(()));
        for setting in schema {
            assert!(
                translations().lookup("ru_RU", &setting.id).title.is_some(),
                "{}",
                setting.id
            );
        }
    }
}
