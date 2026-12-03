use super::installed::{Installed, Scope, USER_SCOPE};
use super::registration::Registration;
use super::switch_record::PendingSwitch;
use super::{MARKETPLACE_NAME, Plugins, Run, listed_plugins, shown_source};
use crate::journal::Journal;
use crate::settings::saved_auto_update;
use crate::setup::read_settings;
use crate::setup_files::write_auto_update;
use crate::ui::info;

impl Run<'_, '_> {
    fn restore_auto_update(&mut self, on: bool) -> Result<(), u8> {
        let mut journal = Journal::new();

        write_auto_update(
            self.world.settings_file,
            self.world.app_dir,
            on,
            None,
            &mut journal,
            self.messages,
        )
        .map(|_| ())
        .map_err(|error| self.screen.failed(&error.message(self.messages)))
    }

    fn pending_switch(&mut self, check: bool) -> Result<Option<PendingSwitch>, u8> {
        let app_dir = self.world.app_dir;

        if PendingSwitch::read(app_dir).is_none() || !(self.world.has_command)("claude") {
            return Ok(None);
        }

        if !check {
            self.take_lock()?;
        }

        Ok(PendingSwitch::read(app_dir))
    }

    pub(super) fn plugins_or_resume(&mut self, check: bool) -> Result<Plugins, u8> {
        let texts = self.messages.update;
        let app_dir = self.world.app_dir;

        if let Some(pending) = self.pending_switch(check)? {
            let listed = listed_plugins(&(self.world.claude)(&["plugin", "list", "--json"]));
            let auto_update = read_settings(self.world.settings_file, self.messages)
                .ok()
                .and_then(|settings| saved_auto_update(&settings, MARKETPLACE_NAME));

            if pending.unfinished(&listed, auto_update) {
                let shown = shown_source(&pending.source);

                if check {
                    return Err(self.screen.failed(&(texts.switch_pending)(&shown)));
                }

                if !(self.world.has_command)("git") {
                    return Err(self.screen.failed(texts.no_git));
                }

                self.refuse_other_scope(&listed)?;

                let colorize = self.screen.colorize_out;
                self.screen
                    .line(&info(&format!("ℹ {}", (texts.resuming)(&shown)), colorize));

                let registration = self.registration();
                let resumed = if registration.holds_another(&pending.source) {
                    self.register_again(&pending)
                } else {
                    self.switch_marketplace(
                        &pending,
                        &listed,
                        registration.source.as_deref(),
                        false,
                    )
                };
                self.resumable(resumed)?;
            }

            if !check {
                PendingSwitch::clear(app_dir);
            }
        }

        self.plugins()
    }

    pub(super) fn switch_channel(
        &mut self,
        plugins: &Plugins,
        registered: &Registration,
        to: &str,
        auto_update: bool,
    ) -> Result<(), u8> {
        let texts = self.messages.update;
        let pending = PendingSwitch {
            source: to.to_owned(),
            auto_update,
            plugins: plugins.ids.clone(),
        };

        pending
            .save(self.world.app_dir)
            .map_err(|failure| self.screen.failed(&failure.message(self.messages)))?;

        let colorize = self.screen.colorize_out;
        let switching = registered.source.as_deref().map_or_else(
            || (texts.switching_to)(&shown_source(to)),
            |from| (texts.switching)(&shown_source(from), &shown_source(to)),
        );

        self.screen.line(&info(&format!("ℹ {switching}"), colorize));

        let switched = if registered.absent() {
            self.switch_marketplace(&pending, &plugins.ids, None, true)
        } else {
            self.register_again(&pending)
        };

        self.resumable(switched)?;
        PendingSwitch::clear(self.world.app_dir);

        Ok(())
    }

    fn register_again(&mut self, pending: &PendingSwitch) -> Result<(), u8> {
        self.claude_step(&["plugin", "marketplace", "remove", MARKETPLACE_NAME])?;
        self.switch_marketplace(pending, &[], None, false)
    }

    fn switch_marketplace(
        &mut self,
        pending: &PendingSwitch,
        listed: &[Installed],
        registered: Option<&str>,
        update_listed: bool,
    ) -> Result<(), u8> {
        if registered != Some(pending.source.as_str()) {
            self.claude_step(&["plugin", "marketplace", "add", &pending.source])?;
        }

        self.restore_auto_update(pending.auto_update)?;

        for plugin in &pending.plugins {
            if !listed.iter().any(|listed| listed.id == plugin.id) {
                self.claude_step(&["plugin", "install", &plugin.id, "--scope", USER_SCOPE])?;
            } else if update_listed {
                self.claude_step(&["plugin", "update", &plugin.id])?;
            }
        }

        for plugin in &pending.plugins {
            if !plugin.enabled && !listed.contains(plugin) {
                self.claude_step(&["plugin", "disable", &plugin.id, "--scope", USER_SCOPE])?;
            }
        }

        Ok(())
    }

    pub(super) fn refuse_other_scope(&mut self, plugins: &[Installed]) -> Result<(), u8> {
        let texts = self.messages.update;
        let outside = plugins.iter().find_map(|plugin| match &plugin.scope {
            Scope::User => None,
            Scope::Other { name, folder } => Some((plugin.id.as_str(), name, folder)),
        });
        let Some((id, scope, folder)) = outside else {
            return Ok(());
        };
        let text = folder.as_deref().map_or_else(
            || (texts.other_scope)(id, scope),
            |folder| (texts.other_scope_in)(id, scope, &folder.to_string_lossy()),
        );

        Err(self.screen.failed(&text))
    }

    fn resumable(&mut self, result: Result<(), u8>) -> Result<(), u8> {
        if result.is_err() {
            let text = format!("ℹ {}", self.messages.update.switch_resume);
            let _shown = writeln!(self.screen.err, "{}", info(&text, self.screen.colorize_err));
        }

        result
    }
}
