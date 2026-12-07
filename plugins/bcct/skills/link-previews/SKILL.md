---
name: link-previews
description: Choose whether the links in the messages of the bot on Telegram, its notices and Claude's replies, show a preview under them. Off by default, so the messages stay short.
argument-hint: "[on | off]"
disable-model-invocation: true
allowed-tools:
  - AskUserQuestion
  - Bash("${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup *)
---

# /bcct:link-previews

Current setup: !`"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --show`

Arguments: `$ARGUMENTS`

1. If the arguments say `on` or `off`, use it. Otherwise call AskUserQuestion once, header "Link previews", asking whether the links in the messages of the bot should show a preview under them, with the options "Off (Recommended)" (`off`) and "On" (`on`), the current value (`linkPreviews`) marked as current.
2. Run `"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --set link-previews <on|off>` and show its output.
3. It applies to the next message, with no restart: the new version card, the new options card, the waiting notice, the failure card, the questions mirrored to Telegram and Claude's replies. A reply of Claude with a table goes out as a Rich Message, which has no such option in the Telegram API, so it shows as Telegram shows it.
