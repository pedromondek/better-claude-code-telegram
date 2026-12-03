use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use semver::Version;
use serde_json::{Map, Value, json};

use crate::config::{
    Switch, UPDATE_MODE_KEY, UpdateMode, read_auto_update, read_config, read_locale, read_switch,
    read_update_mode,
};
use crate::hook::{HOOK_COMMAND, now_ms};
use crate::install::MARKETPLACE_REPO;
use crate::locale::Locale;
use crate::messages::{Messages, messages_for};
use crate::notices::{
    NEW_VERSION_NOTICE, drop_queued, forget_told, notice_file, read_state, save_state,
    send_to_telegram, telegram_card,
};
use crate::package::{NPM_PACKAGE, REPOSITORY_URL};
use crate::paths::Paths;
use crate::stop_failure::{NEXT_EMOJI, QUOTE_PREFIX, REASON_EMOJI, field};
use crate::update::{Getter, UPDATE_COMMAND, http_get, npm_root_of, parse_dist_tags, root_of};

pub const VERSION_CHECK_MODE: &str = "version-check";
pub const GITHUB_API_ROOT_ENV: &str = "BETTER_CC_TELEGRAM_GITHUB_API_ROOT";
pub const CHECK_INTERVAL_MS: u64 = 24 * 60 * 60 * 1000;
pub const NEW_VERSION_EMOJI: &str = "🆕";
pub const RELEASE_EMOJI: &str = "🔗";
pub const CHECKED_AT_KEY: &str = "versionCheckedAt";
pub const NEWEST_KEY: &str = "newestVersion";
pub const TOLD_KEY: &str = "versionTold";
pub const QUEUED_KEY: &str = "versionQueued";

const GITHUB_API_ROOT: &str = "https://api.github.com";
const SUMMARY_HEADINGS: [(Locale, &str); 2] = [
    (Locale::EnUs, "### 📋 Summary"),
    (Locale::PtBr, "### 📋 Resumo"),
];
const PORTUGUESE_LABEL: &str = "🇧🇷 Português";
const HEADING_PREFIX: &str = "### ";
const BULLET_PREFIX: &str = "- ";
const SUMMARY_BULLET: &str = "•";
const HTTP_OK: u16 = 200;
const VERSION_KEY: &str = "version";

#[must_use]
pub fn due(state: &Map<String, Value>, now: u64) -> bool {
    state
        .get(CHECKED_AT_KEY)
        .and_then(Value::as_u64)
        .is_none_or(|at| now < at || now - at >= CHECK_INTERVAL_MS)
}

pub fn start_if_due(
    app_dir: &Path,
    config: &Map<String, Value>,
    now: u64,
    spawn: &dyn Fn(),
) -> bool {
    if !read_switch(config, Switch::NewVersionNotice) || !due(&read_state(app_dir), now) {
        return false;
    }

    let claimed = save_state(
        app_dir,
        Map::from_iter([(CHECKED_AT_KEY.to_owned(), json!(now))]),
    );

    if claimed.is_err() {
        return false;
    }

    spawn();

    true
}

#[must_use]
pub fn is_newer(newest: &str, running: &str) -> bool {
    match (Version::parse(newest), Version::parse(running)) {
        (Ok(newest), Ok(running)) => newest > running,
        _ => false,
    }
}

#[must_use]
pub fn summary_of(body: &str, locale: Locale) -> Vec<String> {
    let text = body.replace("\r\n", "\n");
    let marker = format!("<summary>{PORTUGUESE_LABEL}</summary>");
    let (english, portuguese) = text.split_once(&marker).unwrap_or((&text, ""));
    let part = match locale {
        Locale::EnUs => english,
        Locale::PtBr => portuguese,
    };
    let heading = SUMMARY_HEADINGS
        .iter()
        .find(|(language, _)| *language == locale)
        .map_or("", |(_, heading)| heading);

    part.lines()
        .skip_while(|line| line.trim() != heading)
        .skip(1)
        .take_while(|line| !line.starts_with(HEADING_PREFIX))
        .filter_map(|line| line.strip_prefix(BULLET_PREFIX))
        .map(|bullet| bullet.trim().to_owned())
        .collect()
}

#[must_use]
pub fn release_url(version: &str) -> String {
    format!("{REPOSITORY_URL}/releases/tag/v{version}")
}

