---
name: update-mode
description: Choose which versions the updates bring - only the stable ones, or every new version (alpha, beta, rc and stable). It decides what the plugin auto-update of Claude Code and `bcct update` bring.
argument-hint: "[stable | unstable]"
disable-model-invocation: true
allowed-tools:
  - AskUserQuestion
  - Bash("${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup *)
---

# /bcct:update-mode

Current setup: !`"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --show`

Arguments: `$ARGUMENTS`

1. If the arguments name `stable` or `unstable`, use it. Otherwise call AskUserQuestion once, header "Updates", asking which versions the updates bring, with the options "Stable ones only (Recommended)" (`stable`) and "Every new version (alpha, beta, rc and stable)" (`unstable`), the current value (`updateMode`) marked as current.
2. Run `"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --set update-mode <stable|unstable>` and show its output.
3. If the output has a line with ⚠ saying the marketplace still follows another ref, tell the user to run `bcct update` (or `/bcct:update`) to move the marketplace and the plugins to the ref of the new mode; until then the updates keep following the old ref.
