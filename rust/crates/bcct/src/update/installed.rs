use std::path::PathBuf;

use serde_json::{Map, Value};

const ID_KEY: &str = "id";
const ENABLED_KEY: &str = "enabled";
const SCOPE_KEY: &str = "scope";
const PROJECT_PATH_KEY: &str = "projectPath";
pub(super) const USER_SCOPE: &str = "user";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    User,
    Other {
        name: String,
        folder: Option<PathBuf>,
    },
}

impl Scope {
    #[must_use]
    pub fn of(plugin: &Value) -> Self {
        match plugin.get(SCOPE_KEY).and_then(Value::as_str) {
            None | Some(USER_SCOPE) => Self::User,
            Some(name) => Self::Other {
                name: name.to_owned(),
                folder: plugin
                    .get(PROJECT_PATH_KEY)
                    .and_then(Value::as_str)
                    .map(PathBuf::from),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub enabled: bool,
    pub scope: Scope,
}

impl Installed {
    #[must_use]
    pub fn listed(id: &str, plugin: &Value) -> Self {
        Self {
            id: id.to_owned(),
            enabled: plugin.get(ENABLED_KEY).and_then(Value::as_bool) != Some(false),
            scope: Scope::of(plugin),
        }
    }

    #[must_use]
    pub fn recorded(plugin: &Value) -> Option<Self> {
        Some(Self {
            id: plugin.get(ID_KEY)?.as_str()?.to_owned(),
            enabled: plugin.get(ENABLED_KEY)?.as_bool()?,
            scope: Scope::User,
        })
    }

    #[must_use]
    pub fn record(&self) -> Value {
        Value::Object(Map::from_iter([
            (ID_KEY.to_owned(), Value::from(self.id.as_str())),
            (ENABLED_KEY.to_owned(), Value::from(self.enabled)),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn other(name: &str, folder: Option<&str>) -> Scope {
        Scope::Other {
            name: name.to_owned(),
            folder: folder.map(PathBuf::from),
        }
    }

    #[test]
    fn reads_any_scope_but_user_with_its_project_folder_when_listed() {
        assert_eq!(
            Scope::of(&json!({ "scope": "project", "projectPath": "/work/p" })),
            other("project", Some("/work/p"))
        );
        assert_eq!(
            Scope::of(&json!({ "scope": "local", "projectPath": "/work/l" })),
            other("local", Some("/work/l"))
        );
        assert_eq!(
            Scope::of(&json!({ "scope": "managed" })),
            other("managed", None)
        );
        assert_eq!(
            Scope::of(&json!({ "scope": "project", "projectPath": 1 })),
            other("project", None)
        );
    }

    #[test]
    fn reads_the_user_scope_when_it_says_so_or_says_nothing() {
        for plugin in [
            json!({}),
            json!({ "scope": "user", "projectPath": "/work/u" }),
            json!({ "scope": 1 }),
        ] {
            assert_eq!(Scope::of(&plugin), Scope::User, "{plugin}");
        }
    }

    #[test]
    fn records_a_plugin_by_its_id_and_state_and_reads_it_back_at_the_user_scope() {
        let user = Installed {
            id: "b@m".to_owned(),
            enabled: false,
            scope: Scope::User,
        };

        assert_eq!(user.record(), json!({ "id": "b@m", "enabled": false }));
        assert_eq!(Installed::recorded(&user.record()), Some(user));
        assert_eq!(
            Installed::recorded(
                &json!({ "id": "c@m", "enabled": true, "scope": "project", "projectPath": "/p" })
            ),
            Some(Installed {
                id: "c@m".to_owned(),
                enabled: true,
                scope: Scope::User,
            })
        );
        assert_eq!(Installed::recorded(&json!({ "enabled": true })), None);
        assert_eq!(Installed::recorded(&json!({ "id": "c@m" })), None);
    }

    #[test]
    fn lists_a_plugin_enabled_unless_it_says_false_with_its_scope() {
        let listed = |plugin: Value| Installed::listed("a@m", &plugin).enabled;

        assert!(listed(json!({})));
        assert!(listed(json!({ "enabled": true })));
        assert!(!listed(json!({ "enabled": false })));
        assert_eq!(
            Installed::listed("a@m", &json!({ "scope": "local", "projectPath": "/l" })).scope,
            other("local", Some("/l"))
        );
    }
}
