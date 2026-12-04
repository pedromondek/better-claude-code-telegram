#![cfg(unix)]
#![cfg(test)]

mod support;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use assert_cmd::cargo::cargo_bin_cmd;
use bcct::config::UpdateMode;
use bcct::locale::Locale;
use bcct::messages::messages_for;
use bcct::prompt::{FakePrompter, Reply};
use bcct::self_install::{Channel, Origin, Store};
use bcct::update::{
    Getter, HeldLock, Installed, Newest, Request, Scope, Screen, Wanted, World, asset_name,
    failure_line, followed_source, hash_from_checksums, http_download, http_get, lists_marketplace,
    newer_installed, npm_platform, parse_dist_tags, parse_plugins, parse_request, planned_mode,
    platform, quietly, reason_of, registered_marketplace, registered_source, run_holding,
    shown_source,
};

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::sandbox;

const NPM: &str = "https://npm.test";
const RELEASES: &str = "https://releases.test";
const DIST_TAGS: &str =
    "https://npm.test/-/package/@pedromondek/better-claude-code-telegram/dist-tags";
const PACKAGE_URL: &str = "https://npm.test/@pedromondek/better-claude-code-telegram/";
const HOOKS: &str = "telegram-hooks@better-claude-code-telegram";
const CHANNEL: &str = "telegram@better-claude-code-telegram";
const BCCT: &str = "bcct@better-claude-code-telegram";
const UNREADABLE: &str =
    "Failed to load marketplace configuration: JSON Parse error: Unexpected identifier \"x\"";

fn hash_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, byte| {
            write!(out, "{byte:02x}").unwrap();
            out
        })
}

fn binary_answering(version: &str) -> Vec<u8> {
    format!("#!/bin/sh\necho 'bcct {version}'\n").into_bytes()
}

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

struct Fake {
    root: PathBuf,
    app: PathBuf,
    settings: PathBuf,
    registered: RefCell<Option<String>>,
    plugins_before: Value,
    plugins_after: RefCell<Option<Value>>,
    updated: RefCell<Vec<String>>,
    removed: RefCell<bool>,
    disabled: RefCell<Vec<String>>,
    marketplaces_error: Option<&'static str>,
    calls: RefCell<Vec<String>>,
    failing_call: Option<String>,
    responses: HashMap<String, Result<(u16, Vec<u8>), String>>,
    assets: HashMap<String, Result<(u16, Vec<u8>), String>>,
    has_git: bool,
    has_claude: bool,
    lock_versions_after_download: bool,
    lock_owner_during_download: Option<&'static str>,
    lock_owner_seen: RefCell<Option<String>>,
    signal_during_download: Option<i32>,
    held: HeldLock,
    pending: String,
    pending_asked: RefCell<u32>,
}

struct Outcome {
    code: u8,
    out: String,
    err: String,
    calls: Vec<String>,
    prompts: Vec<String>,
}

fn plugin_list(version: &str, path: &Path, disabled: &[&str]) -> Value {
    Value::Array(
        [CHANNEL, HOOKS, BCCT, "other@elsewhere"]
            .iter()
            .map(|id| {
                json!({
                    "id": id,
                    "version": version,
                    "enabled": !disabled.contains(id),
                    "installPath": path.join(version).display().to_string(),
                })
            })
            .collect(),
    )
}

fn plugin_named<'call>(call: &'call str, prefix: &str) -> Option<&'call str> {
    call.strip_prefix(prefix)?.split(' ').next()
}

