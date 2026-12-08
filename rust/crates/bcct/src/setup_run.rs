use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Map, Number, Value, json};

use crate::browser::{Platform, playwright_chromium, read_dir_names};
use crate::changes::{
    ChangeContext, DELAY_ICON, INBOX_ICON, LANGUAGE_ICON, LINK_PREVIEWS_ICON, PLUGIN_ICON,
    QUIET_HOURS_ICON, REMINDER_ICON, STATUSLINE_ICON, TRANSCRIPTION_ICON, UPDATES_ICON,
    VISUALS_ICON, describe_changes, quiet_hours_text,
};
use crate::config::{
    DEFAULT_DELAY_MINUTES, DEFAULT_REMINDER_MINUTES, DelayKind, Switch, UPDATE_MODE_KEY,
    UpdateMode, Visuals, has_per_kind_delays, kind_minutes, read_auto_update, read_config,
    read_switch, read_update_mode, read_visuals,
};
use crate::files::{FileFailure, create_private_dir, read_json, write_private};
use crate::health::{self, Screen};
use crate::hook::now_ms;
use crate::install::{
    self, ClaudeUndo, CommandsChoice, DISABLE_ANSWERS, Declined, Install, Kept, Parsed, System,
    Tool, TranscriptionChoice, VisualsPick, declined_report, huggingface_cache_dir, kept_message,
    marketplace_source, parse_inbox_days, parse_transcription_model, remove_path,
};
use crate::journal::{Change, ChangeKind, Journal, UndoAction};
use crate::js::{join_path, js_length, js_string, js_trim, js_truthy, stringify_pretty};
use crate::locale::Locale;
use crate::messages::{Messages, messages_for};
use crate::notices::{NOTICES_FILE, drop_queued, forget_told, notice_file, queued_notice_of};
use crate::package::SKILL_PREFIX;
use crate::paths::PREVIOUS_STATUSLINE_FILE;
use crate::prompt::ask_hidden;
use crate::prompt::{
    Choice, Colors, GuardCancel, PromptError, Prompter, ask_yes_no, create_prompter,
};
use crate::settings::{STATUS_LINE, is_our_statusline, remove_if_present, statusline_preview};
use crate::setup::{
    ACCESS_FILE, ALLOW_FROM_KEY, COMMAND_ON_PATH_KEY, ENV_FILE, SETUP_COMMAND, SetupPaths,
    StatuslineState, check_setup, command_on_path, env_deny_rule, git_version_from, launcher_dir,
    mark_launch, parse_env_token, read_settings, read_text, setup_locale, shell_file, shell_script,
    statusline_prompt, statusline_state, telegram_instance_running, whisper_python_works,
};
use crate::setup_ask::{
    DelayPick, QuietRange, ask_delay, ask_inbox, ask_installed_commands, ask_language,
    ask_our_statusline, ask_pairing_choice, ask_quiet_hours, ask_reminder, ask_remove_models,
    ask_statusline_choice, ask_switch, ask_transcription, ask_update_mode, ask_visuals,
    kinds_summary, parse_delay_minutes, parse_kinds, parse_locale, parse_quiet_hours, parse_switch,
    parse_update_mode, parse_visual_mode, parse_visual_review, quiet_answer, saved_kinds,
    single_delay, statusline_example,
};
use crate::setup_files::{
    CUSTOMIZED_KEY, ConfigError, Printer, SetupFiles, StatuslineChoice, apply_statusline,
    current_inbox_days, ensure_env_denied, remove_config_key, remove_our_settings,
    statusline_custom_left, switch_name, update_config, update_mode_name,
};
use crate::setup_options::{pending_terminal, settable_steps};
use crate::setup_telegram::{
    self, PairingChoice, Prompts, TelegramSetup, Tracks, ensure_pairing, ensure_token,
    groups_warning, load_saved_bot, random_bytes,
};
use crate::shell_rc::{install_shell_function, remove_shell_lines};
use crate::signals;
use crate::spinner::{Pending, Terminal, pending, spin_on_stdout};
use crate::telegram::{Interruption, abortable_post_json, api_root};
use crate::ui::{fail, note, question, should_colorize, step_heading, success, warn};
use crate::update::{registered_source, shown_source};
use crate::user_path::{PathChange, UserPath, add_folder, remove_folder};

mod auto_update;

const OK: u8 = 0;
const FAILURE: u8 = 1;
const INTERRUPTED: u8 = 130;
const SETTLE: Duration = Duration::from_millis(50);
const HEALTH_COMMAND: &str = concat!(crate::setup_command!(), " health");
const HEALTH_ICON: &str = "🩺";
const TOKEN_ICON: &str = "🔑";
const PAIRING_ICON: &str = "🔗";
const PATH_ICON: &str = "💻";
const DELAYS_KEY: &str = "delays";
pub const SET_FLAG: &str = "--set";
pub const PENDING_FLAG: &str = "--pending";
const STATUSLINE_CHOICES: [(&str, StatuslineChoice); 5] = [
    ("on", StatuslineChoice::On),
    ("after", StatuslineChoice::After),
    ("replace", StatuslineChoice::Replace),
    ("custom", StatuslineChoice::Custom),
    ("off", StatuslineChoice::Off),
];
const UNDO_INDEX: usize = 0;
const KEEP_INDEX: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Language,
    UpdateMode,
    AutoUpdate,
    NewOptions,
    NewVersionNotice,
    Plugin,
    Token,
    Pairing,
    Delay,
    Reminder,
    QuietHours,
    LinkPreviews,
    Transcription,
    Inbox,
    Visuals,
    Statusline,
    Path,
    Health,
}

pub const SETUP_SECTIONS: [Section; 17] = [
    Section::Language,
    Section::UpdateMode,
    Section::AutoUpdate,
    Section::NewOptions,
    Section::NewVersionNotice,
    Section::Plugin,
    Section::Token,
    Section::Pairing,
    Section::Delay,
    Section::Reminder,
    Section::QuietHours,
    Section::LinkPreviews,
    Section::Transcription,
    Section::Inbox,
    Section::Visuals,
    Section::Statusline,
    Section::Path,
];

impl Section {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::UpdateMode => "update-mode",
            Self::AutoUpdate => "auto-update",
            Self::NewOptions => "new-options",
            Self::NewVersionNotice => "new-version-notice",
            Self::Plugin => "plugin",
            Self::Token => "token",
            Self::Pairing => "pairing",
            Self::Delay => "delay",
            Self::Reminder => "reminder",
            Self::QuietHours => "quiet-hours",
            Self::LinkPreviews => "link-previews",
            Self::Transcription => "transcription",
            Self::Inbox => "inbox",
            Self::Visuals => "visuals",
            Self::Statusline => "statusline",
            Self::Path => "path",
            Self::Health => "health",
        }
    }

    #[must_use]
    pub fn skill(self) -> String {
        match self {
            Self::Reminder => format!("{}{} {}", SKILL_PREFIX, Self::Delay.as_str(), self.as_str()),
            _ => format!("{SKILL_PREFIX}{}", self.as_str()),
        }
    }

    #[must_use]
    pub fn heading(self, messages: &Messages) -> (&'static str, &'static str) {
        let titles = &messages.step_titles;

        match self {
            Self::Language => (LANGUAGE_ICON, titles.language),
            Self::UpdateMode => (UPDATES_ICON, titles.update_mode),
            Self::AutoUpdate => (UPDATES_ICON, titles.auto_update),
            Self::NewOptions => (UPDATES_ICON, titles.new_options),
            Self::NewVersionNotice => (UPDATES_ICON, titles.new_version_notice),
            Self::Plugin => (PLUGIN_ICON, titles.plugin),
            Self::Token => (TOKEN_ICON, titles.token),
            Self::Pairing => (PAIRING_ICON, titles.pairing),
            Self::Delay => (DELAY_ICON, titles.delay),
            Self::Reminder => (REMINDER_ICON, titles.reminder),
            Self::QuietHours => (QUIET_HOURS_ICON, titles.quiet_hours),
            Self::LinkPreviews => (LINK_PREVIEWS_ICON, titles.link_previews),
            Self::Transcription => (TRANSCRIPTION_ICON, titles.transcription),
            Self::Inbox => (INBOX_ICON, titles.inbox),
            Self::Visuals => (VISUALS_ICON, titles.visuals),
            Self::Statusline => (STATUSLINE_ICON, titles.statusline),
            Self::Path => (PATH_ICON, titles.path),
            Self::Health => (HEALTH_ICON, titles.health),
        }
    }
}

pub fn parse_setup_sections(args: &[String], messages: &Messages) -> Result<Vec<Section>, String> {
    let requested: Vec<String> = args
        .iter()
        .map(|arg| js_trim(arg).to_lowercase())
        .filter(|arg| !arg.is_empty())
        .collect();

    if requested.is_empty() {
        return Ok(SETUP_SECTIONS.to_vec());
    }

    let names = || SETUP_SECTIONS.iter().map(|section| section.as_str());
    let unknown: Vec<&str> = requested
        .iter()
        .map(String::as_str)
        .filter(|arg| !names().any(|name| name == *arg))
        .collect();

    if !unknown.is_empty() {
        return Err((messages.unknown_steps)(
            &unknown.join(", "),
            &names().collect::<Vec<_>>().join(", "),
        ));
    }

    Ok(SETUP_SECTIONS
        .into_iter()
        .filter(|section| requested.iter().any(|arg| arg == section.as_str()))
        .collect())
}

#[derive(Debug)]
enum Stop {
    Failed(String),
    Declined(Declined),
    Prompt(PromptError),
    Output,
}

impl Stop {
    fn interrupted(&self) -> bool {
        matches!(self, Self::Prompt(error) if error.is_interrupted())
    }

    fn output(&self) -> bool {
        matches!(self, Self::Output | Self::Prompt(PromptError::Io(_)))
    }
}

impl From<PromptError> for Stop {
    fn from(error: PromptError) -> Self {
        Self::Prompt(error)
    }
}

impl From<setup_telegram::Failure> for Stop {
    fn from(failure: setup_telegram::Failure) -> Self {
        match failure {
            setup_telegram::Failure::Failed(message) => Self::Failed(message),
            setup_telegram::Failure::Screen => Self::Output,
        }
    }
}

impl From<install::Failure<PromptError>> for Stop {
    fn from(failure: install::Failure<PromptError>) -> Self {
        match failure {
            install::Failure::Failed(message) => Self::Failed(message),
            install::Failure::Declined(declined) => Self::Declined(declined),
            install::Failure::Asking(error) => Self::Prompt(error),
            install::Failure::Screen => Self::Output,
        }
    }
}

struct Tracked<'a> {
    inner: &'a mut dyn Write,
    failed: bool,
}

impl Tracked<'_> {
    fn watched<T>(&mut self, result: io::Result<T>) -> io::Result<T> {
        if result.is_err() {
            self.failed = true;
        }

        result
    }
}

impl Write for Tracked<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf);

        self.watched(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        let flushed = self.inner.flush();

        self.watched(flushed)
    }
}

struct Output<'a> {
    out: Tracked<'a>,
    err: &'a mut dyn Write,
    on_terminal: bool,
    colors: Colors,
}

fn terminal_columns() -> Option<u16> {
    #[cfg(unix)]
    let columns = rustix::termios::tcgetwinsize(io::stdout())
        .ok()
        .map(|size| size.ws_col);
    #[cfg(not(unix))]
    let columns = None;

    columns
}

impl Output<'_> {
    fn screen(&mut self) -> Screen<'_> {
        Screen {
            out: &mut self.out,
            err: &mut *self.err,
            terminal: self.on_terminal.then(|| Terminal {
                columns: terminal_columns(),
            }),
            colorize_out: self.colors.out,
            colorize_err: self.colors.err,
            spin: &spin_on_stdout,
        }
    }

    fn printer<'s>(&'s mut self, messages: &'s Messages) -> Printer<'s> {
        Printer::new(&mut self.out, self.colors.out, messages)
    }

    fn line(&mut self, text: &str) {
        let _written = writeln!(self.out, "{text}");
    }

    fn begin(&mut self, section: Section, steps: &[Section], messages: &Messages) -> bool {
        let Some(position) = steps.iter().position(|step| *step == section) else {
            return false;
        };
        let (icon, title) = section.heading(messages);
        let heading = step_heading(position + 1, steps.len(), title, icon, self.colors.out);

        self.line(&heading);

        true
    }

    fn error_line(&mut self, text: &str) {
        let _written = writeln!(self.err, "{text}");
    }

    fn fail(&mut self, text: &str) {
        let line = fail(text, self.colors.err);

        self.error_line(&line);
    }

    fn pending(&mut self, text: &str) -> Pending {
        let terminal = self.on_terminal.then(|| Terminal {
            columns: terminal_columns(),
        });

        pending(
            text,
            &mut self.out,
            terminal,
            self.colors.out,
            &spin_on_stdout,
        )
    }
}

struct Questions<'p> {
    ask: &'p mut dyn Prompter,
    messages: &'static Messages,
}

