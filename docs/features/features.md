# ✨ Features

Every feature the releases shipped, as their notes describe it. The release writes this file from `docs/releases` with `npm run docs:features`; the [versioning](../versioning/versioning.md) doc has the flow.

## 💬 Telegram channel

- ✨ **Answer from Telegram.** Claude's questions arrive as **buttons** on your phone; one tap answers in the terminal.

  No more walking back to the computer to unblock a session.

  [▶ Demo](https://github.com/user-attachments/assets/5a7ec6d6-8c50-4ff5-92d0-664f07e7508a)

- ✨ **Know when Claude is waiting.** If Claude waits for you for a few minutes, Telegram tells you, with its **last message**.

  When it stops on the **usage limit** or an API error, a card says why and when it comes back.

  [▶ Demo](https://github.com/user-attachments/assets/39aa371d-6078-491c-929f-b892de609fed)

- ✨ **Every session, one bot.** Run **several Claude Code sessions** and talk to all of them through one bot.

  Each message carries the **name of its session**, so you always know who is asking.

  [▶ Demo](https://github.com/user-attachments/assets/5a7c5aa6-06ac-4ff8-9bcb-9855ae1ad605)

- ✨ **Tables that read.** When Claude answers with a table, it arrives on Telegram as **aligned columns**, not a wall of pipes.

  Long messages go on in the next ones, with bold and code kept.

  [▶ Demo](https://github.com/user-attachments/assets/5a9e79ce-7a40-4094-88d8-8ce64b9e3ec9)

- ✨ **See the idea before it is built.** With illustrations on, Claude shows a **visual idea** as a board, today next to each proposal, and asks which one to build.

  [▶ Demo](https://github.com/user-attachments/assets/c3b2413a-6336-4ec0-811a-58d380221746)

- ✨ **Allow or deny from your phone.** Permission requests arrive with **See more**, **Allow** and **Deny** buttons, held back while you are active in the terminal.

  [▶ Demo](https://github.com/user-attachments/assets/11c3b732-b656-4aca-9b1b-fc50dfd6395d)

- ✨ **Messages when you want them.** Choose a **delay**, one for all or one per kind, and **quiet hours** that hold the messages; `bcct release` sends what is held right away.

- ✨ **A nudge for unfinished choices.** A multiple-choice question with options marked but no Done gets **one reminder**, as a reply to it.

- ✨ **Your language.** Messages in **English or Brazilian Portuguese**, chosen in the setup.

- ✨ **Native tables.** A table in Claude's reply or edit arrives as a **native Telegram table**: a header, borders and stripes, numbers aligned to the right. A long table is split and repeats its header.

  Read the results on your phone without a wall of pipes.

  [▶ Demo](https://github.com/user-attachments/assets/0bac35c3-3192-4430-a177-702f0801e956)

- ✨ **Quote a part.** Select part of a bot message before replying, and **only that part** reaches Claude as the context.

  Point at the one step you mean, without copying it back.

  [▶ Demo](https://github.com/user-attachments/assets/c2e2bb90-3988-4cb6-858b-0e34faa0c809)

## 🎙️ Voice transcription

- ✨ **Talk instead of typing.** Send a **voice message**; it is transcribed **on your machine** and reaches Claude as text.

  Nothing goes to a transcription service.

  [▶ Demo](https://github.com/user-attachments/assets/7db93347-1fcc-4f46-8ba1-0492ae663c19)

## 🧰 Setup, health and update

- ✨ **Set up in one command.** `npx @pedromondek/better-claude-code-telegram` walks you through the language, the bot token and the pairing.

  It checks everything at the end, and each step runs again on its own (`bcct setup delay`) or from the `/bcct:` commands.

  [▶ Demo](https://github.com/user-attachments/assets/3ae10c55-24f1-43c1-b1f7-3a34b005b43c)

- ✨ **Telegram only when you ask.** `claude --telegram` opens the session with Telegram, and plain `claude` keeps working as before; `/resume` switches conversations without turning it off.

- ✨ **Check and repair.** `bcct health` checks the install, the bot, the pairing and the token protection, and `bcct health --fix` repairs what it can.

- ✨ **Update and remove cleanly.** `bcct update` updates the plugins and the binary, showing what changes and asking first; `bcct uninstall` removes only what the setup added.

- ✨ **Linux, macOS and Windows.** Linux and macOS on x64 and arm64, and native Windows with basic support.

- ✨ **Update without bcct on the PATH.** `npx @pedromondek/better-claude-code-telegram update` updates the plugins and the binary, like `bcct update`.

- ✨ **Guides and the feature list.** The README and the guides explain **setup, update, how bcct works and Windows**, and the Features page lists **every feature**, with its demo when it has one.

- ✨ **Install without Node.** A **one-line command** downloads the binary of your platform, checks it against the `checksums.txt` of its Release and runs the setup: `curl … | sh` on Linux, macOS and WSL, and a PowerShell one on Windows.

  The install alert of each Release shows the command of that version, and the README lists it with the manual download.

- ✨ **Automatic updates.** The setup turns on **Claude Code's automatic update** for bcct, and the plugin brings the **binary of the same version** in the background, checked against the hash it carries.

  A download that fails is tried again later, and the session start says why.

  [▶ Demo](https://github.com/user-attachments/assets/aacf4e6c-8ad9-495f-86d2-aa4e66d94b7a)

- ✨ **Update mode.** Choose **stable versions only** (default) or **every new version** (alpha, beta, rc and stable), in the setup or with `/bcct:update-mode`.

  Going back to stable on a newer test version returns to the newest stable, with a warning first.

- ✨ **User scope only.** bcct works at the **user install scope**: `bcct update` stops before switching the channel when a bcct plugin is installed for a project, and says how to move it.

- ✨ **New options notice.** After an update, bcct tells **which setup options have no answer yet**: `bcct setup --pending` lists them, and `bcct setup <steps>` asks only those.

  [▶ Demo](https://github.com/user-attachments/assets/1d4fd15f-fc88-4100-bed1-2cae10940f56)

- ✨ **New version notice.** Once a day, apart from the session, bcct checks for a **new version of your mode** and tells it on Telegram once, with its summary and the Release link; `bcct health` shows it too.

  [▶ Demo](https://github.com/user-attachments/assets/0d5ee841-51ce-4874-9f79-b181d9fd821e)

- ✨ **Link previews.** A new setup step, **off by default**: links in the bot's messages and in Claude's replies no longer open a large preview. Turn it on with `/bcct:link-previews`.

  The chat stays short, and a link is still one tap away.

- ✨ **New options notice as an announcement.** After an update, the session start lists **one line per option** without an answer, with what it does and its `/bcct:` command, then the terminal command and how to stop the notice.

  Set only what is new, straight from the command on its line.

  [▶ Demo](https://github.com/user-attachments/assets/0239d33e-7b8f-47dc-8454-af1c32e4c844)

## 📊 Status line

- ✨ **Telegram, right in your status line.** An optional indicator shows whether Telegram is **connected, connecting or down**.

  [▶ Demo](https://github.com/user-attachments/assets/f3b6a992-3425-469c-a48a-c0435dc2a57d)
