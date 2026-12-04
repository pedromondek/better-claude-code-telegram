use super::{Run, lists_marketplace, registered_source};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Registration {
    pub(super) source: Option<String>,
    listed: Option<bool>,
}

impl Registration {
    pub(super) fn of(text: &str) -> Self {
        Self {
            source: registered_source(text),
            listed: lists_marketplace(text),
        }
    }

    pub(super) fn follows(&self, source: &str) -> bool {
        self.source.as_deref() == Some(source)
    }

    pub(super) fn absent(&self) -> bool {
        self.listed == Some(false)
    }

    pub(super) fn holds_another(&self, source: &str) -> bool {
        self.listed == Some(true) && !self.follows(source)
    }
}

impl Run<'_, '_> {
    pub(super) fn registration(&self) -> Registration {
        Registration::of(&(self.world.claude)(&[
            "plugin",
            "marketplace",
            "list",
            "--json",
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const REPO: &str = "pedromondek/better-claude-code-telegram";
    const NAME: &str = "better-claude-code-telegram";

    fn listing(ours: Option<Value>) -> String {
        let mut list = vec![json!({ "name": "other", "source": "github", "repo": "o/x" })];

        list.extend(ours);

        Value::Array(list).to_string()
    }

    #[test]
    fn holds_another_only_for_ours_listed_from_another_source() {
        let stable = Registration::of(&listing(Some(
            json!({ "name": NAME, "source": "github", "repo": REPO, "ref": "stable" }),
        )));
        let local = Registration::of(&listing(Some(
            json!({ "name": NAME, "source": "directory", "path": "/dev/bcct" }),
        )));
        let absent = Registration::of(&listing(None));
        let unreadable = Registration::of("✘ Failed to load marketplaces");
        let unstable = format!("{REPO}#unstable");

        assert!(stable.holds_another(&unstable));
        assert!(!stable.holds_another(&format!("{REPO}#stable")));
        assert!(stable.follows(&format!("{REPO}#stable")));
        assert!(local.holds_another(&unstable));
        assert!(!local.absent());
        assert!(!absent.holds_another(&unstable));
        assert!(absent.absent());
        assert!(!unreadable.holds_another(&unstable));
        assert!(!unreadable.absent());
        assert_eq!(unreadable.source, None);
    }
}