#[must_use]
pub fn new_version_text(
    version: &str,
    summary: &[String],
    auto_update: bool,
    messages: &Messages,
) -> String {
    let texts = &messages.notices;
    let mut fields = Vec::new();

    if !summary.is_empty() {
        fields.push(format!(
            "{QUOTE_PREFIX}{REASON_EMOJI} **{}:**",
            texts.version_summary_label
        ));
        fields.extend(
            summary
                .iter()
                .map(|bullet| format!("{QUOTE_PREFIX}{SUMMARY_BULLET} {bullet}")),
        );
    }

    fields.push(field(
        RELEASE_EMOJI,
        texts.version_release_label,
        &release_url(version),
    ));

    let how = if auto_update {
        texts.version_update_automatic.to_owned()
    } else {
        format!("`{UPDATE_COMMAND}`")
    };

    fields.push(field(NEXT_EMOJI, texts.version_update_label, &how));

    telegram_card(NEW_VERSION_EMOJI, texts.version_title, version, &fields)
}

#[must_use]
pub fn cached_newest(app_dir: &Path, mode: UpdateMode) -> Option<String> {
    let state = read_state(app_dir);
    let newest = state.get(NEWEST_KEY)?;

    (newest.get(UPDATE_MODE_KEY).and_then(Value::as_str) == Some(mode.key()))
        .then(|| newest.get(VERSION_KEY).and_then(Value::as_str))
        .flatten()
        .map(str::to_owned)
}

pub struct Check<'a> {
    pub app_dir: &'a Path,
    pub running: &'a str,
    pub get: Getter<'a>,
    pub npm_root: &'a str,
    pub api_root: &'a str,
    pub now: u64,
}

impl std::fmt::Debug for Check<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Check")
            .field("app_dir", &self.app_dir)
            .field("running", &self.running)
            .field("npm_root", &self.npm_root)
            .field("api_root", &self.api_root)
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

fn fetched(check: &Check<'_>, url: &str) -> Result<Vec<u8>, String> {
    match (check.get)(url)? {
        (HTTP_OK, body) => Ok(body),
        (status, _) => Err(format!("HTTP {status}")),
    }
}