impl Fake {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            app: root.join("app"),
            settings: root.join("settings.json"),
            registered: RefCell::new(Some(format!("{REPO}#stable"))),
            plugins_before: Value::Null,
            plugins_after: RefCell::new(None),
            updated: RefCell::new(Vec::new()),
            removed: RefCell::new(false),
            disabled: RefCell::new(Vec::new()),
            marketplaces_error: None,
            calls: RefCell::new(Vec::new()),
            failing_call: None,
            responses: HashMap::new(),
            assets: HashMap::new(),
            has_git: true,
            has_claude: true,
            lock_versions_after_download: false,
            lock_owner_during_download: None,
            lock_owner_seen: RefCell::new(None),
            signal_during_download: None,
            held: HeldLock::default(),
            pending: String::new(),
            pending_asked: RefCell::new(0),
        }
    }

    fn active(&self, version: &str) {
        let path = self.root.join(format!("installed-{version}"));
        let bytes = binary_answering(version);
        fs::write(&path, &bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        Store::new(&self.app)
            .install(&path, &hash_of(&bytes), Origin::Npm)
            .unwrap();
    }

    fn mode(self, mode: &str) -> Self {
        fs::create_dir_all(&self.app).unwrap();
        fs::write(
            self.app.join("better-cc-telegram.json"),
            json!({ "updateMode": mode }).to_string(),
        )
        .unwrap();
        self
    }

    fn registered(self, source: Option<&str>) -> Self {
        *self.registered.borrow_mut() = source.map(str::to_owned);
        self
    }

    fn marketplace_list(&self) -> String {
        let listed = self.registered.borrow().as_ref().map(|source| {
            source.split_once('#').map_or_else(
                || json!({ "name": NAME, "source": "directory", "path": source }),
                |(repo, reference)| {
                    json!({ "name": NAME, "source": "github", "repo": repo, "ref": reference })
                },
            )
        });

        Value::Array(
            [json!({ "name": "other", "source": "github", "repo": "o/x" })]
                .into_iter()
                .chain(listed)
                .collect(),
        )
        .to_string()
    }

    fn config(&self) -> Value {
        fs::read_to_string(self.app.join("better-cc-telegram.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null)
    }

    fn settings_value(&self) -> Value {
        fs::read_to_string(&self.settings)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| json!({}))
    }

    fn declare(&self, source: Option<&str>) {
        if fs::read_to_string(&self.settings)
            .is_ok_and(|text| serde_json::from_str::<Value>(&text).is_err())
        {
            return;
        }

        let mut settings = self.settings_value();
        let Some(marketplaces) = settings
            .as_object_mut()
            .unwrap()
            .entry("extraKnownMarketplaces")
            .or_insert_with(|| json!({}))
            .as_object_mut()
        else {
            return;
        };

        match source.and_then(|source| source.split_once('#')) {
            Some((repo, reference)) => {
                let entry = marketplaces
                    .entry(NAME)
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .unwrap();

                entry.insert(
                    "source".to_owned(),
                    json!({ "source": "github", "repo": repo, "ref": reference }),
                );
            }
            None => {
                marketplaces.remove(NAME);
            }
        }

        fs::write(&self.settings, settings.to_string()).unwrap();
    }

    fn tags(mut self, tags: &Value) -> Self {
        self.responses.insert(
            DIST_TAGS.to_owned(),
            Ok((200, tags.to_string().into_bytes())),
        );
        self
    }

    fn plugins(mut self, before: &str, after: Option<&str>, disabled: &[&str]) -> Self {
        let cache = self.root.join("cache");
        self.plugins_before = plugin_list(before, &cache, disabled);
        *self.plugins_after.borrow_mut() = after.map(|after| plugin_list(after, &cache, disabled));
        *self.disabled.borrow_mut() = disabled.iter().map(|id| (*id).to_owned()).collect();
        self
    }

    fn release(mut self, version: &str, answers: &str, recorded_hash: Option<&str>) -> Self {
        let bytes = binary_answering(answers);
        let hash = recorded_hash.map_or_else(|| hash_of(&bytes), str::to_owned);
        let folder = self.root.join("cache").join(version);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("checksums.txt"),
            format!(
                "# version asset sha256\n{version} {} {hash}\n",
                asset_name()
            ),
        )
        .unwrap();
        self.assets.insert(
            format!("{RELEASES}/v{version}/{}", asset_name()),
            Ok((200, bytes)),
        );
        self
    }

    fn plugin_list(&self) -> String {
        let Some(before) = self.plugins_before.as_array() else {
            return self.plugins_before.to_string();
        };
        let after = self.plugins_after.borrow();
        let updated = self.updated.borrow();
        let removed = *self.removed.borrow();
        let list = before
            .iter()
            .filter_map(|plugin| {
                let id = plugin["id"].as_str().unwrap();
                let moved = updated.iter().any(|done| done == id);

                if removed && id.ends_with(&format!("@{NAME}")) && !moved {
                    return None;
                }

                let now = after
                    .as_ref()
                    .filter(|_| moved)
                    .and_then(|after| after.as_array()?.iter().find(|entry| entry["id"] == id))
                    .unwrap_or(plugin);

                Some(now.clone())
            })
            .collect();

        Value::Array(list).to_string()
    }

    fn lists_plugin(&self, id: &str) -> bool {
        serde_json::from_str::<Value>(&self.plugin_list())
            .unwrap()
            .as_array()
            .is_some_and(|list| list.iter().any(|plugin| plugin["id"] == id))
    }

    fn at_scope(self, id: &str, scope: &str, folder: Option<&str>) -> Self {
        let scoped = |list: &mut Value| {
            for plugin in list.as_array_mut().unwrap() {
                if plugin["id"] == id {
                    plugin["scope"] = json!(scope);

                    if let Some(folder) = folder {
                        plugin["projectPath"] = json!(folder);
                    }
                }
            }
        };
        let mut fake = self;

        scoped(&mut fake.plugins_before);

        if let Some(after) = fake.plugins_after.borrow_mut().as_mut() {
            scoped(after);
        }

        fake
    }

    fn refused_add(&self, source: &str) -> Option<String> {
        let registered = self.registered.borrow();
        let other = registered
            .as_deref()
            .filter(|registered| registered.contains('#') && *registered != source)?;

        Some(format!(
            "✘ Failed to add marketplace: '{NAME}' is registered from {other}, and its source doesn't match its extraKnownMarketplaces entry\n"
        ))
    }

    fn claude(&self, call: &[&str]) -> String {
        let joined = call.join(" ");
        self.calls.borrow_mut().push(joined.clone());

        if self
            .failing_call
            .as_deref()
            .is_some_and(|failing| joined.starts_with(failing))
        {
            return format!("Working…\n✘ Failed: {joined}\n");
        }

        if joined == "plugin list --json" {
            return self.plugin_list();
        }

        if joined == "plugin marketplace list --json" {
            if let Some(error) = self.marketplaces_error {
                return format!("✘ Failed to list marketplaces: {error}\n");
            }

            return self.marketplace_list();
        }

        if let Some(source) = joined.strip_prefix("plugin marketplace add ") {
            if let Some(refused) = self.refused_add(source) {
                return refused;
            }

            *self.registered.borrow_mut() = Some(source.to_owned());
            self.declare(Some(source));
        }

        if joined.starts_with("plugin marketplace remove") {
            if let Some(error) = self.marketplaces_error {
                return format!("✘ Failed to remove marketplace: {error}\n");
            }

            if self.registered.borrow().is_none() {
                return format!("✘ Failed to remove marketplace: Marketplace '{NAME}' not found\n");
            }

            *self.registered.borrow_mut() = None;
            *self.removed.borrow_mut() = true;
            self.updated.borrow_mut().clear();
            self.disabled.borrow_mut().clear();
            self.declare(None);
        }

        if let Some(id) = plugin_named(&joined, "plugin update ")
            && self.registered.borrow().is_none()
        {
            return format!("✘ Failed to update plugin \"{id}\": Plugin not found\n");
        }

        if let Some(id) = plugin_named(&joined, "plugin install ") {
            if self.lists_plugin(id) {
                return format!("✔ Plugin \"{id}\" is already installed (scope: user)\n");
            }

            self.disabled.borrow_mut().retain(|disabled| disabled != id);
        }

        if let Some(id) = plugin_named(&joined, "plugin disable ") {
            if self.disabled.borrow().iter().any(|disabled| disabled == id) {
                return format!(
                    "✘ Failed to disable plugin \"{id}\": already disabled at user scope\n"
                );
            }

            self.disabled.borrow_mut().push(id.to_owned());
        }

        if let Some(id) = plugin_named(&joined, "plugin update ")
            .or_else(|| plugin_named(&joined, "plugin install "))
        {
            self.note_lock_owner();
            self.updated.borrow_mut().push(id.to_owned());
        }

        "✔ Done\n".to_owned()
    }

    fn lock_owner(&self) -> PathBuf {
        self.app.join("bin/update.lock/owner")
    }

    fn note_lock_owner(&self) {
        *self.lock_owner_seen.borrow_mut() = fs::read_to_string(self.lock_owner()).ok();
    }

    fn run(&self, list: &[&str], replies: Vec<Reply>, interactive: bool) -> Outcome {
        let claude = |call: &[&str]| self.claude(call);
        let has_command = |name: &str| match name {
            "git" => self.has_git,
            "claude" => self.has_claude,
            _ => false,
        };
        let get = |url: &str| {
            self.responses.get(url).cloned().unwrap_or_else(|| {
                if url.starts_with(PACKAGE_URL) {
                    Ok((404, Vec::new()))
                } else {
                    Err("unexpected".to_owned())
                }
            })
        };
        let download = |url: &str, file: &Path| match self.assets.get(url) {
            Some(Ok((status, bytes))) => {
                fs::write(file, bytes).unwrap();

                if self.lock_versions_after_download {
                    set_mode(&self.app.join("bin/versions"), 0o555);
                }

                self.note_lock_owner();

                if let Some(taken_over_by) = self.lock_owner_during_download {
                    fs::write(self.lock_owner(), taken_over_by).unwrap();
                }

                if let Some(signal) = self.signal_during_download {
                    signal_hook::low_level::raise(signal).unwrap();

                    loop {
                        thread::park();
                    }
                }

                Ok(*status)
            }
            Some(Err(reason)) => Err(reason.clone()),
            None => Ok(404),
        };
        let pending_options = |launcher: &Path| {
            assert_eq!(launcher, self.app.join("bin/bcct"));
            *self.pending_asked.borrow_mut() += 1;
            self.pending.clone()
        };
        let world = World {
            app_dir: &self.app,
            settings_file: &self.settings,
            running: "0.1.0",
            claude: &claude,
            has_command: &has_command,
            get: &get,
            download: &download,
            pending_options: &pending_options,
            npm_root: NPM,
            releases_root: RELEASES,
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ask = FakePrompter::new(interactive).with_replies(replies);
        let code = run_holding(
            &args(list),
            &world,
            messages_for(Locale::EnUs),
            Screen {
                out: &mut out,
                err: &mut err,
                colorize_out: false,
                colorize_err: false,
            },
            &mut ask,
            &self.held,
        );
        let prompts = ask.calls().iter().map(|call| format!("{call:?}")).collect();

        Outcome {
            code,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
            calls: self.calls.borrow().clone(),
            prompts,
        }
    }
}

const REPO: &str = "pedromondek/better-claude-code-telegram";
const NAME: &str = "better-claude-code-telegram";
const LISTED: &str = "plugin marketplace list --json";

#[test]
fn the_request_takes_one_channel_or_version_and_the_check_flag() {
    let parsed = |list: &[&str]| parse_request(&args(list));

    assert_eq!(
        parsed(&[]),
        Some(Request {
            wanted: Wanted::Default,
            check: false
        })
    );
    assert_eq!(
        parsed(&["beta", "--check"]),
        Some(Request {
            wanted: Wanted::Channel(Channel::Beta),
            check: true
        })
    );
    assert_eq!(
        parsed(&["v0.3.0"]).map(|request| request.wanted),
        Some(Wanted::Version("0.3.0".to_owned()))
    );
    assert_eq!(
        parsed(&["stable"]).map(|request| request.wanted),
        Some(Wanted::Channel(Channel::Stable))
    );
    assert_eq!(
        parsed(&["alpha"]).map(|request| request.wanted),
        Some(Wanted::Channel(Channel::Alpha))
    );
    assert_eq!(parsed(&["beta", "stable"]), None);
    assert_eq!(parsed(&["--yes"]), None);
    assert_eq!(parsed(&["nightly"]), None);
}

#[test]
fn the_dist_tags_give_the_newest_of_each_channel() {
    assert_eq!(
        parse_dist_tags(
            br#"{"latest":"0.2.1","next":"0.3.0-rc.1","beta":"0.3.0-beta.2","alpha":"0.4.0-alpha.1","dev":"9.0.0"}"#
        ),
        Some(Newest {
            stable: Some("0.2.1".to_owned()),
            beta: Some("0.3.0-rc.1".to_owned()),
            alpha: Some("0.4.0-alpha.1".to_owned()),
        })
    );
    assert_eq!(
        parse_dist_tags(br#"{"beta":"0.3.0-beta.2","next":"0.3.0-beta.1"}"#),
        Some(Newest {
            stable: None,
            beta: Some("0.3.0-beta.2".to_owned()),
            alpha: None,
        })
    );
    for tags in [
        br#"{"beta":"0.3.0-beta.1","next":"0.3.0-rc.1"}"#.as_slice(),
        br#"{"next":"0.3.0-rc.1","beta":"0.3.0-beta.1"}"#.as_slice(),
    ] {
        assert_eq!(
            parse_dist_tags(tags).and_then(|newest| newest.beta),
            Some("0.3.0-rc.1".to_owned())
        );
    }
    assert_eq!(
        parse_dist_tags(br#"{"latest":"0.3.0-beta.1","alpha":"1.0.0"}"#),
        Some(Newest::default())
    );
    assert_eq!(parse_dist_tags(br#"{"latest":"<html>"}"#), None);
    assert_eq!(parse_dist_tags(br#"{"latest":3}"#), None);
    assert_eq!(parse_dist_tags(b"[]"), None);
    assert_eq!(parse_dist_tags(b"not json"), None);
}

fn newest(stable: Option<&str>, beta: Option<&str>, alpha: Option<&str>) -> Newest {
    Newest {
        stable: stable.map(str::to_owned),
        beta: beta.map(str::to_owned),
        alpha: alpha.map(str::to_owned),
    }
}

#[test]
fn takes_the_newest_published_version_of_any_stage_by_semver() {
    assert_eq!(
        newest(Some("0.2.1"), Some("0.3.0-rc.1"), Some("0.4.0-alpha.1")).published(),
        Some("0.4.0-alpha.1")
    );
    assert_eq!(
        newest(Some("0.3.0"), Some("0.3.0-rc.1"), Some("0.3.0-alpha.9")).published(),
        Some("0.3.0")
    );
    assert_eq!(
        newest(Some("0.2.1"), Some("0.3.0-rc.1"), Some("0.3.0-alpha.9")).published(),
        Some("0.3.0-rc.1")
    );
    assert_eq!(
        newest(None, None, Some("0.1.0-alpha.2")).published(),
        Some("0.1.0-alpha.2")
    );
    assert_eq!(newest(None, None, None).published(), None);
    assert_eq!(newest(Some("not semver"), None, None).published(), None);
}

#[test]
fn follows_the_ref_of_the_mode_unless_a_target_outside_it_is_asked() {
    let tags = newest(Some("0.2.1"), Some("0.3.0-beta.2"), Some("0.4.0-alpha.1"));
    let stable = format!("{REPO}#stable");
    let unstable = format!("{REPO}#unstable");
    let version = |text: &str| Wanted::Version(text.to_owned());

    assert_eq!(
        followed_source(UpdateMode::Stable, &Wanted::Default, "0.2.1", &tags),
        stable
    );
    assert_eq!(
        followed_source(
            UpdateMode::Unstable,
            &Wanted::Default,
            "0.4.0-alpha.1",
            &tags
        ),
        unstable
    );
    assert_eq!(
        followed_source(
            UpdateMode::Stable,
            &Wanted::Channel(Channel::Stable),
            "0.2.1",
            &tags
        ),
        stable
    );
    assert_eq!(
        followed_source(
            UpdateMode::Unstable,
            &version("0.4.0-alpha.1"),
            "0.4.0-alpha.1",
            &tags
        ),
        unstable
    );
    assert_eq!(
        followed_source(
            UpdateMode::Stable,
            &Wanted::Channel(Channel::Beta),
            "0.3.0-beta.2",
            &tags
        ),
        format!("{REPO}#v0.3.0-beta.2")
    );
    assert_eq!(
        followed_source(
            UpdateMode::Unstable,
            &Wanted::Channel(Channel::Stable),
            "0.2.1",
            &tags
        ),
        format!("{REPO}#v0.2.1")
    );
}

#[test]
fn turns_the_stable_mode_unstable_only_for_a_test_version_asked_by_name() {
    let version = |text: &str| Wanted::Version(text.to_owned());

    assert_eq!(
        planned_mode(
            UpdateMode::Stable,
            &Wanted::Channel(Channel::Beta),
            "0.3.0-beta.2"
        ),
        UpdateMode::Unstable
    );
    assert_eq!(
        planned_mode(
            UpdateMode::Stable,
            &version("0.4.0-alpha.1"),
            "0.4.0-alpha.1"
        ),
        UpdateMode::Unstable
    );
    assert_eq!(
        planned_mode(UpdateMode::Stable, &Wanted::Default, "0.3.0-beta.2"),
        UpdateMode::Stable
    );
    assert_eq!(
        planned_mode(UpdateMode::Stable, &version("0.2.1"), "0.2.1"),
        UpdateMode::Stable
    );
    assert_eq!(
        planned_mode(
            UpdateMode::Unstable,
            &Wanted::Channel(Channel::Stable),
            "0.2.1"
        ),
        UpdateMode::Unstable
    );
}

#[test]
fn goes_back_only_from_a_version_newer_than_the_newest_stable() {
    assert_eq!(
        newer_installed("0.3.0", "0.4.0-beta.1", "0.3.0"),
        Some("0.4.0-beta.1".to_owned())
    );
    assert_eq!(
        newer_installed("0.3.0", "0.2.0", "0.3.1"),
        Some("0.3.1".to_owned())
    );
    assert_eq!(newer_installed("0.3.0", "0.3.0", "0.2.0"), None);
    assert_eq!(newer_installed("0.3.0", "0.3.0-rc.1", "0.3.0"), None);
    assert_eq!(newer_installed("0.3.0", "0.4.0", "x"), None);
    assert_eq!(newer_installed("x", "0.4.0", "0.4.0"), None);
}

#[test]
fn reads_the_registered_source_of_our_marketplace_from_github_only() {
    let list = |entry: Value| {
        json!([{ "name": "other", "source": "github", "repo": "o/x" }, entry]).to_string()
    };
    let with_ref =
        list(json!({ "name": NAME, "source": "github", "repo": REPO, "ref": "unstable" }));
    let without_ref = list(json!({ "name": NAME, "source": "github", "repo": REPO }));

    assert_eq!(
        registered_source(&with_ref),
        Some(format!("{REPO}#unstable"))
    );
    assert_eq!(
        registered_marketplace(&with_ref),
        Some(json!({ "source": "github", "repo": REPO, "ref": "unstable" }))
    );
    assert_eq!(registered_source(&without_ref), Some(REPO.to_owned()));
    assert_eq!(
        registered_marketplace(&without_ref),
        Some(json!({ "source": "github", "repo": REPO }))
    );

    for text in [
        list(json!({ "name": NAME, "source": "directory", "path": "/repo" })),
        list(json!({ "name": NAME, "source": "github" })),
        list(json!({ "name": "else", "source": "github", "repo": REPO })),
        "{}".to_owned(),
        "better-claude-code-telegram".to_owned(),
    ] {
        assert_eq!(registered_source(&text), None, "{text}");
    }
}

#[test]
fn tells_our_marketplace_listed_from_any_source_apart_from_an_unreadable_list() {
    let other = json!({ "name": "other", "source": "github", "repo": "o/x" });

    for (entries, listed) in [
        (
            json!([other, { "name": NAME, "source": "directory", "path": "/repo" }]),
            true,
        ),
        (
            json!([other, { "name": NAME, "source": "github", "repo": REPO }]),
            true,
        ),
        (
            json!([other, { "name": "else", "source": "github", "repo": REPO }]),
            false,
        ),
        (json!([]), false),
    ] {
        assert_eq!(
            lists_marketplace(&entries.to_string()),
            Some(listed),
            "{entries}"
        );
    }

    for text in [
        "{}".to_owned(),
        format!("✘ Failed to list marketplaces: {UNREADABLE}\n"),
    ] {
        assert_eq!(lists_marketplace(&text), None, "{text}");
    }
}

#[test]
fn shows_a_source_by_its_ref_or_whole_without_one() {
    assert_eq!(shown_source(&format!("{REPO}#stable")), "#stable");
    assert_eq!(
        shown_source(&format!("{REPO}#v0.3.0-beta.2")),
        "#v0.3.0-beta.2"
    );
    assert_eq!(shown_source(REPO), REPO);
}

#[test]
fn the_asset_follows_the_npm_platform_names() {
    let expected_os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };

    assert!(
        platform().starts_with(&format!("{expected_os}-")),
        "{}",
        platform()
    );
    assert_eq!(asset_name(), format!("bcct-{}", platform()));
}

#[test]
fn the_checksums_file_is_read_by_version_and_asset() {
    let text = "# version asset sha256\n0.2.0 bcct-linux-x64 aaa\n0.3.0 bcct-darwin-arm64 bbb\n0.3.0 bcct-linux-x64 ccc\nbroken line\n";

    assert_eq!(
        hash_from_checksums(text, "0.3.0", "bcct-linux-x64").as_deref(),
        Some("ccc")
    );
    assert_eq!(hash_from_checksums(text, "0.4.0", "bcct-linux-x64"), None);
    assert_eq!(
        hash_from_checksums("# 0.3.0 bcct-linux-x64 ddd", "0.3.0", "bcct-linux-x64"),
        None
    );
}

#[test]
fn the_plugin_list_keeps_ours_and_the_hooks_folder() {
    let folder = PathBuf::from("/cache");
    let parsed = parse_plugins(&plugin_list("0.2.1", &folder, &[BCCT]).to_string()).unwrap();

    assert_eq!(
        parsed.ids,
        [(CHANNEL, true), (HOOKS, true), (BCCT, false)]
            .map(|(id, enabled)| Installed {
                id: id.to_owned(),
                enabled,
                scope: Scope::User,
            })
            .to_vec()
    );
    assert_eq!(parsed.hooks_version, "0.2.1");
    assert_eq!(parsed.hooks_path, folder.join("0.2.1"));
    assert_eq!(parsed.lagging("0.2.1"), None);
    let mixed = json!([
        { "id": CHANNEL, "version": "0.1.0", "installPath": "/cache/channel" },
        { "id": HOOKS, "version": "0.2.1", "installPath": "/cache/hooks" },
        { "id": BCCT, "version": "0.1.9", "installPath": "/cache/bcct" },
        { "id": format!("extra@{NAME}"), "installPath": "/cache/extra" },
        { "id": "other@elsewhere", "version": "9.9.9" },
    ]);
    let hooks = parse_plugins(&mixed.to_string()).unwrap();

    assert_eq!(hooks.hooks_version, "0.2.1");
    assert_eq!(hooks.hooks_path, PathBuf::from("/cache/hooks"));
    assert_eq!(
        hooks.versions,
        vec![
            (CHANNEL.to_owned(), "0.1.0".to_owned()),
            (HOOKS.to_owned(), "0.2.1".to_owned()),
            (BCCT.to_owned(), "0.1.9".to_owned()),
        ]
    );
    assert_eq!(hooks.lagging("0.2.1"), Some((CHANNEL, "0.1.0")));
    assert_eq!(hooks.lagging("0.1.0"), Some((HOOKS, "0.2.1")));
    assert_eq!(parse_plugins("[]"), None);
    assert_eq!(parse_plugins("{}"), None);
    assert_eq!(parse_plugins("nope"), None);
    assert_eq!(
        parse_plugins(&json!([{ "id": HOOKS, "version": "0.2.1" }]).to_string()),
        None
    );
}

#[test]
fn the_failure_line_is_the_first_one_with_the_cross() {
    assert_eq!(
        failure_line("Cloning…\n  ✘ Failed to add marketplace: x\n✘ second\n").as_deref(),
        Some("Failed to add marketplace: x")
    );
    assert_eq!(failure_line("✔ Successfully updated\n"), None);
}

#[test]
fn a_newer_stable_updates_the_plugins_in_place_and_then_the_binary() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n\
         ✔ Plugins: 0.2.1 → 0.3.0\n\
         ✔ Binary: 0.2.1 → 0.3.0\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace update better-claude-code-telegram".to_owned(),
            format!("plugin update {CHANNEL}"),
            format!("plugin update {HOOKS}"),
            format!("plugin update {BCCT}"),
            "plugin list --json".to_owned(),
        ]
    );
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.3.0"));
    assert_eq!(*fake.pending_asked.borrow(), 1);
    assert!(!fake.app.join("bin/update.lock").exists());
}

#[test]
fn ends_the_update_with_the_setup_options_the_new_binary_finds_without_an_answer() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[])
        .release("0.3.0", "0.3.0", None);
    fake.pending = "bcct: setup options without an answer: New version notice.".to_owned();
    fake.active("0.2.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0);
    assert!(
        outcome.out.ends_with(
            "It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n\
             ℹ bcct: setup options without an answer: New version notice.\n"
        ),
        "{}",
        outcome.out
    );
}

#[test]
fn asks_no_setup_options_when_nothing_was_updated() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[]);
    fake.pending = "never shown".to_owned();
    fake.active("0.2.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0);
    assert!(!outcome.out.contains("never shown"), "{}", outcome.out);
    assert_eq!(*fake.pending_asked.borrow(), 0);
}

#[test]
fn removes_a_stale_download_left_by_an_interrupted_update() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    let versions = fake.app.join("bin/versions");
    let modified = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);

    for name in [".download-old", ".download-new"] {
        fs::write(versions.join(name), "partial").unwrap();
    }

    let stale = fs::File::open(versions.join(".download-old")).unwrap();
    stale.set_modified(modified).unwrap();

    let outcome = fake.run(&[], Vec::new(), false);
    let mut left: Vec<String> = fs::read_dir(&versions)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(left, vec![".download-new", "stable"]);
}

