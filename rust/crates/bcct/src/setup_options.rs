use serde_json::{Map, Value};

use crate::config::{
    DELAY_MINUTES_KEY, DelayKind, LANGUAGE_KEY, QUIET_HOURS_KEY, Switch, TRANSCRIPTION_KEY,
    UPDATE_MODE_KEY, VISUAL_REVIEW_KEY, VISUALS_KEY, VisualMode, has_per_kind_delays, kind_minutes,
    read_switch, read_visuals,
};
use crate::messages::Messages;
use crate::notices::telegram_card;
use crate::package::{BCCT_SETUP_COMMAND, SETUP_COMMAND};
use crate::setup_files::INBOX_KEY;
use crate::setup_run::SET_FLAG;
use crate::setup_section::Section;
use crate::stop_failure::{NEXT_EMOJI, REASON_EMOJI, field};
use crate::update::joined;

pub const PENDING_EMOJI: &str = "⚙️";
pub const STOP_EMOJI: &str = "🔕";

const OFF_VALUE: &str = "off";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Key(&'static str),
    Delay,
    Reminder,
    VisualReview,
    OutsideTheConfig,
}

impl Answer {
    #[must_use]
    pub fn given(self, config: &Map<String, Value>) -> bool {
        match self {
            Self::Key(key) => config.contains_key(key),
            Self::Delay => config.contains_key(DELAY_MINUTES_KEY) || has_per_kind_delays(config),
            Self::Reminder => kind_minutes(config, DelayKind::Reminder).is_some(),
            Self::VisualReview => {
                config.contains_key(VISUAL_REVIEW_KEY)
                    || read_visuals(config).mode == VisualMode::Off
            }
            Self::OutsideTheConfig => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettableOption {
    pub step: &'static str,
    pub section: Section,
    pub answer: Answer,
}

const fn option(step: &'static str, section: Section, answer: Answer) -> SettableOption {
    SettableOption {
        step,
        section,
        answer,
    }
}

pub const SETTABLE_OPTIONS: [SettableOption; 15] = [
    option("language", Section::Language, Answer::Key(LANGUAGE_KEY)),
    option(
        "update-mode",
        Section::UpdateMode,
        Answer::Key(UPDATE_MODE_KEY),
    ),
    option(
        "auto-update",
        Section::AutoUpdate,
        Answer::Key(Switch::AutoUpdate.key()),
    ),
    option(
        "new-options",
        Section::NewOptions,
        Answer::Key(Switch::NewOptions.key()),
    ),
    option(
        "new-version-notice",
        Section::NewVersionNotice,
        Answer::Key(Switch::NewVersionNotice.key()),
    ),
    option("delay", Section::Delay, Answer::Delay),
    option("delays", Section::Delay, Answer::Delay),
    option("reminder", Section::Reminder, Answer::Reminder),
    option(
        "quiet-hours",
        Section::QuietHours,
        Answer::Key(QUIET_HOURS_KEY),
    ),
    option(
        "link-previews",
        Section::LinkPreviews,
        Answer::Key(Switch::LinkPreviews.key()),
    ),
    option(
        "transcription",
        Section::Transcription,
        Answer::Key(TRANSCRIPTION_KEY),
    ),
    option("inbox", Section::Inbox, Answer::Key(INBOX_KEY)),
    option("visuals", Section::Visuals, Answer::Key(VISUALS_KEY)),
    option("visual-review", Section::Visuals, Answer::VisualReview),
    option("statusline", Section::Statusline, Answer::OutsideTheConfig),
];

pub fn settable_steps() -> impl Iterator<Item = &'static str> {
    SETTABLE_OPTIONS.iter().map(|option| option.step)
}

#[must_use]
pub fn pending_sections(config: &Map<String, Value>) -> Vec<Section> {
    let mut pending: Vec<Section> = Vec::new();

    for option in SETTABLE_OPTIONS {
        if !option.answer.given(config) && !pending.contains(&option.section) {
            pending.push(option.section);
        }
    }

    pending
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    sections: Vec<Section>,
}

impl Pending {
    #[must_use]
    pub fn of(config: &Map<String, Value>) -> Option<Self> {
        let sections = pending_sections(config);

        (read_switch(config, Switch::NewOptions) && !sections.is_empty())
            .then_some(Self { sections })
    }

    #[must_use]
    pub fn from_sections(sections: Vec<Section>) -> Self {
        Self { sections }
    }

    fn titles(&self, messages: &Messages) -> String {
        let titles: Vec<String> = self
            .sections
            .iter()
            .map(|section| section.heading(messages).1.to_owned())
            .collect();

        joined(&titles, messages.update.and)
    }

    fn steps(&self) -> Vec<String> {
        self.sections
            .iter()
            .map(|section| section.as_str().to_owned())
            .collect()
    }

    fn setup_command(&self) -> String {
        format!("{BCCT_SETUP_COMMAND} {}", self.steps().join(" "))
    }

    fn skills(&self, messages: &Messages, shown: fn(&str) -> String) -> String {
        let skills: Vec<String> = self
            .sections
            .iter()
            .map(|section| shown(&section.skill()))
            .collect();

        joined(&skills, messages.update.and)
    }

    #[must_use]
    pub fn terminal(&self, messages: &Messages) -> String {
        (messages.notices.pending_terminal)(
            &self.titles(messages),
            &self.setup_command(),
            &self.skills(messages, str::to_owned),
        )
    }

    #[must_use]
    pub fn health(&self, messages: &Messages) -> String {
        (messages.health_detail.new_options_pending)(
            &self.titles(messages),
            &format!("{SETUP_COMMAND} {}", self.steps().join(" ")),
        )
    }

    #[must_use]
    pub fn context(&self, messages: &Messages) -> String {
        (messages.notices.pending_context)(
            &joined(&self.steps(), messages.update.and),
            &self.setup_command(),
            &self.skills(messages, str::to_owned),
            &stop_command(),
        )
    }

    #[must_use]
    pub fn telegram(&self, binary: &str, messages: &Messages) -> String {
        let texts = &messages.notices;
        let setup = code(&self.setup_command());
        let skills = self.skills(messages, code);

        telegram_card(
            PENDING_EMOJI,
            texts.pending_title,
            &format!("bcct {binary}"),
            &[
                field(
                    REASON_EMOJI,
                    texts.pending_options_label,
                    &self.titles(messages),
                ),
                field(
                    NEXT_EMOJI,
                    texts.pending_set_label,
                    &(texts.pending_set)(&setup, &skills),
                ),
                field(STOP_EMOJI, texts.pending_stop_label, &code(&stop_command())),
            ],
        )
    }
}

fn code(text: &str) -> String {
    format!("`{text}`")
}

fn stop_command() -> String {
    format!(
        "{BCCT_SETUP_COMMAND} {SET_FLAG} {} {OFF_VALUE}",
        Switch::NewOptions.step()
    )
}

#[must_use]
pub fn pending_terminal(config: &Map<String, Value>, messages: &Messages) -> Option<String> {
    Pending::of(config).map(|pending| pending.terminal(messages))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::Locale;
    use crate::messages::{EN_US, PT_BR, messages_for};
    use crate::setup_section::SETUP_SECTIONS;
    use serde_json::json;

    fn config(value: Value) -> Map<String, Value> {
        serde_json::from_value(value).unwrap()
    }

    fn answered() -> Map<String, Value> {
        config(json!({
            "language": "en-us",
            "updateMode": "stable",
            "autoUpdate": true,
            "newOptions": true,
            "newVersionNotice": true,
            "delayMinutes": 4,
            "delays": {"reminder": 3},
            "quietHours": null,
            "linkPreviews": false,
            "transcription": null,
            "inboxRetentionDays": 7,
            "visuals": "prints",
            "visualReview": true
        }))
    }

    #[test]
    fn lists_every_option_of_the_setup_as_pending_in_an_empty_config() {
        assert_eq!(
            pending_sections(&Map::new()),
            [
                Section::Language,
                Section::UpdateMode,
                Section::AutoUpdate,
                Section::NewOptions,
                Section::NewVersionNotice,
                Section::Delay,
                Section::Reminder,
                Section::QuietHours,
                Section::LinkPreviews,
                Section::Transcription,
                Section::Inbox,
                Section::Visuals,
            ]
        );
        assert_eq!(pending_sections(&answered()), []);
    }

    #[test]
    fn makes_an_option_pending_as_soon_as_its_answer_leaves_the_config() {
        for option in SETTABLE_OPTIONS {
            let Answer::Key(key) = option.answer else {
                continue;
            };
            let mut without = answered();

            without.remove(key);

            assert_eq!(pending_sections(&without), [option.section], "{key}");
        }
    }

    #[test]
    fn lists_every_option_added_since_an_old_version_together() {
        let before_the_update_options = config(json!({
            "language": "pt-br",
            "delayMinutes": 4,
            "delays": {"reminder": 3},
            "quietHours": {"start": "22:00", "end": "08:00"},
            "transcription": {"model": "base"},
            "inboxRetentionDays": 7,
            "visuals": "off"
        }));

        assert_eq!(
            pending_sections(&before_the_update_options),
            [
                Section::UpdateMode,
                Section::AutoUpdate,
                Section::NewOptions,
                Section::NewVersionNotice,
                Section::LinkPreviews,
            ]
        );
    }

    #[test]
    fn answers_the_delay_reminder_and_review_the_way_their_questions_read_them() {
        let pending = |value: Value| {
            let mut with = answered();

            with.remove("delayMinutes");
            with.remove("delays");
            with.remove("visualReview");
            with.extend(config(value));

            pending_sections(&with)
        };

        assert_eq!(
            pending(json!({"delays": {"questions": 1, "reminder": 3}, "visualReview": false})),
            []
        );
        assert_eq!(
            pending(json!({"delayMinutes": 0, "visuals": "off"})),
            [Section::Reminder]
        );
        assert_eq!(
            pending(json!({"delays": {"reminder": 2}, "visuals": "video"})),
            [Section::Delay, Section::Visuals]
        );
    }

    #[test]
    fn keeps_each_settable_step_a_step_of_the_setup_with_its_own_skill() {
        let skills = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../plugins/bcct/skills");

        assert_eq!(
            settable_steps().collect::<Vec<_>>(),
            [
                "language",
                "update-mode",
                "auto-update",
                "new-options",
                "new-version-notice",
                "delay",
                "delays",
                "reminder",
                "quiet-hours",
                "link-previews",
                "transcription",
                "inbox",
                "visuals",
                "visual-review",
                "statusline",
            ]
        );

        for switch in Switch::ALL {
            assert!(
                SETTABLE_OPTIONS
                    .iter()
                    .any(|option| option.step == switch.step()
                        && option.section.as_str() == switch.step()
                        && option.answer == Answer::Key(switch.key())),
                "{switch:?}"
            );
        }

        for option in SETTABLE_OPTIONS {
            assert!(SETUP_SECTIONS.contains(&option.section), "{}", option.step);

            let skill = option.section.skill();
            let folder = skill
                .trim_start_matches(crate::package::SKILL_PREFIX)
                .split(' ')
                .next()
                .unwrap()
                .to_owned();

            assert!(
                std::path::Path::new(skills)
                    .join(&folder)
                    .join("SKILL.md")
                    .is_file(),
                "{skill}"
            );
        }
    }

    #[test]
    fn tells_nothing_with_the_notice_off_or_nothing_pending() {
        let mut off = config(json!({"newOptions": false}));

        assert_eq!(Pending::of(&off), None);
        assert_eq!(pending_terminal(&off, &EN_US), None);

        off.insert("newOptions".to_owned(), json!(true));

        assert!(Pending::of(&off).is_some());
        assert_eq!(Pending::of(&answered()), None);
    }

    #[test]
    fn tells_the_pending_options_in_the_terminal_and_to_claude_in_both_languages() {
        let pending = Pending::from_sections(vec![Section::NewVersionNotice, Section::Reminder]);

        assert_eq!(
            pending.terminal(&EN_US),
            "bcct: setup options without an answer, on their defaults for now: New version notice and Reminder. Set them with 'bcct setup new-version-notice reminder' in the terminal, or /bcct:new-version-notice and /bcct:delay reminder here."
        );
        assert_eq!(
            pending.terminal(&PT_BR),
            "bcct: opções do setup sem resposta, no padrão por enquanto: Aviso de versão nova e Lembrete. Escolha com 'bcct setup new-version-notice reminder' no terminal, ou /bcct:new-version-notice e /bcct:delay reminder aqui."
        );
        assert_eq!(
            pending.context(&EN_US),
            "better-claude-code-telegram: the setup options new-version-notice and reminder have no answer in the config yet and use their defaults. Tell the user and offer to set them now with /bcct:new-version-notice and /bcct:delay reminder (or 'bcct setup new-version-notice reminder' in the terminal, which asks only those). To stop these notices: 'bcct setup --set new-options off'."
        );
        assert_eq!(
            pending.context(&PT_BR),
            "better-claude-code-telegram: as opções do setup new-version-notice e reminder ainda não têm resposta na config e usam o padrão. Avise o usuário e ofereça escolher agora com /bcct:new-version-notice e /bcct:delay reminder (ou 'bcct setup new-version-notice reminder' no terminal, que pergunta só essas). Para parar estes avisos: 'bcct setup --set new-options off'."
        );
    }

    #[test]
    fn builds_the_telegram_notice_of_each_case_the_channel_renders() {
        let cases: Vec<Value> = serde_json::from_str(include_str!(
            "../../../../plugins/telegram/extensions/__tests__/fixtures/notices.json"
        ))
        .unwrap();
        let options: Vec<&Value> = cases
            .iter()
            .filter(|case| case["kind"] == "new-options")
            .collect();

        assert_eq!(options.len(), 2);

        for case in options {
            let sections = case["steps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|step| {
                    *SETUP_SECTIONS
                        .iter()
                        .find(|section| section.as_str() == step.as_str().unwrap())
                        .unwrap()
                })
                .collect();
            let locale = Locale::parse(case["language"].as_str().unwrap()).unwrap();
            let built = Pending::from_sections(sections)
                .telegram(case["binary"].as_str().unwrap(), messages_for(locale));
            let name = &case["name"];

            assert_eq!(built, case["text"].as_str().unwrap(), "{name}");
        }
    }

    #[test]
    fn builds_each_option_of_the_table_with_its_step_section_and_answer() {
        assert_eq!(
            option("delays", Section::Delay, Answer::Delay),
            SETTABLE_OPTIONS[6]
        );
    }
}
