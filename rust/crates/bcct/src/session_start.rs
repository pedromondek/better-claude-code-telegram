use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

use serde_json::{Map, Value, json};

use crate::config::{Switch, read_config, read_switch};
use crate::hook::millis_of;
use crate::js::stringify;
use crate::launcher_update::{LauncherUpdate, read_launcher_update};
use crate::messages::{Messages, messages_for};
use crate::notices::{NEW_OPTIONS_NOTICE, read_state, save_state, send_to_telegram};
use crate::paths::Paths;
use crate::setup::setup_locale;
use crate::setup_options::Pending;
use crate::update::UPDATE_COMMAND;
use crate::version_check::{spawn_process, start_if_due};

pub const PLUGIN_DIR_ENV: &str = "BETTER_CC_TELEGRAM_PLUGIN_DIR";
pub const OPTIONS_TOLD_KEY: &str = "optionsTold";

const MANIFEST: &str = ".claude-plugin/plugin.json";
const EVENT: &str = "SessionStart";
const NOTICE_SEPARATOR: &str = "\n";

#[must_use]
pub fn plugin_version(plugin_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(plugin_dir.join(MANIFEST)).ok()?;
    let manifest: Value = serde_json::from_str(&text).ok()?;

    manifest
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub message: String,
    pub context: String,
}

#[must_use]
pub fn version_notice(
    plugin: &str,
    binary: &str,
    update: &LauncherUpdate,
    messages: &Messages,
) -> Option<Notice> {
    if plugin == binary {
        return None;
    }

    let texts = &messages.notices;

    match update {
        LauncherUpdate::Done(version) if version == plugin => None,
        LauncherUpdate::Running(version) if version == plugin => Some(Notice {
            message: (texts.binary_updating)(plugin, binary),
            context: (texts.binary_updating_context)(plugin, binary),
        }),
        LauncherUpdate::Retrying { version, reason } if version == plugin => {
            let reason = reason.text(messages);

            Some(Notice {
                message: (texts.binary_retrying)(plugin, binary, &reason),
                context: (texts.binary_retrying_context)(plugin, binary, &reason),
            })
        }
        LauncherUpdate::Failed { version, reason } if version == plugin => {
            let reason = reason.text(messages);

            Some(Notice {
                message: (texts.binary_update_failed)(plugin, binary, &reason),
                context: (texts.binary_update_failed_context)(plugin, binary, &reason),
            })
        }
        _ => Some(Notice {
            message: (messages.session_start_notice)(plugin, binary),
            context: format!(
                "better-claude-code-telegram: plugin {plugin}, binary {binary}. Tell the user and recommend running '{UPDATE_COMMAND}'."
            ),
        }),
    }
}

#[must_use]
pub fn render(notices: &[Notice]) -> Option<String> {
    if notices.is_empty() {
        return None;
    }

    let joined = |pick: fn(&Notice) -> &str| {
        notices
            .iter()
            .map(pick)
            .collect::<Vec<_>>()
            .join(NOTICE_SEPARATOR)
    };
    let output = json!({
        "systemMessage": joined(|notice| &notice.message),
        "hookSpecificOutput": {
            "hookEventName": EVENT,
            "additionalContext": joined(|notice| &notice.context),
        },
    });

    Some(stringify(&output))
}

#[must_use]
pub fn pending_notice(
    app_dir: &Path,
    binary: &str,
    config: &Map<String, Value>,
    messages: &Messages,
    now: u64,
) -> Option<Notice> {
    let told = read_state(app_dir)
        .get(OPTIONS_TOLD_KEY)
        .and_then(Value::as_str)
        .map(str::to_owned);

    if !read_switch(config, Switch::NewOptions) || told.as_deref() == Some(binary) {
        return None;
    }

    let pending = Pending::of(config);
    let queued = pending.as_ref().map_or(Ok(()), |pending| {
        send_to_telegram(
            app_dir,
            NEW_OPTIONS_NOTICE,
            &pending.telegram(binary, messages),
            now,
        )
    });

    if queued.is_ok() {
        let _marked = save_state(
            app_dir,
            Map::from_iter([(OPTIONS_TOLD_KEY.to_owned(), json!(binary))]),
        );
    }

    let pending = pending?;

    Some(Notice {
        message: pending.terminal(binary, messages),
        context: pending.context(binary, messages),
    })
}

pub struct Start<'a> {
    pub var: &'a dyn Fn(&str) -> Option<OsString>,
    pub app_dir: &'a Path,
    pub binary: &'a str,
    pub now: SystemTime,
    pub spawn_check: &'a dyn Fn(),
}