#[test]
fn the_newest_stable_already_in_place_changes_nothing() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[]);
    fake.active("0.2.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n○ Already on 0.2.1, the newest stable.\n"
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );

    let mut by_name = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", None, &[]);
    by_name
        .responses
        .insert(format!("{PACKAGE_URL}0.2.1"), Ok((200, b"{}".to_vec())));

    assert_eq!(
        by_name.run(&["0.2.1"], Vec::new(), false).out,
        "Looking for versions on npm\n○ Already on 0.2.1.\n"
    );
}

#[test]
fn refuses_an_older_stable_the_plugins_cannot_follow() {
    let folder = sandbox();
    let refused =
        "✘ Only the newest stable (0.3.0) can be installed, not 0.2.0. Run 'bcct update stable'.\n";

    for (plugins, wanted) in [
        ("0.3.0", &["0.2.0", "--check"][..]),
        ("0.3.0", &["0.2.0"][..]),
        ("0.4.0-alpha.1", &["0.2.0"][..]),
        ("0.4.0-alpha.1", &["v0.2.0"][..]),
    ] {
        let mut fake = Fake::new(folder.path())
            .tags(&json!({ "latest": "0.3.0", "alpha": "0.4.0-alpha.1" }))
            .plugins(plugins, Some("0.2.0"), &[])
            .release("0.2.0", "0.2.0", None);
        fake.responses
            .insert(format!("{PACKAGE_URL}0.2.0"), Ok((200, b"{}".to_vec())));
        fake.active("0.1.0");

        let outcome = fake.run(wanted, Vec::new(), false);

        assert_eq!(outcome.code, 1, "{plugins} {wanted:?}");
        assert_eq!(outcome.err, refused, "{plugins} {wanted:?}");
        assert_eq!(
            outcome.calls,
            vec!["plugin list --json".to_owned(), LISTED.to_owned()],
            "{plugins} {wanted:?}"
        );
        assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.1.0"));
    }
}

#[test]
fn installs_only_the_binary_of_an_older_stable_the_plugins_already_have() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.0", None, &[])
        .release("0.2.0", "0.2.0", None);
    fake.responses
        .insert(format!("{PACKAGE_URL}0.2.0"), Ok((200, b"{}".to_vec())));
    fake.active("0.1.0");

    let outcome = fake.run(&["0.2.0"], Vec::new(), false);

    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.2.0"));
}

#[test]
fn the_check_only_says_what_would_change() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", None, &[]);
    fake.active("0.2.1");

    let outcome = fake.run(&["--check"], Vec::new(), false);

    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\nWould update from 0.2.1 to 0.3.0 (plugins and binary).\n"
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
}

fn checked(fake: &Fake, list: &[&str]) -> String {
    let outcome = fake.run(list, Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );

    outcome.out
}

#[test]
fn checks_a_channel_switch_that_keeps_every_version_without_changing_it() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", Some("0.2.1"), &[])
        .mode("unstable");
    fake.active("0.2.1");

    assert_eq!(
        checked(&fake, &["--check"]),
        "Looking for versions on npm\nWould switch the channel: #stable → #unstable.\n"
    );
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#stable")));
    assert_eq!(fake.config(), json!({ "updateMode": "unstable" }));
    assert!(!fake.app.join("update-switch.json").exists());

    let other = sandbox();
    let missing = Fake::new(other.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", Some("0.2.1"), &[])
        .registered(None);
    missing.active("0.2.1");

    assert_eq!(
        checked(&missing, &["--check"]),
        "Looking for versions on npm\nWould switch the channel to #stable.\n"
    );
}

#[test]
fn checks_only_the_part_that_moves_when_the_other_one_stays() {
    let (folder, other) = (sandbox(), sandbox());
    let plugins = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", None, &[]);
    plugins.active("0.3.0");
    let binary = Fake::new(other.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[]);
    binary.active("0.2.1");

    assert_eq!(
        checked(&plugins, &["--check"]),
        "Looking for versions on npm\nWould update the plugins from 0.2.1 to 0.3.0.\n"
    );
    assert_eq!(
        checked(&binary, &["--check"]),
        "Looking for versions on npm\nWould update the binary from 0.2.1 to 0.3.0.\n"
    );
}

#[test]
fn checks_a_test_version_already_in_place_by_the_mode_it_would_turn_unstable() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.3.0-beta.2", None, &[])
        .registered(Some(&format!("{REPO}#unstable")));
    fake.active("0.3.0-beta.2");

    assert_eq!(
        checked(&fake, &["beta", "--check"]),
        "Looking for versions on npm\nWould turn the update mode unstable, since 0.3.0-beta.2 is a test version.\n"
    );
    assert_eq!(fake.config(), Value::Null);
}

#[test]
fn a_test_version_asked_in_the_stable_mode_turns_the_mode_unstable_and_follows_its_branch() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[BCCT])
        .release("0.3.0-beta.2", "0.3.0-beta.2", None);
    fake.active("0.2.1");

    let outcome = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n\
         ℹ 0.3.0-beta.2 is a test version, so the update mode is now unstable (every new version). To go back, run 'npx @pedromondek/better-claude-code-telegram update-mode'.\n\
         ℹ Switching channel: #stable → #unstable\n\
         ✔ Plugins: 0.2.1 → 0.3.0-beta.2\n\
         ✔ Binary: 0.2.1 → 0.3.0-beta.2\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n\
         ⚠ Test version (beta). For the stable one: 'bcct update stable'.\n"
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace remove better-claude-code-telegram".to_owned(),
            format!("plugin marketplace add {REPO}#unstable"),
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            format!("plugin disable {BCCT} --scope user"),
            "plugin list --json".to_owned(),
        ]
    );
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME],
        json!({
            "source": { "source": "github", "repo": REPO, "ref": "unstable" },
            "autoUpdate": true
        })
    );
    assert_eq!(fake.config()["updateMode"], json!("unstable"));
}

#[test]
fn an_older_test_version_asked_by_name_pins_its_tag_and_turns_the_mode_unstable() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2", "alpha": "0.4.0-alpha.1" }))
        .plugins("0.2.1", Some("0.3.0-beta.1"), &[])
        .release("0.3.0-beta.1", "0.3.0-beta.1", None);
    fake.responses.insert(
        format!("{PACKAGE_URL}0.3.0-beta.1"),
        Ok((200, b"{}".to_vec())),
    );
    fake.active("0.2.1");

    let outcome = fake.run(&["0.3.0-beta.1"], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(
        outcome
            .out
            .contains("ℹ Switching channel: #stable → #v0.3.0-beta.1\n"),
        "{}",
        outcome.out
    );
    assert_eq!(fake.config()["updateMode"], json!("unstable"));
}

#[test]
fn checks_a_test_version_without_turning_the_mode_unstable() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", None, &[]);
    fake.active("0.2.1");

    let outcome = fake.run(&["beta", "--check"], Vec::new(), false);

    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\nWould update from 0.2.1 to 0.3.0-beta.2 (plugins and binary).\n"
    );
    assert_eq!(fake.config(), Value::Null);
}

#[test]
fn stops_with_the_file_error_when_the_mode_cannot_be_saved() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[]);
    fake.active("0.2.1");
    fs::create_dir_all(fake.app.join("better-cc-telegram.json")).unwrap();

    let outcome = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert!(
        outcome.err.starts_with("✘ Could not save ")
            && outcome.err.ends_with("better-cc-telegram.json.\n"),
        "{}",
        outcome.err
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
}

#[test]
fn keeps_the_auto_update_of_the_marketplace_it_registers_again() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", Some("0.2.1"), &[])
        .registered(Some(&format!("{REPO}#v0.2.0-beta.1")));
    fs::write(
        &fake.settings,
        json!({
            "model": "opus",
            "extraKnownMarketplaces": {
                "other": { "source": { "source": "github", "repo": "o/x" } },
                "better-claude-code-telegram": { "source": {}, "autoUpdate": false }
            }
        })
        .to_string(),
    )
    .unwrap();
    fake.active("0.2.1");

    let outcome = fake.run(&[], Vec::new(), false);
    let settings = fake.settings_value();

    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(settings["model"], "opus");
    assert_eq!(
        settings["extraKnownMarketplaces"]["other"],
        json!({ "source": { "source": "github", "repo": "o/x" } })
    );
    assert_eq!(
        settings["extraKnownMarketplaces"][NAME]["autoUpdate"],
        json!(false)
    );
}

#[test]
fn writes_the_auto_update_of_the_setup_when_the_marketplace_had_none() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", Some("0.2.1"), &[])
        .registered(Some(&format!("{REPO}#v0.2.0-beta.1")));
    fake.active("0.2.1");
    fs::write(
        fake.app.join("better-cc-telegram.json"),
        json!({ "autoUpdate": false }).to_string(),
    )
    .unwrap();

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME]["autoUpdate"],
        json!(false)
    );
}

#[test]
fn stops_with_the_settings_error_when_the_settings_are_not_json_after_the_switch() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[]);
    fake.active("0.2.1");
    fs::write(&fake.settings, "{broken").unwrap();

    let outcome = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        format!(
            "✘ {} is not a valid JSON object. Fix it and run the setup again; nothing was changed.\n",
            fake.settings.display()
        )
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(outcome.out, "Looking for versions on npm\n");
    assert_eq!(fake.config(), Value::Null);
    assert_eq!(fs::read_to_string(&fake.settings).unwrap(), "{broken");
}

#[test]
fn stops_with_the_save_error_when_the_auto_update_cannot_be_written_back() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[])
        .release("0.3.0-beta.2", "0.3.0-beta.2", None);
    fake.active("0.2.1");
    fs::write(&fake.settings, "{}").unwrap();
    set_mode(folder.path(), 0o555);

    let outcome = fake.run(&["beta"], Vec::new(), false);

    set_mode(folder.path(), 0o755);
    assert_eq!(outcome.code, 1, "{}", outcome.out);
    assert!(
        outcome.err.starts_with("✘ Could not save ")
            && outcome.err.ends_with(&format!("settings.json.\n{RESUMES}")),
        "{}",
        outcome.err
    );
    assert_eq!(
        outcome.calls[2..],
        [
            "plugin marketplace remove better-claude-code-telegram".to_owned(),
            format!("plugin marketplace add {REPO}#unstable"),
        ]
    );

    fake.calls.borrow_mut().clear();
    let resumed = fake.run(&[], Vec::new(), false);

    assert_eq!(resumed.code, 0, "{}", resumed.err);
    assert_eq!(
        resumed.calls[2..6],
        [
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            "plugin list --json".to_owned(),
        ]
    );
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME]["autoUpdate"],
        json!(true)
    );
}

const RESUMES: &str =
    "ℹ The channel switch stopped halfway; run 'bcct update' again to resume it.\n";

