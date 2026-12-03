use std::ffi::OsString;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use semver::Version;
use serde_json::{Map, Value};

use crate::config::{UPDATE_MODE_KEY, UpdateMode, read_auto_update, read_config, read_update_mode};
use crate::files::{FileFailure, create_private_dir};
use crate::health_fix::newer_of;
use crate::install::{
    MARKETPLACE_NAME, MARKETPLACE_REPO, System, marketplace_source, pinned_source,
};
use crate::journal::Journal;
use crate::launcher_update::{LOCK_OWNER_FILE, lock_alive, takeover_guards};
use crate::messages::{Messages, messages_for};
use crate::prompt::{FakePrompter, Prompter, create_prompter};
use crate::self_install::{Channel, DOWNLOAD_PREFIX, InstallError, Origin, Store};
use crate::settings::saved_auto_update;
use crate::setup::{HOOKS_PLUGIN_ID, SetupPaths, has_command, read_settings, setup_locale};
use crate::setup_files::update_config;
use crate::setup_run::PENDING_FLAG;
use crate::signals;
use crate::ui::{fail, info, should_colorize, skipped, success, warn};

mod check;
mod installed;
mod registration;
mod switch;
mod switch_record;

use check::CheckPlan;
pub use installed::{Installed, Scope};
use registration::Registration;
pub use switch_record::{keep_switch_auto_update, switch_record_file};

#[macro_export]
macro_rules! update_command {
    () => {
        "bcct update"
    };
}

pub const UPDATE_COMMAND: &str = crate::update_command!();
pub const NPM_ROOT_ENV: &str = "BETTER_CC_TELEGRAM_NPM_ROOT";
pub const RELEASES_ROOT_ENV: &str = "BETTER_CC_TELEGRAM_RELEASES_ROOT";

const NPM_ROOT: &str = "https://registry.npmjs.org";
const PACKAGE: &str = crate::package::NPM_PACKAGE;
const CHECKSUMS_FILE: &str = "checksums.txt";
const CHECK_FLAG: &str = "--check";
const SETUP_SUBCOMMAND: &str = "setup";
const DOWNLOAD_LIMIT: u64 = 256 * 1024 * 1024;
const LIST_LIMIT: u64 = 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const BODY_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_REDIRECTS: u32 = 10;
const HTTP_OK: u16 = 200;
const HTTP_NOT_FOUND: u16 = 404;
const FAILURE_MARK: char = '✘';
const GITHUB_SOURCE: &str = "github";
const NAME_KEY: &str = "name";
const SOURCE_KEY: &str = "source";
const REPO_KEY: &str = "repo";
const REF_KEY: &str = "ref";
const ID_KEY: &str = "id";
const VERSION_KEY: &str = "version";
const SUCCESS: u8 = 0;
const FAILURE: u8 = 1;
const USAGE: u8 = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Newest {
    pub stable: Option<String>,
    pub beta: Option<String>,
    pub alpha: Option<String>,
}

impl Newest {
    #[must_use]
    pub fn of(&self, channel: Channel) -> Option<&str> {
        match channel {
            Channel::Stable => self.stable.as_deref(),
            Channel::Beta => self.beta.as_deref(),
            Channel::Alpha => self.alpha.as_deref(),
        }
    }

    #[must_use]
    pub fn published(&self) -> Option<&str> {
        Channel::ALL
            .into_iter()
            .filter_map(|channel| self.of(channel))
            .filter_map(|version| Version::parse(version).ok().map(|parsed| (parsed, version)))
            .max_by(|(left, _), (right, _)| left.cmp(right))
            .map(|(_, version)| version)
    }

    #[must_use]
    pub fn followed_by(&self, mode: UpdateMode) -> Option<&str> {
        match mode {
            UpdateMode::Stable => self.stable.as_deref(),
            UpdateMode::Unstable => self.published(),
        }
    }
}

#[must_use]
pub fn planned_mode(mode: UpdateMode, wanted: &Wanted, target: &str) -> UpdateMode {
    if *wanted != Wanted::Default && Channel::of(target).is_unstable() {
        UpdateMode::Unstable
    } else {
        mode
    }
}

#[must_use]
pub fn newer_installed(newest_stable: &str, binary: &str, plugin: &str) -> Option<String> {
    let installed = newer_of(binary, plugin);
    let newer = Version::parse(&installed).ok()? > Version::parse(newest_stable).ok()?;

    newer.then_some(installed)
}

fn github_source(repo: &str, reference: Option<&str>) -> Value {
    let mut value = Map::from_iter([
        (SOURCE_KEY.to_owned(), Value::from(GITHUB_SOURCE)),
        (REPO_KEY.to_owned(), Value::from(repo)),
    ]);

    if let Some(reference) = reference {
        value.insert(REF_KEY.to_owned(), Value::from(reference));
    }

    Value::Object(value)
}

#[must_use]
pub fn followed_source(mode: UpdateMode, wanted: &Wanted, target: &str, newest: &Newest) -> String {
    if *wanted == Wanted::Default || newest.followed_by(mode) == Some(target) {
        marketplace_source(mode)
    } else {
        pinned_source(target)
    }
}

