use std::path::Path;

use serde_json::{Map, Value};

use crate::config::{
    Switch, UPDATE_MODE_KEY, UpdateMode, VISUAL_REVIEW_KEY, VISUALS_KEY, VisualMode,
};
use crate::install::MARKETPLACE_NAME;
use crate::journal::{Change, Journal};
use crate::js::{js_basename, js_template, js_truthy, ordered_entries, parse_json, stringify};
use crate::messages::Messages;
use crate::paths::CONFIG_FILE;
use crate::settings::{
    DENY, ENABLED_PLUGINS, PERMISSIONS, SETTINGS_FILE, STATUS_LINE, deny_includes,
    saved_auto_update,
};
use crate::setup::{StatuslineKind, read_text, statusline_kind};
use crate::setup_files::{
    review_name, switch_name, templated_days, templated_delay, update_mode_name, visuals_text,
};
use crate::ui::{green, info, note};

pub const LANGUAGE_ICON: &str = "🌐";
pub const PLUGIN_ICON: &str = "🧩";
pub const DELAY_ICON: &str = "⏳";
pub const REMINDER_ICON: &str = "🔔";
pub const QUIET_HOURS_ICON: &str = "🌙";
pub const LINK_PREVIEWS_ICON: &str = "📰";
pub const TRANSCRIPTION_ICON: &str = "🎤";
pub const INBOX_ICON: &str = "📥";
pub const VISUALS_ICON: &str = "🖼";
pub const STATUSLINE_ICON: &str = "📊";
pub const UPDATES_ICON: &str = "🔄";
pub const SECURITY_RULE_ICON: &str = "🔒";

const PROTECTION_FAILED: &str = "((intermediate value) ?? []).includes is not a function";
const CHANGE_SEPARATOR: &str = "\n  • ";
const OPTION_PREFIX: &str = "\n    – ";
const LONE_SURROGATE_TAG: char = '\u{fffd}';

#[derive(Debug, Clone, Copy)]
pub struct ChangeContext<'a> {
    pub env_rule: &'a str,
    pub app_dir: &'a Path,
    pub messages: &'a Messages,
    pub colorize: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigKey {
    Language,
    Delay,
    QuietHours,
    Transcription,
    Inbox,
    Visuals,
    VisualReview,
    UpdateMode,
    Switch(Switch),
}

const CONFIG_KEYS: [(&str, ConfigKey); 12] = [
    ("language", ConfigKey::Language),
    (UPDATE_MODE_KEY, ConfigKey::UpdateMode),
    (
        Switch::AutoUpdate.key(),
        ConfigKey::Switch(Switch::AutoUpdate),
    ),
    (
        Switch::NewOptions.key(),
        ConfigKey::Switch(Switch::NewOptions),
    ),
    (
        Switch::NewVersionNotice.key(),
        ConfigKey::Switch(Switch::NewVersionNotice),
    ),
    ("delayMinutes", ConfigKey::Delay),
    ("quietHours", ConfigKey::QuietHours),
    (
        Switch::LinkPreviews.key(),
        ConfigKey::Switch(Switch::LinkPreviews),
    ),
    ("transcription", ConfigKey::Transcription),
    ("inboxRetentionDays", ConfigKey::Inbox),
    (VISUALS_KEY, ConfigKey::Visuals),
    (VISUAL_REVIEW_KEY, ConfigKey::VisualReview),
];