impl std::fmt::Debug for Start<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Start")
            .field("app_dir", &self.app_dir)
            .field("binary", &self.binary)
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

pub fn run(start: &Start<'_>, stdout: &mut dyn Write) {
    let config = read_config(start.app_dir);
    let messages = messages_for(setup_locale(start.app_dir, start.var));
    let now = millis_of(start.now);
    let mut notices = Vec::new();

    if let Some(plugin) =
        (start.var)(PLUGIN_DIR_ENV).and_then(|dir| plugin_version(Path::new(&dir)))
    {
        let update = read_launcher_update(start.app_dir, start.now);

        notices.extend(version_notice(&plugin, start.binary, &update, messages));
    }

    notices.extend(pending_notice(
        start.app_dir,
        start.binary,
        &config,
        messages,
        now,
    ));

    start_if_due(start.app_dir, &config, now, start.spawn_check);

    if let Some(output) = render(&notices) {
        let _written = stdout
            .write_all(output.as_bytes())
            .and_then(|()| stdout.flush());
    }
}

pub fn run_process(stdout: &mut dyn Write) {
    let paths = Paths::from_process();

    run(
        &Start {
            var: &|name| std::env::var_os(name),
            app_dir: &paths.app_dir,
            binary: env!("CARGO_PKG_VERSION"),
            now: SystemTime::now(),
            spawn_check: &spawn_process,
        },
        stdout,
    );
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;
    use crate::launcher_update::Reason;
    use crate::messages::{EN_US, PT_BR};

    const PLUGIN_LAUNCHER: &str = include_str!("../../../../plugins/telegram-hooks/scripts/bcct");

    #[test]
    fn writes_the_updating_message_like_the_plugin_launcher_for_an_old_binary() {
        let running = LauncherUpdate::Running("$plugin".to_owned());
        let template = render(&[Notice {
            message: "%s".to_owned(),
            context: "%s".to_owned(),
        }])
        .unwrap();

        for messages in [&EN_US, &PT_BR] {
            let notice = version_notice("$plugin", "$active", &running, messages).unwrap();

            assert!(PLUGIN_LAUNCHER.contains(&format!("message=\"{}\"\n", notice.message)));
            assert!(PLUGIN_LAUNCHER.contains(&format!("context=\"{}\"\n", notice.context)));
        }
        assert!(PLUGIN_LAUNCHER.contains(&format!(
            "printf '{template}\\n' \"$message\" \"$context\"\n"
        )));
    }

    #[test]
    fn says_the_binary_is_being_updated_to_the_plugin_version_in_the_background() {
        let running = LauncherUpdate::Running("0.2.0".to_owned());

        assert_eq!(
            version_notice("0.2.0", "0.1.1", &running, &EN_US),
            Some(Notice {
                message: "bcct: the plugin is on 0.2.0 and the binary on 0.1.1; the binary is being updated to 0.2.0 in the background and applies from the next session.".to_owned(),
                context: "better-claude-code-telegram: plugin 0.2.0, binary 0.1.1; the binary is being updated to 0.2.0 in the background. Tell the user it applies from the next session, with nothing to run.".to_owned(),
            })
        );
        assert_eq!(
            version_notice("0.2.0", "0.1.1", &running, &PT_BR)
                .unwrap()
                .message,
            "bcct: o plugin está na 0.2.0 e o binário na 0.1.1; o binário está sendo atualizado para a 0.2.0 em segundo plano e vale a partir da próxima sessão."
        );
    }

    #[test]
    fn says_why_the_update_failed_and_when_it_tries_again() {
        let failed = LauncherUpdate::Failed {
            version: "0.2.0".to_owned(),
            reason: Reason::Download,
        };

        assert_eq!(
            version_notice("0.2.0", "0.1.1", &failed, &EN_US),
            Some(Notice {
                message: "bcct: the plugin is on 0.2.0 and the binary on 0.1.1. The update of the binary to 0.2.0 failed: the download from the GitHub Release failed (offline?). It tries again at the next session start or in an hour; or run 'bcct update'.".to_owned(),
                context: "better-claude-code-telegram: plugin 0.2.0, binary 0.1.1; the automatic update of the binary to 0.2.0 failed: the download from the GitHub Release failed (offline?). It tries again at the next session start or in an hour. Tell the user and recommend running 'bcct update'.".to_owned(),
            })
        );
        assert_eq!(
            version_notice(
                "0.2.0",
                "0.1.1",
                &LauncherUpdate::Failed {
                    version: "0.2.0".to_owned(),
                    reason: Reason::Interrupted
                },
                &PT_BR
            )
            .unwrap()
            .message,
            "bcct: o plugin está na 0.2.0 e o binário na 0.1.1. A atualização do binário para a 0.2.0 falhou: parou antes de terminar. Tenta de novo no próximo início de sessão ou em uma hora; ou rode 'bcct update'."
        );
    }

    #[test]
    fn says_why_the_last_update_failed_while_it_is_tried_again() {
        let retrying = |reason: Reason| LauncherUpdate::Retrying {
            version: "0.2.0".to_owned(),
            reason,
        };

        assert_eq!(
            version_notice("0.2.0", "0.1.1", &retrying(Reason::Download), &EN_US),
            Some(Notice {
                message: "bcct: the plugin is on 0.2.0 and the binary on 0.1.1. The last update of the binary to 0.2.0 failed: the download from the GitHub Release failed (offline?). It is being tried again now in the background and applies from the next session.".to_owned(),
                context: "better-claude-code-telegram: plugin 0.2.0, binary 0.1.1; the last automatic update of the binary to 0.2.0 failed: the download from the GitHub Release failed (offline?), and it is being tried again now in the background. Tell the user it applies from the next session, with nothing to run; if it fails again, recommend running 'bcct update'.".to_owned(),
            })
        );
        assert_eq!(
            version_notice("0.2.0", "0.1.1", &retrying(Reason::Hash), &PT_BR),
            Some(Notice {
                message: "bcct: o plugin está na 0.2.0 e o binário na 0.1.1. A última atualização do binário para a 0.2.0 falhou: o binário baixado não confere com o hash. Ela está sendo tentada de novo agora em segundo plano e vale a partir da próxima sessão.".to_owned(),
                context: "better-claude-code-telegram: plugin 0.2.0, binário 0.1.1; a última atualização automática do binário para a 0.2.0 falhou: o binário baixado não confere com o hash, e ela está sendo tentada de novo agora em segundo plano. Avise o usuário que vale a partir da próxima sessão, sem nada a rodar; se falhar de novo, recomende rodar 'bcct update'.".to_owned(),
            })
        );
    }

    #[test]
    fn keeps_the_plain_notice_for_another_version_or_no_update_and_none_once_done() {
        let plain = Notice {
            message: "bcct: the plugin is on 0.2.0 and the binary on 0.1.1. Run 'bcct update'."
                .to_owned(),
            context: "better-claude-code-telegram: plugin 0.2.0, binary 0.1.1. Tell the user and recommend running 'bcct update'.".to_owned(),
        };

        for update in [
            LauncherUpdate::None,
            LauncherUpdate::Unreadable("x".into()),
            LauncherUpdate::Running("0.1.9".to_owned()),
            LauncherUpdate::Retrying {
                version: "0.1.9".to_owned(),
                reason: Reason::Download,
            },
            LauncherUpdate::Done("0.1.9".to_owned()),
            LauncherUpdate::Failed {
                version: "0.1.9".to_owned(),
                reason: Reason::Hash,
            },
            LauncherUpdate::Kept {
                version: "0.2.0".to_owned(),
            },
        ] {
            assert_eq!(
                version_notice("0.2.0", "0.1.1", &update, &EN_US),
                Some(plain.clone()),
                "{update:?}"
            );
        }

        assert_eq!(
            version_notice(
                "0.2.0",
                "0.1.1",
                &LauncherUpdate::Done("0.2.0".to_owned()),
                &EN_US
            ),
            None
        );
        assert_eq!(
            version_notice(
                "0.2.0",
                "0.2.0",
                &LauncherUpdate::Running("0.2.0".to_owned()),
                &EN_US
            ),
            None
        );
    }

    #[test]
    fn joins_every_notice_in_one_output_line_by_line() {
        let notice = |text: &str| Notice {
            message: format!("m {text}"),
            context: format!("c {text}"),
        };

        assert_eq!(render(&[]), None);
        assert_eq!(
            serde_json::from_str::<Value>(&render(&[notice("a"), notice("b")]).unwrap()).unwrap(),
            json!({
                "systemMessage": "m a\nm b",
                "hookSpecificOutput": {
                    "hookEventName": "SessionStart",
                    "additionalContext": "c a\nc b"
                }
            })
        );
    }

    #[test]
    fn shows_the_plain_fields_of_the_start() {
        let start = Start {
            var: &|_| None,
            app_dir: Path::new("/app"),
            binary: "0.2.0",
            now: UNIX_EPOCH,
            spawn_check: &|| {},
        };

        assert!(
            format!("{start:?}").starts_with("Start { app_dir: \"/app\", binary: \"0.2.0\", now: "),
            "{start:?}"
        );
        assert_eq!((start.var)("HOME"), None);
        (start.spawn_check)();
    }
}