#[must_use]
pub fn registered_marketplace(text: &str) -> Option<Value> {
    let list: Value = serde_json::from_str(text).ok()?;
    let ours = list
        .as_array()?
        .iter()
        .find(|entry| entry[NAME_KEY].as_str() == Some(MARKETPLACE_NAME))?;

    if ours[SOURCE_KEY].as_str() != Some(GITHUB_SOURCE) {
        return None;
    }

    Some(github_source(
        ours[REPO_KEY].as_str()?,
        ours[REF_KEY].as_str(),
    ))
}

#[must_use]
pub fn lists_marketplace(text: &str) -> Option<bool> {
    let list: Value = serde_json::from_str(text).ok()?;

    Some(
        list.as_array()?
            .iter()
            .any(|entry| entry[NAME_KEY].as_str() == Some(MARKETPLACE_NAME)),
    )
}

#[must_use]
pub fn registered_source(text: &str) -> Option<String> {
    let source = registered_marketplace(text)?;
    let repo = source.get(REPO_KEY).and_then(Value::as_str)?;

    Some(source.get(REF_KEY).and_then(Value::as_str).map_or_else(
        || repo.to_owned(),
        |reference| format!("{repo}#{reference}"),
    ))
}

#[must_use]
pub fn shown_source(source: &str) -> String {
    source.rsplit_once('#').map_or_else(
        || source.to_owned(),
        |(_, reference)| format!("#{reference}"),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    Default,
    Channel(Channel),
    Version(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub wanted: Wanted,
    pub check: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugins {
    pub ids: Vec<Installed>,
    pub versions: Vec<(String, String)>,
    pub hooks_version: String,
    pub hooks_path: PathBuf,
}

impl Plugins {
    #[must_use]
    pub fn lagging(&self, target: &str) -> Option<(&str, &str)> {
        self.versions
            .iter()
            .filter(|(_, version)| version != target)
            .min_by_key(|(id, _)| id != HOOKS_PLUGIN_ID)
            .map(|(id, version)| (id.as_str(), version.as_str()))
    }
}

pub type Getter<'a> = &'a dyn Fn(&str) -> Result<(u16, Vec<u8>), String>;

pub struct World<'a> {
    pub app_dir: &'a Path,
    pub settings_file: &'a Path,
    pub running: &'a str,
    pub claude: &'a dyn Fn(&[&str]) -> String,
    pub has_command: &'a dyn Fn(&str) -> bool,
    pub get: Getter<'a>,
    pub download: &'a dyn Fn(&str, &Path) -> Result<u16, String>,
    pub pending_options: &'a dyn Fn(&Path) -> String,
    pub npm_root: &'a str,
    pub releases_root: &'a str,
}

impl std::fmt::Debug for World<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("World")
            .field("app_dir", &self.app_dir)
            .field("settings_file", &self.settings_file)
            .field("running", &self.running)
            .field("npm_root", &self.npm_root)
            .field("releases_root", &self.releases_root)
            .finish_non_exhaustive()
    }
}

pub struct Screen<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    pub colorize_out: bool,
    pub colorize_err: bool,
}

impl std::fmt::Debug for Screen<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Screen")
            .field("colorize_out", &self.colorize_out)
            .field("colorize_err", &self.colorize_err)
            .finish_non_exhaustive()
    }
}

impl Screen<'_> {
    fn line(&mut self, text: &str) {
        let _shown = writeln!(self.out, "{text}");
    }

    fn failed(&mut self, text: &str) -> u8 {
        let _shown = writeln!(self.err, "{}", fail(text, self.colorize_err));
        FAILURE
    }
}

#[must_use]
pub fn parse_request(args: &[OsString]) -> Option<Request> {
    let mut wanted = None;
    let mut check = false;

    for arg in args {
        match arg.to_str()? {
            CHECK_FLAG => check = true,
            word if wanted.is_none() => wanted = Some(parse_wanted(word)?),
            _ => return None,
        }
    }

    Some(Request {
        wanted: wanted.unwrap_or(Wanted::Default),
        check,
    })
}

fn parse_wanted(word: &str) -> Option<Wanted> {
    if let Some(channel) = Channel::ALL
        .into_iter()
        .find(|channel| channel.name() == word)
    {
        return Some(Wanted::Channel(channel));
    }

    let version = word.strip_prefix('v').unwrap_or(word);

    Version::parse(version)
        .ok()
        .map(|parsed| Wanted::Version(parsed.to_string()))
}

#[must_use]
pub fn parse_dist_tags(bytes: &[u8]) -> Option<Newest> {
    let tags: Value = serde_json::from_slice(bytes).ok()?;
    let mut found: Vec<(Channel, Version)> = Vec::new();

    for (tag, value) in tags.as_object()? {
        let version = Version::parse(value.as_str()?).ok()?;
        let channel = Channel::of(&version.to_string());

        if matches!(
            (tag.as_str(), channel),
            ("latest", Channel::Stable)
                | ("beta" | "next", Channel::Beta)
                | ("alpha", Channel::Alpha)
        ) {
            found.push((channel, version));
        }
    }

    let newest_of = |wanted: Channel| {
        found
            .iter()
            .filter(|(channel, _)| *channel == wanted)
            .map(|(_, version)| version)
            .max()
            .map(Version::to_string)
    };

    Some(Newest {
        stable: newest_of(Channel::Stable),
        beta: newest_of(Channel::Beta),
        alpha: newest_of(Channel::Alpha),
    })
}

