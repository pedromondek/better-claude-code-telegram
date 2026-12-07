use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::config::Switch;
use crate::files::{create_private_dir, read_json, write_private};
use crate::hook::millis;
use crate::js::stringify;
use crate::paths::PINGS_FOLDER;
use crate::session_start::OPTIONS_TOLD_KEY;
use crate::stop_failure::NOTICE_SUFFIX;
use crate::version_check::{QUEUED_KEY, TOLD_KEY, told_versions};

pub const NOTICES_FILE: &str = "notices.json";
pub const TELEGRAM_NOTICE_KIND: &str = "notice";
pub const NEW_OPTIONS_NOTICE: &str = "bcct-new-options";
pub const NEW_VERSION_NOTICE: &str = "bcct-new-version";

#[must_use]
pub fn read_state(app_dir: &Path) -> Map<String, Value> {
    match read_json(&app_dir.join(NOTICES_FILE)) {
        Some(Value::Object(state)) => state,
        _ => Map::new(),
    }
}

pub fn save_state(app_dir: &Path, patch: Map<String, Value>) -> io::Result<()> {
    let mut state = read_state(app_dir);

    state.extend(patch);
    create_private_dir(app_dir)?;
    write_private(
        &app_dir.join(NOTICES_FILE),
        stringify(&Value::Object(state)).as_bytes(),
    )
}

#[must_use]
pub fn notice_file(app_dir: &Path, name: &str) -> PathBuf {
    app_dir
        .join(PINGS_FOLDER)
        .join(format!("{name}{NOTICE_SUFFIX}"))
}

#[must_use]
pub fn queued_notice_of(switch: Switch) -> Option<&'static str> {
    match switch {
        Switch::NewOptions => Some(NEW_OPTIONS_NOTICE),
        Switch::NewVersionNotice => Some(NEW_VERSION_NOTICE),
        Switch::AutoUpdate | Switch::LinkPreviews => None,
    }
}