fn interrupted_fake(root: &Path) -> Fake {
    let mut fake = Fake::new(root)
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[BCCT])
        .release("0.3.0-beta.2", "0.3.0-beta.2", None);
    fs::write(
        &fake.settings,
        json!({
            "extraKnownMarketplaces": {
                "better-claude-code-telegram": {
                    "source": { "source": "github", "repo": REPO, "ref": "stable" },
                    "autoUpdate": false
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    fake.active("0.2.1");
    fake.failing_call = Some("plugin marketplace add".to_owned());

    let outcome = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        format!(
            "✘ Plugins: Failed: plugin marketplace add {REPO}#unstable. Run 'bcct update' again.\n{RESUMES}"
        )
    );
    assert!(fake.app.join("update-switch.json").is_file());
    fake.calls.borrow_mut().clear();

    fake
}

#[test]
fn resumes_the_channel_switch_that_a_failed_add_left_without_plugins() {
    let folder = sandbox();
    let mut fake = interrupted_fake(folder.path());

    let again = fake.run(&[], Vec::new(), false);

    assert_eq!(again.code, 1);
    assert_eq!(
        again.err,
        format!(
            "✘ Plugins: Failed: plugin marketplace add {REPO}#unstable. Run 'bcct update' again.\n{RESUMES}"
        )
    );
    assert_eq!(
        again.out,
        "Looking for versions on npm\nℹ Resuming the channel switch to #unstable\n"
    );

    fake.failing_call = None;
    fake.calls.borrow_mut().clear();
    let resumed = fake.run(&[], Vec::new(), false);

    assert_eq!(resumed.err, "");
    assert_eq!(resumed.code, 0);
    assert_eq!(
        resumed.out,
        "Looking for versions on npm\n\
         ℹ Resuming the channel switch to #unstable\n\
         ✔ Binary: 0.2.1 → 0.3.0-beta.2\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n\
         ⚠ Test version (beta). For the stable one: 'bcct update stable'.\n"
    );
    assert_eq!(
        resumed.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            format!("plugin marketplace add {REPO}#unstable"),
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            format!("plugin disable {BCCT} --scope user"),
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
        ]
    );
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME],
        json!({
            "source": { "source": "github", "repo": REPO, "ref": "unstable" },
            "autoUpdate": false
        })
    );
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#unstable")));
    assert_eq!(
        Store::new(&fake.app).current().as_deref(),
        Some("0.3.0-beta.2")
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

#[test]
fn checks_an_interrupted_channel_switch_without_resuming_it() {
    let folder = sandbox();
    let fake = interrupted_fake(folder.path());

    let outcome = fake.run(&["--check"], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        "✘ A channel switch to #unstable stopped halfway. Run 'bcct update' to resume it.\n"
    );
    assert_eq!(outcome.calls, vec!["plugin list --json".to_owned()]);
    assert!(fake.app.join("update-switch.json").is_file());
}

#[test]
fn stops_before_resuming_the_channel_switch_without_git() {
    let folder = sandbox();
    let mut fake = interrupted_fake(folder.path());
    fake.has_git = false;

    assert_eq!(
        failed(&fake, &[]),
        "✘ git is not installed, and Claude Code needs it to update the plugins. Install git and run 'bcct update' again.\n"
    );
    assert_eq!(*fake.calls.borrow(), vec!["plugin list --json".to_owned()]);
    assert!(fake.app.join("update-switch.json").is_file());
}

fn finished_switch_fake(root: &Path) -> Fake {
    let fake = Fake::new(root)
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[BCCT]);
    fake.active("0.2.1");
    fs::write(
        fake.app.join("update-switch.json"),
        json!({
            "source": format!("{REPO}#stable"),
            "autoUpdate": true,
            "plugins": [{ "id": HOOKS, "enabled": true }, { "id": BCCT, "enabled": false }]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        &fake.settings,
        json!({ "extraKnownMarketplaces": { NAME: { "autoUpdate": true } } }).to_string(),
    )
    .unwrap();

    fake
}

#[test]
fn keeps_a_finished_channel_switch_record_in_the_check() {
    let folder = sandbox();
    let fake = finished_switch_fake(folder.path());

    let outcome = fake.run(&["--check"], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(fake.app.join("update-switch.json").is_file());
}

#[test]
fn refuses_to_drop_a_finished_channel_switch_record_while_another_update_holds_the_lock() {
    let folder = sandbox();
    let fake = finished_switch_fake(folder.path());
    let lock = live_lock(&fake);

    assert_eq!(failed(&fake, &[]), BUSY);
    assert!(fake.app.join("update-switch.json").is_file());
    assert_eq!(fs::read_to_string(lock.join("owner")).unwrap(), "4242\n");
}

#[test]
fn resumes_the_channel_switch_before_asking_npm_for_the_versions() {
    let folder = sandbox();
    let mut fake = interrupted_fake(folder.path());
    fake.failing_call = None;
    fake.responses.remove(DIST_TAGS);

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(
        outcome.err,
        "✘ Could not fetch the versions from npm (unexpected). Try again.\n"
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            format!("plugin marketplace add {REPO}#unstable"),
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            format!("plugin disable {BCCT} --scope user"),
            "plugin list --json".to_owned(),
        ]
    );
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#unstable")));
    assert!(!fake.app.join("update-switch.json").exists());
}

#[test]
fn drops_a_finished_channel_switch_record_and_updates_as_usual() {
    let folder = sandbox();
    let fake = finished_switch_fake(folder.path());

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n○ Already on 0.2.1, the newest stable.\n"
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            "plugin list --json".to_owned(),
            LISTED.to_owned()
        ]
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

fn added_switch_fake(root: &Path, settings: &str) -> Fake {
    let fake = Fake::new(root)
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[BCCT]);
    fake.active("0.2.1");
    fs::write(&fake.settings, settings).unwrap();
    fs::write(
        fake.app.join("update-switch.json"),
        json!({
            "source": format!("{REPO}#stable"),
            "autoUpdate": true,
            "plugins": [
                { "id": CHANNEL, "enabled": true },
                { "id": HOOKS, "enabled": true },
                { "id": BCCT, "enabled": false }
            ]
        })
        .to_string(),
    )
    .unwrap();

    fake
}

#[test]
fn restores_the_recorded_auto_update_that_a_switch_stopped_after_the_add_left_out() {
    let folder = sandbox();
    let added = json!({
        "extraKnownMarketplaces": {
            NAME: { "source": { "source": "github", "repo": REPO, "ref": "stable" } }
        }
    });
    let fake = added_switch_fake(folder.path(), &added.to_string());

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n\
         ℹ Resuming the channel switch to #stable\n\
         ○ Already on 0.2.1, the newest stable.\n"
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
        ]
    );
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME],
        json!({
            "source": { "source": "github", "repo": REPO, "ref": "stable" },
            "autoUpdate": true
        })
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

#[test]
fn checks_a_switch_without_its_auto_update_and_leaves_the_settings_alone() {
    let folder = sandbox();
    let added = json!({
        "extraKnownMarketplaces": {
            NAME: { "source": { "source": "github", "repo": REPO, "ref": "stable" } }
        }
    })
    .to_string();
    let fake = added_switch_fake(folder.path(), &added);

    assert_eq!(
        failed(&fake, &["--check"]),
        "✘ A channel switch to #stable stopped halfway. Run 'bcct update' to resume it.\n"
    );
    assert_eq!(fs::read_to_string(&fake.settings).unwrap(), added);
    assert!(fake.app.join("update-switch.json").is_file());
}

#[test]
fn keeps_the_switch_record_when_the_settings_to_restore_are_not_json() {
    let folder = sandbox();
    let fake = added_switch_fake(folder.path(), "{broken");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        format!(
            "✘ {} is not a valid JSON object. Fix it and run the setup again; nothing was changed.\n{RESUMES}",
            fake.settings.display()
        )
    );
    assert!(fake.app.join("update-switch.json").is_file());
}

#[test]
fn finishes_a_channel_switch_that_stopped_between_the_installs() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[]);
    let extra = format!("extra@{NAME}");
    fake.active("0.2.1");
    fs::write(
        fake.app.join("update-switch.json"),
        json!({
            "source": format!("{REPO}#stable"),
            "autoUpdate": true,
            "plugins": [
                { "id": CHANNEL, "enabled": true },
                { "id": HOOKS, "enabled": true },
                { "id": BCCT, "enabled": false },
                { "id": extra, "enabled": true }
            ]
        })
        .to_string(),
    )
    .unwrap();

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            format!("plugin install {extra} --scope user"),
            format!("plugin disable {BCCT} --scope user"),
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
        ]
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

#[test]
fn skips_a_plugin_already_disabled_when_finishing_a_channel_switch() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[CHANNEL]);
    fake.active("0.2.1");
    fs::write(
        fake.app.join("update-switch.json"),
        json!({
            "source": format!("{REPO}#stable"),
            "autoUpdate": true,
            "plugins": [
                { "id": CHANNEL, "enabled": false },
                { "id": HOOKS, "enabled": true },
                { "id": BCCT, "enabled": false }
            ]
        })
        .to_string(),
    )
    .unwrap();

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            format!("plugin disable {BCCT} --scope user"),
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
        ]
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

const PROJECT: &str = "/work/project";

fn other_scope_failure(scope: &str, folder: Option<&str>) -> String {
    let (place, cd) = folder.map_or_else(
        || (String::new(), String::new()),
        |folder| (format!(" of {folder}"), format!("  cd \"{folder}\"\n")),
    );

    format!(
        "✘ Plugins: {CHANNEL} is installed at the {scope} scope{place}, and bcct works only at the user scope, since the bot, the token and the pairing are yours alone. Move it to the user scope and run 'bcct update' again:\n\
         {cd}  claude plugin uninstall {CHANNEL} --scope {scope}\n  \
         npx @pedromondek/better-claude-code-telegram plugin\n  \
         bcct update\n"
    )
}

fn scoped_fake(root: &Path, scope: &str, folder: Option<&str>) -> Fake {
    let fake = Fake::new(root)
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[BCCT])
        .at_scope(CHANNEL, scope, folder)
        .release("0.3.0-beta.2", "0.3.0-beta.2", None);
    fake.active("0.2.1");

    fake
}

fn assert_untouched(fake: &Fake) {
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#stable")));
    assert_eq!(fake.config(), Value::Null);
    assert_eq!(fake.settings_value(), json!({}));
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.2.1"));
    assert!(!fake.app.join("update-switch.json").exists());
    assert!(!fake.app.join("bin/update.lock").exists());
}

#[test]
fn stops_a_channel_switch_on_a_plugin_at_a_project_or_local_scope_before_changing_anything() {
    for scope in ["project", "local"] {
        for list in [&["beta"][..], &["beta", "--check"][..]] {
            let folder = sandbox();
            let fake = scoped_fake(folder.path(), scope, Some(PROJECT));

            let outcome = fake.run(list, Vec::new(), false);

            assert_eq!(outcome.code, 1, "{scope} {list:?}");
            assert_eq!(outcome.err, other_scope_failure(scope, Some(PROJECT)));
            assert_eq!(outcome.out, "Looking for versions on npm\n");
            assert_eq!(
                outcome.calls,
                vec!["plugin list --json".to_owned(), LISTED.to_owned()]
            );
            assert_untouched(&fake);
        }
    }
}

#[test]
fn stops_a_channel_switch_on_a_plugin_at_another_scope_without_naming_a_folder() {
    let folder = sandbox();
    let fake = scoped_fake(folder.path(), "project", None);

    let outcome = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(outcome.err, other_scope_failure("project", None));
    assert_untouched(&fake);
}

#[test]
fn records_a_channel_switch_by_id_and_state_and_resumes_it_at_the_user_scope() {
    let folder = sandbox();
    let mut fake = scoped_fake(folder.path(), "user", None);
    fake.failing_call = Some("plugin marketplace add".to_owned());

    assert_eq!(fake.run(&["beta"], Vec::new(), false).code, 1);
    assert_eq!(
        serde_json::from_str::<Value>(
            &fs::read_to_string(fake.app.join("update-switch.json")).unwrap()
        )
        .unwrap()["plugins"],
        json!([
            { "id": CHANNEL, "enabled": true },
            { "id": HOOKS, "enabled": true },
            { "id": BCCT, "enabled": false }
        ])
    );

    fake.failing_call = None;
    fake.calls.borrow_mut().clear();
    let resumed = fake.run(&[], Vec::new(), false);

    assert_eq!(resumed.code, 0, "{}", resumed.err);
    assert_eq!(
        resumed.calls[..8],
        [
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            format!("plugin marketplace add {REPO}#unstable"),
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            format!("plugin disable {BCCT} --scope user"),
            "plugin list --json".to_owned(),
        ]
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

#[test]
fn stops_resuming_a_channel_switch_on_a_plugin_at_a_local_scope() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[])
        .at_scope(CHANNEL, "local", Some(PROJECT));
    fake.active("0.2.1");
    let record = json!({
        "source": format!("{REPO}#unstable"),
        "autoUpdate": true,
        "plugins": [
            { "id": CHANNEL, "enabled": true },
            { "id": HOOKS, "enabled": true },
            { "id": BCCT, "enabled": true }
        ]
    })
    .to_string();
    fs::write(fake.app.join("update-switch.json"), &record).unwrap();

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(outcome.err, other_scope_failure("local", Some(PROJECT)));
    assert_eq!(outcome.out, "Looking for versions on npm\n");
    assert_eq!(outcome.calls, vec!["plugin list --json".to_owned()]);
    assert_eq!(
        fs::read_to_string(fake.app.join("update-switch.json")).unwrap(),
        record
    );
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#stable")));
    assert_eq!(fake.settings_value(), json!({}));
}

#[test]
fn removes_the_registration_a_failed_remove_left_before_resuming_the_switch() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[BCCT])
        .release("0.3.0-beta.2", "0.3.0-beta.2", None);
    fake.declare(Some(&format!("{REPO}#stable")));
    fake.active("0.2.1");
    fake.failing_call = Some("plugin marketplace remove".to_owned());

    let first = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(first.code, 1);
    assert_eq!(
        first.err,
        format!(
            "✘ Plugins: Failed: plugin marketplace remove {NAME}. Run 'bcct update' again.\n{RESUMES}"
        )
    );
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME].get("autoUpdate"),
        None
    );

    fake.failing_call = None;
    fake.calls.borrow_mut().clear();
    let again = fake.run(&[], Vec::new(), false);

    assert_eq!(again.err, "");
    assert_eq!(again.code, 0);
    assert_eq!(
        again.calls[..9],
        [
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            format!("plugin marketplace remove {NAME}"),
            format!("plugin marketplace add {REPO}#unstable"),
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            format!("plugin disable {BCCT} --scope user"),
            "plugin list --json".to_owned(),
        ]
    );
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#unstable")));
    assert!(!fake.app.join("update-switch.json").exists());
}