impl install::Asker for Questions<'_> {
    type Error = PromptError;

    fn yes_no(&mut self, prompt: &str, default_yes: bool) -> Result<bool, PromptError> {
        ask_yes_no(prompt, self.messages, default_yes, &mut *self.ask)
    }

    fn installed_commands(&mut self) -> Result<CommandsChoice, PromptError> {
        ask_installed_commands(self.messages, &mut *self.ask)
    }

    fn transcription(
        &mut self,
        current: Option<&'static str>,
        saved: bool,
        installed: &[&'static str],
    ) -> Result<TranscriptionChoice, PromptError> {
        ask_transcription(current, saved, installed, self.messages, &mut *self.ask)
    }

    fn remove_models(
        &mut self,
        others: &[&'static str],
        previous: Option<&'static str>,
        tag: &str,
    ) -> Result<Vec<&'static str>, PromptError> {
        ask_remove_models(others, previous, tag, self.messages, &mut *self.ask)
    }

    fn inbox(&mut self, current: Option<f64>, saved: bool) -> Result<Option<f64>, PromptError> {
        ask_inbox(current, saved, self.messages, &mut *self.ask)
    }

    fn visuals(
        &mut self,
        current: Visuals,
        saved: bool,
        review_saved: bool,
    ) -> Result<VisualsPick, PromptError> {
        ask_visuals(current, saved, review_saved, self.messages, &mut *self.ask)
    }
}

impl Prompts for Questions<'_> {
    type Error = Stop;

    fn yes_no(&mut self, prompt: &str) -> Result<bool, Stop> {
        Ok(ask_yes_no(prompt, self.messages, true, &mut *self.ask)?)
    }

    fn hidden(&mut self, prompt: &str) -> Result<String, Stop> {
        Ok(ask_hidden(prompt, self.messages, &mut *self.ask)?)
    }

    fn pairing_choice(&mut self, accounts: &str) -> Result<PairingChoice, Stop> {
        Ok(ask_pairing_choice(accounts, self.messages, &mut *self.ask)?)
    }
}

struct InstallJournal<'j> {
    journal: &'j mut Journal,
    system: &'j Rc<System>,
    messages: &'static Messages,
}

impl install::Journal for InstallJournal<'_> {
    fn record(&mut self, kind: ChangeKind, target: String, undo: Option<ClaudeUndo>) {
        let action = undo.map(|undo| {
            let system = Rc::clone(self.system);
            let messages = self.messages;
            let action: UndoAction = Box::new(move || undo.run(&system, messages).is_ok());

            action
        });

        self.journal.record(kind, &target, action);
    }

    fn track_dir(&mut self, dir: &Path) {
        self.journal.track_dir(dir);
    }

    fn track_file(&mut self, file: &Path) -> io::Result<()> {
        self.journal.track_file(file)
    }
}

impl Tracks for Journal {
    fn track_dir(&mut self, dir: &Path) {
        Self::track_dir(self, dir);
    }

    fn track_file(&mut self, file: &Path) -> io::Result<()> {
        Self::track_file(self, file)
    }
}

