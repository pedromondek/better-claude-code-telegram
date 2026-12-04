---
name: new-version-notice
description: Choose whether bcct sends a message on Telegram when a new version of your update mode comes out, checked at most once a day when a session starts.
argument-hint: "[on | off]"
disable-model-invocation: true
allowed-tools:
  - AskUserQuestion
  - Bash("${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup *)
---

# /bcct:new-version-notice

Current setup: !`"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --show`

Arguments: `$ARGUMENTS`

1. If the arguments say `on` or `off`, use it. Otherwise call AskUserQuestion once, header "New version", asking whether to get a message on Telegram when a new version comes out, with the options "On (Recommended)" (`on`) and "Off" (`off`), the current value (`newVersionNotice`) marked as current.
2. Run `"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --set new-version-notice <on|off>` and show its output.
3. Which versions count is the update mode (`/bcct:update-mode`): only the stable ones, or every new version. One message per version, with its summary and the link to the Release.