#[must_use]
pub fn parsed_json(text: Option<&str>) -> Map<String, Value> {
    match parse_json(text.unwrap_or("{}")) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

#[must_use]
pub fn quiet_hours_text(value: &Value) -> String {
    let part = |name: &str| value.get(name).filter(|part| js_truthy(part));

    match (part("start"), part("end")) {
        (Some(start), Some(end)) => format!("{}-{}", js_template(start), js_template(end)),
        _ => String::new(),
    }
}

fn config_setting_text(key: ConfigKey, value: Option<&Value>, messages: &Messages) -> String {
    let Some(value) = value else {
        return messages.not_set.to_owned();
    };

    match key {
        ConfigKey::Delay => templated_delay(messages, &js_template(value)),
        ConfigKey::QuietHours => {
            let text = quiet_hours_text(value);

            if text.is_empty() {
                messages.quiet_off.to_owned()
            } else {
                text
            }
        }
        ConfigKey::Transcription => value
            .get("model")
            .filter(|model| !model.is_null())
            .map_or_else(|| messages.transcription_off_label.to_owned(), js_template),
        ConfigKey::Inbox if value.is_null() => messages.inbox_forever.to_owned(),
        ConfigKey::Inbox => templated_days(messages, &js_template(value)),
        ConfigKey::Language => js_template(value),
        ConfigKey::Visuals => {
            let mode = value.as_str().and_then(VisualMode::parse);

            mode.map_or_else(
                || js_template(value),
                |mode| visuals_text(messages, mode, None),
            )
        }
        ConfigKey::VisualReview => review_name(messages, value != &Value::Bool(false)).to_owned(),
        ConfigKey::UpdateMode => match value.as_str().and_then(UpdateMode::parse) {
            Some(mode) => update_mode_name(messages, mode).to_owned(),
            None => js_template(value),
        },
        ConfigKey::Switch(switch) => switch_name(
            switch.texts(messages),
            value.as_bool().unwrap_or(switch.default_on()),
        )
        .to_owned(),
    }
}

#[must_use]
pub fn setting_text(key: &str, value: Option<&Value>, messages: &Messages) -> String {
    CONFIG_KEYS
        .iter()
        .find(|(name, _)| *name == key)
        .map_or_else(
            || value.map_or_else(|| messages.not_set.to_owned(), js_template),
            |(_, config_key)| config_setting_text(*config_key, value, messages),
        )
}

fn option_change(
    context: &ChangeContext<'_>,
    icon: &str,
    label: &str,
    before: &str,
    after: &str,
) -> String {
    (context.messages.changed_setting)(
        &info(&format!("{icon} {label}"), context.colorize),
        &note(before, context.colorize),
        &green(after, context.colorize),
    )
}

fn statusline_label(settings: &Map<String, Value>, context: &ChangeContext<'_>) -> &'static str {
    let detail = &context.messages.health_detail.statusline;

    match statusline_kind(settings.get(STATUS_LINE), context.app_dir) {
        StatuslineKind::None => detail.none,
        StatuslineKind::Ours => detail.ours,
        StatuslineKind::OursAfter => detail.ours_after,
        StatuslineKind::Other => detail.other,
    }
}

fn protection_label(
    settings: &Map<String, Value>,
    context: &ChangeContext<'_>,
) -> Result<&'static str, String> {
    let deny = settings
        .get(PERMISSIONS)
        .and_then(Value::as_object)
        .and_then(|permissions| permissions.get(DENY))
        .filter(|deny| !deny.is_null());

    match deny_includes(deny, context.env_rule) {
        Some(true) => Ok(context.messages.rule_on),
        Some(false) => Ok(context.messages.rule_off),
        None => Err(PROTECTION_FAILED.to_owned()),
    }
}

fn unit_value(unit: u16) -> Value {
    Value::String(
        String::from_utf16(&[unit]).unwrap_or_else(|_| format!("{LONE_SURROGATE_TAG}{unit:x}")),
    )
}

fn js_keys(value: &Value) -> Vec<String> {
    match value {
        Value::Object(map) => ordered_entries(map)
            .into_iter()
            .map(|(key, _)| key.clone())
            .collect(),
        Value::Array(items) => (0..items.len()).map(|index| index.to_string()).collect(),
        Value::String(text) => (0..text.encode_utf16().count())
            .map(|index| index.to_string())
            .collect(),
        _ => Vec::new(),
    }
}

fn js_index(value: &Value, key: &str) -> Option<Value> {
    let index = || {
        key.parse::<usize>()
            .ok()
            .filter(|index| index.to_string() == key)
    };

    match value {
        Value::Object(map) => map.get(key).cloned(),
        Value::Array(items) => index().and_then(|index| items.get(index)).cloned(),
        Value::String(text) => index()
            .and_then(|index| text.encode_utf16().nth(index))
            .map(unit_value),
        _ => None,
    }
}

fn strictly_equal(left: Option<&Value>, right: Option<&Value>) -> bool {
    match (left, right) {
        (Some(Value::Number(left)), Some(Value::Number(right))) => left.as_f64() == right.as_f64(),
        (Some(Value::Array(_) | Value::Object(_)), _)
        | (_, Some(Value::Array(_) | Value::Object(_))) => false,
        _ => left == right,
    }
}

fn plugin_state(value: Option<&Value>, messages: &Messages) -> &'static str {
    match value {
        None => messages.not_set,
        Some(value) if js_truthy(value) => messages.plugin_on,
        Some(_) => messages.plugin_off,
    }
}