fn set_in_setup(fake: &Fake, step: &str, value: &str) {
    let empty = fake.root.join("empty-path");
    fs::create_dir_all(&empty).unwrap();

    let output = cargo_bin_cmd!("bcct")
        .args(["setup", "--set", step, value])
        .env_clear()
        .envs(support::coverage_env())
        .env("PATH", &empty)
        .env("HOME", fake.root.join("home"))
        .env("CLAUDE_CONFIG_DIR", &fake.root)
        .env("BETTER_CC_TELEGRAM_DIR", &fake.app)
        .env("LANG", "C")
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

fn stopped_switch_fake(root: &Path) -> Fake {
    let fake = Fake::new(root)
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[]);
    fake.active("0.2.1");
    fs::write(
        &fake.settings,
        json!({
            "extraKnownMarketplaces": {
                NAME: {
                    "source": { "source": "github", "repo": REPO, "ref": "stable" },
                    "autoUpdate": true
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        fake.app.join("update-switch.json"),
        json!({
            "source": format!("{REPO}#stable"),
            "autoUpdate": true,
            "plugins": [
                { "id": CHANNEL, "enabled": true },
                { "id": HOOKS, "enabled": true },
                { "id": BCCT, "enabled": true },
                { "id": format!("extra@{NAME}"), "enabled": true }
            ]
        })
        .to_string(),
    )
    .unwrap();

    fake
}

#[test]
fn keeps_the_auto_update_the_setup_saved_after_the_switch_stopped() {
    let folder = sandbox();
    let fake = stopped_switch_fake(folder.path());

    set_in_setup(&fake, "auto-update", "off");

    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME]["autoUpdate"],
        json!(false)
    );

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(
        outcome
            .calls
            .contains(&format!("plugin install extra@{NAME} --scope user")),
        "{:?}",
        outcome.calls
    );
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME]["autoUpdate"],
        json!(false)
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

#[test]
fn leaves_the_switch_record_alone_when_the_setup_saves_another_setting() {
    let folder = sandbox();
    let fake = stopped_switch_fake(folder.path());
    let record = fs::read_to_string(fake.app.join("update-switch.json")).unwrap();

    set_in_setup(&fake, "new-options", "off");

    assert_eq!(
        fs::read_to_string(fake.app.join("update-switch.json")).unwrap(),
        record
    );
}

#[test]
fn reads_a_broken_channel_switch_record_as_none() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", None, &[]);
    fake.active("0.2.1");

    for text in [
        "{broken",
        r#"{"autoUpdate":true,"plugins":[]}"#,
        r#"{"source":"x","plugins":[]}"#,
        r#"{"source":"x","autoUpdate":true}"#,
        r#"{"source":"x","autoUpdate":true,"plugins":[{"enabled":true}]}"#,
    ] {
        fs::write(fake.app.join("update-switch.json"), text).unwrap();
        fake.calls.borrow_mut().clear();

        let outcome = fake.run(&[], Vec::new(), false);

        assert_eq!(outcome.code, 0, "{text} {}", outcome.err);
        assert_eq!(
            outcome.calls,
            vec!["plugin list --json".to_owned(), LISTED.to_owned()],
            "{text}"
        );
    }
}

#[test]
fn stops_before_removing_the_marketplace_when_the_switch_cannot_be_recorded() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.2" }))
        .plugins("0.2.1", Some("0.3.0-beta.2"), &[]);
    fake.active("0.2.1");
    let record = fake.app.join("update-switch.json");
    fs::create_dir_all(&record).unwrap();

    let outcome = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        format!("✘ Could not save {}.\n", record.display())
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#stable")));
}

const BUSY: &str = "✘ Another update of bcct is in progress (the background install of the plugin or another 'bcct update'). Run 'bcct update' again in a few minutes.\n";

fn live_lock(fake: &Fake) -> PathBuf {
    let lock = fake.app.join("bin/update.lock");
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("owner"), "4242\n").unwrap();

    lock
}

#[test]
fn refuses_to_move_only_the_plugins_while_another_update_holds_the_lock() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[]);
    fake.active("0.3.0");
    let lock = live_lock(&fake);

    assert_eq!(failed(&fake, &[]), BUSY);
    assert_eq!(
        *fake.calls.borrow(),
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(fs::read_to_string(lock.join("owner")).unwrap(), "4242\n");
}

#[test]
fn refuses_to_resume_the_channel_switch_while_another_update_holds_the_lock() {
    let folder = sandbox();
    let mut fake = interrupted_fake(folder.path());
    fake.failing_call = None;
    let lock = live_lock(&fake);

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(outcome.err, BUSY);
    assert_eq!(outcome.out, "Looking for versions on npm\n");
    assert_eq!(outcome.calls, Vec::<String>::new());
    assert!(fake.app.join("update-switch.json").is_file());
    assert_eq!(fs::read_to_string(lock.join("owner")).unwrap(), "4242\n");
}

#[test]
fn moves_only_the_plugins_under_the_lock_and_releases_it() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[]);
    fake.active("0.3.0");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(
        outcome.out.contains("✔ Plugins: 0.2.1 → 0.3.0\n"),
        "{}",
        outcome.out
    );
    assert_eq!(
        *fake.lock_owner_seen.borrow(),
        Some(format!("{}\n", std::process::id()))
    );
    assert!(!fake.app.join("bin/update.lock").exists());
}

#[test]
fn writes_its_pid_as_the_owner_of_the_lock_while_it_installs_the_binary() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        *fake.lock_owner_seen.borrow(),
        Some(format!("{}\n", std::process::id()))
    );
    assert!(!fake.app.join("bin/update.lock").exists());
}

#[test]
fn keeps_the_lock_a_launcher_took_over_during_the_install() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    fake.lock_owner_during_download = Some("4242\n");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        fs::read_to_string(fake.app.join("bin/update.lock/owner")).unwrap(),
        "4242\n"
    );
}

const SIGNAL_DRIVE: &str = "BCCT_UPDATE_SIGNAL_DRIVE";
const TAKEN_OVER: &str = "taken-over";
const DRIVER_LIMIT: Duration = Duration::from_secs(20);
const DRIVER_POLL: Duration = Duration::from_millis(10);

#[test]
#[ignore = "ends by a signal during the download, started by the tests below"]
fn signal_update_driver() {
    let drive = std::env::var(SIGNAL_DRIVE).unwrap();
    let (owner, root) = drive.split_once(':').unwrap();
    let mut fake = Fake::new(Path::new(root))
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    fake.lock_owner_during_download = (owner == TAKEN_OVER).then_some("4242\n");
    fake.signal_during_download = Some(signal_hook::consts::SIGTERM);

    bcct::signals::watch_with(None, Some(fake.held.releaser()), |_| Ok(()));

    let _never = fake.run(&[], Vec::new(), false);
}

fn ended_before(child: &mut std::process::Child, limit: Duration) -> Option<ExitStatus> {
    let started = std::time::Instant::now();

    while started.elapsed() < limit {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }

        thread::sleep(DRIVER_POLL);
    }

    let _killed = child.kill();
    let _reaped = child.wait();

    None
}

fn signalled_update(owner: &str) -> (Option<i32>, PathBuf, tempfile::TempDir) {
    let folder = sandbox();
    let mut driver = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "signal_update_driver",
            "--exact",
            "--ignored",
            "--test-threads",
            "1",
        ])
        .env(SIGNAL_DRIVE, format!("{owner}:{}", folder.path().display()))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let Some(status) = ended_before(&mut driver, DRIVER_LIMIT) else {
        panic!("SIGTERM did not end the update");
    };
    let app = folder.path().join("app");

    (status.code(), app, folder)
}

#[test]
fn kills_a_driver_that_outlives_the_limit() {
    let mut sleeper = std::process::Command::new("/bin/sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let mut quick = std::process::Command::new("/bin/sh")
        .args(["-c", "exit 0"])
        .spawn()
        .unwrap();

    assert_eq!(ended_before(&mut sleeper, Duration::from_millis(50)), None);
    assert!(sleeper.try_wait().unwrap().is_some());
    assert_eq!(
        ended_before(&mut quick, DRIVER_LIMIT).map(|status| status.code()),
        Some(Some(0))
    );
}

#[test]
fn releases_the_lock_and_exits_143_on_sigterm_during_the_update() {
    let (code, app, _folder) = signalled_update("own");

    assert_eq!(code, Some(143));
    assert!(!app.join("bin/update.lock").exists());
    assert_eq!(Store::new(&app).current().as_deref(), Some("0.2.1"));
}

#[test]
fn keeps_on_sigterm_the_lock_a_launcher_took_over() {
    let (code, app, _folder) = signalled_update(TAKEN_OVER);

    assert_eq!(code, Some(143));
    assert_eq!(
        fs::read_to_string(app.join("bin/update.lock/owner")).unwrap(),
        "4242\n"
    );
}

fn serve_until_download(tags: &str) -> (String, mpsc::Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let tags = tags.to_owned();
    let (downloading, started) = mpsc::channel();

    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            let mut line = String::new();

            let _read = reader.read_line(&mut request);

            while reader.read_line(&mut line).unwrap_or_default() > 0 && line != "\r\n" {
                line.clear();
            }

            if request.starts_with("GET /v") {
                let _sent = downloading.send(());
                let _closed = reader.read_line(&mut line);
            } else {
                let body = if request.contains("/dist-tags ") {
                    tags.as_str()
                } else {
                    "{}"
                };
                let _written = stream.write_all(response("200 OK", body).as_bytes());
            }
        }
    });

    (format!("http://{address}"), started)
}

fn signalled_during_download(args: &[&str]) -> (ExitStatus, bool, PathBuf, tempfile::TempDir) {
    use rustix::process::{Pid, Signal, kill_process};

    let folder = sandbox();
    let root = folder.path();
    let bin = root.join("bin");
    let app = root.join("app");
    let cache = root.join("cache");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(cache.join("0.3.0")).unwrap();
    let installed = root.join("installed");
    let body = binary_answering("0.2.1");
    fs::write(&installed, &body).unwrap();
    set_mode(&installed, 0o755);
    Store::new(&app)
        .install(&installed, &hash_of(&body), Origin::Release)
        .unwrap();
    fs::write(
        cache.join("0.3.0/checksums.txt"),
        format!("0.3.0 {} {}\n", asset_name(), hash_of(b"new")),
    )
    .unwrap();
    fs::write(
        root.join("plugins.json"),
        plugin_list("0.3.0", &cache, &[]).to_string(),
    )
    .unwrap();
    fs::write(
        root.join("marketplaces.json"),
        json!([{ "name": NAME, "source": "github", "repo": REPO, "ref": "stable" }]).to_string(),
    )
    .unwrap();
    fs::write(
        bin.join("claude"),
        format!(
            "#!/bin/sh\ncase \"$*\" in\n\"plugin list --json\") cat '{}' ;;\n\"plugin marketplace list --json\") cat '{}' ;;\n*) echo done ;;\nesac\n",
            root.join("plugins.json").display(),
            root.join("marketplaces.json").display()
        ),
    )
    .unwrap();
    set_mode(&bin.join("claude"), 0o755);
    fs::write(bin.join("git"), "#!/bin/sh\n").unwrap();
    set_mode(&bin.join("git"), 0o755);
    std::os::unix::fs::symlink("/bin/sh", bin.join("sh")).unwrap();
    std::os::unix::fs::symlink("/bin/cat", bin.join("cat")).unwrap();
    let (server, started) = serve_until_download(r#"{"latest":"0.3.0"}"#);

    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin!("bcct"))
        .args(args)
        .env_clear()
        .envs(support::coverage_env())
        .env("PATH", &bin)
        .env("HOME", root.join("home"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env("BETTER_CC_TELEGRAM_DIR", &app)
        .env("BETTER_CC_TELEGRAM_NPM_ROOT", &server)
        .env("BETTER_CC_TELEGRAM_RELEASES_ROOT", &server)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let reached = started.recv_timeout(Duration::from_secs(60));
    let held = app.join("bin/update.lock").is_dir();

    kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
    let status = child.wait().unwrap();

    assert_eq!(reached, Ok(()));

    (status, held, app, folder)
}

#[test]
fn releases_the_lock_on_sigterm_during_the_download_of_bcct_update() {
    let (status, held, app, _folder) = signalled_during_download(&["update"]);

    assert!(held);
    assert_eq!(status.signal(), Some(signal_hook::consts::SIGTERM));
    assert!(!app.join("bin/update.lock").exists());
    assert_eq!(Store::new(&app).current().as_deref(), Some("0.2.1"));
}

#[test]
fn releases_the_lock_on_sigterm_during_the_update_of_the_health_fix() {
    let (status, held, app, _folder) =
        signalled_during_download(&["health", "install", "--fix", "--only", "update"]);

    assert!(held);
    assert_eq!(status.signal(), Some(signal_hook::consts::SIGTERM));
    assert!(!app.join("bin/update.lock").exists());
    assert_eq!(Store::new(&app).current().as_deref(), Some("0.2.1"));
}

#[test]
fn refuses_while_the_plugin_installs_the_binary_in_the_background() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    let lock = fake.app.join("bin/update.lock");
    fs::create_dir(&lock).unwrap();
    fs::write(lock.join("download"), "partial").unwrap();

    assert_eq!(failed(&fake, &[]), BUSY);
    assert_eq!(
        *fake.calls.borrow(),
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert!(lock.join("download").is_file());
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.2.1"));
}

#[test]
fn takes_over_a_background_install_lock_older_than_ten_minutes() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    let lock = fake.app.join("bin/update.lock");
    fs::create_dir(&lock).unwrap();
    fs::File::open(&lock)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 60 + 5))
        .unwrap();

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.3.0"));
    assert!(!lock.exists());
}

#[test]
fn releases_the_lock_when_the_binary_download_fails() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    fake.assets.insert(
        format!("{RELEASES}/v0.3.0/{}", asset_name()),
        Err("timed out".to_owned()),
    );

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert!(outcome.err.contains("timed out"), "{}", outcome.err);
    assert!(!fake.app.join("bin/update.lock").exists());
    assert!(fake.app.join("bin/versions").is_dir());
}

#[test]
fn fails_with_could_not_remove_for_a_stale_lock_in_a_read_only_bin() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    let bin = fake.app.join("bin");
    let stale_lock = bin.join("update.lock");
    fs::create_dir(&stale_lock).unwrap();
    fs::File::open(&stale_lock)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();
    set_mode(&bin, 0o555);
    let removed = failed(&fake, &[]);
    set_mode(&bin, 0o755);

    assert_eq!(
        removed,
        format!("✘ Could not remove {}.\n", stale_lock.display())
    );
}

#[test]
fn removes_the_lock_it_made_when_its_owner_cannot_be_written() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    let lock = fake.app.join("bin/update.lock");

    let _previous = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o277));
    let refused = failed(&fake, &[]);
    let _restored = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));

    assert_eq!(refused, format!("✘ Could not save {}.\n", lock.display()));
    assert!(!lock.exists());
}

#[test]
fn fails_with_could_not_save_when_bin_is_a_file() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.3.0", None, &[])
        .release("0.3.0", "0.3.0", None);
    fs::create_dir_all(&fake.app).unwrap();
    fs::write(fake.app.join("bin"), "").unwrap();

    assert_eq!(
        failed(&fake, &[]),
        format!(
            "✘ Could not save {}.\n",
            fake.app.join("bin/update.lock").display()
        )
    );
}