const NPM_OS_NAMES: [(&str, &str); 2] = [("macos", "darwin"), ("windows", "win32")];
const NPM_ARCH_NAMES: [(&str, &str); 2] = [("x86_64", "x64"), ("aarch64", "arm64")];

fn npm_name<'a>(names: &[(&str, &'a str)], value: &'a str) -> &'a str {
    names
        .iter()
        .find(|(rust, _)| *rust == value)
        .map_or(value, |(_, npm)| npm)
}

#[must_use]
pub fn npm_platform(os: &str, arch: &str) -> String {
    format!(
        "{}-{}",
        npm_name(&NPM_OS_NAMES, os),
        npm_name(&NPM_ARCH_NAMES, arch)
    )
}

#[must_use]
pub fn platform() -> String {
    npm_platform(std::env::consts::OS, std::env::consts::ARCH)
}

#[must_use]
pub fn asset_name() -> String {
    let extension = if cfg!(windows) { ".exe" } else { "" };

    format!("bcct-{}{extension}", platform())
}

#[must_use]
pub fn hash_from_checksums(text: &str, version: &str, asset: &str) -> Option<String> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .find_map(|line| {
            let mut words = line.split_whitespace();
            let found = (words.next()?, words.next()?, words.next()?);

            (found.0 == version && found.1 == asset).then(|| found.2.to_owned())
        })
}

fn our_plugins(list: &[Value]) -> impl Iterator<Item = (&str, &Value)> {
    let suffix = format!("@{MARKETPLACE_NAME}");

    list.iter().filter_map(move |plugin| {
        plugin[ID_KEY]
            .as_str()
            .filter(|id| id.ends_with(&suffix))
            .map(|id| (id, plugin))
    })
}

fn plugin_name(id: &str) -> &str {
    id.split_once('@').map_or(id, |(name, _)| name)
}

fn listed_plugins(text: &str) -> Vec<Installed> {
    let list: Value = serde_json::from_str(text).unwrap_or(Value::Null);

    our_plugins(list.as_array().map_or(&[], Vec::as_slice))
        .map(|(id, plugin)| Installed::listed(id, plugin))
        .collect()
}

#[must_use]
pub fn parse_plugins(text: &str) -> Option<Plugins> {
    let list: Value = serde_json::from_str(text).ok()?;
    let mut ids = Vec::new();
    let mut versions = Vec::new();
    let mut hooks = None;

    for (id, plugin) in our_plugins(list.as_array()?) {
        ids.push(Installed::listed(id, plugin));

        if let Some(version) = plugin[VERSION_KEY].as_str() {
            versions.push((id.to_owned(), version.to_owned()));
        }

        if id == HOOKS_PLUGIN_ID {
            hooks = Some((
                plugin[VERSION_KEY].as_str()?.to_owned(),
                PathBuf::from(plugin["installPath"].as_str()?),
            ));
        }
    }

    let (hooks_version, hooks_path) = hooks?;

    Some(Plugins {
        ids,
        versions,
        hooks_version,
        hooks_path,
    })
}

enum LockFailure {
    Busy,
    File(FileFailure),
}

fn owner_line() -> String {
    format!("{}\n", std::process::id())
}

fn claim(lock: &Path) -> io::Result<()> {
    fs::create_dir(lock)?;
    fs::write(lock.join(LOCK_OWNER_FILE), owner_line())
        .or_else(|error| fs::remove_dir(lock).and(Err(error)))
}

fn acquire_lock(lock: &Path, now: SystemTime) -> Result<(), LockFailure> {
    let not_saved = || LockFailure::File(FileFailure::NotSaved(lock.to_path_buf()));

    create_private_dir(lock.parent().unwrap_or(lock)).map_err(|_| not_saved())?;

    match claim(lock) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(not_saved()),
        Err(_) if lock_alive(lock, now) => Err(LockFailure::Busy),
        Err(_) => take_over(lock, now),
    }
}

struct TakeoverGuards(Vec<PathBuf>);

impl Drop for TakeoverGuards {
    fn drop(&mut self) {
        for guard in &self.0 {
            let _removed = fs::remove_dir(guard);
        }
    }
}

fn guard_takeover(lock: &Path, now: SystemTime) -> Result<TakeoverGuards, LockFailure> {
    let mut guards = TakeoverGuards(Vec::new());

    for guard in takeover_guards(lock, now) {
        fs::create_dir(&guard).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                LockFailure::Busy
            } else {
                LockFailure::File(FileFailure::NotRemoved(lock.to_path_buf()))
            }
        })?;
        guards.0.push(guard);
    }

    Ok(guards)
}

fn take_over(lock: &Path, now: SystemTime) -> Result<(), LockFailure> {
    let _guards = guard_takeover(lock, now)?;

    if lock_alive(lock, now) {
        return Err(LockFailure::Busy);
    }

    fs::remove_dir_all(lock)
        .map_err(|_| LockFailure::File(FileFailure::NotRemoved(lock.to_path_buf())))?;
    claim(lock).map_err(|_| LockFailure::Busy)
}

fn release_owned(lock: &Path) {
    let owner = fs::read_to_string(lock.join(LOCK_OWNER_FILE)).unwrap_or_default();

    if owner == owner_line() {
        let _released = fs::remove_dir_all(lock);
    }
}

#[derive(Debug, Clone, Default)]
pub struct HeldLock(Arc<Mutex<Option<PathBuf>>>);

