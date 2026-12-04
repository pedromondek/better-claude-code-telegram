---
name: new-options
description: Choose whether bcct tells you, after an update, which setup options have no answer yet (at the session start, at the end of `bcct update` and on Telegram), or keeps their defaults without a word.
argument-hint: "[on | off]"
disable-model-invocation: true
allowed-tools:
  - AskUserQuestion
  - Bash("${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup *)
---

# /bcct:new-options

Current setup: !`"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --show`

Arguments: `$ARGUMENTS`

1. If the arguments say `on` or `off`, use it. Otherwise call AskUserQuestion once, header "New options", asking whether bcct should tell, after an update, which setup options have no answer yet, with the options "On (Recommended)" (`on`) and "Off (they keep their defaults)" (`off`), the current value (`newOptions`) marked as current.
2. Run `"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" setup --set new-options <on|off>` and show its output.
3. It is told once per new version of the binary, until the options are answered. To answer them now, run `bcct setup --pending` in the terminal to see which.
