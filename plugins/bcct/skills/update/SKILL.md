---
name: update
description: Update the plugins and the bcct binary to the newest release of the update mode, or to the channel or version given. Shows what would change and asks before applying.
argument-hint: "[stable | beta | alpha | <version>]"
disable-model-invocation: true
allowed-tools:
  - AskUserQuestion
  - Bash("${CLAUDE_PLUGIN_ROOT}/scripts/bcct" update *)
---

# /bcct:update

Arguments: `$ARGUMENTS`

1. Take the target from the arguments: `stable`, `beta`, `alpha` or a version such as `0.3.0`. Anything else: say the usage is `/bcct:update [stable | beta | alpha | <version>]` and stop. When the plugins need to change, the only stable version accepted is the newest stable: bcct refuses an older one with a line with ✘ that points to `bcct update stable`. Test versions (alpha, beta and rc) have no such limit. Without a target, bcct follows the update mode (`/bcct:update-mode`): the newest stable in the `stable` mode, the newest version of any stage in the `unstable` one, and it moves the marketplace to the ref of the mode when it follows another one. A test version asked by name turns the update mode unstable, and bcct says so. In the `stable` mode, a test version newer than the newest stable goes back to the newest stable, plugins and binary, and bcct warns with a line with ⚠ before the update.
2. Run `"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" update <target> --check`, without `<target>` when there is none. It changes nothing. Read its last line:
   - Already on a version, or a line with ✘: show it and stop.
   - A line that says what would change (the plugins and the binary, only one of them, a channel switch or the update mode): call AskUserQuestion once, header "Update", with two options: `update` (Recommended), description the line itself, and `not now`, which changes nothing. When a line with ⚠ above it says the update goes back to the newest stable, put that line in the question too.
3. If the user picked `not now`, stop. Otherwise run `"${CLAUDE_PLUGIN_ROOT}/scripts/bcct" update <target>`, with the target of step 1, and show its output. A non-zero exit means it stopped on the line with ✘: show that line and the fix it gives.
4. After an update that went through, say it applies to new Claude Code sessions and that this one needs `/reload-plugins`.