impl HeldLock {
    pub fn releaser(&self) -> signals::Release {
        let held = self.clone();

        Box::new(move || held.release())
    }

    fn slot(&self) -> MutexGuard<'_, Option<PathBuf>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take(&self, lock: PathBuf, now: SystemTime) -> Result<(), LockFailure> {
        let mut slot = self.slot();

        acquire_lock(&lock, now)?;
        *slot = Some(lock);

        Ok(())
    }

    fn release(&self) {
        let held = self.slot().take();

        if let Some(lock) = held {
            release_owned(&lock);
        }
    }
}

struct LauncherLock(HeldLock);

impl Drop for LauncherLock {
    fn drop(&mut self) {
        self.0.release();
    }
}

#[must_use]
pub fn failure_line(output: &str) -> Option<String> {
    output
        .lines()
        .find(|line| line.contains(FAILURE_MARK))
        .map(|line| {
            line.trim()
                .trim_start_matches(FAILURE_MARK)
                .trim()
                .to_owned()
        })
}

pub(crate) fn joined(items: &[String], last: &str) -> String {
    let mut text = String::new();

    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            text.push_str(if index + 1 == items.len() { last } else { ", " });
        }

        text.push_str(item);
    }

    text
}

fn channel_label(channel: Channel, messages: &Messages) -> &'static str {
    let names = messages.version_channels;

    match channel {
        Channel::Stable => names.stable,
        Channel::Beta => names.beta,
        Channel::Alpha => names.alpha,
    }
}

enum Fetched {
    Found(Vec<u8>),
    Missing,
}

fn fetch(world: &World<'_>, url: &str) -> Result<Fetched, String> {
    match (world.get)(url)? {
        (HTTP_OK, body) => Ok(Fetched::Found(body)),
        (HTTP_NOT_FOUND, _) => Ok(Fetched::Missing),
        (status, _) => Err(format!("HTTP {status}")),
    }
}

struct Run<'a, 'b> {
    world: &'a World<'b>,
    messages: &'static Messages,
    screen: Screen<'a>,
    store: Store,
    held: HeldLock,
    lock: Option<LauncherLock>,
}

impl Run<'_, '_> {
    fn newest(&mut self) -> Result<Newest, u8> {
        let texts = self.messages.update;
        let url = format!("{}/-/package/{PACKAGE}/dist-tags", self.world.npm_root);

        match fetch(self.world, &url) {
            Ok(Fetched::Found(body)) => {
                parse_dist_tags(&body).ok_or_else(|| self.screen.failed(texts.bad_list))
            }
            Ok(Fetched::Missing) => Err(self.screen.failed(texts.bad_list)),
            Err(reason) => Err(self.screen.failed(&(texts.npm_failed)(&reason))),
        }
    }

