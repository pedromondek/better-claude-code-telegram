---
name: setup
description: How to run the whole better-claude-code-telegram setup, or reinstall its plugins and shell line - in your own terminal.
disable-model-invocation: true
---

# /bcct:setup

Do not run anything. Tell the user, in their language:

- The full setup runs in their own terminal, because it asks the bot token hidden and pairs their Telegram account: `npx @pedromondek/better-claude-code-telegram`. Running it again keeps what is already done.
- Only the plugins and the shell line: `npx @pedromondek/better-claude-code-telegram plugin`, also in their terminal.
- Everything else can be changed from here: `/bcct:language`, `/bcct:update-mode`, `/bcct:auto-update`, `/bcct:new-options`, `/bcct:new-version-notice`, `/bcct:delay`, `/bcct:quiet-hours`, `/bcct:link-previews`, `/bcct:transcription`, `/bcct:inbox`, `/bcct:visuals`, `/bcct:statusline`; and `/bcct:health` checks it all.
- Only the options that have no answer yet: `bcct setup --pending` lists them, and `bcct setup <steps>` in their terminal asks only those steps.