pub fn drop_queued(app_dir: &Path, name: &str) -> io::Result<()> {
    match std::fs::remove_file(notice_file(app_dir, name)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn untold(state: &mut Map<String, Value>, name: &str) {
    if name == NEW_OPTIONS_NOTICE {
        state.remove(OPTIONS_TOLD_KEY);
    } else if let Some(Value::String(queued)) = state.remove(QUEUED_KEY) {
        let told: Vec<String> = told_versions(state)
            .into_iter()
            .filter(|version| *version != queued)
            .collect();

        state.insert(TOLD_KEY.to_owned(), json!(told));
    }
}

pub fn forget_told(app_dir: &Path, name: &str) -> io::Result<()> {
    let before = read_state(app_dir);
    let mut state = before.clone();

    untold(&mut state, name);

    if state == before {
        return Ok(());
    }

    write_private(
        &app_dir.join(NOTICES_FILE),
        stringify(&Value::Object(state)).as_bytes(),
    )
}

pub fn send_to_telegram(app_dir: &Path, name: &str, text: &str, now: u64) -> io::Result<()> {
    let pings = app_dir.join(PINGS_FOLDER);
    let created = millis(now);
    let record = json!({
        "sessionId": "",
        "createdAt": created,
        "dueAt": created,
        "text": text,
        "instance": Value::Null,
        "kind": TELEGRAM_NOTICE_KIND,
    });

    create_private_dir(&pings)?;
    write_private(&notice_file(app_dir, name), stringify(&record).as_bytes())
}

#[must_use]
pub fn telegram_card(emoji: &str, title: &str, subject: &str, fields: &[String]) -> String {
    let mut lines = vec![format!("{emoji} **{title}** · {subject}")];

    lines.extend(fields.iter().cloned());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_notice_kind_the_channel_sends_as_written() {
        let channel = include_str!("../../../../plugins/telegram/extensions/waiting-ping.ts");

        assert_eq!(TELEGRAM_NOTICE_KIND, "notice");
        assert!(channel.contains(&format!(
            "export const NOTICE_KIND = \"{TELEGRAM_NOTICE_KIND}\";"
        )));
    }

    #[test]
    fn merges_the_saved_state_and_reads_a_missing_or_broken_one_as_empty() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("app");

        assert_eq!(read_state(&app), Map::new());

        save_state(&app, Map::from_iter([("a".to_owned(), json!(1))])).unwrap();
        save_state(&app, Map::from_iter([("b".to_owned(), json!("x"))])).unwrap();

        assert_eq!(Value::Object(read_state(&app)), json!({"a": 1, "b": "x"}));

        for text in ["{broken", "[1]", "null"] {
            std::fs::write(app.join(NOTICES_FILE), text).unwrap();
            assert_eq!(read_state(&app), Map::new(), "{text}");
        }
    }

    #[test]
    fn forgets_only_the_queued_version_and_the_options_told() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();

        forget_told(app, NEW_VERSION_NOTICE).unwrap();
        assert!(!app.join(NOTICES_FILE).exists());

        save_state(
            app,
            Map::from_iter([
                (TOLD_KEY.to_owned(), json!("0.2.0")),
                (QUEUED_KEY.to_owned(), json!("0.2.0")),
                (OPTIONS_TOLD_KEY.to_owned(), json!("0.1.0")),
            ]),
        )
        .unwrap();
        forget_told(app, NEW_VERSION_NOTICE).unwrap();

        assert_eq!(
            Value::Object(read_state(app)),
            json!({ TOLD_KEY: [], OPTIONS_TOLD_KEY: "0.1.0" })
        );

        forget_told(app, NEW_OPTIONS_NOTICE).unwrap();

        assert_eq!(Value::Object(read_state(app)), json!({ TOLD_KEY: [] }));
    }

    #[test]
    fn fails_to_save_the_state_when_the_app_folder_is_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("app");

        std::fs::write(&app, "").unwrap();

        assert!(save_state(&app, Map::new()).is_err());
        assert!(send_to_telegram(&app, NEW_VERSION_NOTICE, "x", 1).is_err());
    }

    #[test]
    fn writes_the_notice_the_channel_sends_right_away_in_the_pings_folder() {
        let folder = tempfile::tempdir().unwrap();

        send_to_telegram(folder.path(), NEW_OPTIONS_NOTICE, "⚙️ **x**", 1_700).unwrap();

        let file = folder.path().join("pings/bcct-new-options.notice.json");
        let record: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

        assert_eq!(
            record,
            json!({
                "sessionId": "",
                "createdAt": 1_700,
                "dueAt": 1_700,
                "text": "⚙️ **x**",
                "instance": null,
                "kind": "notice"
            })
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            assert_eq!(
                std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn names_the_queued_notice_of_each_notice_switch_only() {
        assert_eq!(
            queued_notice_of(Switch::NewOptions),
            Some("bcct-new-options")
        );
        assert_eq!(
            queued_notice_of(Switch::NewVersionNotice),
            Some("bcct-new-version")
        );
        assert_eq!(queued_notice_of(Switch::AutoUpdate), None);
        assert_eq!(queued_notice_of(Switch::LinkPreviews), None);
    }

    #[test]
    fn drops_a_queued_notice_and_takes_a_missing_one_as_dropped() {
        let folder = tempfile::tempdir().unwrap();

        send_to_telegram(folder.path(), NEW_VERSION_NOTICE, "x", 1).unwrap();
        drop_queued(folder.path(), NEW_VERSION_NOTICE).unwrap();

        assert!(
            !folder
                .path()
                .join("pings/bcct-new-version.notice.json")
                .exists()
        );
        assert!(drop_queued(folder.path(), NEW_VERSION_NOTICE).is_ok());
        assert!(drop_queued(folder.path(), NEW_OPTIONS_NOTICE).is_ok());
    }

    #[test]
    fn fails_to_drop_a_queued_notice_that_is_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let queued = notice_file(folder.path(), NEW_VERSION_NOTICE);

        std::fs::create_dir_all(&queued).unwrap();

        assert!(drop_queued(folder.path(), NEW_VERSION_NOTICE).is_err());
        assert!(queued.is_dir());
    }

    #[test]
    fn builds_the_card_with_the_title_in_bold_and_one_field_per_line() {
        assert_eq!(
            telegram_card("🆕", "New", "1.0.0", &["> a".to_owned(), "> b".to_owned()]),
            "🆕 **New** · 1.0.0\n> a\n> b"
        );
        assert_eq!(telegram_card("⚙️", "T", "s", &[]), "⚙️ **T** · s");
    }
}
