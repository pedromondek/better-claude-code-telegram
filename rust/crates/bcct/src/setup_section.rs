use crate::changes::{
    DELAY_ICON, INBOX_ICON, LANGUAGE_ICON, LINK_PREVIEWS_ICON, PLUGIN_ICON, QUIET_HOURS_ICON,
    REMINDER_ICON, STATUSLINE_ICON, TRANSCRIPTION_ICON, UPDATES_ICON, VISUALS_ICON,
};
use crate::js::js_trim;
use crate::messages::Messages;
use crate::package::SKILL_PREFIX;

const HEALTH_ICON: &str = "🩺";
const TOKEN_ICON: &str = "🔑";
const PAIRING_ICON: &str = "🔗";
const PATH_ICON: &str = "💻";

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

    #[must_use]
    pub fn summary(self, messages: &Messages) -> Option<&'static str> {
        let summaries = &messages.step_summaries;

        match self {
            Self::Language => Some(summaries.language),
            Self::UpdateMode => Some(summaries.update_mode),
            Self::AutoUpdate => Some(summaries.auto_update),
            Self::NewOptions => Some(summaries.new_options),
            Self::NewVersionNotice => Some(summaries.new_version_notice),
            Self::Delay => Some(summaries.delay),
            Self::Reminder => Some(summaries.reminder),
            Self::QuietHours => Some(summaries.quiet_hours),
            Self::LinkPreviews => Some(summaries.link_previews),
            Self::Transcription => Some(summaries.transcription),
            Self::Inbox => Some(summaries.inbox),
            Self::Visuals => Some(summaries.visuals),
            Self::Plugin
            | Self::Token
            | Self::Pairing
            | Self::Statusline
            | Self::Path
            | Self::Health => None,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::Locale;
    use crate::messages::messages_for;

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
    fn keeps_the_final_check_a_step_that_cannot_be_asked_for() {
        assert_eq!(Section::Health.as_str(), "health");
        assert!(!SETUP_SECTIONS.contains(&Section::Health));
        assert!(parse_setup_sections(&["health".to_owned()], messages_for(Locale::EnUs)).is_err());
    }
}