fn unstable_fake(root: &Path) -> Fake {
    let fake = Fake::new(root)
        .tags(&json!({
            "latest": "0.2.1",
            "beta": "0.3.0-beta.2",
            "alpha": "0.4.0-alpha.1"
        }))
        .plugins("0.3.0-beta.1", Some("0.3.0-beta.2"), &[])
        .release("0.3.0-beta.2", "0.3.0-beta.2", None);
    fake.active("0.4.0-alpha.1");
    fake.active("0.3.0-beta.1");

    fake
}

#[test]
fn the_unstable_mode_brings_the_newest_version_of_any_stage_and_offers_to_clean_the_old_ones() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({
            "latest": "0.2.1",
            "beta": "0.3.0-beta.2",
            "alpha": "0.4.0-alpha.1"
        }))
        .plugins("0.3.0-beta.2", Some("0.4.0-alpha.1"), &[])
        .release("0.4.0-alpha.1", "0.4.0-alpha.1", None)
        .registered(Some(&format!("{REPO}#v0.3.0-beta.2")))
        .mode("unstable");
    fake.active("0.3.0-beta.1");
    fake.active("0.3.0-beta.2");

    let outcome = fake.run(&[], vec![Reply::Text("s".to_owned()), Reply::End], true);

    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n\
         ℹ Switching channel: #v0.3.0-beta.2 → #unstable\n\
         ✔ Plugins: 0.3.0-beta.2 → 0.4.0-alpha.1\n\
         ✔ Binary: 0.3.0-beta.2 → 0.4.0-alpha.1\n\
         ✔ Deleted 0.3.0-beta.1 and 0.3.0-beta.2.\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n\
         ⚠ Test version (alpha). For the stable one: 'bcct update stable'.\n"
    );
    assert_eq!(outcome.prompts.len(), 1, "{:?}", outcome.prompts);
    assert!(
        outcome.prompts[0].contains(
            "There are 3 test versions kept (0.3.0-beta.1, 0.3.0-beta.2, 0.4.0-alpha.1). Delete the ones not in use? (y/N):"
        ),
        "{:?}",
        outcome.prompts
    );
    assert!(
        outcome
            .calls
            .contains(&format!("plugin marketplace add {REPO}#unstable")),
        "{:?}",
        outcome.calls
    );
    assert_eq!(
        Store::new(&fake.app).unstable_versions(),
        vec!["0.4.0-alpha.1"]
    );
}

#[test]
fn outside_a_terminal_the_cleanup_is_never_asked() {
    let folder = sandbox();
    let fake = unstable_fake(folder.path());

    let outcome = fake.run(&["beta"], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(outcome.prompts, Vec::<String>::new());
    assert_eq!(Store::new(&fake.app).unstable_versions().len(), 3);
}

#[test]
fn a_declined_or_cancelled_cleanup_keeps_every_test_version() {
    let folder = sandbox();

    for reply in [Reply::Text("n".to_owned()), Reply::Cancel] {
        let fake = unstable_fake(folder.path());
        let outcome = fake.run(&["beta"], vec![reply.clone(), Reply::End], true);

        assert_eq!(outcome.code, 0, "{reply:?}");
        assert!(!outcome.out.contains("Deleted"), "{}", outcome.out);
        assert_eq!(Store::new(&fake.app).unstable_versions().len(), 3);
    }
}

#[test]
fn the_unstable_mode_on_the_newest_test_version_changes_nothing() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-beta.1" }))
        .plugins("0.3.0-beta.1", None, &[])
        .registered(Some(&format!("{REPO}#unstable")))
        .mode("unstable");
    fake.active("0.3.0-beta.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n○ Already on 0.3.0-beta.1.\n"
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
}

#[test]
fn the_stable_mode_moves_a_test_version_to_a_newest_stable_at_least_as_new() {
    let folder = sandbox();

    for (installed, stable) in [("0.3.0-beta.1", "0.3.0"), ("0.3.0-beta.1", "0.3.1")] {
        let fake = Fake::new(folder.path())
            .tags(&json!({ "latest": stable, "beta": installed }))
            .plugins(installed, Some(stable), &[])
            .release(stable, stable, None)
            .registered(Some(&format!("{REPO}#v{installed}")));
        fake.active(installed);

        let outcome = fake.run(&[], Vec::new(), false);

        assert_eq!(outcome.err, "", "{stable}");
        assert_eq!(
            outcome.out,
            format!(
                "Looking for versions on npm\n\
                 ℹ Switching channel: #v{installed} → #stable\n\
                 ✔ Plugins: {installed} → {stable}\n\
                 ✔ Binary: {installed} → {stable}\n\
                 It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
            )
        );
        assert_eq!(Store::new(&fake.app).current().as_deref(), Some(stable));
    }
}

const GOING_BACK: &str = "⚠ Going back from 0.4.0-beta.1 to 0.3.0, the newest stable, since the update mode is stable.\n";

fn newer_test_fake(root: &Path, registered: &str, plugins: &str) -> Fake {
    let fake = Fake::new(root)
        .tags(&json!({ "latest": "0.3.0", "beta": "0.4.0-beta.1" }))
        .plugins(plugins, Some("0.3.0"), &[])
        .release("0.3.0", "0.3.0", None)
        .registered(Some(registered));
    fs::write(
        &fake.settings,
        json!({
            "model": "opus",
            "extraKnownMarketplaces": {
                "better-claude-code-telegram": {
                    "source": { "source": "github", "repo": REPO, "ref": "v0.4.0-beta.1" },
                    "autoUpdate": false
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    fake.active("0.4.0-beta.1");

    fake
}

#[test]
fn goes_back_to_the_newest_stable_from_a_newer_test_version_in_the_stable_mode() {
    let folder = sandbox();
    let fake = newer_test_fake(
        folder.path(),
        &format!("{REPO}#v0.4.0-beta.1"),
        "0.4.0-beta.1",
    );

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        format!(
            "Looking for versions on npm\n\
             {GOING_BACK}\
             ℹ Switching channel: #v0.4.0-beta.1 → #stable\n\
             ✔ Plugins: 0.4.0-beta.1 → 0.3.0\n\
             ✔ Binary: 0.4.0-beta.1 → 0.3.0\n\
             It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
        )
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace remove better-claude-code-telegram".to_owned(),
            format!("plugin marketplace add {REPO}#stable"),
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            "plugin list --json".to_owned(),
        ]
    );
    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME],
        json!({
            "source": { "source": "github", "repo": REPO, "ref": "stable" },
            "autoUpdate": false
        })
    );
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.3.0"));
    assert_eq!(
        Store::new(&fake.app).unstable_versions(),
        vec!["0.4.0-beta.1"]
    );
}

#[test]
fn goes_back_through_the_plugin_update_when_the_marketplace_is_on_stable() {
    let folder = sandbox();
    let fake = newer_test_fake(folder.path(), &format!("{REPO}#stable"), "0.4.0-beta.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(
        outcome
            .out
            .starts_with(&format!("Looking for versions on npm\n{GOING_BACK}")),
        "{}",
        outcome.out
    );
    assert_eq!(
        outcome.calls[2..],
        [
            "plugin marketplace update better-claude-code-telegram".to_owned(),
            format!("plugin update {CHANNEL}"),
            format!("plugin update {HOOKS}"),
            format!("plugin update {BCCT}"),
            "plugin list --json".to_owned(),
        ]
    );
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.3.0"));
}

#[test]
fn takes_only_the_binary_back_when_the_plugins_already_went_back() {
    let folder = sandbox();
    let fake = newer_test_fake(folder.path(), &format!("{REPO}#stable"), "0.3.0");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        outcome.out,
        format!(
            "Looking for versions on npm\n\
             {GOING_BACK}\
             ✔ Binary: 0.4.0-beta.1 → 0.3.0\n\
             It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
        )
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.3.0"));
}

#[test]
fn takes_only_the_binary_back_for_a_stable_target_in_the_stable_mode() {
    let folder = sandbox();
    let fake = newer_test_fake(folder.path(), &format!("{REPO}#stable"), "0.3.0").mode("stable");

    let outcome = fake.run(&["stable"], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert_eq!(
        outcome.out,
        format!(
            "Looking for versions on npm\n\
             {GOING_BACK}\
             ✔ Binary: 0.4.0-beta.1 → 0.3.0\n\
             It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
        )
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(fake.config()["updateMode"], json!("stable"));
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.3.0"));
}

#[test]
fn takes_a_stable_target_back_without_the_warning_in_the_unstable_mode() {
    let folder = sandbox();
    let fake = newer_test_fake(folder.path(), &format!("{REPO}#stable"), "0.3.0").mode("unstable");

    let outcome = fake.run(&["stable"], Vec::new(), false);

    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(!outcome.out.contains(GOING_BACK), "{}", outcome.out);
    assert_eq!(Store::new(&fake.app).current().as_deref(), Some("0.3.0"));
}

#[test]
fn checks_the_way_back_to_the_newest_stable_without_changing_anything() {
    let folder = sandbox();
    let fake = newer_test_fake(
        folder.path(),
        &format!("{REPO}#v0.4.0-beta.1"),
        "0.4.0-beta.1",
    );
    let settings = fake.settings_value();

    let outcome = fake.run(&["--check"], Vec::new(), false);

    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        format!(
            "Looking for versions on npm\n\
             {GOING_BACK}\
             Would update from 0.4.0-beta.1 to 0.3.0 (plugins and binary).\n"
        )
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(fake.settings_value(), settings);
    assert_eq!(
        Store::new(&fake.app).current().as_deref(),
        Some("0.4.0-beta.1")
    );
}

#[test]
fn stops_before_going_back_when_git_or_the_settings_are_missing() {
    let folder = sandbox();
    let mut without_git = newer_test_fake(
        folder.path(),
        &format!("{REPO}#v0.4.0-beta.1"),
        "0.4.0-beta.1",
    );
    without_git.has_git = false;
    let outcome = without_git.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        "✘ git is not installed, and Claude Code needs it to update the plugins. Install git and run 'bcct update' again.\n"
    );
    assert_eq!(outcome.out, "Looking for versions on npm\n");

    let broken = newer_test_fake(
        folder.path(),
        &format!("{REPO}#v0.4.0-beta.1"),
        "0.4.0-beta.1",
    );
    fs::write(&broken.settings, "{broken").unwrap();

    assert_eq!(
        failed(&broken, &[]),
        format!(
            "✘ {} is not a valid JSON object. Fix it and run the setup again; nothing was changed.\n",
            broken.settings.display()
        )
    );
    assert_eq!(
        *broken.calls.borrow(),
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
    assert_eq!(
        Store::new(&broken.app).current().as_deref(),
        Some("0.4.0-beta.1")
    );
}

#[test]
fn the_unstable_mode_moves_the_marketplace_even_when_the_version_stays() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.1", Some("0.2.1"), &[])
        .mode("unstable");
    fake.active("0.2.1");

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n\
         ℹ Switching channel: #stable → #unstable\n\
         ✔ Plugins: 0.2.1 → 0.2.1\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace remove better-claude-code-telegram".to_owned(),
            format!("plugin marketplace add {REPO}#unstable"),
            format!("plugin install {CHANNEL} --scope user"),
            format!("plugin install {HOOKS} --scope user"),
            format!("plugin install {BCCT} --scope user"),
            "plugin list --json".to_owned(),
        ]
    );
}

#[test]
fn moves_a_missing_or_local_marketplace_to_the_ref_of_the_mode() {
    for registered in [None, Some("/home/dev/better-claude-code-telegram")] {
        let folder = sandbox();
        let fake = Fake::new(folder.path())
            .tags(&json!({ "latest": "0.2.1" }))
            .plugins("0.2.1", Some("0.2.1"), &[])
            .registered(registered);
        fake.active("0.2.1");

        let listed: Value = serde_json::from_str(&fake.marketplace_list()).unwrap();
        let outcome = fake.run(&[], Vec::new(), false);

        assert_eq!(
            listed.get(1).cloned(),
            registered.map(|path| json!({ "name": NAME, "source": "directory", "path": path })),
            "{listed}"
        );
        assert_eq!(outcome.code, 0, "{}", outcome.err);
        assert!(
            outcome.out.contains("ℹ Switching channel to #stable\n"),
            "{}",
            outcome.out
        );
        let add = format!("plugin marketplace add {REPO}#stable");
        let switch: Vec<String> = match registered {
            Some(_) => [
                "plugin marketplace remove better-claude-code-telegram".to_owned(),
                add,
            ]
            .into_iter()
            .chain([CHANNEL, HOOKS, BCCT].map(|id| format!("plugin install {id} --scope user")))
            .collect(),
            None => [add]
                .into_iter()
                .chain([CHANNEL, HOOKS, BCCT].map(|id| format!("plugin update {id}")))
                .collect(),
        };

        assert_eq!(outcome.calls[2..outcome.calls.len() - 1], switch);
        assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#stable")));
    }
}

fn unregistered_fake(root: &Path, newest: &str) -> Fake {
    let fake = Fake::new(root)
        .tags(&json!({ "latest": newest }))
        .plugins("0.2.1", Some(newest), &[BCCT])
        .registered(None);
    fake.active(newest);

    fake
}

#[test]
fn registers_the_missing_marketplace_again_when_the_version_is_current() {
    let folder = sandbox();
    let fake = unregistered_fake(folder.path(), "0.2.1");
    fs::write(
        fake.app.join("better-cc-telegram.json"),
        json!({ "autoUpdate": false }).to_string(),
    )
    .unwrap();

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(
        fake.settings_value()["extraKnownMarketplaces"][NAME],
        json!({
            "source": { "source": "github", "repo": REPO, "ref": "stable" },
            "autoUpdate": false
        })
    );
    assert_eq!(outcome.err, "");
    assert_eq!(outcome.code, 0);
    assert_eq!(
        outcome.out,
        "Looking for versions on npm\n\
         ℹ Switching channel to #stable\n\
         ✔ Plugins: 0.2.1 → 0.2.1\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
    );
    assert_eq!(
        outcome.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            format!("plugin marketplace add {REPO}#stable"),
            format!("plugin update {CHANNEL}"),
            format!("plugin update {HOOKS}"),
            format!("plugin update {BCCT}"),
            "plugin list --json".to_owned(),
        ]
    );
    assert!(!fake.app.join("update-switch.json").exists());

    fake.calls.borrow_mut().clear();
    let again = fake.run(&[], Vec::new(), false);

    assert_eq!(again.code, 0, "{}", again.err);
    assert_eq!(
        again.out,
        "Looking for versions on npm\n○ Already on 0.2.1, the newest stable.\n"
    );
    assert_eq!(
        again.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
}

#[test]
fn resumes_a_switch_that_stopped_after_registering_the_missing_marketplace() {
    let folder = sandbox();
    let mut fake = unregistered_fake(folder.path(), "0.2.2");
    fake.failing_call = Some("plugin update".to_owned());

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        format!("✘ Plugins: Failed: plugin update {CHANNEL}. Run 'bcct update' again.\n{RESUMES}")
    );
    assert_eq!(*fake.registered.borrow(), Some(format!("{REPO}#stable")));
    assert!(fake.app.join("update-switch.json").is_file());

    fake.failing_call = None;
    fake.calls.borrow_mut().clear();
    let resumed = fake.run(&[], Vec::new(), false);

    assert_eq!(resumed.err, "");
    assert_eq!(resumed.code, 0);
    assert_eq!(
        resumed.out,
        "Looking for versions on npm\n\
         ✔ Plugins: 0.2.1 → 0.2.2\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
    );
    assert_eq!(
        resumed.calls,
        vec![
            "plugin list --json".to_owned(),
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace update better-claude-code-telegram".to_owned(),
            format!("plugin update {CHANNEL}"),
            format!("plugin update {HOOKS}"),
            format!("plugin update {BCCT}"),
            "plugin list --json".to_owned(),
        ]
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

fn our_versions(fake: &Fake) -> Vec<(String, String)> {
    parse_plugins(&fake.plugin_list()).unwrap().versions
}

#[test]
fn repeats_the_plugin_update_a_resumed_switch_left_behind() {
    let folder = sandbox();
    let mut fake = unregistered_fake(folder.path(), "0.2.2");
    fake.failing_call = Some(format!("plugin update {BCCT}"));

    let outcome = fake.run(&[], Vec::new(), false);

    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome.err,
        format!("✘ Plugins: Failed: plugin update {BCCT}. Run 'bcct update' again.\n{RESUMES}")
    );
    assert!(fake.app.join("update-switch.json").is_file());

    fake.failing_call = None;
    fake.calls.borrow_mut().clear();
    let resumed = fake.run(&[], Vec::new(), false);

    assert_eq!(resumed.err, "");
    assert_eq!(resumed.code, 0);
    assert_eq!(
        resumed.out,
        "Looking for versions on npm\n\
         ✔ Plugins: 0.2.1 → 0.2.2\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
    );
    assert_eq!(
        resumed.calls,
        vec![
            "plugin list --json".to_owned(),
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace update better-claude-code-telegram".to_owned(),
            format!("plugin update {CHANNEL}"),
            format!("plugin update {HOOKS}"),
            format!("plugin update {BCCT}"),
            "plugin list --json".to_owned(),
        ]
    );
    assert!(
        our_versions(&fake)
            .iter()
            .all(|(_, version)| version == "0.2.2")
    );
    assert!(!fake.app.join("update-switch.json").exists());
}

#[test]
fn keeps_the_marketplace_error_when_its_list_is_unreadable() {
    let folder = sandbox();
    let mut fake = unregistered_fake(folder.path(), "0.2.1");
    fake.marketplaces_error = Some(UNREADABLE);

    assert_eq!(
        failed(&fake, &[]),
        format!(
            "✘ Plugins: Failed to remove marketplace: {UNREADABLE}. Run 'bcct update' again.\n{RESUMES}"
        )
    );
    assert_eq!(
        *fake.calls.borrow(),
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace remove better-claude-code-telegram".to_owned(),
        ]
    );
}

