use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::installed::Installed;
use crate::config::AUTO_UPDATE_KEY;
use crate::files::{FileFailure, create_private_dir, read_json, write_private};
use crate::js::stringify;

const SWITCH_FILE: &str = "update-switch.json";
const SOURCE_KEY: &str = "source";
const PLUGINS_KEY: &str = "plugins";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingSwitch {
    pub(super) source: String,
    pub(super) auto_update: bool,
    pub(super) plugins: Vec<Installed>,
}

impl PendingSwitch {
    pub(super) fn read(app_dir: &Path) -> Option<Self> {
        let record = read_json(&switch_record_file(app_dir))?;
        let plugins = record
            .get(PLUGINS_KEY)?
            .as_array()?
            .iter()
            .map(Installed::recorded)
            .collect::<Option<Vec<_>>>()?;

        Some(Self {
            source: record.get(SOURCE_KEY)?.as_str()?.to_owned(),
            auto_update: record.get(AUTO_UPDATE_KEY)?.as_bool()?,
            plugins,
        })
    }

    pub(super) fn save(&self, app_dir: &Path) -> Result<(), FileFailure> {
        let file = switch_record_file(app_dir);
        let record = Value::Object(Map::from_iter([
            (SOURCE_KEY.to_owned(), Value::from(self.source.as_str())),
            (AUTO_UPDATE_KEY.to_owned(), Value::from(self.auto_update)),
            (
                PLUGINS_KEY.to_owned(),
                self.plugins.iter().map(Installed::record).collect(),
            ),
        ]));

        create_private_dir(app_dir)
            .and_then(|()| write_private(&file, stringify(&record).as_bytes()))
            .map_err(|_| FileFailure::NotSaved(file))
    }

    pub(super) fn clear(app_dir: &Path) {
        let _cleared = fs::remove_file(switch_record_file(app_dir));
    }

    pub(super) fn unfinished(&self, listed: &[Installed], auto_update: Option<bool>) -> bool {
        auto_update != Some(self.auto_update)
            || self.plugins.iter().any(|plugin| !listed.contains(plugin))
    }
}

#[must_use]
pub fn switch_record_file(app_dir: &Path) -> PathBuf {
    app_dir.join(SWITCH_FILE)
}

pub fn keep_switch_auto_update(app_dir: &Path, on: bool) -> Result<(), FileFailure> {
    match PendingSwitch::read(app_dir) {
        Some(pending) if pending.auto_update != on => PendingSwitch {
            auto_update: on,
            ..pending
        }
        .save(app_dir),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::installed::Scope;
    use serde_json::json;

    fn pending(auto_update: bool) -> PendingSwitch {
        PendingSwitch {
            source: "o/r#stable".to_owned(),
            auto_update,
            plugins: vec![
                Installed {
                    id: "a@m".to_owned(),
                    enabled: true,
                    scope: Scope::User,
                },
                Installed {
                    id: "b@m".to_owned(),
                    enabled: false,
                    scope: Scope::User,
                },
            ],
        }
    }

    #[test]
    fn saves_the_switch_and_reads_it_back() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("app");

        pending(true).save(&app).unwrap();

        assert_eq!(PendingSwitch::read(&app), Some(pending(true)));

        PendingSwitch::clear(&app);

        assert_eq!(PendingSwitch::read(&app), None);
    }

    #[test]
    fn fails_with_not_saved_when_the_record_is_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let file = switch_record_file(folder.path());

        fs::create_dir_all(&file).unwrap();

        assert!(matches!(
            pending(true).save(folder.path()),
            Err(FileFailure::NotSaved(path)) if path == file
        ));
    }

    #[test]
    fn rewrites_only_the_auto_update_of_a_record_that_differs() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let file = switch_record_file(app);
        let spaced = format!(
            "{}\n",
            serde_json::to_string_pretty(&json!({
                "source": "o/r#stable",
                "autoUpdate": true,
                "plugins": [{ "id": "a@m", "enabled": true }]
            }))
            .unwrap()
        );

        fs::write(&file, &spaced).unwrap();
        keep_switch_auto_update(app, true).unwrap();

        assert_eq!(fs::read_to_string(&file).unwrap(), spaced);

        keep_switch_auto_update(app, false).unwrap();

        assert_eq!(
            PendingSwitch::read(app),
            Some(PendingSwitch {
                source: "o/r#stable".to_owned(),
                auto_update: false,
                plugins: vec![Installed {
                    id: "a@m".to_owned(),
                    enabled: true,
                    scope: Scope::User,
                }],
            })
        );
    }

    #[test]
    fn leaves_a_missing_or_broken_record_alone() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let file = switch_record_file(app);

        assert_eq!(keep_switch_auto_update(app, false), Ok(()));
        assert!(!file.exists());

        fs::write(&file, "{broken").unwrap();

        assert_eq!(keep_switch_auto_update(app, false), Ok(()));
        assert_eq!(fs::read_to_string(&file).unwrap(), "{broken");
    }

    #[test]
    fn tells_a_switch_unfinished_by_a_missing_plugin_or_another_auto_update() {
        let switch = pending(true);
        let listed = switch.plugins.clone();

        assert!(!switch.unfinished(&listed, Some(true)));
        assert!(switch.unfinished(&listed, Some(false)));
        assert!(switch.unfinished(&listed, None));
        assert!(switch.unfinished(&listed[..1], Some(true)));
    }
}