fn number(value: f64) -> Value {
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

fn saved_delays(config: &Map<String, Value>) -> Map<String, Value> {
    config
        .get(DELAYS_KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn saved_reminder(config: &Map<String, Value>) -> Option<Value> {
    saved_delays(config).remove(DelayKind::Reminder.key())
}

fn quiet_value(range: Option<&QuietRange>) -> Value {
    range.map_or(
        Value::Null,
        |(start, end)| json!({ "start": start, "end": end }),
    )
}

fn quiet_text(range: Option<&QuietRange>) -> String {
    range.map_or_else(String::new, |(start, end)| format!("{start}-{end}"))
}

fn kept_quiet(range: Option<&QuietRange>) -> Kept<'_> {
    Kept::QuietHours(
        range
            .as_ref()
            .map(|(start, end)| (start.as_str(), end.as_str())),
    )
}

fn setup_files<'f>(paths: &'f SetupPaths, home: &'f str) -> SetupFiles<'f> {
    SetupFiles {
        app_dir: &paths.app_dir,
        state_dir: &paths.state_dir,
        settings_file: &paths.settings_file,
        home,
    }
}

struct Setup<'a> {
    var: &'a dyn Fn(&str) -> Option<OsString>,
    home: PathBuf,
    home_text: String,
    shell: Option<String>,
    macos: bool,
    flags: bool,
    uid: Option<u32>,
    paths: SetupPaths,
    hf_cache: PathBuf,
    api_root: String,
    system: Rc<System>,
    interruption: Interruption,
    journal: Journal,
    user_path: Option<Rc<dyn UserPath>>,
    output: Output<'a>,
}

impl<'a> Setup<'a> {
    fn new(
        var: &'a dyn Fn(&str) -> Option<OsString>,
        home: PathBuf,
        system: System,
        stdout: &'a mut dyn Write,
        stderr: &'a mut dyn Write,
    ) -> Self {
        let on_terminal = io::stdout().is_terminal();
        let filled = |name: &str| var(name).is_some_and(|value| !value.is_empty());
        #[cfg(unix)]
        let uid = Some(rustix::process::getuid().as_raw());
        #[cfg(not(unix))]
        let uid = None;

        Self {
            var,
            home_text: home.to_string_lossy().into_owned(),
            shell: var("SHELL").map(|shell| shell.to_string_lossy().into_owned()),
            macos: cfg!(target_os = "macos"),
            flags: !cfg!(windows) && !filled("WSL_DISTRO_NAME") && !filled("WT_SESSION"),
            uid,
            paths: SetupPaths::resolve(var, &home),
            hf_cache: huggingface_cache_dir(var, &home),
            api_root: api_root(var),
            system: Rc::new(system),
            interruption: Interruption::new(),
            journal: Journal::new(),
            #[cfg(windows)]
            user_path: Some(Rc::new(crate::windows::RegistryUserPath)),
            #[cfg(not(windows))]
            user_path: None,
            home,
            output: Output {
                out: Tracked {
                    inner: stdout,
                    failed: false,
                },
                err: stderr,
                on_terminal,
                colors: Colors {
                    out: should_colorize(var, on_terminal),
                    err: should_colorize(var, io::stderr().is_terminal()),
                },
            },
        }
    }

    fn messages(&self) -> &'static Messages {
        messages_for(setup_locale(&self.paths.app_dir, self.var))
    }

    fn save_shell_script(&mut self, script: &Path) -> Result<(), FileFailure> {
        let contents = shell_script(&self.paths.app_dir, command_on_path(&self.paths.app_dir));

        if read_text(script).as_deref() == Some(contents.as_str()) {
            return Ok(());
        }

        let not_saved = |_| FileFailure::NotSaved(script.to_path_buf());

        self.journal.track_dir(&self.paths.app_dir);
        create_private_dir(&self.paths.app_dir).map_err(not_saved)?;
        self.journal.track_file(script).map_err(not_saved)?;
        write_private(script, contents.as_bytes()).map_err(not_saved)
    }

    fn ready(&self) -> Result<(), Stop> {
        if self.output.out.failed {
            Err(Stop::Output)
        } else {
            Ok(())
        }
    }

    fn installing<T>(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
        work: impl FnOnce(&mut Install<'_, '_, PromptError>) -> Result<T, install::Failure<PromptError>>,
    ) -> Result<T, Stop> {
        self.ready()?;

        let var = self.var;
        let home = &self.home;
        let marketplace = marketplace_source(read_update_mode(&read_config(&self.paths.app_dir)));
        let machine = install::Machine {
            home: &self.home,
            app_dir: &self.paths.app_dir,
            marketplace: &marketplace,
            hf_cache: &self.hf_cache,
            settings_file: &self.paths.settings_file,
            shell: self.shell.as_deref(),
            macos: self.macos,
            system: &self.system,
            run_installer: &|system, command| system.run_installer(command),
            chromium: &|| playwright_chromium(Platform::current(), home, var, &read_dir_names),
        };
        let mut screen = self.output.screen();
        let mut journal = InstallJournal {
            journal: &mut self.journal,
            system: &self.system,
            messages,
        };
        let mut asker = Questions { ask, messages };
        let mut install = Install::new(&machine, &mut screen, &mut journal, &mut asker, messages);

        Ok(work(&mut install)?)
    }

    fn save_setting(
        &mut self,
        key: &str,
        value: Value,
        messages: &Messages,
    ) -> Result<PathBuf, Stop> {
        let patch = Map::from_iter([(key.to_owned(), value)]);

        update_config(&self.paths.app_dir, &patch, &mut self.journal)
            .map_err(|failure| Stop::Failed(failure.message(messages)))
    }

    fn kept_setting(&mut self, kept: Kept<'_>, messages: &Messages) -> bool {
        let app_dir = &self.paths.app_dir;
        let Some(message) = kept_message(
            kept,
            &read_config(app_dir),
            app_dir,
            &self.hf_cache,
            messages,
        ) else {
            return false;
        };

        self.output.printer(messages).skipped(&message);

        true
    }

    fn begin(&mut self, section: Section, steps: &[Section], messages: &Messages) -> bool {
        self.output.begin(section, steps, messages)
    }

    fn enter_keeps_default(&self) -> String {
        let chosen = read_config(&self.paths.app_dir)
            .get("language")
            .and_then(Value::as_str)
            .and_then(Locale::parse);

        chosen.map_or_else(
            || {
                Locale::ALL
                    .map(|locale| {
                        format!(
                            "[{}] {}",
                            locale.as_str(),
                            messages_for(locale).enter_keeps_default
                        )
                    })
                    .join(" / ")
            },
            |locale| messages_for(locale).enter_keeps_default.to_owned(),
        )
    }

    fn ensure_language(&mut self, ask: &mut dyn Prompter) -> Result<(), Stop> {
        let current = setup_locale(&self.paths.app_dir, self.var);
        let saved = read_config(&self.paths.app_dir)
            .get("language")
            .and_then(Value::as_str)
            .and_then(Locale::parse)
            .is_some();

        self.ready()?;

        let language = ask_language(current, saved, self.flags, messages_for(current), ask)?;

        self.save_language(language)
    }

    fn save_language(&mut self, language: Locale) -> Result<(), Stop> {
        let messages = messages_for(language);
        let name = language.as_str();

        if self.kept_setting(Kept::Language(name), messages) {
            return Ok(());
        }

        let config_file = self.save_setting("language", json!(name), messages)?;

        self.output
            .printer(messages)
            .success(&(messages.language_saved)(
                name,
                &config_file.to_string_lossy(),
            ));

        Ok(())
    }

    fn marketplace_listing(&self) -> String {
        if self.system.has_command("claude") {
            self.system
                .claude_output(&["plugin", "marketplace", "list", "--json"])
        } else {
            String::new()
        }
    }

    fn ensure_update_mode(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        let config = read_config(&self.paths.app_dir);

        self.ready()?;

        let mode = ask_update_mode(
            read_update_mode(&config),
            config.contains_key(UPDATE_MODE_KEY),
            messages,
            ask,
        )?;

        self.save_update_mode(mode, messages)
    }

    fn save_update_mode(&mut self, mode: UpdateMode, messages: &Messages) -> Result<(), Stop> {
        if !self.kept_setting(Kept::UpdateMode(mode), messages) {
            let config_file = self.save_setting(UPDATE_MODE_KEY, json!(mode.key()), messages)?;

            self.output
                .printer(messages)
                .success(&(messages.update_mode_saved)(
                    update_mode_name(messages, mode),
                    &config_file.to_string_lossy(),
                ));
        }

        let wanted = marketplace_source(mode);

        if let Some(registered) = registered_source(&self.marketplace_listing())
            && registered != wanted
        {
            let switch = match mode {
                UpdateMode::Stable => messages.update_mode_switch_stable,
                UpdateMode::Unstable => messages.update_mode_switch,
            };

            self.output
                .printer(messages)
                .warn(&switch(&shown_source(&registered), &shown_source(&wanted)));
        }

        Ok(())
    }

    fn ensure_switch(
        &mut self,
        switch: Switch,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        let config = read_config(&self.paths.app_dir);

        self.ready()?;

        let on = ask_switch(
            switch,
            read_switch(&config, switch),
            config.contains_key(switch.key()),
            messages,
            ask,
        )?;

        self.save_switch(switch, on, messages)
    }

    fn save_switch(&mut self, switch: Switch, on: bool, messages: &Messages) -> Result<(), Stop> {
        if !self.kept_setting(Kept::Switch(switch, on), messages) {
            let texts = switch.texts(messages);
            let config_file = self.save_setting(switch.key(), Value::Bool(on), messages)?;

            self.output.printer(messages).success(&(texts.saved)(
                switch_name(texts, on),
                &config_file.to_string_lossy(),
            ));
        }

        if switch == Switch::AutoUpdate {
            self.sync_auto_update(on, messages)?;
        }

        if let Some(notice) = queued_notice_of(switch).filter(|_| !on) {
            let file = notice_file(&self.paths.app_dir, notice);
            let state_file = self.paths.app_dir.join(NOTICES_FILE);
            let queued = file.exists();
            let not_removed =
                |_| Stop::Failed(FileFailure::NotRemoved(file.clone()).message(messages));
            let not_saved =
                |_| Stop::Failed(FileFailure::NotSaved(state_file.clone()).message(messages));

            if queued {
                self.journal.track_file(&file).map_err(not_removed)?;
            }

            if queued && state_file.exists() {
                self.journal.track_file(&state_file).map_err(not_saved)?;
            }

            drop_queued(&self.paths.app_dir, notice).map_err(not_removed)?;

            if queued {
                forget_told(&self.paths.app_dir, notice).map_err(not_saved)?;
            }
        }

        Ok(())
    }

    fn ensure_delay(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        let config = read_config(&self.paths.app_dir);
        let typed = config
            .get("delayMinutes")
            .filter(|minutes| !minutes.is_null())
            .map(js_string)
            .unwrap_or_default();
        let single = parse_delay_minutes(&typed).unwrap_or(DEFAULT_DELAY_MINUTES);
        let saved = config.contains_key("delayMinutes") || has_per_kind_delays(&config);
        let saved_kinds = saved_kinds(&config, single);
        let current = saved_kinds.and_then(single_delay).unwrap_or(single);
        let kinds = saved_kinds.filter(|kinds| single_delay(*kinds).is_none());

        self.ready()?;

        match ask_delay(current, saved, kinds, messages, ask)? {
            DelayPick::Minutes(minutes) => self.save_delay(minutes, messages),
            DelayPick::Kinds(kinds) => self.save_kinds(kinds, messages),
        }
    }

    fn ensure_reminder(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        let config = read_config(&self.paths.app_dir);
        let saved = kind_minutes(&config, DelayKind::Reminder);

        self.ready()?;

        let minutes = ask_reminder(
            saved.unwrap_or(DEFAULT_REMINDER_MINUTES),
            saved.is_some(),
            messages,
            ask,
        )?;

        self.save_reminder(minutes, messages)
    }

    fn save_reminder(&mut self, minutes: f64, messages: &Messages) -> Result<(), Stop> {
        if self.kept_setting(Kept::Reminder(minutes), messages) {
            return Ok(());
        }

        let mut delays = saved_delays(&read_config(&self.paths.app_dir));

        delays.insert(DelayKind::Reminder.key().to_owned(), number(minutes));

        let config_file = self.save_setting(DELAYS_KEY, Value::Object(delays), messages)?;

        self.output
            .printer(messages)
            .success(&(messages.reminder_saved)(
                minutes,
                &config_file.to_string_lossy(),
            ));

        Ok(())
    }

    fn save_delay(&mut self, minutes: f64, messages: &Messages) -> Result<(), Stop> {
        self.clear_kinds(messages)?;

        if self.kept_setting(Kept::Delay(minutes), messages) {
            return Ok(());
        }

        let config_file = self.save_setting("delayMinutes", number(minutes), messages)?;

        self.output
            .printer(messages)
            .success(&(messages.delay_saved)(
                minutes,
                &config_file.to_string_lossy(),
            ));

        Ok(())
    }

    fn clear_kinds(&mut self, messages: &Messages) -> Result<(), Stop> {
        let config = read_config(&self.paths.app_dir);

        if !has_per_kind_delays(&config) {
            return Ok(());
        }

        match saved_reminder(&config) {
            Some(reminder) => {
                let only_reminder =
                    Map::from_iter([(DelayKind::Reminder.key().to_owned(), reminder)]);

                self.save_setting(DELAYS_KEY, Value::Object(only_reminder), messages)?;
            }
            None => {
                remove_config_key(&self.paths.app_dir, DELAYS_KEY, &mut self.journal)
                    .map_err(|failure| Stop::Failed(failure.message(messages)))?;
            }
        }

        self.output
            .printer(messages)
            .success(messages.delays_cleared);

        Ok(())
    }

    fn save_kinds(&mut self, kinds: [f64; 3], messages: &Messages) -> Result<(), Stop> {
        if let Some(minutes) = single_delay(kinds) {
            return self.save_delay(minutes, messages);
        }

        let summary = kinds_summary(kinds, messages);

        if self.kept_setting(
            Kept::Delays {
                kinds,
                summary: &summary,
            },
            messages,
        ) {
            return Ok(());
        }

        let mut delays: Map<String, Value> = DelayKind::PER_KIND
            .iter()
            .zip(kinds)
            .map(|(kind, minutes)| (kind.key().to_owned(), number(minutes)))
            .collect();

        if let Some(reminder) = saved_reminder(&read_config(&self.paths.app_dir)) {
            delays.insert(DelayKind::Reminder.key().to_owned(), reminder);
        }

        let config_file = self.save_setting(DELAYS_KEY, Value::Object(delays), messages)?;

        self.output
            .printer(messages)
            .success(&(messages.delays_saved)(
                &summary,
                &config_file.to_string_lossy(),
            ));

        Ok(())
    }

    fn ensure_quiet_hours(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        let config = read_config(&self.paths.app_dir);
        let text = quiet_hours_text(config.get("quietHours").unwrap_or(&Value::Null));
        let current = match parse_quiet_hours(&text) {
            Parsed::Value(range) => Some(range),
            Parsed::Off | Parsed::Keep => None,
        };
        let saved = config.contains_key("quietHours");

        self.ready()?;

        let quiet = ask_quiet_hours(current.as_ref(), saved, messages, ask)?;

        self.save_quiet_hours(quiet.as_ref(), messages)
    }

    fn save_quiet_hours(
        &mut self,
        quiet: Option<&QuietRange>,
        messages: &Messages,
    ) -> Result<(), Stop> {
        if self.kept_setting(kept_quiet(quiet), messages) {
            return Ok(());
        }

        let config_file = self.save_setting("quietHours", quiet_value(quiet), messages)?;
        let text = quiet.map_or_else(|| messages.quiet_off.to_owned(), |_| quiet_text(quiet));

        self.output
            .printer(messages)
            .success(&(messages.quiet_saved)(
                &text,
                &config_file.to_string_lossy(),
            ));

        Ok(())
    }

    fn apply_statusline(
        &mut self,
        choice: StatuslineChoice,
        messages: &Messages,
    ) -> Result<(), Stop> {
        let files = setup_files(&self.paths, &self.home_text);
        let mut printer = self.output.printer(messages);

        apply_statusline(&files, choice, now_ms(), &mut self.journal, &mut printer)
            .map_err(|error: ConfigError| Stop::Failed(error.message(messages)))
    }

    fn ensure_statusline(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        let settings = read_settings(&self.paths.settings_file, messages).map_err(Stop::Failed)?;
        let current = settings.get(STATUS_LINE);

        self.ready()?;

        if is_our_statusline(current, &self.paths.app_dir) {
            let restores = join_path(&self.paths.app_dir, PREVIOUS_STATUSLINE_FILE).exists();

            if ask_our_statusline(restores, messages, ask)? == CommandsChoice::Remove {
                return self.apply_statusline(StatuslineChoice::Off, messages);
            }

            self.output
                .printer(messages)
                .skipped(messages.statusline_ours_kept);

            return Ok(());
        }

        if !current.is_some_and(js_truthy) {
            let prompt = (messages.statusline_prompt)(&statusline_example(messages));

            if ask_yes_no(&prompt, messages, false, ask)? {
                return self.apply_statusline(StatuslineChoice::On, messages);
            }

            self.output.line(messages.statusline_skipped);

            return Ok(());
        }

        let customized =
            read_config(&self.paths.app_dir).get(CUSTOMIZED_KEY) == Some(&Value::Bool(true));
        let choice =
            ask_statusline_choice(&statusline_preview(current), customized, messages, ask)?;

        self.apply_statusline(choice, messages)
    }

    fn bot_steps(
        &mut self,
        sections: &[Section],
        steps: &[Section],
        offer_saved: bool,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        let wants_token = sections.contains(&Section::Token);

        if !wants_token && !sections.contains(&Section::Pairing) {
            return Ok(());
        }

        if wants_token {
            self.output.begin(Section::Token, steps, messages);
        }

        self.ready()?;

        let interruption = self.interruption.clone();
        let fetch = move |url: &str, body: &str| abortable_post_json(url, body, &interruption);
        let setup = TelegramSetup {
            state_dir: &self.paths.state_dir,
            messages,
            fetch: &fetch,
            api_root: &self.api_root,
            now: &now_ms,
            random: &random_bytes,
            is_running: &telegram_instance_running,
        };
        let bot = {
            let mut screen = self.output.screen();

            if wants_token {
                let mut questions = Questions { ask, messages };

                ensure_token(
                    &setup,
                    offer_saved,
                    &mut screen,
                    &mut questions,
                    &mut self.journal,
                )?
            } else {
                load_saved_bot(&setup, &mut screen)?
            }
        };

        if wants_token {
            let files = setup_files(&self.paths, &self.home_text);
            let mut printer = self.output.printer(messages);

            ensure_env_denied(&files, &mut self.journal, &mut printer)
                .map_err(|error| Stop::Failed(error.message(messages)))?;

            if let Some(warning) = groups_warning(&bot, messages, self.output.colors.out) {
                self.output.line(&warning);
            }

            if bot.screen_refused {
                return Err(Stop::Output);
            }
        }

        if self.output.begin(Section::Pairing, steps, messages) {
            self.ready()?;

            let mut screen = self.output.screen();
            let mut questions = Questions { ask, messages };

            ensure_pairing(&setup, &bot, &mut screen, &mut questions, &mut self.journal)?;
        }

        Ok(())
    }

    fn final_check(&mut self, messages: &'static Messages) -> Result<(), Stop> {
        self.ready()?;

        let interruption = self.interruption.clone();
        let system = Rc::clone(&self.system);
        let git_system = Rc::clone(&self.system);
        let claude_system = Rc::clone(&self.system);
        let has_command = move |name: &str| system.has_command(name);
        let claude_output = move |args: &[&str]| claude_system.claude_output(args);
        let git_version = move || git_version_from(git_system.command("git"));
        let fetch = move |url: &str, body: &str| abortable_post_json(url, body, &interruption);
        let machine = health::Machine {
            var: self.var,
            home: &self.home,
            uid: self.uid,
            now: now_ms(),
            git_version: &git_version,
            has_command: &has_command,
            claude_output: &claude_output,
            python_works: &whisper_python_works,
            fetch: &fetch,
            update: &crate::update::run_quietly,
        };
        let failed = health::check_all(&machine, &mut self.output.screen(), messages);

        self.ready()?;

        if failed.map_err(Stop::Failed)? {
            let colorize = self.output.colors.out;

            self.output.line(&warn(
                &(messages.health_has_failures)(HEALTH_COMMAND),
                colorize,
            ));
        }

        Ok(())
    }

    fn main(&mut self, args: &[String], ask: &mut dyn Prompter) -> Result<(), Stop> {
        let first = self.messages();
        let sections = parse_setup_sections(args, first).map_err(Stop::Failed)?;
        let runs_all = sections.len() == SETUP_SECTIONS.len();
        let colorize = self.output.colors.out;
        let intro = note(&self.enter_keeps_default(), colorize);

        self.output.line(&intro);

        let mut steps = sections.clone();

        if runs_all {
            steps.push(Section::Health);
        }

        if self.begin(Section::Language, &steps, first) {
            self.ensure_language(ask)?;
        }

        let messages = self.messages();

        if self.begin(Section::UpdateMode, &steps, messages) {
            self.ensure_update_mode(messages, ask)?;
        }

        for (section, switch) in [
            (Section::AutoUpdate, Switch::AutoUpdate),
            (Section::NewOptions, Switch::NewOptions),
            (Section::NewVersionNotice, Switch::NewVersionNotice),
        ] {
            if self.begin(section, &steps, messages) {
                self.ensure_switch(switch, messages, ask)?;
            }
        }

        if self.begin(Section::Plugin, &steps, messages) {
            self.plugin_step(messages, ask)?;
        }

        self.bot_steps(&sections, &steps, runs_all, messages, ask)?;

        if self.begin(Section::Delay, &steps, messages) {
            self.ensure_delay(messages, ask)?;
        }

        if self.begin(Section::Reminder, &steps, messages) {
            self.ensure_reminder(messages, ask)?;
        }

        if self.begin(Section::QuietHours, &steps, messages) {
            self.ensure_quiet_hours(messages, ask)?;
        }

        if self.begin(Section::LinkPreviews, &steps, messages) {
            self.ensure_switch(Switch::LinkPreviews, messages, ask)?;
        }

        let app_dir = self.paths.app_dir.clone();

        if self.begin(Section::Transcription, &steps, messages) {
            self.installing(messages, ask, |install| {
                install.ensure_transcription(&app_dir)
            })?;
        }

        if self.begin(Section::Inbox, &steps, messages) {
            self.installing(messages, ask, |install| install.ensure_inbox(&app_dir))?;
        }

        if self.begin(Section::Visuals, &steps, messages) {
            self.installing(messages, ask, |install| install.ensure_visuals(&app_dir))?;
        }

        if self.begin(Section::Statusline, &steps, messages) {
            self.ensure_statusline(messages, ask)?;
        }

        if self.begin(Section::Path, &steps, messages) {
            self.ensure_path(messages, ask)?;
        }

        if self.begin(Section::Health, &steps, messages) {
            self.final_check(messages)?;
        }

        let needs_reopen = [
            Section::Plugin,
            Section::Token,
            Section::Pairing,
            Section::Visuals,
        ]
        .iter()
        .any(|section| sections.contains(section));
        let applies_at_start = [
            Section::UpdateMode,
            Section::AutoUpdate,
            Section::NewOptions,
            Section::NewVersionNotice,
        ]
        .iter()
        .any(|section| sections.contains(section));
        let done = if runs_all {
            messages.done_all
        } else if needs_reopen {
            messages.done_reopen
        } else if sections.contains(&Section::Path) {
            messages.done_new_terminal
        } else if applies_at_start {
            messages.done_next_start
        } else {
            messages.done_live
        };

        self.output.line(&format!("\n{}", success(done, colorize)));

        if runs_all {
            self.output.line(messages.secretary_tip);
        }

        Ok(())
    }

    #[allow(
        clippy::redundant_closure_for_method_calls,
        reason = "the path of the method is not general enough over the lifetimes of Install"
    )]
    fn plugin_step(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        if !self.system.has_command("git") {
            return Err(Stop::Failed(messages.git_missing_setup.to_owned()));
        }

        self.installing(messages, ask, |install| {
            install.ensure_requirements(&Tool::REQUIRED)
        })?;

        let choice = self.installing(messages, ask, |install| install.confirm_plugin_step())?;

        self.installing(messages, ask, |install| install.ensure_plugins(&choice))?;

        let auto_update = read_auto_update(&read_config(&self.paths.app_dir));

        self.sync_auto_update(auto_update, messages)?;
        self.install_shell(messages)
    }

    fn install_shell(&mut self, messages: &'static Messages) -> Result<(), Stop> {
        let script = shell_file(&self.paths.app_dir);

        self.save_shell_script(&script)
            .map_err(|failure| Stop::Failed(failure.message(messages)))?;

        let mut printer = self.output.printer(messages);

        install_shell_function(
            &self.home_text,
            self.shell.as_deref(),
            self.macos,
            &script,
            &mut self.journal,
            &mut printer,
        )
        .map_err(|error| Stop::Failed(error.message(messages)))
    }

    fn ensure_path(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        self.ready()?;

        let current = command_on_path(&self.paths.app_dir);
        let wanted = ask_yes_no(messages.path_question, messages, current, ask)?;
        let script = shell_file(&self.paths.app_dir);
        let shown = script.to_string_lossy().into_owned();

        if wanted != current {
            self.save_setting(COMMAND_ON_PATH_KEY, Value::Bool(wanted), messages)?;
        }

        if !wanted {
            if current {
                self.save_shell_script(&script)
                    .map_err(|failure| Stop::Failed(failure.message(messages)))?;
                self.output
                    .printer(messages)
                    .success(&(messages.path_removed)(&shown));
            } else {
                self.output.line(messages.path_off);
            }

            return self.sync_user_path(false, messages);
        }

        self.install_shell(messages)?;

        let mut printer = self.output.printer(messages);

        if current {
            printer.skipped(&(messages.path_already)(&shown));
        } else {
            printer.success(&(messages.path_added)(&shown));
        }

        self.sync_user_path(true, messages)
    }

    fn sync_user_path(&mut self, wanted: bool, messages: &'static Messages) -> Result<(), Stop> {
        let Some(user_path) = self.user_path.clone() else {
            return Ok(());
        };
        let folder = launcher_dir(&self.paths.app_dir)
            .to_string_lossy()
            .into_owned();
        let change = if wanted {
            add_folder(user_path.as_ref(), &folder)
        } else {
            remove_folder(user_path.as_ref(), &folder)
        }
        .map_err(|error| Stop::Failed((messages.user_path_failed)(&error.kind().to_string())))?;
        let PathChange::Changed { previous } = change else {
            if wanted {
                self.output
                    .printer(messages)
                    .skipped(messages.user_path_already);
            }

            return Ok(());
        };
        let restore = Rc::clone(&user_path);

        self.journal.record(
            ChangeKind::UserPathChanged,
            &folder,
            Some(Box::new(move || {
                restore
                    .write(previous.as_deref().unwrap_or_default())
                    .is_ok()
            })),
        );
        self.output.printer(messages).success(if wanted {
            messages.user_path_added
        } else {
            messages.user_path_removed
        });

        Ok(())
    }

    fn forget_user_path(&mut self, messages: &'static Messages) -> Result<(), Stop> {
        self.sync_user_path(false, messages)
    }

    fn apply_setting(
        &mut self,
        step: &str,
        value: &str,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        if !settable_steps().any(|settable| settable == step) {
            return Err(Stop::Failed((messages.not_settable)(
                step,
                &settable_steps().collect::<Vec<_>>().join(", "),
            )));
        }

        let invalid = |hint: &str| Stop::Failed((messages.invalid_setting)(step, value, hint));
        let hints = messages.setting_hints;

        if let Some(switch) = Switch::ALL.into_iter().find(|switch| switch.step() == step) {
            let on = parse_switch(value).ok_or_else(|| invalid(switch.hint(messages)))?;

            return self.save_switch(switch, on, messages);
        }

        match step {
            "language" => {
                let language = parse_locale(value).ok_or_else(|| invalid(hints.language))?;

                self.save_language(language)
            }
            "update-mode" => {
                let mode = parse_update_mode(value).ok_or_else(|| invalid(hints.update_mode))?;

                self.save_update_mode(mode, messages)
            }
            "delay" => {
                let minutes = parse_delay_minutes(value).ok_or_else(|| invalid(hints.delay))?;

                self.save_delay(minutes, messages)
            }
            "delays" => {
                if DISABLE_ANSWERS.contains(&js_trim(value).to_lowercase().as_str()) {
                    if !has_per_kind_delays(&read_config(&self.paths.app_dir)) {
                        self.output
                            .printer(messages)
                            .skipped(messages.delays_already_off);

                        return Ok(());
                    }

                    return self.clear_kinds(messages);
                }

                let kinds = parse_kinds(value).ok_or_else(|| invalid(hints.delays))?;

                self.save_kinds(kinds, messages)
            }
            "reminder" => {
                let minutes = parse_delay_minutes(value).ok_or_else(|| invalid(hints.reminder))?;

                self.save_reminder(minutes, messages)
            }
            "quiet-hours" => {
                let quiet = quiet_answer(value).ok_or_else(|| invalid(hints.quiet_hours))?;

                self.save_quiet_hours(quiet.as_ref(), messages)
            }
            "transcription" => {
                let model = match parse_transcription_model(value) {
                    Parsed::Value(model) => Some(model),
                    Parsed::Off => None,
                    Parsed::Keep => return Err(invalid(hints.transcription)),
                };

                if self.kept_setting(Kept::Transcription(model), messages) {
                    return Ok(());
                }

                let app_dir = self.paths.app_dir.clone();

                self.installing(messages, ask, |install| {
                    install.apply_transcription(&app_dir, model)
                })
            }
            "inbox" => {
                let days = match parse_inbox_days(value) {
                    Parsed::Value(days) => Some(days),
                    Parsed::Off => None,
                    Parsed::Keep => return Err(invalid(hints.inbox)),
                };

                if self.kept_setting(Kept::Inbox(days), messages) {
                    return Ok(());
                }

                let app_dir = self.paths.app_dir.clone();

                self.installing(messages, ask, |install| {
                    install.save_inbox_days(&app_dir, days)
                })
            }
            "visuals" => {
                let mode = parse_visual_mode(value).ok_or_else(|| invalid(hints.visuals))?;
                let app_dir = self.paths.app_dir.clone();
                let pick = VisualsPick { mode, review: None };

                self.installing(messages, ask, |install| {
                    install.save_visuals(&app_dir, pick)
                })
            }
            "visual-review" => {
                let review =
                    parse_visual_review(value).ok_or_else(|| invalid(hints.visual_review))?;
                let app_dir = self.paths.app_dir.clone();

                self.installing(messages, ask, |install| {
                    install.save_visual_review(&app_dir, review)
                })
            }
            _ => {
                let typed = js_trim(value).to_lowercase();
                let choice = STATUSLINE_CHOICES
                    .iter()
                    .find(|(name, _)| *name == typed)
                    .ok_or_else(|| invalid(hints.statusline))?
                    .1;

                self.apply_statusline(choice, messages)
            }
        }
    }

    #[allow(
        clippy::redundant_closure_for_method_calls,
        reason = "the path of the method is not general enough over the lifetimes of Install"
    )]
    fn uninstall(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
    ) -> Result<(), Stop> {
        if telegram_instance_running(&self.paths.state_dir).is_some() {
            return Err(Stop::Failed(
                messages.close_instance_before_uninstall.to_owned(),
            ));
        }

        let settings = read_settings(&self.paths.settings_file, messages).map_err(Stop::Failed)?;
        let script = shell_file(&self.paths.app_dir);
        let colorize = self.output.colors.out;

        {
            let files = setup_files(&self.paths, &self.home_text);
            let mut printer = self.output.printer(messages);
            let failed = |error: ConfigError| Stop::Failed(error.message(messages));

            remove_shell_lines(&self.home_text, &script, &mut printer).map_err(failed)?;
            remove_if_present(&script).map_err(|_| {
                Stop::Failed(FileFailure::NotRemoved(script.clone()).message(messages))
            })?;
            remove_our_settings(&settings, &files, &mut self.journal, &mut printer)
                .map_err(failed)?;
        }

        self.forget_user_path(messages)?;
        self.installing(messages, ask, |install| install.remove_plugins())?;

        if let Some(left) = statusline_custom_left(&self.paths.app_dir, messages, colorize) {
            self.output.line(&left);
        }

        let app_dir = self.paths.app_dir.clone();

        self.installing(messages, ask, |install| {
            install.remove_transcription(&app_dir)
        })?;
        self.installing(messages, ask, |install| install.remove_mermaid())?;
        self.ready()?;

        let state_dir = self.paths.state_dir.clone();
        let state_text = state_dir.to_string_lossy();
        let app_text = app_dir.to_string_lossy();

        if ask_yes_no(
            &(messages.delete_state_prompt)(&state_text, &app_text),
            messages,
            false,
            ask,
        )? {
            let removed = |failure: FileFailure| Stop::Failed(failure.message(messages));

            remove_path(&state_dir).map_err(removed)?;
            remove_path(&app_dir).map_err(removed)?;
            self.output.line(&success(
                &(messages.state_deleted)(&state_text, &app_text),
                colorize,
            ));
        } else {
            self.output
                .line(&(messages.state_kept)(&state_text, &app_text));
        }

        self.output
            .line(&format!("\n{}", success(messages.uninstall_done, colorize)));

        Ok(())
    }

    fn report_stop(&mut self, stop: &Stop) {
        let colorize = self.output.colors.out;

        match stop {
            Stop::Failed(message) => self.output.fail(message),
            Stop::Prompt(error) if !stop.output() => self.output.fail(&error.to_string()),
            Stop::Declined(declined) => {
                let report = declined_report(declined, colorize);
                let _written = self.output.out.write_all(report.as_bytes());
            }
            Stop::Prompt(_) | Stop::Output => self.output.out.failed = true,
        }
    }

    fn finish(&mut self, code: u8) -> u8 {
        if self.output.out.failed {
            let line = self.messages().output_not_shown;

            self.output.fail(line);

            return FAILURE;
        }

        code
    }

    fn concluded(&mut self, result: Result<(), Stop>) -> u8 {
        match result {
            Ok(()) => self.finish(OK),
            Err(stop) => {
                self.report_stop(&stop);
                self.finish(FAILURE)
            }
        }
    }

    fn change_context_rule(&self) -> String {
        env_deny_rule(&join_path(&self.paths.state_dir, ENV_FILE), &self.home_text)
    }

    fn described(&self, changes: &[Change], messages: &Messages) -> Result<String, String> {
        let rule = self.change_context_rule();
        let context = ChangeContext {
            env_rule: &rule,
            app_dir: &self.paths.app_dir,
            messages,
            colorize: self.output.colors.out,
        };

        describe_changes(changes, &self.journal, &context)
    }

    fn undo_everything(&mut self, messages: &Messages) -> Result<(), String> {
        let output = RefCell::new(&mut self.output);
        let waiting: RefCell<Option<Pending>> = RefCell::new(None);
        let left = self.journal.undo_all(
            &mut |change| {
                let text = (messages.undoing)(&change.describe(messages));

                waiting.replace(Some(output.borrow_mut().pending(&text)));
            },
            &mut |change, done| {
                let mut output = output.borrow_mut();

                let _cleared = waiting
                    .take()
                    .map(|shown| shown.finish(None, &mut output.out));

                if done {
                    let line = (messages.undone_item)(&change.describe(messages));

                    output.printer(messages).success(&line);
                }
            },
        );

        if left.is_empty() {
            self.output.printer(messages).success(messages.undone);

            return Ok(());
        }

        let text = self.described(&left, messages)?;

        self.output
            .printer(messages)
            .warn(&(messages.undo_left)(&text));

        Ok(())
    }

    fn offer_undo(
        &mut self,
        messages: &'static Messages,
        ask: &mut dyn Prompter,
        interrupted: bool,
    ) -> Result<(), String> {
        let changes = self.journal.changes();

        if changes.is_empty() {
            self.output.line(messages.nothing_changed);

            return Ok(());
        }

        let text = self.described(&changes, messages)?;

        self.output.line(&(messages.done_so_far)(&text));

        let title = question(messages.undo_prompt, ask.colors().out);
        let choices = [
            Choice::new(messages.undo_all),
            Choice::new(messages.keep_done),
        ];
        let index = if interrupted { UNDO_INDEX } else { KEEP_INDEX };
        let chosen = ask.select(&title, &choices, index, messages);

        if !matches!(chosen, Ok(UNDO_INDEX)) {
            self.output.line(&(messages.kept_done)(SETUP_COMMAND));

            return Ok(());
        }

        self.undo_everything(messages)
    }

    fn run_interactive(&mut self, args: &[String], terminal: &mut dyn Prompter) -> u8 {
        let interrupted = Arc::new(AtomicBool::new(false));

        signals::watch(Some(signals::Interrupted {
            flag: Arc::clone(&interrupted),
            interruption: self.interruption.clone(),
        }));

        let result = {
            let mut guarded = GuardCancel::new(&mut *terminal);

            self.main(args, &mut guarded)
        };
        let Err(stop) = result else {
            return self.finish(OK);
        };

        thread::sleep(SETTLE);

        if stop.output() {
            self.report_stop(&stop);

            return self.finish(FAILURE);
        }

        let stopped = interrupted.load(Ordering::SeqCst) || stop.interrupted();
        let messages = self.messages();

        if stopped {
            let line = warn(messages.interrupted, self.output.colors.out);

            self.output.error_line(&line);
        } else {
            self.report_stop(&stop);
        }

        if let Err(message) = self.offer_undo(messages, terminal, stopped) {
            self.output.fail(&message);

            return self.finish(FAILURE);
        }

        self.finish(if stopped { INTERRUPTED } else { FAILURE })
    }

    fn run_setup(&mut self, args: &[String], terminal: &mut dyn Prompter) -> u8 {
        if terminal.interactive() {
            return self.run_interactive(args, terminal);
        }

        let result = self.main(args, terminal);

        self.concluded(result)
    }

    fn run_uninstall(&mut self, terminal: &mut dyn Prompter) -> u8 {
        if terminal.interactive() {
            signals::watch(None);
        }

        let messages = self.messages();
        let result = self.uninstall(messages, terminal);

        self.concluded(result)
    }

    fn run_set(&mut self, step: &str, value: &str, terminal: &mut dyn Prompter) -> u8 {
        if terminal.interactive() {
            signals::watch(None);
        }

        let messages = self.messages();
        let result = self.apply_setting(step, value, messages, terminal);

        self.concluded(result)
    }

    fn check(&mut self, args: &[String]) -> u8 {
        let refusal = check_setup(&self.paths, self.var, args, &telegram_instance_running);

        refusal.map_or(OK, |text| {
            self.output.fail(&text);

            FAILURE
        })
    }

    fn statusline_request(&mut self, take: bool) -> u8 {
        match statusline_prompt(take, &self.paths, self.var) {
            Ok(request) => {
                if !request.is_empty() {
                    self.output.line(&request);
                }

                self.finish(OK)
            }
            Err(failure) => {
                let text = failure.message(self.messages());

                self.output.fail(&text);

                FAILURE
            }
        }
    }

    fn mark_launch(&mut self) -> u8 {
        match mark_launch(&self.paths.app_dir, now_ms()) {
            Ok(()) => OK,
            Err(failure) => {
                let text = failure.message(self.messages());

                self.output.fail(&text);

                FAILURE
            }
        }
    }

    fn pending(&mut self) -> u8 {
        let config = read_config(&self.paths.app_dir);

        if let Some(text) = pending_terminal(&config, self.messages()) {
            self.output.line(&text);
        }

        self.finish(OK)
    }

    fn show(&mut self) -> u8 {
        let state = current_state(&self.paths, self.var);

        self.output.line(&stringify_pretty(&state));
        self.finish(OK)
    }
}