fn plugins_of(settings: &Map<String, Value>) -> Value {
    settings
        .get(ENABLED_PLUGINS)
        .filter(|plugins| !plugins.is_null())
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()))
}

pub fn settings_changes(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    context: &ChangeContext<'_>,
) -> Result<Vec<String>, String> {
    let messages = context.messages;
    let mut changes = Vec::new();
    let (status_before, status_after) = (
        statusline_label(before, context),
        statusline_label(after, context),
    );

    if status_before != status_after {
        changes.push(option_change(
            context,
            STATUSLINE_ICON,
            messages.settings_keys.status_line,
            status_before,
            status_after,
        ));
    }

    let rule_before = protection_label(before, context)?;
    let rule_after = protection_label(after, context)?;

    if rule_before != rule_after {
        changes.push(option_change(
            context,
            SECURITY_RULE_ICON,
            messages.settings_keys.permissions,
            rule_before,
            rule_after,
        ));
    }

    let before_plugins = plugins_of(before);
    let after_plugins = plugins_of(after);
    let mut plugin_ids: Vec<String> = Vec::new();

    for plugin_id in js_keys(&after_plugins)
        .into_iter()
        .chain(js_keys(&before_plugins))
    {
        if !plugin_ids.contains(&plugin_id) {
            plugin_ids.push(plugin_id);
        }
    }

    for plugin_id in plugin_ids {
        let was = js_index(&before_plugins, &plugin_id);
        let is = js_index(&after_plugins, &plugin_id);

        if !strictly_equal(was.as_ref(), is.as_ref()) {
            changes.push(option_change(
                context,
                PLUGIN_ICON,
                &(messages.plugin_setting)(&plugin_id),
                plugin_state(was.as_ref(), messages),
                plugin_state(is.as_ref(), messages),
            ));
        }
    }

    let auto_update_before = saved_auto_update(before, MARKETPLACE_NAME);
    let auto_update_after = saved_auto_update(after, MARKETPLACE_NAME);

    if auto_update_before != auto_update_after {
        let shown = |value: Option<bool>| {
            value.map_or(messages.not_set, |on| {
                switch_name(&messages.auto_update, on)
            })
        };

        changes.push(option_change(
            context,
            UPDATES_ICON,
            Switch::AutoUpdate.title(messages),
            shown(auto_update_before),
            shown(auto_update_after),
        ));
    }

    Ok(changes)
}

fn step_title(key: ConfigKey, messages: &Messages) -> (&'static str, &'static str) {
    let titles = &messages.step_titles;

    match key {
        ConfigKey::Language => (LANGUAGE_ICON, titles.language),
        ConfigKey::Delay => (DELAY_ICON, titles.delay),
        ConfigKey::QuietHours => (QUIET_HOURS_ICON, titles.quiet_hours),
        ConfigKey::Transcription => (TRANSCRIPTION_ICON, titles.transcription),
        ConfigKey::Inbox => (INBOX_ICON, titles.inbox),
        ConfigKey::Visuals => (VISUALS_ICON, titles.visuals),
        ConfigKey::VisualReview => (VISUALS_ICON, messages.visual_review_question),
        ConfigKey::UpdateMode => (UPDATES_ICON, titles.update_mode),
        ConfigKey::Switch(switch) => (switch_icon(switch), switch.title(messages)),
    }
}