#[test]
fn the_unstable_mode_without_any_version_reports_the_list() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "dev": "9.0.0" }))
        .plugins("0.2.1", None, &[])
        .mode("unstable");

    assert_eq!(
        failed(&fake, &[]),
        "✘ The version list came in an unexpected format. Try again in a moment.\n"
    );
}

#[test]
fn the_stable_mode_without_a_stable_version_says_so() {
    let folder = sandbox();
    let fake = Fake::new(folder.path())
        .tags(&json!({ "beta": "0.3.0-beta.2", "alpha": "0.4.0-alpha.1" }))
        .plugins("0.3.0-beta.1", None, &[]);
    fake.active("0.3.0-beta.1");

    assert_eq!(failed(&fake, &[]), "✘ There is no stable version yet.\n");
}

fn failed(fake: &Fake, list: &[&str]) -> String {
    let outcome = fake.run(list, Vec::new(), false);

    assert_eq!(outcome.code, 1, "{}", outcome.out);
    outcome.err
}

#[test]
fn a_broken_version_list_is_reported_without_changing_anything() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path()).plugins("0.2.1", None, &[]);

    fake.responses
        .insert(DIST_TAGS.to_owned(), Err("timed out".to_owned()));
    assert_eq!(
        failed(&fake, &[]),
        "✘ Could not fetch the versions from npm (timed out). Try again.\n"
    );

    fake.responses
        .insert(DIST_TAGS.to_owned(), Ok((500, Vec::new())));
    assert_eq!(
        failed(&fake, &[]),
        "✘ Could not fetch the versions from npm (HTTP 500). Try again.\n"
    );

    let bad = "✘ The version list came in an unexpected format. Try again in a moment.\n";

    fake.responses
        .insert(DIST_TAGS.to_owned(), Ok((404, Vec::new())));
    assert_eq!(failed(&fake, &[]), bad);

    fake.responses
        .insert(DIST_TAGS.to_owned(), Ok((200, b"<html>".to_vec())));
    assert_eq!(failed(&fake, &[]), bad);
    assert_eq!(
        *fake.calls.borrow(),
        vec!["plugin list --json".to_owned(); 4]
    );
}

#[test]
fn a_missing_version_or_channel_names_what_exists() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1", "beta": "0.3.0-rc.1" }))
        .plugins("0.2.1", None, &[]);

    assert_eq!(
        failed(&fake, &["9.9.9"]),
        "✘ Version 9.9.9 does not exist. Newest: stable 0.2.1, beta 0.3.0-rc.1.\n"
    );
    assert_eq!(
        failed(&fake, &["alpha"]),
        "✘ There is no alpha version yet.\n"
    );

    fake.responses.insert(
        format!("{PACKAGE_URL}9.9.9"),
        Err("connection failed".to_owned()),
    );
    assert_eq!(
        failed(&fake, &["9.9.9"]),
        "✘ Could not fetch the versions from npm (connection failed). Try again.\n"
    );

    let empty = Fake::new(folder.path())
        .tags(&json!({}))
        .plugins("0.2.1", None, &[]);
    assert_eq!(failed(&empty, &[]), "✘ There is no stable version yet.\n");
}

#[test]
fn missing_plugins_claude_or_git_stop_before_any_change() {
    let folder = sandbox();
    let base = || {
        Fake::new(folder.path())
            .tags(&json!({ "latest": "0.3.0" }))
            .plugins("0.2.1", None, &[])
    };
    let no_plugins =
        "✘ The plugins are not installed. Run 'npx @pedromondek/better-claude-code-telegram'.\n";

    let mut without_claude = base();
    without_claude.has_claude = false;
    assert_eq!(failed(&without_claude, &[]), no_plugins);

    let mut without_hooks = base();
    without_hooks.plugins_before = json!([{ "id": CHANNEL, "version": "0.2.1" }]);
    assert_eq!(failed(&without_hooks, &[]), no_plugins);

    let mut without_git = base();
    without_git.has_git = false;
    assert_eq!(
        failed(&without_git, &[]),
        "✘ git is not installed, and Claude Code needs it to update the plugins. Install git and run 'bcct update' again.\n"
    );
    assert_eq!(
        *without_git.calls.borrow(),
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
}

#[test]
fn a_claude_step_that_fails_stops_with_its_line() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[]);
    fake.failing_call = Some(format!("plugin update {HOOKS}"));

    assert_eq!(
        failed(&fake, &[]),
        format!("✘ Plugins: Failed: plugin update {HOOKS}. Run 'bcct update' again.\n")
    );
    assert!(
        !fake
            .calls
            .borrow()
            .contains(&format!("plugin update {BCCT}"))
    );
}

#[test]
fn refuses_an_older_stable_while_another_plugin_is_past_it() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.2.1" }))
        .plugins("0.2.0", Some("0.2.0"), &[])
        .release("0.2.0", "0.2.0", None);
    for plugin in fake.plugins_before.as_array_mut().unwrap() {
        if plugin["id"] == BCCT {
            plugin["version"] = json!("0.2.1");
        }
    }
    fake.responses
        .insert(format!("{PACKAGE_URL}0.2.0"), Ok((200, b"{}".to_vec())));
    fake.active("0.2.0");

    let outcome = fake.run(&["0.2.0"], Vec::new(), false);

    assert_eq!(outcome.code, 1, "{}", outcome.out);
    assert_eq!(
        outcome.err,
        "✘ Only the newest stable (0.2.1) can be installed, not 0.2.0. Run 'bcct update stable'.\n"
    );
    assert_eq!(
        outcome.calls,
        vec!["plugin list --json".to_owned(), LISTED.to_owned()]
    );
}

#[test]
fn updates_the_plugin_a_cut_off_update_left_behind() {
    let folder = sandbox();
    let mut fake = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[])
        .release("0.3.0", "0.3.0", None);
    fake.active("0.2.1");
    fake.failing_call = Some(format!("plugin update {BCCT}"));

    assert_eq!(
        failed(&fake, &[]),
        format!("✘ Plugins: Failed: plugin update {BCCT}. Run 'bcct update' again.\n")
    );

    fake.failing_call = None;
    fake.calls.borrow_mut().clear();
    let again = fake.run(&[], Vec::new(), false);

    assert_eq!(again.err, "");
    assert_eq!(again.code, 0);
    assert_eq!(
        again.out,
        "Looking for versions on npm\n\
         ✔ Plugins: 0.2.1 → 0.3.0\n\
         ✔ Binary: 0.2.1 → 0.3.0\n\
         It applies to new Claude Code sessions; in open ones, run /reload-plugins.\n"
    );
    assert_eq!(
        again.calls,
        vec![
            "plugin list --json".to_owned(),
            LISTED.to_owned(),
            "plugin marketplace update better-claude-code-telegram".to_owned(),
            format!("plugin update {CHANNEL}"),
            format!("plugin update {HOOKS}"),
            format!("plugin update {BCCT}"),
            "plugin list --json".to_owned(),
        ]
    );
    assert!(
        our_versions(&fake)
            .iter()
            .all(|(_, version)| version == "0.3.0")
    );
}

#[test]
fn plugins_that_stay_behind_or_bring_no_hash_stop_before_the_binary() {
    let folder = sandbox();
    let stayed = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.2.1"), &[]);

    assert_eq!(
        failed(&stayed, &[]),
        "✘ The telegram-hooks plugin stayed on 0.2.1, not 0.3.0. Run 'bcct update' again.\n"
    );

    let bcct_stayed = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[]);
    bcct_stayed.plugins_after.borrow_mut().as_mut().unwrap()[2]["version"] = json!("0.2.1");

    assert_eq!(
        failed(&bcct_stayed, &[]),
        "✘ The bcct plugin stayed on 0.2.1, not 0.3.0. Run 'bcct update' again.\n"
    );

    let no_hash = Fake::new(folder.path())
        .tags(&json!({ "latest": "0.3.0" }))
        .plugins("0.2.1", Some("0.3.0"), &[]);

    assert_eq!(
        failed(&no_hash, &[]),
        format!("✘ Plugin 0.3.0 has no binary hash for {}.\n", platform())
    );
}

#[test]
fn a_binary_that_fails_to_download_or_install_keeps_the_old_one_active() {
    let folder = sandbox();
    let make = |answers: &str, hash: Option<&str>| {
        let fake = Fake::new(folder.path())
            .tags(&json!({ "latest": "0.3.0" }))
            .plugins("0.3.0", None, &[])
            .release("0.3.0", answers, hash);
        fake.active("0.2.1");
        fake
    };
    let tail = "The plugins are already on 0.3.0. Run 'bcct update' again.\n";

    let mut unreachable = make("0.3.0", None);
    unreachable.assets.insert(
        format!("{RELEASES}/v0.3.0/{}", asset_name()),
        Err("timed out".to_owned()),
    );
    assert_eq!(
        failed(&unreachable, &[]),
        format!("✘ Binary: could not download 0.3.0 from GitHub (timed out). {tail}")
    );

    let mut missing = make("0.3.0", None);
    missing.assets.clear();
    assert_eq!(
        failed(&missing, &[]),
        format!("✘ Binary: could not download 0.3.0 from GitHub (HTTP 404). {tail}")
    );

    let zeros = "0".repeat(64);
    assert_eq!(
        failed(&make("0.3.0", Some(&zeros)), &[]),
        format!("✘ Binary: could not install 0.3.0 (hash mismatch). {tail}")
    );
    assert_eq!(
        failed(&make("other", None), &[]),
        format!("✘ Binary: could not install 0.3.0 (did not answer as bcct 0.3.0). {tail}")
    );
    assert_eq!(
        Store::new(&folder.path().join("app")).current().as_deref(),
        Some("0.2.1")
    );
}

#[test]
fn a_versions_folder_without_write_permission_fails_the_binary_step() {
    let folder = sandbox();
    let tail = "The plugins are already on 0.3.0. Run 'bcct update' again.\n";
    let make = || {
        let fake = Fake::new(folder.path())
            .tags(&json!({ "latest": "0.3.0" }))
            .plugins("0.3.0", None, &[])
            .release("0.3.0", "0.3.0", None);
        fake.active("0.2.1");
        fake
    };
    let versions = folder.path().join("app/bin/versions");

    let before = make();
    set_mode(&versions, 0o555);
    let locked = failed(&before, &[]);
    set_mode(&versions, 0o755);

    assert_eq!(
        locked,
        format!("✘ Binary: could not download 0.3.0 from GitHub (permission denied). {tail}")
    );

    let mut during = make();
    during.lock_versions_after_download = true;
    let installing = failed(&during, &[]);
    set_mode(&versions, 0o755);

    assert_eq!(
        installing,
        format!("✘ Binary: could not install 0.3.0 (permission denied). {tail}")
    );
}