fn statusline_state_name(state: StatuslineState) -> &'static str {
    match state {
        StatuslineState::None => "none",
        StatuslineState::Ours => "ours",
        StatuslineState::OursAfter => "ours-after",
        StatuslineState::Other => "other",
        StatuslineState::Custom => "custom",
        StatuslineState::CustomPending => "custom-pending",
    }
}

#[must_use]
pub fn current_state(paths: &SetupPaths, var: &dyn Fn(&str) -> Option<OsString>) -> Value {
    let config = read_config(&paths.app_dir);
    let delay = config
        .get("delayMinutes")
        .filter(|minutes| !minutes.is_null())
        .map(js_string)
        .unwrap_or_default();
    let token =
        parse_env_token(&read_text(&join_path(&paths.state_dir, ENV_FILE)).unwrap_or_default())
            .is_some_and(|token| !token.is_empty());
    let accounts = read_json(&join_path(&paths.state_dir, ACCESS_FILE))
        .as_ref()
        .and_then(|access| access.get(ALLOW_FROM_KEY))
        .and_then(js_length)
        .unwrap_or_default();

    let delay_minutes = parse_delay_minutes(&delay).unwrap_or(DEFAULT_DELAY_MINUTES);
    let delays = saved_kinds(&config, delay_minutes).map_or(Value::Null, |kinds| {
        Value::Object(
            DelayKind::PER_KIND
                .iter()
                .zip(kinds)
                .map(|(kind, minutes)| (kind.key().to_owned(), number(minutes)))
                .collect(),
        )
    });
    let reminder = kind_minutes(&config, DelayKind::Reminder).unwrap_or(DEFAULT_REMINDER_MINUTES);

    let visuals = read_visuals(&config);

    json!({
        "language": setup_locale(&paths.app_dir, var).as_str(),
        "updateMode": read_update_mode(&config).key(),
        "autoUpdate": read_auto_update(&config),
        "newOptions": read_switch(&config, Switch::NewOptions),
        "newVersionNotice": read_switch(&config, Switch::NewVersionNotice),
        "delayMinutes": number(delay_minutes),
        "delays": delays,
        "reminder": number(reminder),
        "quietHours": config
            .get("quietHours")
            .cloned()
            .unwrap_or(Value::Null),
        "linkPreviews": read_switch(&config, Switch::LinkPreviews),
        "transcription": config
            .get("transcription")
            .and_then(|transcription| transcription.get("model"))
            .cloned()
            .unwrap_or(Value::Null),
        "inboxRetentionDays": current_inbox_days(&paths.app_dir).map_or(Value::Null, number),
        "visuals": visuals.mode.key(),
        "visualReview": visuals.review,
        "statusline": statusline_state_name(statusline_state(paths)),
        "token": token,
        "pairedAccounts": accounts,
    })
}