    fn newest_list(&self, newest: &Newest) -> String {
        Channel::ALL
            .into_iter()
            .filter_map(|channel| {
                newest
                    .of(channel)
                    .map(|version| format!("{} {version}", channel_label(channel, self.messages)))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn existing(&mut self, version: &str, newest: &Newest) -> Result<String, u8> {
        let texts = self.messages.update;
        let url = format!("{}/{PACKAGE}/{version}", self.world.npm_root);

        match fetch(self.world, &url) {
            Ok(Fetched::Found(_)) => Ok(version.to_owned()),
            Ok(Fetched::Missing) => {
                let list = self.newest_list(newest);
                Err(self.screen.failed(&(texts.no_version)(version, &list)))
            }
            Err(reason) => Err(self.screen.failed(&(texts.npm_failed)(&reason))),
        }
    }

    fn of_channel(&mut self, channel: Channel, newest: &Newest) -> Result<String, u8> {
        let label = channel_label(channel, self.messages);

        newest.of(channel).map(str::to_owned).ok_or_else(|| {
            self.screen
                .failed(&(self.messages.update.no_channel)(label))
        })
    }

    fn target(
        &mut self,
        request: &Request,
        mode: UpdateMode,
        newest: &Newest,
    ) -> Result<String, u8> {
        match &request.wanted {
            Wanted::Version(version) => self.existing(version, newest),
            Wanted::Channel(channel) => self.of_channel(*channel, newest),
            Wanted::Default => match mode {
                UpdateMode::Stable => self.of_channel(Channel::Stable, newest),
                UpdateMode::Unstable => newest
                    .published()
                    .map(str::to_owned)
                    .ok_or_else(|| self.screen.failed(self.messages.update.bad_list)),
            },
        }
    }

    fn previous_auto_update(&mut self) -> Result<bool, u8> {
        let settings = read_settings(self.world.settings_file, self.messages)
            .map_err(|error| self.screen.failed(&error))?;

        Ok(saved_auto_update(&settings, MARKETPLACE_NAME)
            .unwrap_or_else(|| read_auto_update(&read_config(self.world.app_dir))))
    }

    fn plugins(&mut self) -> Result<Plugins, u8> {
        let texts = self.messages.update;

        if !(self.world.has_command)("claude") {
            return Err(self.screen.failed(texts.no_plugins));
        }

        parse_plugins(&(self.world.claude)(&["plugin", "list", "--json"]))
            .ok_or_else(|| self.screen.failed(texts.no_plugins))
    }

    fn take_lock(&mut self) -> Result<(), u8> {
        if self.lock.is_some() {
            return Ok(());
        }

        let path = self.store.update_lock();

        match self.held.take(path, SystemTime::now()) {
            Ok(()) => {
                self.lock = Some(LauncherLock(self.held.clone()));
                Ok(())
            }
            Err(LockFailure::Busy) => Err(self.screen.failed(self.messages.update.busy)),
            Err(LockFailure::File(failure)) => {
                Err(self.screen.failed(&failure.message(self.messages)))
            }
        }
    }

    fn claude_step(&mut self, args: &[&str]) -> Result<(), u8> {
        let output = (self.world.claude)(args);

        failure_line(&output).map_or(Ok(()), |line| {
            Err(self
                .screen
                .failed(&(self.messages.update.plugin_failed)(&line)))
        })
    }

    fn update_plugins(
        &mut self,
        plugins: &Plugins,
        target: &str,
        registered: &Registration,
        to: &str,
        switch_auto_update: Option<bool>,
    ) -> Result<Plugins, u8> {
        let texts = self.messages.update;

        if let Some(auto_update) = switch_auto_update {
            self.switch_channel(plugins, registered, to, auto_update)?;
        } else {
            self.claude_step(&["plugin", "marketplace", "update", MARKETPLACE_NAME])?;

            for plugin in &plugins.ids {
                self.claude_step(&["plugin", "update", &plugin.id])?;
            }
        }

        let updated = self.plugins()?;

        if let Some((id, version)) = updated.lagging(target) {
            return Err(self.screen.failed(&(texts.plugin_stayed)(
                plugin_name(id),
                version,
                target,
            )));
        }

        let from = plugins
            .lagging(target)
            .map_or(plugins.hooks_version.as_str(), |(_, version)| version);
        let colorize = self.screen.colorize_out;
        self.screen
            .line(&success(&(texts.plugins)(from, target), colorize));

        Ok(updated)
    }

    fn update_binary(&mut self, plugins: &Plugins, from: &str, target: &str) -> Result<(), u8> {
        let texts = self.messages.update;
        let asset = asset_name();
        let checksums =
            fs::read_to_string(plugins.hooks_path.join(CHECKSUMS_FILE)).unwrap_or_default();
        let Some(hash) = hash_from_checksums(&checksums, target, &asset) else {
            return Err(self.screen.failed(&(texts.no_hash)(target, &platform())));
        };
        let downloaded = self
            .store
            .versions_dir()
            .and_then(|versions| {
                tempfile::Builder::new()
                    .prefix(DOWNLOAD_PREFIX)
                    .tempfile_in(&versions)
            })
            .map_err(|error| {
                self.screen
                    .failed(&(texts.download_failed)(target, &error.kind().to_string()))
            })?;
        let url = format!("{}/v{target}/{asset}", self.world.releases_root);

        match (self.world.download)(&url, downloaded.path()) {
            Ok(HTTP_OK) => {}
            Ok(status) => {
                return Err(self
                    .screen
                    .failed(&(texts.download_failed)(target, &format!("HTTP {status}"))));
            }
            Err(reason) => {
                return Err(self
                    .screen
                    .failed(&(texts.download_failed)(target, &reason)));
            }
        }

        match self
            .store
            .install(downloaded.path(), &hash, Origin::Release)
        {
            Ok(_) => {
                let colorize = self.screen.colorize_out;
                self.screen
                    .line(&success(&(texts.binary)(from, target), colorize));
                Ok(())
            }
            Err(failure) => {
                let reason = match failure {
                    InstallError::HashMismatch => texts.hash_mismatch.to_owned(),
                    InstallError::NotBcct => (texts.not_bcct)(target),
                    InstallError::Io(error) => error.kind().to_string(),
                };
                Err(self.screen.failed(&(texts.binary_failed)(target, &reason)))
            }
        }
    }

    fn cleanup(&mut self, ask: &mut dyn Prompter) {
        let texts = self.messages.update;
        let kept = self.store.unstable_versions();

        if kept.len() <= 2 || !ask.interactive() {
            return;
        }

        let count = u64::try_from(kept.len()).unwrap_or(u64::MAX);
        let question = (texts.cleanup_question)(count, &kept.join(", "));
        let Ok(answer) = ask.line(&question, self.messages) else {
            return;
        };

        if !matches!(answer.trim().chars().next(), Some('s' | 'S' | 'y' | 'Y')) {
            return;
        }

        let removed: Vec<String> = kept
            .into_iter()
            .filter(|version| self.store.remove(version).is_ok())
            .collect();

        if !removed.is_empty() {
            let colorize = self.screen.colorize_out;
            self.screen.line(&success(
                &(texts.cleaned)(&joined(&removed, texts.and)),
                colorize,
            ));
        }
    }

    fn save_mode(&mut self, mode: UpdateMode, target: &str) -> Result<(), u8> {
        let patch = Map::from_iter([(UPDATE_MODE_KEY.to_owned(), Value::from(mode.key()))]);

        update_config(self.world.app_dir, &patch, &mut Journal::new())
            .map_err(|failure| self.screen.failed(&failure.message(self.messages)))?;

        let colorize = self.screen.colorize_out;
        self.screen.line(&info(
            &format!("ℹ {}", (self.messages.update.mode_unstable)(target)),
            colorize,
        ));

        Ok(())
    }

    fn tell_going_back(&mut self, going_back: Option<&str>, target: &str) {
        if let Some(installed) = going_back {
            let colorize = self.screen.colorize_out;
            self.screen.line(&warn(
                &(self.messages.update.going_back)(installed, target),
                colorize,
            ));
        }
    }

    fn run(&mut self, request: &Request, ask: &mut dyn Prompter) -> u8 {
        let texts = self.messages.update;
        let current = self
            .store
            .active()
            .map_or_else(|| self.world.running.to_owned(), |active| active.version);

        self.screen.line(texts.looking);

        let mode = read_update_mode(&read_config(self.world.app_dir));
        let plugins = match self.plugins_or_resume(request.check) {
            Ok(plugins) => plugins,
            Err(code) => return code,
        };
        let newest = match self.newest() {
            Ok(newest) => newest,
            Err(code) => return code,
        };
        let target = match self.target(request, mode, &newest) {
            Ok(target) => target,
            Err(code) => return code,
        };
        let planned = planned_mode(mode, &request.wanted, &target);
        let source = followed_source(planned, &request.wanted, &target, &newest);
        let registered = self.registration();
        let going_back = (matches!(
            request.wanted,
            Wanted::Default | Wanted::Channel(Channel::Stable)
        ) && mode == UpdateMode::Stable)
            .then(|| newer_installed(&target, &current, &plugins.hooks_version))
            .flatten();
        let realigns = !registered.follows(&source) && source == marketplace_source(planned);

        let plugins_behind = plugins.lagging(&target).is_some();

        if target == current && !plugins_behind && !realigns && planned == mode {
            let text = if request.wanted == Wanted::Default && !Channel::of(&target).is_unstable() {
                (texts.newest_stable)(&target)
            } else {
                (texts.already)(&target)
            };
            let colorize = self.screen.colorize_out;
            self.screen.line(&skipped(&text, colorize));
            return SUCCESS;
        }

        if let Some(newest_stable) = newest.of(Channel::Stable)
            && newest_stable != target
            && plugins_behind
            && !Channel::of(&target).is_unstable()
        {
            return self
                .screen
                .failed(&(texts.only_newest_stable)(&target, newest_stable));
        }

        let moves_plugins = plugins_behind || realigns;
        let switches = moves_plugins && !registered.follows(&source);

        if switches && let Err(code) = self.refuse_other_scope(&plugins.ids) {
            return code;
        }

        if request.check {
            let plan = CheckPlan {
                current: &current,
                target: &target,
                lagging_plugins: plugins.lagging(&target).map(|(_, version)| version),
                switch: switches.then_some((registered.source.as_deref(), source.as_str())),
            };

            self.tell_going_back(going_back.as_deref(), &target);
            self.screen.line(&plan.line(&texts));
            return SUCCESS;
        }

        if !(self.world.has_command)("git") {
            return self.screen.failed(texts.no_git);
        }

        if (moves_plugins || current != target)
            && let Err(code) = self.take_lock()
        {
            return code;
        }

        let switch_auto_update = match switches.then(|| self.previous_auto_update()).transpose() {
            Ok(auto_update) => auto_update,
            Err(code) => return code,
        };

        self.tell_going_back(going_back.as_deref(), &target);

        if planned != mode
            && let Err(code) = self.save_mode(planned, &target)
        {
            return code;
        }

        let plugins = if moves_plugins {
            match self.update_plugins(&plugins, &target, &registered, &source, switch_auto_update) {
                Ok(updated) => updated,
                Err(code) => return code,
            }
        } else {
            plugins
        };

        if current != target
            && let Err(code) = self.update_binary(&plugins, &current, &target)
        {
            return code;
        }

        self.finish(&target, ask)
    }

    fn finish(&mut self, target: &str, ask: &mut dyn Prompter) -> u8 {
        self.cleanup(ask);
        self.screen.line(self.messages.update.reload);

        let channel = Channel::of(target);

        if channel.is_unstable() {
            let colorize = self.screen.colorize_out;
            self.screen.line(&warn(
                &(self.messages.version_unstable)(channel.name()),
                colorize,
            ));
        }

        let pending = (self.world.pending_options)(&self.store.launcher());

        if !pending.is_empty() {
            let colorize = self.screen.colorize_out;
            self.screen.line(&info(&format!("ℹ {pending}"), colorize));
        }

        SUCCESS
    }
}

pub fn run_holding<'a>(
    args: &[OsString],
    world: &'a World<'a>,
    messages: &'static Messages,
    screen: Screen<'a>,
    ask: &mut dyn Prompter,
    held: &HeldLock,
) -> u8 {
    let Some(request) = parse_request(args) else {
        let _shown = writeln!(screen.err, "{}", messages.update.usage);
        return USAGE;
    };
    let mut run = Run {
        world,
        messages,
        screen,
        store: Store::new(world.app_dir),
        held: held.clone(),
        lock: None,
    };

    run.run(&request, ask)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(MAX_REDIRECTS)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .timeout_recv_body(Some(BODY_TIMEOUT))
        .build()
        .into()
}

#[must_use]
pub fn reason_of(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Timeout(_) => "timed out".to_owned(),
        ureq::Error::Io(error) => error.kind().to_string(),
        ureq::Error::HostNotFound => "host not found".to_owned(),
        ureq::Error::ConnectionFailed => "connection failed".to_owned(),
        _ => "request failed".to_owned(),
    }
}

pub fn http_get(url: &str) -> Result<(u16, Vec<u8>), String> {
    let mut response = agent().get(url).call().map_err(|error| reason_of(&error))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(LIST_LIMIT)
        .read_to_vec()
        .map_err(|error| reason_of(&error))?;

    Ok((status, body))
}

pub fn http_download(url: &str, file: &Path) -> Result<u16, String> {
    let mut response = agent().get(url).call().map_err(|error| reason_of(&error))?;
    let status = response.status().as_u16();

    if status != HTTP_OK {
        return Ok(status);
    }

    let mut reader = response
        .body_mut()
        .with_config()
        .limit(DOWNLOAD_LIMIT)
        .reader();
    let mut output = fs::File::create(file).map_err(|error| error.kind().to_string())?;

    io::copy(&mut reader, &mut output).map_err(|error| error.kind().to_string())?;

    Ok(status)
}

fn claude_with_errors(args: &[&str]) -> String {
    System::from_process()
        .command("claude")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map(|output| {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            text
        })
        .unwrap_or_default()
}

pub(crate) fn root_of(
    var: &dyn Fn(&str) -> Option<OsString>,
    name: &str,
    fallback: &str,
) -> String {
    var(name)
        .map(|value| value.to_string_lossy().trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

pub(crate) fn npm_root_of(var: &dyn Fn(&str) -> Option<OsString>) -> String {
    root_of(var, NPM_ROOT_ENV, NPM_ROOT)
}

fn launcher_output(launcher: &Path, args: &[&str]) -> String {
    std::process::Command::new(launcher)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn launcher_pending_options(launcher: &Path) -> String {
    launcher_output(launcher, &[SETUP_SUBCOMMAND, PENDING_FLAG])
}

fn with_process_world<T>(
    run: impl FnOnce(&World<'_>, &'static Messages, &dyn Fn(&str) -> Option<OsString>) -> T,
) -> T {
    let var = |name: &str| std::env::var_os(name);
    let paths = SetupPaths::resolve(&var, &std::env::home_dir().unwrap_or_default());
    let messages = messages_for(setup_locale(&paths.app_dir, &var));
    let npm_root = npm_root_of(&var);
    let releases_root = root_of(
        &var,
        RELEASES_ROOT_ENV,
        &format!("https://github.com/{MARKETPLACE_REPO}/releases/download"),
    );
    let world = World {
        app_dir: &paths.app_dir,
        settings_file: &paths.settings_file,
        running: env!("CARGO_PKG_VERSION"),
        claude: &claude_with_errors,
        has_command: &has_command,
        get: &http_get,
        download: &http_download,
        pending_options: &launcher_pending_options,
        npm_root: &npm_root,
        releases_root: &releases_root,
    };

    run(&world, messages, &var)
}

fn watched_lock() -> HeldLock {
    let held = HeldLock::default();

    signals::watch_releasing(held.releaser());

    held
}

pub fn run_process(args: &[OsString], stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8 {
    let held = watched_lock();

    with_process_world(|world, messages, var| {
        let screen = Screen {
            out: stdout,
            err: stderr,
            colorize_out: should_colorize(var, io::stdout().is_terminal()),
            colorize_err: should_colorize(var, io::stderr().is_terminal()),
        };
        let mut ask = create_prompter(var);

        run_holding(args, world, messages, screen, &mut *ask, &held)
    })
}

pub fn run_quietly(version: &str) -> Result<(), String> {
    let held = watched_lock();

    with_process_world(|world, messages, _| quietly(world, messages, version, &held))
}

pub fn quietly(
    world: &World<'_>,
    messages: &'static Messages,
    version: &str,
    held: &HeldLock,
) -> Result<(), String> {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let screen = Screen {
        out: &mut out,
        err: &mut err,
        colorize_out: false,
        colorize_err: false,
    };
    let code = run_holding(
        &[OsString::from(version)],
        world,
        messages,
        screen,
        &mut FakePrompter::new(false),
        held,
    );

    if code == SUCCESS {
        return Ok(());
    }

    let text = String::from_utf8_lossy(&err);

    Err(text
        .lines()
        .next()
        .unwrap_or_default()
        .trim_start_matches(FAILURE_MARK)
        .trim()
        .to_owned())
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(folder: &Path, body: &str) -> PathBuf {
        let file = folder.join("bcct");

        fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();

        file
    }

    #[test]
    fn releases_the_lock_only_once_it_holds_one() {
        let folder = tempfile::tempdir().unwrap();
        let lock = folder.path().join("update.lock");
        let held = HeldLock::default();

        held.release();
        assert!(held.take(lock.clone(), SystemTime::now()).is_ok());
        assert_eq!(
            fs::read_to_string(lock.join(LOCK_OWNER_FILE)).unwrap(),
            owner_line()
        );

        held.release();
        assert!(!lock.exists());
    }

    #[test]
    fn claims_the_lock_only_while_holding_the_slot_the_signal_releases() {
        let folder = tempfile::tempdir().unwrap();
        let lock = folder.path().join("update.lock");
        let held = HeldLock::default();
        let slot = held.slot();
        let taking = {
            let held = held.clone();
            let lock = lock.clone();

            std::thread::spawn(move || held.take(lock, SystemTime::now()).is_ok())
        };

        std::thread::sleep(Duration::from_millis(200));
        assert!(!lock.exists());

        drop(slot);
        assert!(taking.join().unwrap());
        assert!(lock.is_dir());

        held.release();
        assert!(!lock.exists());
    }

    fn expired_lock(folder: &Path) -> PathBuf {
        let lock = folder.join("update.lock");
        let expired = Duration::from_secs(10 * 60 + 5);

        fs::create_dir(&lock).unwrap();
        fs::File::open(&lock)
            .unwrap()
            .set_modified(SystemTime::now() - expired)
            .unwrap();

        lock
    }

    fn entries(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn lets_one_of_several_updaters_take_over_an_expired_lock() {
        const UPDATERS: usize = 8;

        for _ in 0..50 {
            let folder = tempfile::tempdir().unwrap();
            let lock = expired_lock(folder.path());
            let start = std::sync::Barrier::new(UPDATERS);
            let results: Vec<Result<(), LockFailure>> = std::thread::scope(|scope| {
                let updaters: Vec<_> = (0..UPDATERS)
                    .map(|_| {
                        scope.spawn(|| {
                            start.wait();
                            acquire_lock(&lock, SystemTime::now())
                        })
                    })
                    .collect();

                updaters
                    .into_iter()
                    .map(|updater| updater.join().unwrap())
                    .collect()
            });
            let taken = results.iter().filter(|result| result.is_ok()).count();
            let busy = results
                .iter()
                .filter(|result| matches!(result, Err(LockFailure::Busy)))
                .count();

            assert_eq!((taken, busy), (1, UPDATERS - 1));
            assert_eq!(
                fs::read_to_string(lock.join(LOCK_OWNER_FILE)).unwrap(),
                owner_line()
            );
            assert_eq!(entries(folder.path()), 1);
        }
    }

    #[test]
    fn refuses_the_takeover_while_another_updater_holds_a_guard() {
        for held in 0..2 {
            let folder = tempfile::tempdir().unwrap();
            let lock = expired_lock(folder.path());
            let now = SystemTime::now();
            let guards = takeover_guards(&lock, now);

            fs::create_dir(&guards[held]).unwrap();

            assert!(matches!(acquire_lock(&lock, now), Err(LockFailure::Busy)));
            assert!(lock.is_dir());
            assert!(!lock.join(LOCK_OWNER_FILE).exists());
            assert!(guards[held].is_dir());
            assert_eq!(entries(folder.path()), 2);
        }
    }

    #[test]
    fn fails_with_could_not_remove_for_an_expired_lock_with_a_read_only_folder() {
        let folder = tempfile::tempdir().unwrap();
        let lock = folder.path().join("update.lock");
        let kept = lock.join("kept");

        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("download"), "partial").unwrap();
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o555)).unwrap();
        fs::File::open(&lock)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(10 * 60 + 5))
            .unwrap();

        let taken = acquire_lock(&lock, SystemTime::now());
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(matches!(
            taken,
            Err(LockFailure::File(FileFailure::NotRemoved(path))) if path == lock
        ));
        assert_eq!(entries(folder.path()), 1);
    }

    #[test]
    fn fails_with_could_not_remove_when_the_takeover_guard_cannot_be_made() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("bin");

        fs::create_dir(&store).unwrap();

        let lock = expired_lock(&store);

        fs::set_permissions(&store, fs::Permissions::from_mode(0o555)).unwrap();
        let taken = acquire_lock(&lock, SystemTime::now());
        fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(matches!(
            taken,
            Err(LockFailure::File(FileFailure::NotRemoved(path))) if path == lock
        ));
        assert_eq!(entries(&store), 1);
    }

    #[test]
    fn reports_busy_for_a_fresh_lock_in_a_read_only_folder() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("bin");
        let lock = store.join("update.lock");

        fs::create_dir_all(&lock).unwrap();
        fs::write(lock.join(LOCK_OWNER_FILE), "4242\n").unwrap();

        fs::set_permissions(&store, fs::Permissions::from_mode(0o555)).unwrap();
        let taken = acquire_lock(&lock, SystemTime::now());
        fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(matches!(taken, Err(LockFailure::Busy)));
        assert_eq!(entries(&store), 1);
    }

