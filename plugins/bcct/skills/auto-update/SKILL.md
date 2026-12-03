---
name: auto-update
description: Choose whether Claude Code updates bcct on its own when it starts (the auto-update of the marketplace), or only with `bcct update`.
argument-hint: "[on | off]"
disable-model-invocation: true
allowed-tools:
  - AskUserQuestion
  - Bash("${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup *)
---

# /bcct:auto-update

Current setup: !`"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --show`

Arguments: `$ARGUMENTS`

1. If the arguments say `on` or `off`, use it. Otherwise call AskUserQuestion once, header "Auto-update", asking whether to update bcct on its own when Claude Code starts, with the options "On (Recommended)" (`on`) and "Off (only with 'bcct update')" (`off`), the current value (`autoUpdate`) marked as current.
2. Run `"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --set auto-update <on|off>` and show its output.
3. It applies from the next start of Claude Code. Which versions the updates bring is the update mode (`/bcct:update-mode`).