const fn switch_icon(switch: Switch) -> &'static str {
    match switch {
        Switch::LinkPreviews => LINK_PREVIEWS_ICON,
        Switch::AutoUpdate | Switch::NewOptions | Switch::NewVersionNotice => UPDATES_ICON,
    }
}

pub fn changed_options(
    target: &str,
    journal: &Journal,
    context: &ChangeContext<'_>,
) -> Result<Vec<String>, String> {
    let name = js_basename(target);

    if name != CONFIG_FILE && name != SETTINGS_FILE {
        return Ok(Vec::new());
    }

    let before = parsed_json(journal.original(target).flatten());
    let after = parsed_json(read_text(Path::new(target)).as_deref());

    if name == SETTINGS_FILE {
        return settings_changes(&before, &after, context);
    }

    let text = |value: Option<&Value>| value.map(stringify);

    Ok(CONFIG_KEYS
        .iter()
        .filter(|(key, _)| text(before.get(*key)) != text(after.get(*key)))
        .map(|(key, config_key)| {
            let (icon, title) = step_title(*config_key, context.messages);

            option_change(
                context,
                icon,
                title,
                &config_setting_text(*config_key, before.get(*key), context.messages),
                &config_setting_text(*config_key, after.get(*key), context.messages),
            )
        })
        .collect())
}

