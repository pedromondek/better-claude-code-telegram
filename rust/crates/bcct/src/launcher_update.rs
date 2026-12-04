use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::files::read_json;
use crate::messages::Messages;
use crate::self_install::BIN_FOLDER;

pub const UPDATE_RECORD_FILE: &str = "update.json";
pub const UPDATE_LOCK_FOLDER: &str = "update.lock";
pub const LOCK_OWNER_FILE: &str = "owner";
pub const LOCK_STALE_MINUTES: u64 = 10;

const SECONDS_PER_MINUTE: u64 = 60;
const TAKEOVER_INFIX: &str = ".takeover.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Platform,
    Checksum,
    Downloader,
    Download,
    Sha256Tool,
    Hash,
    SelfInstall,
    Interrupted,
    Unknown(String),
}

impl Reason {
    pub const CODES: [(&'static str, Self); 7] = [
        ("platform", Self::Platform),
        ("checksum", Self::Checksum),
        ("downloader", Self::Downloader),
        ("download", Self::Download),
        ("sha256-tool", Self::Sha256Tool),
        ("hash", Self::Hash),
        ("self-install", Self::SelfInstall),
    ];

    #[must_use]
    pub fn parse(code: &str) -> Self {
        Self::CODES
            .into_iter()
            .find(|(known, _)| *known == code)
            .map_or_else(|| Self::Unknown(code.to_owned()), |(_, reason)| reason)
    }

    #[must_use]
    pub fn text(&self, messages: &Messages) -> String {
        let reasons = &messages.notices.reasons;

        match self {
            Self::Platform => reasons.platform.to_owned(),
            Self::Checksum => reasons.checksum.to_owned(),
            Self::Downloader => reasons.downloader.to_owned(),
            Self::Download => reasons.download.to_owned(),
            Self::Sha256Tool => reasons.sha256_tool.to_owned(),
            Self::Hash => reasons.hash.to_owned(),
            Self::SelfInstall => reasons.self_install.to_owned(),
            Self::Interrupted => reasons.interrupted.to_owned(),
            Self::Unknown(code) => (reasons.unknown)(code),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherUpdate {
    None,
    Unreadable(PathBuf),
    Running(String),
    Retrying { version: String, reason: Reason },
    Done(String),
    Kept { version: String },
    Failed { version: String, reason: Reason },
}

impl LauncherUpdate {
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Running(version)
            | Self::Done(version)
            | Self::Retrying { version, .. }
            | Self::Kept { version }
            | Self::Failed { version, .. } => Some(version),
            Self::None | Self::Unreadable(_) => None,
        }
    }
}

pub(crate) fn lock_alive(lock: &Path, now: SystemTime) -> bool {
    let stale = Duration::from_secs(LOCK_STALE_MINUTES * SECONDS_PER_MINUTE);

    fs::metadata(lock)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| now.duration_since(modified).unwrap_or_default() < stale)
}

pub(crate) fn takeover_guards(lock: &Path, now: SystemTime) -> [PathBuf; 2] {
    let window = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
        / (LOCK_STALE_MINUTES * SECONDS_PER_MINUTE);

    [window, window.saturating_sub(1)].map(|window| {
        let mut guard = lock.as_os_str().to_owned();

        guard.push(format!("{TAKEOVER_INFIX}{window}"));
        PathBuf::from(guard)
    })
}

#[must_use]
pub fn read_launcher_update(app_dir: &Path, now: SystemTime) -> LauncherUpdate {
    let store = app_dir.join(BIN_FOLDER);
    let record = store.join(UPDATE_RECORD_FILE);

    if !record.exists() {
        return LauncherUpdate::None;
    }

    let saved = read_json(&record);
    let field = |name: &str| {
        saved
            .as_ref()
            .and_then(|saved| saved.get(name))
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let Some(version) = field("version") else {
        return LauncherUpdate::Unreadable(record);
    };

    match field("state").as_deref() {
        Some("running") if lock_alive(&store.join(UPDATE_LOCK_FOLDER), now) => {
            match field("reason") {
                Some(code) => LauncherUpdate::Retrying {
                    version,
                    reason: Reason::parse(&code),
                },
                None => LauncherUpdate::Running(version),
            }
        }
        Some("running") => LauncherUpdate::Failed {
            version,
            reason: Reason::Interrupted,
        },
        Some("done") => LauncherUpdate::Done(version),
        Some("kept") => LauncherUpdate::Kept { version },
        Some("failed") => LauncherUpdate::Failed {
            version,
            reason: Reason::parse(&field("reason").unwrap_or_default()),
        },
        _ => LauncherUpdate::Unreadable(record),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::{EN_US, PT_BR};
    use crate::self_install::KEPT_EXIT;

    const LAUNCHER: &str = include_str!("../../../../plugins/telegram-hooks/scripts/bcct");

    fn world() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join(BIN_FOLDER);

        fs::create_dir_all(&store).unwrap();

        (folder, store)
    }

    fn read(folder: &tempfile::TempDir, now: SystemTime) -> LauncherUpdate {
        read_launcher_update(folder.path(), now)
    }

    #[test]
    fn reads_the_files_and_the_reasons_the_launcher_writes() {
        assert!(LAUNCHER.contains("lock=\"$store/update.lock\""));
        assert!(LAUNCHER.contains("record=\"$store/update.json\""));
        assert!(LAUNCHER.contains(&format!("LOCK_STALE_MINUTES={LOCK_STALE_MINUTES}\n")));

        for (code, _) in Reason::CODES {
            assert!(
                LAUNCHER.contains(&format!("save \"$version\" failed {code}\n")),
                "{code}"
            );
        }

        assert_eq!(UPDATE_RECORD_FILE, "update.json");
        assert_eq!(UPDATE_LOCK_FOLDER, "update.lock");
    }

    #[test]
    fn names_the_takeover_guards_of_the_window_and_the_one_before_like_the_launcher() {
        let lock = Path::new("/store/update.lock");
        let at = |seconds: u64| takeover_guards(lock, UNIX_EPOCH + Duration::from_secs(seconds));

        assert!(LAUNCHER.contains(&format!(
            "window=$(($(date +%s) / (LOCK_STALE_MINUTES * {SECONDS_PER_MINUTE})))\n"
        )));
        assert!(LAUNCHER.contains(&format!("guard=\"$lock{TAKEOVER_INFIX}$window\"\n")));
        assert!(LAUNCHER.contains(&format!(
            "prior_guard=\"$lock{TAKEOVER_INFIX}$((window - 1))\"\n"
        )));
        assert_eq!(TAKEOVER_INFIX, ".takeover.");
        assert_eq!(
            at(1234 * 600 + 599),
            [
                PathBuf::from("/store/update.lock.takeover.1234"),
                PathBuf::from("/store/update.lock.takeover.1233")
            ]
        );
        assert_eq!(
            at(1235 * 600),
            [
                PathBuf::from("/store/update.lock.takeover.1235"),
                PathBuf::from("/store/update.lock.takeover.1234")
            ]
        );
    }

    #[test]
    fn matches_the_owner_file_and_the_kept_exit_of_the_launcher() {
        assert!(LAUNCHER.contains(&format!(">\"$lock/{LOCK_OWNER_FILE}\"\n")));
        assert!(LAUNCHER.contains(&format!("<\"$lock/{LOCK_OWNER_FILE}\";")));
        assert!(LAUNCHER.contains(&format!("\nKEPT_EXIT={KEPT_EXIT}\n")));
        assert!(LAUNCHER.contains("save \"$version\" kept\n"));
        assert_eq!(LOCK_OWNER_FILE, "owner");
        assert_eq!(KEPT_EXIT, 3);
    }

    #[test]
    fn reads_the_install_that_kept_the_active_version_as_kept() {
        let (folder, store) = world();

        fs::write(
            store.join(UPDATE_RECORD_FILE),
            r#"{"version":"0.2.0","state":"kept","time":1}"#,
        )
        .unwrap();

        let kept = read(&folder, SystemTime::now());

        assert_eq!(
            kept,
            LauncherUpdate::Kept {
                version: "0.2.0".to_owned()
            }
        );
        assert_eq!(kept.version(), Some("0.2.0"));
    }

    #[test]
    fn reads_no_update_without_the_record() {
        let (folder, _) = world();

        assert_eq!(read(&folder, SystemTime::now()), LauncherUpdate::None);
        assert_eq!(LauncherUpdate::None.version(), None);
    }

    #[test]
    fn reads_the_update_done_and_the_one_that_failed_with_its_reason() {
        let (folder, store) = world();
        let record = store.join(UPDATE_RECORD_FILE);

        fs::write(&record, r#"{"version":"0.2.0","state":"done","time":1}"#).unwrap();
        assert_eq!(
            read(&folder, SystemTime::now()),
            LauncherUpdate::Done("0.2.0".to_owned())
        );

        fs::write(
            &record,
            r#"{"version":"0.2.0","state":"failed","reason":"sha256-tool","time":1}"#,
        )
        .unwrap();
        assert_eq!(
            read(&folder, SystemTime::now()),
            LauncherUpdate::Failed {
                version: "0.2.0".to_owned(),
                reason: Reason::Sha256Tool
            }
        );

        fs::write(&record, r#"{"version":"0.2.0","state":"failed","time":1}"#).unwrap();
        assert_eq!(
            read(&folder, SystemTime::now()),
            LauncherUpdate::Failed {
                version: "0.2.0".to_owned(),
                reason: Reason::Unknown(String::new())
            }
        );
    }

    #[test]
    fn reads_a_running_update_by_the_age_of_its_lock() {
        let (folder, store) = world();
        let now = SystemTime::now();
        let lock = store.join(UPDATE_LOCK_FOLDER);

        fs::write(
            store.join(UPDATE_RECORD_FILE),
            r#"{"version":"0.3.0-beta.1","state":"running","time":1}"#,
        )
        .unwrap();

        let died = LauncherUpdate::Failed {
            version: "0.3.0-beta.1".to_owned(),
            reason: Reason::Interrupted,
        };

        assert_eq!(read(&folder, now), died);

        fs::create_dir(&lock).unwrap();

        assert_eq!(
            read(&folder, now),
            LauncherUpdate::Running("0.3.0-beta.1".to_owned())
        );
        assert_eq!(
            read(&folder, now + Duration::from_mins(9)),
            LauncherUpdate::Running("0.3.0-beta.1".to_owned())
        );
        assert_eq!(read(&folder, now + Duration::from_secs(10 * 60 + 1)), died);
        assert_eq!(
            read(&folder, SystemTime::UNIX_EPOCH),
            LauncherUpdate::Running("0.3.0-beta.1".to_owned())
        );
        assert_eq!(died.version(), Some("0.3.0-beta.1"));
        assert_eq!(read(&folder, now).version(), Some("0.3.0-beta.1"));
        assert_eq!(
            LauncherUpdate::Done("0.3.0".to_owned()).version(),
            Some("0.3.0")
        );
    }

    #[test]
    fn reads_the_update_as_interrupted_when_its_lock_turns_ten_minutes_old() {
        let (folder, store) = world();
        let lock = store.join(UPDATE_LOCK_FOLDER);

        fs::write(
            store.join(UPDATE_RECORD_FILE),
            r#"{"version":"0.3.0","state":"running","time":1}"#,
        )
        .unwrap();
        fs::create_dir(&lock).unwrap();

        let locked_at = fs::metadata(&lock).unwrap().modified().unwrap();
        let ten_minutes = Duration::from_mins(10);

        assert_eq!(
            read(&folder, locked_at + ten_minutes - Duration::from_millis(1)),
            LauncherUpdate::Running("0.3.0".to_owned())
        );
        assert_eq!(
            read(&folder, locked_at + ten_minutes),
            LauncherUpdate::Failed {
                version: "0.3.0".to_owned(),
                reason: Reason::Interrupted
            }
        );
    }

    #[test]
    fn reads_a_running_update_with_the_reason_of_the_last_try_as_a_retry() {
        let (folder, store) = world();
        let now = SystemTime::now();

        fs::write(
            store.join(UPDATE_RECORD_FILE),
            r#"{"version":"0.3.0","state":"running","reason":"download","time":1}"#,
        )
        .unwrap();

        assert_eq!(
            read(&folder, now),
            LauncherUpdate::Failed {
                version: "0.3.0".to_owned(),
                reason: Reason::Interrupted
            }
        );

        fs::create_dir(store.join(UPDATE_LOCK_FOLDER)).unwrap();

        let retrying = read(&folder, now);

        assert_eq!(
            retrying,
            LauncherUpdate::Retrying {
                version: "0.3.0".to_owned(),
                reason: Reason::Download
            }
        );
        assert_eq!(retrying.version(), Some("0.3.0"));

        fs::write(
            store.join(UPDATE_RECORD_FILE),
            r#"{"version":"0.3.0","state":"running","reason":"","time":1}"#,
        )
        .unwrap();

        assert_eq!(
            read(&folder, now),
            LauncherUpdate::Running("0.3.0".to_owned())
        );
    }

    #[test]
    fn reads_a_record_without_version_or_state_as_unreadable() {
        let (folder, store) = world();
        let record = store.join(UPDATE_RECORD_FILE);

        for text in [
            "{broken",
            r#"{"state":"done"}"#,
            r#"{"version":"","state":"done"}"#,
            r#"{"version":"0.2.0","state":"paused"}"#,
            r#"{"version":"0.2.0"}"#,
            r#"{"version":2,"state":"done"}"#,
        ] {
            fs::write(&record, text).unwrap();

            let read = read(&folder, SystemTime::now());

            assert_eq!(read, LauncherUpdate::Unreadable(record.clone()), "{text}");
            assert_eq!(read.version(), None, "{text}");
        }
    }

    #[test]
    fn tells_each_reason_in_both_languages() {
        let texts: Vec<(String, String)> = [
            "platform",
            "checksum",
            "downloader",
            "download",
            "sha256-tool",
            "hash",
            "self-install",
            "x-1",
        ]
        .into_iter()
        .map(Reason::parse)
        .chain([Reason::Interrupted])
        .map(|reason| (reason.text(&EN_US), reason.text(&PT_BR)))
        .collect();

        assert_eq!(
            texts,
            [
                (
                    "this system or processor has no bcct binary",
                    "este sistema ou processador não tem binário do bcct"
                ),
                (
                    "the checksums.txt of the plugin has no hash for this binary",
                    "o checksums.txt do plugin não tem o hash deste binário"
                ),
                (
                    "neither curl nor wget is installed",
                    "nem o curl nem o wget estão instalados"
                ),
                (
                    "the download from the GitHub Release failed (offline?)",
                    "o download da Release do GitHub falhou (sem internet?)"
                ),
                (
                    "no tool to compute the SHA-256 (sha256sum, shasum or openssl)",
                    "não há sha256sum, shasum nem openssl para conferir o hash"
                ),
                (
                    "the downloaded binary does not match its hash",
                    "o binário baixado não confere com o hash"
                ),
                (
                    "the new binary could not be installed",
                    "não deu para instalar o binário novo"
                ),
                ("an unknown error (x-1)", "um erro desconhecido (x-1)"),
                ("it stopped before finishing", "parou antes de terminar"),
            ]
            .map(|(en, pt)| (en.to_owned(), pt.to_owned()))
        );
    }
}