#[test]
fn the_npm_platform_names_follow_the_npm_packages() {
    assert_eq!(npm_platform("linux", "x86_64"), "linux-x64");
    assert_eq!(npm_platform("macos", "aarch64"), "darwin-arm64");
    assert_eq!(npm_platform("windows", "x86_64"), "win32-x64");
    assert_eq!(npm_platform("freebsd", "riscv64"), "freebsd-riscv64");
}

#[test]
fn the_http_errors_become_a_short_reason() {
    assert_eq!(
        reason_of(&ureq::Error::Timeout(ureq::Timeout::Global)),
        "timed out"
    );
    assert_eq!(
        reason_of(&ureq::Error::Io(std::io::Error::from(
            std::io::ErrorKind::ConnectionRefused
        ))),
        "connection refused"
    );
    assert_eq!(reason_of(&ureq::Error::HostNotFound), "host not found");
    assert_eq!(
        reason_of(&ureq::Error::ConnectionFailed),
        "connection failed"
    );
    assert_eq!(reason_of(&ureq::Error::TooManyRedirects), "request failed");
}

#[test]
fn the_world_and_the_screen_show_only_their_plain_fields() {
    let folder = sandbox();
    let settings = folder.path().join("settings.json");
    let world = World {
        app_dir: folder.path(),
        settings_file: &settings,
        running: "0.1.0",
        claude: &|_| String::new(),
        has_command: &|_| false,
        get: &|_| Err(String::new()),
        download: &|_, _| Ok(200),
        pending_options: &|_| String::new(),
        npm_root: NPM,
        releases_root: RELEASES,
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let screen = Screen {
        out: &mut out,
        err: &mut err,
        colorize_out: true,
        colorize_err: false,
    };

    assert!(format!("{world:?}").contains("npm_root: \"https://npm.test\""));
    assert!(format!("{screen:?}").contains("colorize_out: true"));
    assert!(format!("{:?}", HeldLock::default()).starts_with("HeldLock("));
}

fn quiet_world_result(get: Getter<'_>, running: &str) -> Result<(), String> {
    let folder = sandbox();
    let list = plugin_list("0.2.1", &folder.path().join("cache"), &[]).to_string();
    let world = World {
        app_dir: &folder.path().join("app"),
        settings_file: &folder.path().join("settings.json"),
        running,
        claude: &|_| list.clone(),
        has_command: &|_| true,
        get,
        download: &|_, _| Ok(404),
        pending_options: &|_| String::new(),
        npm_root: NPM,
        releases_root: RELEASES,
    };

    quietly(
        &world,
        messages_for(Locale::EnUs),
        "0.2.1",
        &HeldLock::default(),
    )
}

#[test]
fn the_quiet_update_gives_only_the_reason_when_it_fails() {
    assert_eq!(
        quiet_world_result(&|_| Err("timed out".to_owned()), "0.2.1"),
        Err("Could not fetch the versions from npm (timed out). Try again.".to_owned())
    );
    assert_eq!(
        quiet_world_result(
            &|url| {
                if url == DIST_TAGS {
                    Ok((200, br#"{"latest":"0.2.1"}"#.to_vec()))
                } else {
                    Ok((200, Vec::new()))
                }
            },
            "0.2.1"
        ),
        Ok(())
    );
}

#[test]
fn runs_the_quiet_update_of_the_binary_on_the_health_fix() {
    let folder = sandbox();
    let root = folder.path();
    let bin = root.join("bin");
    let store = Store::new(&root.join("app"));
    fs::create_dir_all(&bin).unwrap();
    let installed = root.join("installed");
    let body = binary_answering("0.1.0");
    fs::write(&installed, &body).unwrap();
    set_mode(&installed, 0o755);
    store
        .install(&installed, &hash_of(&body), Origin::Release)
        .unwrap();
    fs::write(
        root.join("plugins.json"),
        plugin_list("0.2.0", &root.join("cache"), &[]).to_string(),
    )
    .unwrap();
    fs::write(
        bin.join("claude"),
        format!(
            "#!/bin/sh\nif [ \"$3\" = --json ]; then cat '{}'; else printf '%s\\n' {CHANNEL} {HOOKS}; fi\n",
            root.join("plugins.json").display()
        ),
    )
    .unwrap();
    set_mode(&bin.join("claude"), 0o755);
    std::os::unix::fs::symlink("/bin/sh", bin.join("sh")).unwrap();
    std::os::unix::fs::symlink("/bin/cat", bin.join("cat")).unwrap();
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };

    let output = cargo_bin_cmd!("bcct")
        .args(["health", "install", "--fix", "--only", "update"])
        .env_clear()
        .envs(support::coverage_env())
        .env("PATH", &bin)
        .env("HOME", root.join("home"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env("BETTER_CC_TELEGRAM_DIR", root.join("app"))
        .env("BETTER_CC_TELEGRAM_NPM_ROOT", &closed)
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);

    assert!(
        shown.contains("✘ Version: the plugin is on 0.2.0 and the binary on 0.1.0."),
        "{shown}"
    );
    assert!(
        shown.contains("Could not fetch the versions from npm ("),
        "{shown}"
    );
}

#[test]
fn wrong_arguments_show_the_usage_and_exit_2() {
    let folder = sandbox();
    let fake = Fake::new(folder.path());

    for list in [vec!["--yes"], vec!["beta", "alpha"], vec!["nightly"]] {
        let outcome = fake.run(&list, Vec::new(), false);

        assert_eq!(outcome.code, 2, "{list:?}");
        assert_eq!(
            outcome.err,
            "Usage: bcct update [stable|beta|alpha|<version>] [--check]\n"
        );
        assert_eq!(outcome.out, "");
    }
}

fn serve(responses: Vec<String>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();

    thread::spawn(move || {
        for (stream, response) in listener.incoming().zip(responses) {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();

            while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                line.clear();
            }

            let _written = stream.write_all(response.as_bytes());
        }
    });

    format!("http://{address}")
}

fn response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn the_http_helpers_return_the_status_and_the_body() {
    let root = serve(vec![
        response("200 OK", "{\"latest\":\"0.3.0\"}"),
        response("404 Not Found", ""),
        response("200 OK", "binary bytes"),
        response("404 Not Found", ""),
    ]);
    let folder = sandbox();
    let file = folder.path().join("downloaded");

    assert_eq!(
        http_get(&format!("{root}/tags")),
        Ok((200, b"{\"latest\":\"0.3.0\"}".to_vec()))
    );
    assert_eq!(
        http_get(&format!("{root}/missing")).map(|(status, _)| status),
        Ok(404)
    );
    assert_eq!(http_download(&format!("{root}/asset"), &file), Ok(200));
    assert_eq!(fs::read(&file).unwrap(), b"binary bytes");
    assert_eq!(
        http_download(&format!("{root}/gone"), &folder.path().join("gone")),
        Ok(404)
    );
    assert!(!folder.path().join("gone").exists());
}

#[test]
fn the_http_helpers_take_a_list_and_a_binary_bigger_than_a_few_kilobytes() {
    let list = format!("{{\"latest\":\"{}\"}}", "0".repeat(8 * 1024));
    let binary = "b".repeat(2 * 1024 * 1024);
    let root = serve(vec![response("200 OK", &list), response("200 OK", &binary)]);
    let folder = sandbox();
    let file = folder.path().join("big");

    assert_eq!(
        http_get(&format!("{root}/tags")).map(|(_, body)| body.len()),
        Ok(list.len())
    );
    assert_eq!(http_download(&format!("{root}/asset"), &file), Ok(200));
    assert_eq!(fs::metadata(&file).unwrap().len(), 2 * 1024 * 1024);
}

#[test]
fn the_http_helpers_fail_on_a_body_too_big_cut_short_or_with_nowhere_to_go() {
    let big = "x".repeat(2 * 1024 * 1024);
    let root = serve(vec![
        response("200 OK", &big),
        response("200 OK", "binary"),
        "HTTP/1.1 200 OK\r\ncontent-length: 100\r\nconnection: close\r\n\r\nshort".to_owned(),
    ]);
    let folder = sandbox();

    assert_eq!(
        http_get(&format!("{root}/tags")),
        Err("request failed".to_owned())
    );
    assert_eq!(
        http_download(
            &format!("{root}/asset"),
            &folder.path().join("missing/file")
        ),
        Err("entity not found".to_owned())
    );
    assert!(http_download(&format!("{root}/cut"), &folder.path().join("cut")).is_err());
}

#[test]
fn the_http_helpers_turn_connection_errors_into_a_short_reason() {
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let folder = sandbox();

    assert!(http_get(&format!("{closed}/tags")).is_err());
    assert!(http_download(&format!("{closed}/asset"), &folder.path().join("x")).is_err());
    assert!(http_get("http://bcct.invalid/tags").is_err());
}

#[test]
fn stops_the_resumed_switch_of_the_binary_on_a_plugin_at_a_project_scope() {
    let folder = sandbox();
    let root = folder.path();
    let bin = root.join("bin");
    let app = root.join("app");
    let project = root.join("project");
    let log = root.join("claude.log");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&app).unwrap();
    let mut plugins = plugin_list("0.2.1", &root.join("cache"), &[]);
    plugins[0]["scope"] = json!("project");
    plugins[0]["projectPath"] = json!(project.display().to_string());
    fs::write(root.join("plugins.json"), plugins.to_string()).unwrap();
    fs::write(
        root.join("marketplaces.json"),
        json!([{ "name": NAME, "source": "github", "repo": REPO, "ref": "stable" }]).to_string(),
    )
    .unwrap();
    fs::write(
        app.join("update-switch.json"),
        json!({
            "source": format!("{REPO}#stable"),
            "autoUpdate": true,
            "plugins": [{ "id": CHANNEL, "enabled": true }]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        bin.join("claude"),
        format!(
            "#!/bin/sh\necho \"$PWD $*\" >> '{}'\ncase \"$*\" in\n\"plugin list --json\") cat '{}' ;;\n\"plugin marketplace list --json\") cat '{}' ;;\n*) echo done ;;\nesac\n",
            log.display(),
            root.join("plugins.json").display(),
            root.join("marketplaces.json").display()
        ),
    )
    .unwrap();
    set_mode(&bin.join("claude"), 0o755);
    fs::write(bin.join("git"), "#!/bin/sh\n").unwrap();
    set_mode(&bin.join("git"), 0o755);
    std::os::unix::fs::symlink("/bin/sh", bin.join("sh")).unwrap();
    std::os::unix::fs::symlink("/bin/cat", bin.join("cat")).unwrap();
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };

    let output = cargo_bin_cmd!("bcct")
        .arg("update")
        .env_clear()
        .envs(support::coverage_env())
        .env("PATH", &bin)
        .env("HOME", root.join("home"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env("BETTER_CC_TELEGRAM_DIR", &app)
        .env("BETTER_CC_TELEGRAM_NPM_ROOT", &closed)
        .output()
        .unwrap();
    let calls = fs::read_to_string(&log).unwrap();

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(&format!(
            "✘ Plugins: {CHANNEL} is installed at the project scope of {}, and bcct works only at the user scope",
            project.display()
        )),
        "{output:?}"
    );
    assert_eq!(calls.lines().count(), 1, "{calls}");
    assert!(calls.ends_with(" plugin list --json\n"), "{calls}");
    assert!(app.join("update-switch.json").is_file());
}

#[test]
fn reads_the_roots_of_the_update_from_the_environment() {
    let folder = sandbox();
    let root = serve(vec![response("500 Internal Server Error", "")]);
    let installed = folder.path().join("installed");
    fs::create_dir_all(&installed).unwrap();
    fs::write(
        installed.join("claude"),
        format!(
            "#!/bin/sh\necho '{}'\n",
            json!([{ "id": HOOKS, "version": "0.2.1", "installPath": "/plugins/hooks" }])
        ),
    )
    .unwrap();
    set_mode(&installed.join("claude"), 0o755);
    std::os::unix::fs::symlink("/bin/sh", installed.join("sh")).unwrap();

    let output = cargo_bin_cmd!("bcct")
        .arg("update")
        .env_clear()
        .envs(support::coverage_env())
        .env("PATH", &installed)
        .env("HOME", folder.path().join("home"))
        .env("CLAUDE_CONFIG_DIR", folder.path().join("claude"))
        .env("BETTER_CC_TELEGRAM_NPM_ROOT", format!("{root}/"))
        .env("BETTER_CC_TELEGRAM_RELEASES_ROOT", "")
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Looking for versions on npm\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "✘ Could not fetch the versions from npm (HTTP 500). Try again.\n"
    );

    let bin = folder.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let called = folder.path().join("claude-called");
    fs::write(
        bin.join("claude"),
        format!(
            "#!/bin/sh\n: > '{}'\necho '[]'\necho 'note' >&2\n",
            called.display()
        ),
    )
    .unwrap();
    set_mode(&bin.join("claude"), 0o755);
    std::os::unix::fs::symlink("/bin/sh", bin.join("sh")).unwrap();
    let tags = serve(vec![response("200 OK", "{\"latest\":\"0.3.0\"}")]);
    let listed = cargo_bin_cmd!("bcct")
        .args(["update", "stable"])
        .env_clear()
        .envs(support::coverage_env())
        .env("PATH", &bin)
        .env("HOME", folder.path().join("home"))
        .env("CLAUDE_CONFIG_DIR", folder.path().join("claude"))
        .env("BETTER_CC_TELEGRAM_NPM_ROOT", &tags)
        .output()
        .unwrap();

    assert_eq!(listed.status.code(), Some(1));
    assert!(called.exists());
    assert_eq!(
        String::from_utf8_lossy(&listed.stderr),
        "✘ The plugins are not installed. Run 'npx @pedromondek/better-claude-code-telegram'.\n"
    );

    let usage = cargo_bin_cmd!("bcct")
        .args(["update", "--yes"])
        .env_clear()
        .envs(support::coverage_env())
        .env("HOME", folder.path().join("home"))
        .env("CLAUDE_CONFIG_DIR", folder.path().join("claude"))
        .output()
        .unwrap();

    assert_eq!(usage.status.code(), Some(2));
}