fn release_summary(check: &Check<'_>, version: &str, locale: Locale) -> Vec<String> {
    let url = format!(
        "{}/repos/{MARKETPLACE_REPO}/releases/tags/v{version}",
        check.api_root
    );

    fetched(check, &url)
        .ok()
        .and_then(|body| serde_json::from_slice::<Value>(&body).ok())
        .and_then(|release| {
            release
                .get("body")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .map(|body| summary_of(&body, locale))
        .unwrap_or_default()
}

#[must_use]
pub fn told_versions(state: &Map<String, Value>) -> Vec<String> {
    match state.get(TOLD_KEY) {
        Some(Value::String(version)) => vec![version.clone()],
        Some(Value::Array(versions)) => versions
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn saved(result: io::Result<()>) -> Result<(), String> {
    result.map_err(|error| error.kind().to_string())
}

pub fn check(check: &Check<'_>) -> Result<Option<String>, String> {
    let config = read_config(check.app_dir);

    if !read_switch(&config, Switch::NewVersionNotice) {
        return Ok(None);
    }

    let mode = read_update_mode(&config);
    let url = format!("{}/-/package/{NPM_PACKAGE}/dist-tags", check.npm_root);
    let newest = parse_dist_tags(&fetched(check, &url)?)
        .ok_or_else(|| "bad dist-tags".to_owned())?
        .followed_by(mode)
        .map(str::to_owned);
    let Some(newest) = newest else {
        return Ok(None);
    };

    let mut patch = Map::from_iter([(
        NEWEST_KEY.to_owned(),
        json!({ UPDATE_MODE_KEY: mode.key(), VERSION_KEY: newest }),
    )]);
    let state = read_state(check.app_dir);
    let undelivered = state
        .get(QUEUED_KEY)
        .and_then(Value::as_str)
        .filter(|_| notice_file(check.app_dir, NEW_VERSION_NOTICE).exists());
    let told = told_versions(&state);
    let mut kept: Vec<String> = told
        .iter()
        .filter(|version| is_newer(version, check.running))
        .cloned()
        .collect();
    let tells = is_newer(&newest, check.running) && !told.contains(&newest);

    if tells {
        kept.retain(|version| Some(version.as_str()) != undelivered);
        let locale = read_locale(&config);
        let summary = release_summary(check, &newest, locale);
        let text = new_version_text(
            &newest,
            &summary,
            read_auto_update(&config),
            messages_for(locale),
        );

        saved(send_to_telegram(
            check.app_dir,
            NEW_VERSION_NOTICE,
            &text,
            check.now,
        ))?;
        kept.push(newest.clone());
        patch.insert(QUEUED_KEY.to_owned(), json!(newest));
    }

    if tells || kept.len() != told.len() {
        patch.insert(TOLD_KEY.to_owned(), json!(kept));
    }

    saved(save_state(check.app_dir, patch))?;

    if tells && !read_switch(&read_config(check.app_dir), Switch::NewVersionNotice) {
        saved(drop_queued(check.app_dir, NEW_VERSION_NOTICE))?;
        saved(forget_told(check.app_dir, NEW_VERSION_NOTICE))?;

        return Ok(None);
    }

    Ok(tells.then_some(newest))
}

pub fn run_process() {
    let var = |name: &str| std::env::var_os(name);
    let paths = Paths::from_process();
    let npm_root = npm_root_of(&var);
    let api_root = github_api_root(&var);

    let _checked = check(&Check {
        app_dir: &paths.app_dir,
        running: env!("CARGO_PKG_VERSION"),
        get: &http_get,
        npm_root: &npm_root,
        api_root: &api_root,
        now: now_ms(),
    });
}

#[must_use]
pub fn github_api_root(var: &dyn Fn(&str) -> Option<OsString>) -> String {
    root_of(var, GITHUB_API_ROOT_ENV, GITHUB_API_ROOT)
}

#[must_use]
pub fn detached(program: &Path) -> Command {
    let mut command = Command::new(program);

    command
        .args([HOOK_COMMAND, VERSION_CHECK_MODE])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        command.process_group(0);
    }

    #[cfg(windows)]
    crate::windows::detach(&mut command);

    command
}

pub fn spawn_process() {
    if let Ok(program) = std::env::current_exe() {
        let _started = detached(&program).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::{EN_US, PT_BR};
    use std::cell::{Cell, RefCell};

    const NOTES: &str = "<!-- opening @x: https://x/y.mp4 -->\n\n> [!NOTE]\n> 🐛 fix\n\n<details><summary>🇺🇸 English</summary>\n\n### 📋 Summary\n\n- **Faster**: less memory.\r\n- Update with `bcct update`.\n\n### 🧩 Plugin and binary\n\n- 🐛 **Memory.** Detail.\n\n</details>\n\n<details><summary>🇧🇷 Português</summary>\n\n### 📋 Resumo\n\n- **Mais rápido**: menos memória.\n\n</details>\n";

    fn config(app: &Path, value: &Value) {
        std::fs::create_dir_all(app).unwrap();
        std::fs::write(app.join(crate::paths::CONFIG_FILE), value.to_string()).unwrap();
    }

    fn state(app: &Path) -> Value {
        Value::Object(read_state(app))
    }

    struct Server {
        tags: Result<(u16, Vec<u8>), String>,
        release: Result<(u16, Vec<u8>), String>,
        asked: RefCell<Vec<String>>,
    }

    impl Server {
        fn new(tags: &str) -> Self {
            Self {
                tags: Ok((200, tags.as_bytes().to_vec())),
                release: Ok((200, json!({ "body": NOTES }).to_string().into_bytes())),
                asked: RefCell::new(Vec::new()),
            }
        }

        fn get(&self, url: &str) -> Result<(u16, Vec<u8>), String> {
            self.asked.borrow_mut().push(url.to_owned());

            if url.contains("/dist-tags") {
                self.tags.clone()
            } else {
                self.release.clone()
            }
        }

        fn run(&self, app: &Path, running: &str) -> Result<Option<String>, String> {
            let get = |url: &str| self.get(url);

            check(&Check {
                app_dir: app,
                running,
                get: &get,
                npm_root: "http://npm",
                api_root: "http://api",
                now: 5_000,
            })
        }
    }

    fn notice(app: &Path) -> Option<Value> {
        std::fs::read_to_string(app.join("pings/bcct-new-version.notice.json"))
            .ok()
            .map(|text| serde_json::from_str(&text).unwrap())
    }

    #[test]
    fn checks_again_only_a_day_after_the_last_check() {
        let at = |value: Value| Map::from_iter([(CHECKED_AT_KEY.to_owned(), value)]);

        assert!(due(&Map::new(), 0));
        assert!(due(&at(json!(1_000)), 1_000 + CHECK_INTERVAL_MS));
        assert!(!due(&at(json!(1_000)), 999 + CHECK_INTERVAL_MS));
        assert!(!due(&at(json!(1_000)), 1_000));
        assert!(due(&at(json!(9_000)), 1_000));
        assert!(due(&at(json!("1000")), 1_000));
        assert_eq!(CHECK_INTERVAL_MS, 86_400_000);
    }

    #[test]
    fn claims_the_check_before_starting_it_and_only_when_due_and_on() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let started = Cell::new(0);
        let spawn = || started.set(started.get() + 1);

        assert!(start_if_due(app, &Map::new(), 10, &spawn));
        assert_eq!(state(app), json!({ "versionCheckedAt": 10 }));
        assert!(!start_if_due(app, &Map::new(), 20, &spawn));
        assert!(start_if_due(
            app,
            &Map::new(),
            10 + CHECK_INTERVAL_MS,
            &spawn
        ));

        let off = serde_json::from_value(json!({"newVersionNotice": false})).unwrap();

        assert!(!start_if_due(app, &off, 30 * CHECK_INTERVAL_MS, &spawn));
        assert_eq!(started.get(), 2);
    }

    #[test]
    fn starts_nothing_when_the_claim_cannot_be_saved() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("app");
        let started = Cell::new(0);
        let spawn = || started.set(started.get() + 1);

        std::fs::write(&app, "").unwrap();

        assert!(!start_if_due(&app, &Map::new(), 10, &spawn));
        assert_eq!(started.get(), 0);

        spawn();

        assert_eq!(started.get(), 1);
    }

    #[test]
    fn compares_versions_by_semver_and_never_a_broken_one() {
        assert!(is_newer("0.2.0", "0.1.1"));
        assert!(is_newer("0.2.0", "0.2.0-rc.1"));
        assert!(is_newer("0.2.0-beta.2", "0.2.0-beta.1"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("x", "0.1.0"));
        assert!(!is_newer("0.2.0", "x"));
    }

    #[test]
    fn reads_the_summary_of_the_notes_in_each_language() {
        assert_eq!(
            summary_of(NOTES, Locale::EnUs),
            ["**Faster**: less memory.", "Update with `bcct update`."]
        );
        assert_eq!(
            summary_of(NOTES, Locale::PtBr),
            ["**Mais rápido**: menos memória."]
        );
        assert_eq!(
            summary_of("no summary here", Locale::EnUs),
            Vec::<String>::new()
        );
        assert_eq!(
            summary_of("### 📋 Resumo\n- a", Locale::PtBr),
            Vec::<String>::new()
        );
        assert_eq!(
            summary_of("### 📋 Summary\n- last\n</details>", Locale::EnUs),
            ["last"]
        );
    }

    #[test]
    fn reads_the_summary_where_the_release_notes_put_it() {
        let announce = include_str!("../../../../scripts/release-announce.mjs");
        let languages = include_str!("../../../../scripts/patch-notes.constants.mjs");

        for (locale, heading) in SUMMARY_HEADINGS {
            assert!(
                announce.contains(&format!("\"{}\": \"{heading}\"", locale.as_str())),
                "{heading}"
            );
        }

        assert!(languages.contains(&format!("portuguese: \"{PORTUGUESE_LABEL}\"")));
    }

    #[test]
    fn builds_the_telegram_notice_of_each_case_the_channel_renders() {
        let cases: Vec<Value> = serde_json::from_str(include_str!(
            "../../../../plugins/telegram/extensions/__tests__/fixtures/notices.json"
        ))
        .unwrap();
        let versions: Vec<&Value> = cases
            .iter()
            .filter(|case| case["kind"] == "new-version")
            .collect();

        assert_eq!(versions.len(), 5);

        for case in versions {
            let summary: Vec<String> = case["summary"]
                .as_array()
                .unwrap()
                .iter()
                .map(|bullet| bullet.as_str().unwrap().to_owned())
                .collect();
            let locale = Locale::parse(case["language"].as_str().unwrap()).unwrap();
            let built = new_version_text(
                case["version"].as_str().unwrap(),
                &summary,
                case["autoUpdate"].as_bool().unwrap(),
                messages_for(locale),
            );
            let name = &case["name"];

            assert_eq!(built, case["text"].as_str().unwrap(), "{name}");
        }
    }

    #[test]
    fn tells_a_newer_stable_once_with_the_summary_in_the_language_of_the_config() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let server = Server::new(r#"{"latest": "0.2.0", "beta": "0.3.0-beta.1"}"#);

        config(app, &json!({"language": "pt-br", "autoUpdate": false}));

        assert_eq!(server.run(app, "0.1.1"), Ok(Some("0.2.0".to_owned())));
        assert_eq!(
            notice(app).unwrap()["text"],
            new_version_text(
                "0.2.0",
                &["**Mais rápido**: menos memória.".to_owned()],
                false,
                &PT_BR
            )
        );
        assert_eq!(notice(app).unwrap()["kind"], "notice");
        assert_eq!(
            server.asked.borrow().as_slice(),
            [
                "http://npm/-/package/@pedromondek/better-claude-code-telegram/dist-tags",
                "http://api/repos/pedromondek/better-claude-code-telegram/releases/tags/v0.2.0"
            ]
        );
        assert_eq!(
            state(app),
            json!({
                "newestVersion": {"updateMode": "stable", "version": "0.2.0"},
                "versionTold": ["0.2.0"],
                "versionQueued": "0.2.0"
            })
        );

        std::fs::remove_dir_all(app.join("pings")).unwrap();

        assert_eq!(server.run(app, "0.1.1"), Ok(None));
        assert_eq!(notice(app), None);
        assert_eq!(
            cached_newest(app, UpdateMode::Stable).as_deref(),
            Some("0.2.0")
        );
        assert_eq!(cached_newest(app, UpdateMode::Unstable), None);
    }

    fn switched_during_the_fetch(app: &Path, on: bool) -> Result<Option<String>, String> {
        let server = Server::new(r#"{"latest": "0.2.0"}"#);
        let get = |url: &str| {
            if url.contains("/dist-tags") {
                config(app, &json!({ "newVersionNotice": on }));
            }

            server.get(url)
        };

        config(app, &json!({}));
        check(&Check {
            app_dir: app,
            running: "0.1.0",
            get: &get,
            npm_root: "http://npm",
            api_root: "http://api",
            now: 5_000,
        })
    }

    #[test]
    fn drops_the_notice_of_a_check_turned_off_while_it_fetched_the_versions() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();

        assert_eq!(switched_during_the_fetch(app, false), Ok(None));
        assert_eq!(notice(app), None);
        assert_eq!(state(app)[TOLD_KEY], json!([]));
        assert_eq!(state(app).get(QUEUED_KEY), None);
    }

    #[test]
    fn queues_the_notice_of_a_check_left_on_while_it_fetched_the_versions() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();

        assert_eq!(
            switched_during_the_fetch(app, true),
            Ok(Some("0.2.0".to_owned()))
        );
        assert!(notice(app).is_some());
        assert_eq!(state(app)[TOLD_KEY], json!(["0.2.0"]));
        assert_eq!(state(app)[QUEUED_KEY], json!("0.2.0"));
    }

    #[test]
    fn tells_the_newest_of_any_stage_in_the_unstable_mode() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let server = Server::new(r#"{"latest": "0.2.0", "beta": "0.3.0-beta.1"}"#);

        config(app, &json!({"updateMode": "unstable"}));

        assert_eq!(
            server.run(app, "0.2.0"),
            Ok(Some("0.3.0-beta.1".to_owned()))
        );
        assert_eq!(
            notice(app).unwrap()["text"],
            new_version_text("0.3.0-beta.1", &[], true, &EN_US)
                .replace("· 0.3.0-beta.1\n", "· 0.3.0-beta.1\n> 📋 **Summary:**\n> • **Faster**: less memory.\n> • Update with `bcct update`.\n")
        );
        assert_eq!(
            cached_newest(app, UpdateMode::Unstable).as_deref(),
            Some("0.3.0-beta.1")
        );
    }

    #[test]
    fn tells_each_version_once_across_a_switch_of_the_update_mode() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let tags = r#"{"latest": "0.2.0", "beta": "0.3.0-beta.1"}"#;

        config(app, &json!({}));
        assert_eq!(
            Server::new(tags).run(app, "0.1.1"),
            Ok(Some("0.2.0".to_owned()))
        );

        std::fs::remove_dir_all(app.join("pings")).unwrap();
        config(app, &json!({"updateMode": "unstable"}));
        assert_eq!(
            Server::new(tags).run(app, "0.1.1"),
            Ok(Some("0.3.0-beta.1".to_owned()))
        );

        std::fs::remove_dir_all(app.join("pings")).unwrap();
        config(app, &json!({}));
        assert_eq!(Server::new(tags).run(app, "0.1.1"), Ok(None));
        assert_eq!(notice(app), None);
        assert_eq!(state(app)[TOLD_KEY], json!(["0.2.0", "0.3.0-beta.1"]));

        assert_eq!(
            Server::new(r#"{"latest": "0.2.1"}"#).run(app, "0.2.0"),
            Ok(Some("0.2.1".to_owned()))
        );
        assert_eq!(state(app)[TOLD_KEY], json!(["0.3.0-beta.1", "0.2.1"]));

        assert_eq!(
            Server::new(r#"{"latest": "0.2.1"}"#).run(app, "0.3.0"),
            Ok(None)
        );
        assert_eq!(state(app)[TOLD_KEY], json!([]));
    }

    #[test]
    fn tells_again_a_version_whose_notice_another_one_replaced_before_delivery() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let tags = r#"{"latest": "0.2.0", "beta": "0.3.0-beta.1"}"#;

        config(app, &json!({}));
        assert_eq!(
            Server::new(tags).run(app, "0.1.1"),
            Ok(Some("0.2.0".to_owned()))
        );

        config(app, &json!({"updateMode": "unstable"}));
        assert_eq!(
            Server::new(tags).run(app, "0.1.1"),
            Ok(Some("0.3.0-beta.1".to_owned()))
        );
        assert_eq!(state(app)["versionTold"], json!(["0.3.0-beta.1"]));

        config(app, &json!({}));
        assert_eq!(
            Server::new(tags).run(app, "0.1.1"),
            Ok(Some("0.2.0".to_owned()))
        );
        assert_eq!(
            notice(app).unwrap()["text"],
            new_version_text(
                "0.2.0",
                &[
                    "**Faster**: less memory.".to_owned(),
                    "Update with `bcct update`.".to_owned()
                ],
                true,
                &EN_US
            )
        );
        assert_eq!(state(app)["versionTold"], json!(["0.2.0"]));
        assert_eq!(state(app)["versionQueued"], json!("0.2.0"));
    }

    #[test]
    fn reads_a_single_told_version_and_ignores_a_broken_list() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let server = Server::new(r#"{"latest": "0.2.0"}"#);

        save_state(app, Map::from_iter([(TOLD_KEY.to_owned(), json!("0.2.0"))])).unwrap();
        assert_eq!(server.run(app, "0.1.1"), Ok(None));
        assert_eq!(state(app)[TOLD_KEY], json!("0.2.0"));

        for told in [json!(7), json!([7, "0.1.0"])] {
            save_state(app, Map::from_iter([(TOLD_KEY.to_owned(), told.clone())])).unwrap();
            let _removed = std::fs::remove_dir_all(app.join("pings"));

            assert_eq!(
                server.run(app, "0.1.1"),
                Ok(Some("0.2.0".to_owned())),
                "{told}"
            );
            assert_eq!(state(app)[TOLD_KEY], json!(["0.2.0"]), "{told}");
        }
    }

    #[test]
    fn tells_without_the_summary_when_the_release_cannot_be_read() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();

        for release in [
            Err("timed out".to_owned()),
            Ok((403, Vec::new())),
            Ok((200, b"{broken".to_vec())),
            Ok((200, b"{\"body\":1}".to_vec())),
        ] {
            let mut server = Server::new(r#"{"latest": "1.0.0"}"#);
            server.release = release;

            let _removed = std::fs::remove_file(app.join(crate::notices::NOTICES_FILE));

            assert_eq!(server.run(app, "0.9.0"), Ok(Some("1.0.0".to_owned())));
            assert_eq!(
                notice(app).unwrap()["text"],
                "🆕 **New version of bcct** · 1.0.0\n> 🔗 **Release:** https://github.com/pedromondek/better-claude-code-telegram/releases/tag/v1.0.0\n> 👉 **Update:** on its own at the next start of Claude Code"
            );
        }
    }

    #[test]
    fn tells_nothing_when_up_to_date_off_or_without_a_version_of_the_mode() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();

        assert_eq!(
            Server::new(r#"{"latest": "0.1.1"}"#).run(app, "0.1.1"),
            Ok(None)
        );
        assert_eq!(
            Server::new(r#"{"latest": "0.1.0"}"#).run(app, "0.2.0-alpha.1"),
            Ok(None)
        );
        assert_eq!(
            Server::new(r#"{"beta": "0.3.0-beta.1"}"#).run(app, "0.1.0"),
            Ok(None)
        );
        assert_eq!(notice(app), None);

        let server = Server::new(r#"{"latest": "9.0.0"}"#);

        config(app, &json!({"newVersionNotice": false}));

        assert_eq!(server.run(app, "0.1.0"), Ok(None));
        assert!(server.asked.borrow().is_empty());
        assert_eq!(notice(app), None);
    }

    #[test]
    fn fails_on_a_registry_that_does_not_answer_the_tags() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let mut server = Server::new("{}");

        server.tags = Err("connection failed".to_owned());
        assert_eq!(
            server.run(app, "0.1.0"),
            Err("connection failed".to_owned())
        );

        server.tags = Ok((404, Vec::new()));
        assert_eq!(server.run(app, "0.1.0"), Err("HTTP 404".to_owned()));

        server.tags = Ok((200, b"[]".to_vec()));
        assert_eq!(server.run(app, "0.1.0"), Err("bad dist-tags".to_owned()));
        assert_eq!(state(app), json!({}));
    }

    #[test]
    fn fails_when_the_state_or_the_notice_cannot_be_saved() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("app");
        let server = Server::new(r#"{"latest": "1.0.0"}"#);

        std::fs::write(&app, "").unwrap();
        assert!(server.run(&app, "0.1.0").is_err());
        assert!(server.run(&app, "2.0.0").is_err());

        let app = folder.path().join("other");

        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("pings"), "").unwrap();
        assert!(server.run(&app, "0.1.0").is_err());
        assert_eq!(state(&app), json!({}));
    }

    #[test]
    fn shows_the_plain_fields_of_the_check() {
        let get = |_: &str| Err(String::new());
        let check = Check {
            app_dir: Path::new("/app"),
            running: "0.1.0",
            get: &get,
            npm_root: "http://npm",
            api_root: "http://api",
            now: 7,
        };

        assert_eq!(
            format!("{check:?}"),
            "Check { app_dir: \"/app\", running: \"0.1.0\", npm_root: \"http://npm\", api_root: \"http://api\", now: 7, .. }"
        );
        assert_eq!((check.get)("http://npm"), Err(String::new()));
    }

    #[test]
    fn reads_the_api_root_from_the_environment_or_github() {
        let var = |name: &str| (name == GITHUB_API_ROOT_ENV).then(|| OsString::from("http://x/"));

        assert_eq!(github_api_root(&var), "http://x");
        assert_eq!(github_api_root(&|_| None), "https://api.github.com");
    }

    #[test]
    fn runs_the_program_with_the_hook_version_check_arguments() {
        let command = detached(Path::new("/bin/bcct"));

        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["hook", "version-check"]
        );
        assert_eq!(command.get_program(), "/bin/bcct");
    }

    #[cfg(unix)]
    const DETACHED_DRIVE: &str = "BCCT_DETACHED_DRIVE";

    #[cfg(unix)]
    #[test]
    #[ignore = "started by the test that checks the detached check"]
    fn detached_check_driver() {
        use std::os::unix::fs::PermissionsExt;

        let folder = std::path::PathBuf::from(std::env::var(DETACHED_DRIVE).unwrap());
        let program = folder.join("bcct");
        let seen = folder.join("seen");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\nexec 3> '{}'\nps -o pgid= -p $$ >&3\nfor fd in 0 1 2; do\n  if [ /dev/fd/$fd -ef /dev/null ]; then echo null >&3; else echo open >&3; fi\ndone\n",
                seen.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut child = detached(&program).spawn().unwrap();
        std::fs::write(folder.join("pid"), child.id().to_string()).unwrap();

        assert!(child.wait().unwrap().success());
    }

    #[cfg(unix)]
    #[test]
    fn starts_the_check_in_its_own_process_group_with_no_input_or_output() {
        let folder = tempfile::tempdir().unwrap();

        let driver = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "version_check::tests::detached_check_driver",
                "--exact",
                "--ignored",
                "--test-threads",
                "1",
            ])
            .env(DETACHED_DRIVE, folder.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap();

        assert!(driver.status.success());
        let pid = std::fs::read_to_string(folder.path().join("pid")).unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.path().join("seen"))
                .unwrap()
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>(),
            [pid.as_str(), "null", "null", "null"]
        );
    }
}