fn text_args(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

pub fn run_process(args: &[OsString], stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8 {
    let var = |name: &str| std::env::var_os(name);
    let args = text_args(args);
    let mut setup = process_setup(&var, stdout, stderr);

    match args.first().map(String::as_str) {
        Some("--check") => setup.check(args.get(1..).unwrap_or_default()),
        Some("--statusline-prompt") => {
            setup.statusline_request(args.iter().any(|arg| arg == "--take"))
        }
        Some("--mark-launch") => setup.mark_launch(),
        Some("--show") => setup.show(),
        Some(PENDING_FLAG) => setup.pending(),
        first => {
            let mut terminal = create_prompter(&var);

            match first {
                Some("--uninstall") => setup.run_uninstall(&mut *terminal),
                Some(SET_FLAG) => {
                    let word = |index: usize| args.get(index).map_or("", String::as_str);

                    setup.run_set(word(1), word(2), &mut *terminal)
                }
                _ => setup.run_setup(&args, &mut *terminal),
            }
        }
    }
}

fn process_setup<'a>(
    var: &'a dyn Fn(&str) -> Option<OsString>,
    stdout: &'a mut dyn Write,
    stderr: &'a mut dyn Write,
) -> Setup<'a> {
    Setup::new(
        var,
        std::env::home_dir().unwrap_or_default(),
        System::from_process(),
        stdout,
        stderr,
    )
}