    #[test]
    fn leaves_a_lock_that_turned_fresh_before_the_takeover() {
        let folder = tempfile::tempdir().unwrap();
        let lock = folder.path().join("update.lock");

        fs::create_dir(&lock).unwrap();
        fs::write(lock.join(LOCK_OWNER_FILE), "4242\n").unwrap();

        assert!(matches!(
            take_over(&lock, SystemTime::now()),
            Err(LockFailure::Busy)
        ));
        assert_eq!(
            fs::read_to_string(lock.join(LOCK_OWNER_FILE)).unwrap(),
            "4242\n"
        );
        assert_eq!(entries(folder.path()), 1);
    }

    #[test]
    fn reads_what_the_launcher_prints_only_when_it_succeeds() {
        let folder = tempfile::tempdir().unwrap();

        assert_eq!(
            launcher_output(
                &script(folder.path(), "echo \"  $1 $2 \"; echo err >&2"),
                &["setup", PENDING_FLAG]
            ),
            "setup --pending"
        );
        assert_eq!(
            launcher_output(&script(folder.path(), "echo nope; exit 2"), &[]),
            ""
        );
        assert_eq!(launcher_output(&folder.path().join("missing"), &[]), "");
        assert_eq!(
            launcher_pending_options(&script(folder.path(), "echo \"$1 $2\"")),
            "setup --pending"
        );
    }
}