pub fn describe_changes(
    changes: &[Change],
    journal: &Journal,
    context: &ChangeContext<'_>,
) -> Result<String, String> {
    let mut described = Vec::new();

    for change in changes {
        let options = changed_options(&change.target, journal, context)?;
        let mut text = change.describe(context.messages);

        for option in options {
            text.push_str(OPTION_PREFIX);
            text.push_str(&option);
        }

        described.push(text);
    }

    Ok(described.join(CHANGE_SEPARATOR))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::messages::{EN_US, PT_BR};

    #[test]
    fn names_the_visual_mode_in_the_language_of_the_setup() {
        let text =
            |value: Value, messages: &Messages| setting_text(VISUALS_KEY, Some(&value), messages);

        assert_eq!(text(json!("off"), &EN_US), "off");
        assert_eq!(text(json!("prints"), &EN_US), "screenshots only");
        assert_eq!(text(json!("video"), &PT_BR), "prints e vídeo");
        assert_eq!(text(json!("gif"), &EN_US), "gif");
        assert_eq!(text(json!(3), &EN_US), "3");
        assert_eq!(setting_text(VISUALS_KEY, None, &EN_US), EN_US.not_set);
    }

    #[test]
    fn names_the_review_as_with_review_unless_it_is_the_boolean_false() {
        let text = |value: Value, messages: &Messages| {
            setting_text(VISUAL_REVIEW_KEY, Some(&value), messages)
        };

        assert_eq!(text(json!(false), &EN_US), "sent directly");
        assert_eq!(text(json!(false), &PT_BR), "envio direto");
        assert_eq!(text(json!(true), &EN_US), "with review");
        assert_eq!(text(json!("false"), &EN_US), "with review");
        assert_eq!(setting_text(VISUAL_REVIEW_KEY, None, &PT_BR), PT_BR.not_set);
    }

    #[test]
    fn names_the_update_mode_and_the_auto_update_in_the_language_of_the_setup() {
        assert_eq!(
            setting_text(UPDATE_MODE_KEY, Some(&json!("unstable")), &EN_US),
            "every new version"
        );
        assert_eq!(
            setting_text(UPDATE_MODE_KEY, Some(&json!("stable")), &PT_BR),
            "só as estáveis"
        );
        assert_eq!(
            setting_text(UPDATE_MODE_KEY, Some(&json!("nightly")), &EN_US),
            "nightly"
        );
        assert_eq!(
            setting_text("autoUpdate", Some(&json!(false)), &PT_BR),
            "desligada"
        );
        assert_eq!(
            setting_text("autoUpdate", Some(&json!("false")), &EN_US),
            "on"
        );
        assert_eq!(setting_text("autoUpdate", None, &EN_US), EN_US.not_set);
    }

    #[test]
    fn names_the_notices_of_new_options_and_versions_in_the_language_of_the_setup() {
        assert_eq!(
            setting_text("newOptions", Some(&json!(false)), &PT_BR),
            "desligado"
        );
        assert_eq!(
            setting_text("newVersionNotice", Some(&json!(true)), &EN_US),
            "on"
        );
        assert_eq!(setting_text("newOptions", None, &EN_US), EN_US.not_set);
    }

    #[test]
    fn names_the_link_previews_as_off_unless_the_saved_value_is_true() {
        assert_eq!(
            setting_text("linkPreviews", Some(&json!(true)), &PT_BR),
            "ligada"
        );
        assert_eq!(
            setting_text("linkPreviews", Some(&json!(false)), &EN_US),
            "off"
        );
        assert_eq!(
            setting_text("linkPreviews", Some(&json!("true")), &EN_US),
            "off"
        );
        assert_eq!(
            setting_text("newOptions", Some(&json!("false")), &EN_US),
            "on"
        );
        assert_eq!(
            step_title(ConfigKey::Switch(Switch::LinkPreviews), &EN_US),
            (LINK_PREVIEWS_ICON, "Link previews")
        );
    }

    #[test]
    fn titles_the_update_keys_with_the_icon_of_the_updates() {
        assert_eq!(
            step_title(ConfigKey::UpdateMode, &EN_US),
            (UPDATES_ICON, "Updates")
        );
        assert_eq!(
            step_title(ConfigKey::Switch(Switch::AutoUpdate), &PT_BR),
            (UPDATES_ICON, "Atualização automática")
        );
        assert_eq!(
            step_title(ConfigKey::Switch(Switch::NewOptions), &EN_US),
            (UPDATES_ICON, "New options notice")
        );
        assert_eq!(
            step_title(ConfigKey::Switch(Switch::NewVersionNotice), &PT_BR),
            (UPDATES_ICON, "Aviso de versão nova")
        );
    }

    #[test]
    fn describes_the_auto_update_of_the_marketplace_in_the_settings() {
        let folder = tempfile::tempdir().unwrap();
        let settings = |entry: Option<Value>| {
            let marketplaces = entry.map_or_else(
                || json!({ "other": { "autoUpdate": true } }),
                |entry| json!({ "other": {}, "better-claude-code-telegram": entry }),
            );

            json!({ "extraKnownMarketplaces": marketplaces })
                .as_object()
                .unwrap()
                .clone()
        };
        let described = |before: Option<Value>, after: Option<Value>, messages: &Messages| {
            let context = ChangeContext {
                env_rule: "",
                app_dir: folder.path(),
                messages,
                colorize: false,
            };

            settings_changes(&settings(before), &settings(after), &context).unwrap()
        };

        assert_eq!(
            described(None, Some(json!({ "autoUpdate": true })), &EN_US),
            vec!["🔄 Automatic update: not set → on"]
        );
        assert_eq!(
            described(
                Some(json!({ "autoUpdate": true })),
                Some(json!({ "autoUpdate": false })),
                &PT_BR
            ),
            vec!["🔄 Atualização automática: ligada → desligada"]
        );
        assert_eq!(
            described(Some(json!({})), Some(json!({ "source": {} })), &EN_US),
            Vec::<String>::new()
        );
    }

    #[test]
    fn titles_the_visual_keys_with_the_icon_of_the_step_and_their_own_name() {
        assert_eq!(
            step_title(ConfigKey::Visuals, &EN_US),
            (VISUALS_ICON, "Illustrations on Telegram")
        );
        assert_eq!(
            step_title(ConfigKey::VisualReview, &PT_BR),
            (VISUALS_ICON, "Revisão antes de enviar")
        );
    }
}