pub fn run_uninstall_process(stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8 {
    let var = |name: &str| std::env::var_os(name);
    let mut setup = process_setup(&var, stdout, stderr);
    let mut terminal = create_prompter(&var);

    setup.run_uninstall(&mut *terminal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::{FakePrompter, Reply};
    use crate::user_path::fake::FakeUserPath;

    const PLUGIN: &str = "telegram@better-claude-code-telegram";

    fn sandboxed<'a>(
        var: &'a dyn Fn(&str) -> Option<OsString>,
        home: &Path,
        out: &'a mut dyn Write,
        err: &'a mut dyn Write,
    ) -> Setup<'a> {
        Setup::new(var, home.to_path_buf(), System::new(Vec::new()), out, err)
    }

    #[test]
    fn builds_the_test_setup_in_the_home_and_system_it_is_given() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let setup = sandboxed(&var, folder.path(), &mut out, &mut err);

        assert_eq!(setup.home, folder.path());
        assert_eq!(setup.home_text, folder.path().to_string_lossy());
        assert!(setup.paths.app_dir.starts_with(folder.path()));
        assert!(setup.paths.settings_file.starts_with(folder.path()));
        assert!(setup.hf_cache.starts_with(folder.path()));
        assert_eq!(setup.system.path(), None);
    }

    #[test]
    fn brings_back_the_queued_notice_of_a_notice_turned_off_when_undone() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let queued_text = r#"{"text":"🆕 0.2.0"}"#;
        let state_text = r#"{"versionTold":["0.2.0"],"versionQueued":"0.2.0"}"#;
        let (code, queued, config_file, state_file) = {
            let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
            let queued = notice_file(&setup.paths.app_dir, crate::notices::NEW_VERSION_NOTICE);
            let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);
            let state_file = setup.paths.app_dir.join(crate::notices::NOTICES_FILE);
            let mut ask = FakePrompter::new(true).with_replies([
                Reply::Choose(1),
                Reply::Cancel,
                Reply::Choose(1),
                Reply::Choose(0),
                Reply::End,
            ]);

            std::fs::create_dir_all(queued.parent().unwrap()).unwrap();
            std::fs::write(&queued, queued_text).unwrap();
            std::fs::write(&state_file, state_text).unwrap();

            let code = setup.run_interactive(
                &["new-version-notice".to_owned(), "delay".to_owned()],
                &mut ask,
            );

            (code, queued, config_file, state_file)
        };

        assert_eq!(code, INTERRUPTED, "{}", String::from_utf8_lossy(&err));
        assert_eq!(std::fs::read_to_string(&queued).unwrap(), queued_text);
        assert_eq!(std::fs::read_to_string(&state_file).unwrap(), state_text);
        assert!(!config_file.exists());
    }

    #[test]
    fn leaves_the_told_state_out_of_the_journal_when_no_notice_was_queued() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let state_file = setup.paths.app_dir.join(crate::notices::NOTICES_FILE);
        let state_text = r#"{"versionTold":["0.2.0"]}"#;
        let mut ask = FakePrompter::new(false).with_replies([Reply::End]);

        std::fs::create_dir_all(&setup.paths.app_dir).unwrap();
        std::fs::write(&state_file, state_text).unwrap();

        assert_eq!(setup.run_set("new-version-notice", "off", &mut ask), OK);
        assert!(
            setup
                .journal
                .changes()
                .iter()
                .all(|change| change.target != state_file.to_string_lossy())
        );
        assert_eq!(std::fs::read_to_string(&state_file).unwrap(), state_text);
    }

    fn turned_off_and_on(setup: &mut Setup<'_>, step: &str) {
        let mut ask = FakePrompter::new(false).with_replies([Reply::End]);

        assert_eq!(setup.run_set(step, "off", &mut ask), OK);
        assert_eq!(setup.run_set(step, "on", &mut ask), OK);
    }

    #[test]
    fn tells_again_the_queued_version_of_a_notice_turned_off_and_on() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let app = setup.paths.app_dir.clone();
        let get = |url: &str| {
            if url.contains("/dist-tags") {
                Ok((200, br#"{"latest": "0.2.0"}"#.to_vec()))
            } else {
                Ok((404, Vec::new()))
            }
        };
        let checked = || {
            crate::version_check::check(&crate::version_check::Check {
                app_dir: &app,
                running: "0.1.1",
                get: &get,
                npm_root: "http://npm",
                api_root: "http://api",
                now: 5_000,
            })
        };
        let told = |state: Map<String, Value>| {
            (
                state.get(crate::version_check::TOLD_KEY).cloned(),
                state.get(crate::version_check::QUEUED_KEY).cloned(),
            )
        };

        crate::notices::save_state(
            &app,
            Map::from_iter([(crate::version_check::TOLD_KEY.to_owned(), json!(["0.1.9"]))]),
        )
        .unwrap();

        assert_eq!(checked(), Ok(Some("0.2.0".to_owned())));

        turned_off_and_on(&mut setup, "new-version-notice");

        assert_eq!(
            told(crate::notices::read_state(&app)),
            (Some(json!(["0.1.9"])), None)
        );
        assert_eq!(checked(), Ok(Some("0.2.0".to_owned())));
        assert_eq!(checked(), Ok(None));
    }

    #[test]
    fn tells_again_the_new_options_of_a_notice_turned_off_and_on() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let app = setup.paths.app_dir.clone();
        let messages = messages_for(Locale::EnUs);
        let pending = || {
            crate::session_start::pending_notice(&app, "0.2.0", &read_config(&app), messages, 5_000)
        };

        assert!(pending().is_some());
        assert!(pending().is_none());

        turned_off_and_on(&mut setup, "new-options");

        assert!(pending().is_some());
        assert!(notice_file(&app, crate::notices::NEW_OPTIONS_NOTICE).is_file());
    }

    #[test]
    fn stops_turning_a_notice_off_when_the_told_state_cannot_be_read() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let (code, queued, state_file) = {
            let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
            let app = setup.paths.app_dir.clone();
            let state_file = app.join(NOTICES_FILE);
            let mut ask = FakePrompter::new(false).with_replies([Reply::End]);

            crate::notices::send_to_telegram(&app, crate::notices::NEW_VERSION_NOTICE, "x", 1)
                .unwrap();
            std::fs::create_dir_all(state_file.join("inside")).unwrap();

            (
                setup.run_set("new-version-notice", "off", &mut ask),
                notice_file(&app, crate::notices::NEW_VERSION_NOTICE),
                state_file,
            )
        };

        assert_eq!(code, FAILURE);
        assert_eq!(
            String::from_utf8_lossy(&err),
            format!("✘ Could not save {}.\n", state_file.display())
        );
        assert!(queued.is_file());
    }

    fn launcher_folder(setup: &Setup<'_>) -> String {
        launcher_dir(&setup.paths.app_dir)
            .to_string_lossy()
            .into_owned()
    }

    fn path_answer(yes: bool) -> FakePrompter {
        FakePrompter::new(true).with_replies([
            crate::prompt::Reply::Choose(usize::from(!yes)),
            crate::prompt::Reply::End,
        ])
    }

    #[test]
    fn puts_the_launcher_folder_on_the_user_path_and_undoes_it() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let user_path = Rc::new(FakeUserPath::holding("C:\\tools"));
        let messages = messages_for(Locale::EnUs);
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let bin = launcher_folder(&setup);

        setup.user_path = Some(user_path.clone());
        setup.ensure_path(messages, &mut path_answer(true)).unwrap();

        assert_eq!(
            user_path.value.borrow().clone(),
            Some(format!("{bin};C:\\tools"))
        );
        assert!(setup.journal.changes().contains(&Change {
            kind: ChangeKind::UserPathChanged,
            target: bin.clone(),
        }));

        setup.undo_everything(messages).unwrap();
        drop(setup);

        assert_eq!(user_path.value.borrow().as_deref(), Some("C:\\tools"));
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains(messages.user_path_added)
        );
    }

    #[test]
    fn keeps_the_user_path_that_already_has_the_launcher_folder() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let user_path = Rc::new(FakeUserPath::holding(&launcher_folder(&setup)));

        setup.user_path = Some(user_path.clone());
        setup.ensure_path(messages, &mut path_answer(true)).unwrap();
        drop(setup);

        assert!(user_path.writes.borrow().is_empty());
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains(messages.user_path_already)
        );
    }

    #[test]
    fn takes_the_launcher_folder_off_the_user_path_when_turned_off() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let bin = launcher_folder(&setup);
        let user_path = Rc::new(FakeUserPath::holding(&format!("{bin};C:\\tools")));

        setup.user_path = Some(user_path.clone());
        setup.ensure_path(messages, &mut path_answer(true)).unwrap();
        setup
            .ensure_path(messages, &mut path_answer(false))
            .unwrap();
        drop(setup);

        assert_eq!(user_path.value.borrow().as_deref(), Some("C:\\tools"));
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains(messages.user_path_removed)
        );
    }

    #[test]
    fn stops_with_the_error_when_the_user_path_cannot_be_written() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let user_path = Rc::new(FakeUserPath {
            fails_to_write: true,
            ..FakeUserPath::holding("C:\\tools")
        });

        setup.user_path = Some(user_path);

        let stop = setup
            .ensure_path(messages, &mut path_answer(true))
            .unwrap_err();

        assert_eq!(
            format!("{stop:?}"),
            format!(
                "{:?}",
                Stop::Failed((messages.user_path_failed)("permission denied"))
            )
        );
    }

    #[test]
    fn takes_the_launcher_folder_off_the_user_path_on_uninstall() {
        let folder = tempfile::tempdir().unwrap();
        let bin = {
            let var = |_: &str| None::<OsString>;
            let (mut out, mut err) = (Vec::new(), Vec::new());
            launcher_folder(&sandboxed(&var, folder.path(), &mut out, &mut err))
        };
        let user_path = Rc::new(FakeUserPath::holding(&format!("C:\\tools;{bin}")));
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);

        setup.user_path = Some(user_path.clone());
        setup.forget_user_path(messages_for(Locale::EnUs)).unwrap();
        drop(setup);

        assert_eq!(user_path.value.borrow().as_deref(), Some("C:\\tools"));
    }

    #[test]
    fn skips_the_user_path_where_the_system_has_none() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);

        setup.user_path = None;
        setup.forget_user_path(messages_for(Locale::EnUs)).unwrap();
        drop(setup);

        assert_eq!(out, Vec::<u8>::new());
        assert_eq!(err, Vec::<u8>::new());
    }

    #[test]
    fn leaves_the_user_path_without_the_launcher_folder_untouched_on_uninstall() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let user_path = Rc::new(FakeUserPath::holding("C:\\tools"));

        setup.user_path = Some(user_path.clone());
        setup.forget_user_path(messages_for(Locale::EnUs)).unwrap();
        drop(setup);

        assert!(user_path.writes.borrow().is_empty());
        assert_eq!(out, Vec::<u8>::new());
        assert_eq!(err, Vec::<u8>::new());
    }

    fn tampered_journal(file: &Path) -> Journal {
        let mut journal = Journal::new();

        std::fs::write(file, "{}").unwrap();
        journal.track_file(file).unwrap();
        journal.record(ChangeKind::ToolInstalled, PLUGIN, None);
        std::fs::write(file, r#"{"permissions":{"deny":5}}"#).unwrap();

        journal
    }

    #[test]
    fn ends_with_its_error_when_a_change_cannot_be_described() {
        let folder = tempfile::tempdir().unwrap();
        let settings = folder.path().join("settings.json");
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = {
            let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
            let mut ask = FakePrompter::new(true);

            setup.journal = tampered_journal(&settings);
            setup.run_interactive(&["modelo".to_owned()], &mut ask)
        };
        let err = String::from_utf8(err).unwrap();

        assert_eq!(code, FAILURE);
        assert!(err.contains("includes is not a function"), "{err}");
        assert_eq!(out, Vec::<u8>::new());
    }

    #[test]
    fn what_was_left_that_cannot_be_described_ends_with_its_error() {
        let folder = tempfile::tempdir().unwrap();
        let settings = folder.path().join("settings.json");
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let target = settings.to_string_lossy().into_owned();
        let change = Change {
            kind: ChangeKind::FileChanged,
            target,
        };

        std::fs::write(&settings, r#"{"permissions":{"deny":5}}"#).unwrap();

        assert!(setup.described(&[change], messages).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn stops_with_the_failure_when_the_delays_cannot_be_cleared() {
        use std::os::unix::fs::PermissionsExt;

        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let result = {
            let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
            let app_dir = setup.paths.app_dir.clone();

            std::fs::create_dir_all(&app_dir).unwrap();
            std::fs::write(
                app_dir.join(crate::paths::CONFIG_FILE),
                r#"{"delays":[1,2,3]}"#,
            )
            .unwrap();
            std::fs::set_permissions(&app_dir, std::fs::Permissions::from_mode(0o500)).unwrap();

            let result = setup.clear_kinds(messages);

            std::fs::set_permissions(&app_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
            result
        };

        assert!(matches!(result, Err(Stop::Failed(text)) if text.contains("Could not save")));
        assert_eq!(out, Vec::<u8>::new());
    }

    fn set_delays_off(config: Option<&str>, locale: Locale) -> (String, Option<String>) {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(locale);
        let config_file = {
            let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
            let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);

            if let Some(text) = config {
                std::fs::create_dir_all(&setup.paths.app_dir).unwrap();
                std::fs::write(&config_file, text).unwrap();
            }

            setup
                .apply_setting("delays", "off", messages, &mut FakePrompter::new(false))
                .unwrap();
            config_file
        };

        assert_eq!(err, Vec::<u8>::new());

        (
            String::from_utf8(out).unwrap(),
            std::fs::read_to_string(config_file).ok(),
        )
    }

    #[test]
    fn says_the_delay_per_kind_stays_off_when_none_is_saved() {
        assert_eq!(
            set_delays_off(None, Locale::EnUs),
            (
                "○ Delay per kind kept: off, the single delay applies to everything.\n".to_owned(),
                None
            )
        );
        assert_eq!(
            set_delays_off(Some(r#"{"delay":4}"#), Locale::PtBr),
            (
                "○ Atraso por tipo mantido: desligado, o atraso único vale para tudo.\n".to_owned(),
                Some(r#"{"delay":4}"#.to_owned())
            )
        );
    }

    #[test]
    fn turns_the_saved_delay_per_kind_off() {
        let (out, config) = set_delays_off(Some(r#"{"delays":[1,2,3],"delay":4}"#), Locale::EnUs);

        assert_eq!(
            out,
            "✔ Delay per kind turned off: the single delay applies to everything.\n"
        );
        assert!(!config.unwrap().contains("delays"));
    }

    fn set_setting(
        step: &str,
        value: &str,
        config: Option<&str>,
        locale: Locale,
    ) -> (Result<(), Stop>, String, Value) {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(locale);
        let (result, config_file) = {
            let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
            let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);

            if let Some(text) = config {
                std::fs::create_dir_all(&setup.paths.app_dir).unwrap();
                std::fs::write(&config_file, text).unwrap();
            }

            (
                setup.apply_setting(step, value, messages, &mut FakePrompter::new(false)),
                config_file,
            )
        };
        let saved = std::fs::read_to_string(config_file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);

        (result, String::from_utf8(out).unwrap(), saved)
    }

    #[cfg(unix)]
    mod update_settings {
        use super::*;

        struct UpdateWorld {
            folder: tempfile::TempDir,
            registered: Option<&'static str>,
            settings: Option<Value>,
            config: Option<Value>,
        }

        struct UpdateOutcome {
            result: Result<(), Stop>,
            out: String,
            config: Value,
            settings: Value,
        }

        const OUR_REPO: &str = "pedromondek/better-claude-code-telegram";

        impl UpdateWorld {
            fn new(registered: Option<&'static str>) -> Self {
                Self {
                    folder: tempfile::tempdir().unwrap(),
                    registered,
                    settings: None,
                    config: None,
                }
            }

            fn system(&self) -> System {
                use std::os::unix::fs::PermissionsExt;

                let bin = self.folder.path().join("bin");
                let listed = self.registered.map_or_else(
                    || "[]".to_owned(),
                    |reference| {
                        json!([{
                            "name": "better-claude-code-telegram",
                            "source": "github",
                            "repo": OUR_REPO,
                            "ref": reference
                        }])
                        .to_string()
                    },
                );

                std::fs::create_dir_all(&bin).unwrap();
                std::fs::write(bin.join("listed.json"), listed).unwrap();
                std::fs::write(
                bin.join("claude"),
                format!(
                    "#!/bin/sh\n[ \"$*\" = 'plugin marketplace list --json' ] && cat '{}'\nexit 0\n",
                    bin.join("listed.json").display()
                ),
            )
            .unwrap();
                std::fs::set_permissions(
                    bin.join("claude"),
                    std::fs::Permissions::from_mode(0o755),
                )
                .unwrap();

                for tool in ["sh", "cat"] {
                    std::os::unix::fs::symlink(format!("/bin/{tool}"), bin.join(tool)).unwrap();
                }

                System::new(vec![(OsString::from("PATH"), bin.into_os_string())])
            }

            fn read(path: &Path) -> Value {
                std::fs::read_to_string(path)
                    .ok()
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .unwrap_or(Value::Null)
            }

            fn run(&self, work: impl FnOnce(&mut Setup<'_>) -> Result<(), Stop>) -> UpdateOutcome {
                let var = |_: &str| None::<OsString>;
                let (mut out, mut err) = (Vec::new(), Vec::new());
                let (result, config_file, settings_file) = {
                    let mut setup = Setup::new(
                        &var,
                        self.folder.path().to_path_buf(),
                        self.system(),
                        &mut out,
                        &mut err,
                    );
                    let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);
                    let settings_file = setup.paths.settings_file.clone();

                    if let Some(config) = &self.config {
                        std::fs::create_dir_all(&setup.paths.app_dir).unwrap();
                        std::fs::write(&config_file, config.to_string()).unwrap();
                    }

                    if let Some(settings) = &self.settings {
                        std::fs::create_dir_all(settings_file.parent().unwrap()).unwrap();
                        std::fs::write(&settings_file, settings.to_string()).unwrap();
                    }

                    (work(&mut setup), config_file, settings_file)
                };

                UpdateOutcome {
                    result,
                    out: String::from_utf8(out).unwrap(),
                    config: Self::read(&config_file),
                    settings: Self::read(&settings_file),
                }
            }

            fn set(&self, step: &str, value: &str) -> UpdateOutcome {
                self.run(|setup| {
                    setup.apply_setting(
                        step,
                        value,
                        messages_for(Locale::EnUs),
                        &mut FakePrompter::new(false),
                    )
                })
            }
        }

        #[test]
        fn saves_the_unstable_mode_and_says_to_move_the_marketplace_with_the_update() {
            let world = UpdateWorld::new(Some("stable"));
            let outcome = world.set("update-mode", " Unstable ");

            assert!(outcome.result.is_ok(), "{:?}", outcome.result);
            assert!(
                outcome
                    .out
                    .starts_with("✔ Updates:\n  • every new version\nSaved in "),
                "{}",
                outcome.out
            );
            assert!(
            outcome.out.ends_with(
                "⚠ The marketplace still follows #stable. Run 'bcct update' to move it to #unstable.\n"
            ),
            "{}",
            outcome.out
        );
            assert_eq!(outcome.config, json!({"updateMode": "unstable"}));
        }

        #[test]
        fn keeps_the_mode_without_a_warning_when_the_marketplace_already_follows_it() {
            let mut world = UpdateWorld::new(Some("unstable"));
            world.config = Some(json!({"updateMode": "unstable"}));

            let outcome = world.set("update-mode", "unstable");

            assert!(outcome.result.is_ok());
            assert_eq!(outcome.out, "○ Updates kept:\n  • every new version\n");
        }

        #[test]
        fn warns_that_a_newer_test_version_goes_back_even_when_the_stable_mode_is_kept() {
            let mut world = UpdateWorld::new(Some("v0.2.0-beta.1"));
            world.config = Some(json!({"updateMode": "stable"}));

            let outcome = world.set("update-mode", "stable");

            assert_eq!(
                outcome.out,
                "○ Updates kept:\n  • stable ones only\n⚠ The marketplace still follows #v0.2.0-beta.1. Run 'bcct update' to move it to #stable; a test version newer than the newest stable goes back to the newest stable.\n"
            );
        }

        #[test]
        fn saves_the_mode_without_a_warning_when_no_marketplace_is_registered() {
            let outcome = UpdateWorld::new(None).set("update-mode", "stable");

            assert!(outcome.result.is_ok());
            assert!(!outcome.out.contains('⚠'), "{}", outcome.out);
            assert_eq!(outcome.config, json!({"updateMode": "stable"}));
        }

        #[test]
        fn refuses_an_unknown_update_mode_or_auto_update_and_changes_nothing() {
            for (step, value, hint) in [
                ("update-mode", "beta", "stable or unstable"),
                ("auto-update", "maybe", "on or off"),
            ] {
                let outcome = UpdateWorld::new(Some("stable")).set(step, value);

                assert!(
                    matches!(&outcome.result, Err(Stop::Failed(text)) if text.contains(&format!("--set {step}")) && text.contains(hint)),
                    "{step}: {:?}",
                    outcome.result
                );
                assert_eq!(outcome.config, Value::Null, "{step}");
                assert_eq!(outcome.settings, Value::Null, "{step}");
            }
        }

        #[test]
        fn turns_the_auto_update_off_on_our_marketplace_in_the_settings() {
            let mut world = UpdateWorld::new(Some("stable"));
            world.settings = Some(json!({
                "model": "opus",
                "extraKnownMarketplaces": {
                    "other": { "source": { "source": "github", "repo": "o/x" } },
                    "better-claude-code-telegram": { "source": { "source": "github" }, "autoUpdate": true }
                }
            }));

            let outcome = world.set("auto-update", "off");

            assert!(outcome.result.is_ok(), "{:?}", outcome.result);
            assert!(
                outcome
                    .out
                    .starts_with("✔ Automatic update:\n  • off\nSaved in "),
                "{}",
                outcome.out
            );
            assert!(
                outcome
                    .out
                    .contains("✔ Automatic update of the marketplace off in "),
                "{}",
                outcome.out
            );
            assert_eq!(outcome.config, json!({"autoUpdate": false}));
            assert_eq!(
                outcome.settings,
                json!({
                    "model": "opus",
                    "extraKnownMarketplaces": {
                        "other": { "source": { "source": "github", "repo": "o/x" } },
                        "better-claude-code-telegram": { "source": { "source": "github" }, "autoUpdate": false }
                    }
                })
            );
        }

        #[test]
        fn declares_our_registered_marketplace_in_the_settings_when_the_entry_is_missing() {
            let outcome = UpdateWorld::new(Some("unstable")).set("auto-update", "on");

            assert!(outcome.result.is_ok(), "{:?}", outcome.result);
            assert_eq!(
                outcome.settings,
                json!({
                    "extraKnownMarketplaces": {
                        "better-claude-code-telegram": {
                            "source": { "source": "github", "repo": OUR_REPO, "ref": "unstable" },
                            "autoUpdate": true
                        }
                    }
                })
            );
        }

        #[test]
        fn saves_the_auto_update_alone_when_the_marketplace_is_not_registered() {
            let outcome = UpdateWorld::new(None).set("auto-update", "on");

            assert!(outcome.result.is_ok());
            assert!(
                !outcome.out.contains("of the marketplace"),
                "{}",
                outcome.out
            );
            assert_eq!(outcome.config, json!({"autoUpdate": true}));
            assert_eq!(outcome.settings, Value::Null);
        }

        #[test]
        fn keeps_the_auto_update_already_saved_and_applied() {
            let mut world = UpdateWorld::new(Some("stable"));
            world.config = Some(json!({"autoUpdate": true}));
            world.settings = Some(json!({
                "extraKnownMarketplaces": {
                    "better-claude-code-telegram": { "source": {}, "autoUpdate": true }
                }
            }));

            let outcome = world.set("auto-update", "yes");

            assert!(outcome.result.is_ok());
            assert_eq!(outcome.out, "○ Automatic update kept:\n  • on\n");
        }

        #[test]
        fn stops_the_auto_update_with_the_error_of_settings_that_are_not_json() {
            let world = UpdateWorld::new(Some("stable"));
            let settings_file = world.folder.path().join(".claude/settings.json");

            std::fs::create_dir_all(settings_file.parent().unwrap()).unwrap();
            std::fs::write(&settings_file, "{broken").unwrap();

            let outcome = world.set("auto-update", "on");

            assert!(
                matches!(&outcome.result, Err(Stop::Failed(text)) if text.contains("is not a valid JSON object")),
                "{:?}",
                outcome.result
            );
        }

        #[test]
        fn asks_the_update_mode_and_the_auto_update_in_their_steps() {
            let world = UpdateWorld::new(None);
            let outcome = world.run(|setup| {
                let messages = messages_for(Locale::EnUs);
                let mut ask = FakePrompter::new(true).with_replies([
                    Reply::Choose(1),
                    Reply::Choose(1),
                    Reply::End,
                ]);

                setup.ensure_update_mode(messages, &mut ask)?;
                setup.ensure_switch(Switch::AutoUpdate, messages, &mut ask)
            });

            assert!(outcome.result.is_ok(), "{:?}", outcome.result);
            assert_eq!(
                outcome.config,
                json!({"updateMode": "unstable", "autoUpdate": false})
            );
        }

        #[test]
        fn asks_the_notices_of_new_options_and_versions_without_touching_the_settings() {
            let world = UpdateWorld::new(Some("stable"));
            let outcome = world.run(|setup| {
                let messages = messages_for(Locale::PtBr);
                let mut ask = FakePrompter::new(true).with_replies([
                    Reply::Choose(1),
                    Reply::Choose(0),
                    Reply::End,
                ]);

                setup.ensure_switch(Switch::NewOptions, messages, &mut ask)?;
                setup.ensure_switch(Switch::NewVersionNotice, messages, &mut ask)
            });

            assert!(outcome.result.is_ok(), "{:?}", outcome.result);
            assert_eq!(
                outcome.config,
                json!({"newOptions": false, "newVersionNotice": true})
            );
            assert_eq!(outcome.settings, Value::Null);
            assert!(
                outcome
                    .out
                    .starts_with("✔ Aviso de opções novas:\n  • desligado\nSalvo em "),
                "{}",
                outcome.out
            );
            assert!(
                outcome
                    .out
                    .contains("✔ Aviso de versão nova:\n  • ligado\nSalvo em "),
                "{}",
                outcome.out
            );
        }

        #[test]
        fn sets_the_notices_of_new_options_and_versions_and_keeps_the_same_value() {
            let mut world = UpdateWorld::new(None);
            world.config = Some(json!({"newVersionNotice": false}));

            let saved = UpdateWorld::new(None).set("new-options", " OFF ");
            let kept = world.set("new-version-notice", "no");

            assert!(saved.result.is_ok(), "{:?}", saved.result);
            assert!(
                saved
                    .out
                    .starts_with("✔ New options notice:\n  • off\nSaved in "),
                "{}",
                saved.out
            );
            assert_eq!(
                kept.out, "○ New version notice kept:\n  • off\n",
                "{}",
                kept.out
            );
            assert_eq!(kept.settings, Value::Null);
        }

        #[test]
        fn refuses_an_unknown_value_for_the_notices_and_changes_nothing() {
            for step in ["new-options", "new-version-notice"] {
                let outcome = UpdateWorld::new(None).set(step, "maybe");

                assert!(
                    matches!(&outcome.result, Err(Stop::Failed(text)) if text.contains(&format!("--set {step}")) && text.contains("on or off")),
                    "{step}: {:?}",
                    outcome.result
                );
                assert_eq!(outcome.config, Value::Null, "{step}");
            }
        }
    }

    #[test]
    fn saves_the_update_mode_without_claude_on_the_path() {
        let folder = tempfile::tempdir().unwrap();
        let empty = folder.path().join("empty");
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let system = System::new(vec![(OsString::from("PATH"), empty.into_os_string())]);
        let (result, config_file) = {
            let mut setup = Setup::new(
                &var,
                folder.path().to_path_buf(),
                system,
                &mut out,
                &mut err,
            );
            let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);

            (
                setup.apply_setting(
                    "update-mode",
                    "unstable",
                    messages_for(Locale::PtBr),
                    &mut FakePrompter::new(false),
                ),
                config_file,
            )
        };
        let out = String::from_utf8(out).unwrap();

        assert!(result.is_ok(), "{result:?}");
        assert!(
            out.starts_with("✔ Atualizações:\n  • toda versão nova\nSalvo em "),
            "{out}"
        );
        assert!(!out.contains('⚠'), "{out}");
        assert_eq!(
            std::fs::read_to_string(config_file).unwrap(),
            "{\n  \"updateMode\": \"unstable\"\n}\n"
        );
    }

    #[test]
    fn stops_the_update_steps_without_saving_when_the_question_ends() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let ended = || FakePrompter::new(true).with_replies([Reply::End]);

        assert!(matches!(
            setup.ensure_update_mode(messages, &mut ended()),
            Err(Stop::Prompt(_))
        ));
        for switch in [
            Switch::AutoUpdate,
            Switch::NewOptions,
            Switch::NewVersionNotice,
        ] {
            assert!(matches!(
                setup.ensure_switch(switch, messages, &mut ended()),
                Err(Stop::Prompt(_))
            ));
        }
        assert!(!setup.paths.app_dir.join(crate::paths::CONFIG_FILE).exists());
    }

    #[test]
    fn reports_the_switches_and_the_update_mode_in_the_state() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let paths = SetupPaths::resolve(&var, folder.path());
        let state = current_state(&paths, &var);

        assert_eq!(state["updateMode"], "stable");
        assert_eq!(state["autoUpdate"], true);
        assert_eq!(state["newOptions"], true);
        assert_eq!(state["newVersionNotice"], true);
        assert_eq!(state["linkPreviews"], false);

        std::fs::create_dir_all(&paths.app_dir).unwrap();
        std::fs::write(
            paths.app_dir.join(crate::paths::CONFIG_FILE),
            r#"{"updateMode":"unstable","autoUpdate":false,"newOptions":false,"newVersionNotice":false,"linkPreviews":true}"#,
        )
        .unwrap();

        let state = current_state(&paths, &var);

        assert_eq!(state["updateMode"], "unstable");
        assert_eq!(state["autoUpdate"], false);
        assert_eq!(state["newOptions"], false);
        assert_eq!(state["newVersionNotice"], false);
        assert_eq!(state["linkPreviews"], true);
    }

    #[test]
    fn prints_the_options_without_an_answer_only_with_the_notice_on() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let printed = |config: &str| {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = {
                let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);

                std::fs::create_dir_all(&setup.paths.app_dir).unwrap();
                std::fs::write(setup.paths.app_dir.join(crate::paths::CONFIG_FILE), config)
                    .unwrap();

                setup.pending()
            };

            (code, String::from_utf8(out).unwrap())
        };
        let answered = r#"{"language":"pt-br","updateMode":"stable","autoUpdate":true,"newOptions":true,"newVersionNotice":true,"delayMinutes":4,"delays":{"reminder":3},"quietHours":null,"linkPreviews":false,"transcription":null,"inboxRetentionDays":7,"visuals":"off"}"#;

        assert_eq!(printed(answered), (OK, String::new()));
        assert_eq!(
            printed(r#"{"language":"en-us","newOptions":true,"delayMinutes":4}"#),
            (
                OK,
                "bcct: setup options without an answer, on their defaults for now: Updates, Automatic update, New version notice, Reminder, Quiet hours, Link previews, Audio transcription, Received files and Illustrations on Telegram. Set them with 'bcct setup update-mode auto-update new-version-notice reminder quiet-hours link-previews transcription inbox visuals' in the terminal, or /bcct:update-mode, /bcct:auto-update, /bcct:new-version-notice, /bcct:delay reminder, /bcct:quiet-hours, /bcct:link-previews, /bcct:transcription, /bcct:inbox and /bcct:visuals here.\n"
                    .to_owned()
            )
        );
        assert_eq!(
            printed(r#"{"language":"en-us","newOptions":false}"#),
            (OK, String::new())
        );
    }

    #[test]
    fn saves_the_reminder_beside_the_delay_per_kind_already_saved() {
        let (result, out, config) = set_setting(
            "reminder",
            "2,5",
            Some(r#"{"delayMinutes":4,"delays":{"questions":1,"permissions":2,"waiting":3}}"#),
            Locale::EnUs,
        );

        assert!(result.is_ok());
        assert!(
            out.starts_with("✔ Reminder after 2 min 30 s saved in "),
            "{out}"
        );
        assert_eq!(
            config["delays"],
            json!({"questions": 1, "permissions": 2, "waiting": 3, "reminder": 2.5})
        );
        assert_eq!(config["delayMinutes"], json!(4));
    }

    #[test]
    fn saves_the_reminder_alone_in_both_languages_without_a_delay_per_kind() {
        let (result, out, config) = set_setting("reminder", "0", None, Locale::PtBr);

        assert!(result.is_ok());
        assert!(out.starts_with("✔ Lembrete após 0 s salvo em "), "{out}");
        assert_eq!(config, json!({"delays": {"reminder": 0}}));
    }

    #[test]
    fn replaces_a_delays_value_that_is_not_an_object_when_the_reminder_is_saved() {
        let (result, _, config) =
            set_setting("reminder", "4", Some(r#"{"delays":[1,2,3]}"#), Locale::EnUs);

        assert!(result.is_ok());
        assert_eq!(config, json!({"delays": {"reminder": 4}}));
    }

    #[test]
    fn keeps_the_reminder_when_it_is_already_saved_with_the_same_minutes() {
        let text = r#"{"delays":{"reminder":3}}"#;
        let (result, out, config) = set_setting("reminder", "3", Some(text), Locale::EnUs);

        assert!(result.is_ok());
        assert_eq!(out, "○ Reminder time kept:\n  • 3 min\n");
        assert_eq!(config, json!({"delays": {"reminder": 3}}));
    }

    #[test]
    fn refuses_a_reminder_that_is_not_a_number_of_minutes_and_changes_nothing() {
        for value in ["soon", "-1", ""] {
            let (result, _, config) = set_setting(
                "reminder",
                value,
                Some(r#"{"delays":{"reminder":3}}"#),
                Locale::EnUs,
            );

            assert!(
                matches!(&result, Err(Stop::Failed(text)) if text.contains("--set reminder")
                    && text.contains("the minutes, 0 or more")),
                "{value}: {result:?}"
            );
            assert_eq!(config, json!({"delays": {"reminder": 3}}), "{value}");
        }
    }

    #[test]
    fn lists_the_reminder_among_the_steps_that_can_be_set() {
        let (result, _, _) = set_setting("reminders", "3", None, Locale::EnUs);

        assert!(
            matches!(&result, Err(Stop::Failed(text)) if text.contains("delays, reminder, quiet-hours"))
        );
    }

    #[test]
    fn keeps_the_reminder_when_the_delay_per_kind_is_saved_again() {
        let (result, _, config) = set_setting(
            "delays",
            "0/1/2",
            Some(r#"{"delays":{"questions":4,"permissions":4,"waiting":4,"reminder":5}}"#),
            Locale::EnUs,
        );

        assert!(result.is_ok());
        assert_eq!(
            config["delays"],
            json!({"questions": 0, "permissions": 1, "waiting": 2, "reminder": 5})
        );
    }

    #[test]
    fn keeps_the_reminder_when_a_single_delay_clears_the_delay_per_kind() {
        let (result, out, config) = set_setting(
            "delay",
            "7",
            Some(r#"{"delays":{"questions":4,"permissions":1,"waiting":4,"reminder":5}}"#),
            Locale::EnUs,
        );

        assert!(result.is_ok());
        assert!(out.contains("Delay per kind turned off"), "{out}");
        assert_eq!(
            config,
            json!({"delayMinutes": 7, "delays": {"reminder": 5}})
        );
    }

    #[test]
    fn saves_a_single_delay_without_touching_a_reminder_saved_alone() {
        let (result, out, config) = set_setting(
            "delay",
            "7",
            Some(r#"{"delays":{"reminder":5}}"#),
            Locale::EnUs,
        );

        assert!(result.is_ok());
        assert!(!out.contains("turned off"), "{out}");
        assert_eq!(
            config,
            json!({"delayMinutes": 7, "delays": {"reminder": 5}})
        );
    }

    #[test]
    fn drops_the_delays_key_when_a_single_delay_clears_the_last_kinds_without_a_reminder() {
        let (result, _, config) = set_setting(
            "delay",
            "7",
            Some(r#"{"delays":{"questions":4,"permissions":1,"waiting":4}}"#),
            Locale::EnUs,
        );

        assert!(result.is_ok());
        assert_eq!(config, json!({"delayMinutes": 7}));
    }

    #[test]
    fn keeps_the_reminder_when_the_delay_per_kind_is_turned_off() {
        let (result, out, config) = set_setting(
            "delays",
            "off",
            Some(r#"{"delays":{"questions":4,"permissions":1,"waiting":4,"reminder":5}}"#),
            Locale::EnUs,
        );

        assert!(result.is_ok());
        assert!(out.contains("Delay per kind turned off"), "{out}");
        assert_eq!(config, json!({"delays": {"reminder": 5}}));
    }

    #[test]
    fn says_the_delay_per_kind_stays_off_when_only_the_reminder_is_saved() {
        let (result, out, config) = set_setting(
            "delays",
            "off",
            Some(r#"{"delays":{"reminder":5}}"#),
            Locale::EnUs,
        );

        assert!(result.is_ok());
        assert_eq!(
            out,
            "○ Delay per kind kept: off, the single delay applies to everything.\n"
        );
        assert_eq!(config, json!({"delays": {"reminder": 5}}));
    }

    fn answer_the_reminder_step(
        config: Option<&str>,
        replies: Vec<Reply>,
    ) -> (Value, FakePrompter) {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let mut ask = FakePrompter::new(true).with_replies(replies);
        let config_file = {
            let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
            let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);

            if let Some(text) = config {
                std::fs::create_dir_all(&setup.paths.app_dir).unwrap();
                std::fs::write(&config_file, text).unwrap();
            }

            setup.ensure_reminder(messages, &mut ask).unwrap();
            config_file
        };
        let saved = serde_json::from_str(&std::fs::read_to_string(config_file).unwrap()).unwrap();

        (saved, ask)
    }

    #[test]
    fn asks_the_reminder_alone_and_saves_the_chosen_minutes() {
        let (config, ask) = answer_the_reminder_step(None, vec![Reply::Choose(0)]);

        assert_eq!(config, json!({"delays": {"reminder": 0}}));
        assert_eq!(ask.calls().len(), 1);
    }

    #[test]
    fn saves_the_default_reminder_on_enter_and_marks_the_saved_one_as_current() {
        let (config, _) = answer_the_reminder_step(None, vec![Reply::Default]);
        let (kept, ask) = answer_the_reminder_step(
            Some(r#"{"delayMinutes":9,"delays":{"reminder":10}}"#),
            vec![Reply::Default],
        );
        let (choices, index) = ask.calls()[0].select().unwrap();

        assert_eq!(config, json!({"delays": {"reminder": 3}}));
        assert_eq!(kept, json!({"delayMinutes": 9, "delays": {"reminder": 10}}));
        assert!(choices[index].label.starts_with("10 min"));
        assert!(choices[index].previous);
    }

    #[test]
    fn stops_the_reminder_step_without_saving_when_the_question_ends() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let messages = messages_for(Locale::EnUs);
        let mut ask = FakePrompter::new(true).with_replies([Reply::End]);
        let mut setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);

        assert!(matches!(
            setup.ensure_reminder(messages, &mut ask),
            Err(Stop::Prompt(PromptError::Ended(_)))
        ));
        assert!(!config_file.exists());
    }

    #[test]
    fn runs_the_reminder_step_after_the_delay_and_names_it() {
        let names: Vec<&str> = SETUP_SECTIONS
            .iter()
            .map(|section| section.as_str())
            .collect();
        let delay = names.iter().position(|name| *name == "delay").unwrap();

        assert_eq!(names[delay + 1], "reminder");
        assert_eq!(
            parse_setup_sections(
                &["reminder".to_owned(), "DELAY".to_owned()],
                messages_for(Locale::EnUs)
            ),
            Ok(vec![Section::Delay, Section::Reminder])
        );
        assert_eq!(
            Section::Reminder.heading(messages_for(Locale::EnUs)).1,
            "Reminder"
        );
        assert_eq!(
            Section::Reminder.heading(messages_for(Locale::PtBr)).1,
            "Lembrete"
        );
    }

    #[test]
    fn reports_the_saved_reminder_or_the_default_in_the_state() {
        let folder = tempfile::tempdir().unwrap();
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let setup = sandboxed(&var, folder.path(), &mut out, &mut err);
        let config_file = setup.paths.app_dir.join(crate::paths::CONFIG_FILE);

        assert_eq!(
            current_state(&setup.paths, &var)["reminder"],
            json!(DEFAULT_REMINDER_MINUTES)
        );

        std::fs::create_dir_all(&setup.paths.app_dir).unwrap();
        std::fs::write(&config_file, r#"{"delays":{"reminder":1.5}}"#).unwrap();

        let state = current_state(&setup.paths, &var);

        assert_eq!(state["reminder"], json!(1.5));
        assert_eq!(state["delays"], Value::Null);
    }

    struct Refusing;

    impl Write for Refusing {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn remembers_each_failure_of_the_tracked_output_and_writes_everything() {
        let mut written = Vec::new();
        let mut tracked = Tracked {
            inner: &mut written,
            failed: false,
        };

        tracked.write_all(b"abc").unwrap();
        tracked.flush().unwrap();
        assert!(!tracked.failed);
        assert_eq!(written, b"abc");

        let mut refusing = Refusing;
        let mut tracked = Tracked {
            inner: &mut refusing,
            failed: false,
        };

        assert!(tracked.flush().is_err());
        assert!(tracked.failed);

        let mut tracked = Tracked {
            inner: &mut refusing,
            failed: false,
        };

        assert!(tracked.write(b"x").is_err());
        assert!(tracked.failed);
    }

    #[test]
    fn keeps_the_final_check_a_step_that_cannot_be_asked_for() {
        assert_eq!(Section::Health.as_str(), "health");
        assert!(!SETUP_SECTIONS.contains(&Section::Health));
        assert!(parse_setup_sections(&["health".to_owned()], messages_for(Locale::EnUs)).is_err());
    }
}
