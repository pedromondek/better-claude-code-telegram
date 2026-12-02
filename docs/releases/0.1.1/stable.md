<!-- opening @bcct_tips: https://github.com/user-attachments/assets/43fce146-3ad8-4b73-9a0a-b3a5a719731b -->
<!-- opening @bcct_tips_br: https://github.com/user-attachments/assets/95f033c3-13ac-4902-a517-09ae283add91 -->
<!-- opening @bcct_tips_prereleases: https://github.com/user-attachments/assets/43fce146-3ad8-4b73-9a0a-b3a5a719731b -->
<!-- opening @bcct_tips_prelancamentos: https://github.com/user-attachments/assets/95f033c3-13ac-4902-a517-09ae283add91 -->

![v0.1.1](https://github.com/user-attachments/assets/ff80b7dd-3b61-4452-8fd3-dc3b920f5f70)

> [!TIP]
> 📣 **Follow the releases on Telegram · Acompanhe os lançamentos no Telegram**\
> 🇺🇸 [@bcct_tips](https://t.me/bcct_tips) (stable) · [@bcct_tips_prereleases](https://t.me/bcct_tips_prereleases) (every version)\
> 🇧🇷 [@bcct_tips_br](https://t.me/bcct_tips_br) (estáveis) · [@bcct_tips_prelancamentos](https://t.me/bcct_tips_prelancamentos) (todas as versões)

> [!IMPORTANT]
> 🚀 **Install · Instalar**
> ```
> npx @pedromondek/better-claude-code-telegram
> ```
> 📌 **This exact version · Esta versão exata**
> ```
> npx @pedromondek/better-claude-code-telegram@0.1.1
> ```
> 📦 **Native install · Instalação nativa**
> ```
> curl -fsSL https://github.com/pedromondek/better-claude-code-telegram/releases/download/v0.1.1/install.sh | sh -s 0.1.1
> ```
> Windows (PowerShell):
> ```
> & ([scriptblock]::Create((irm https://github.com/pedromondek/better-claude-code-telegram/releases/download/v0.1.1/install.ps1))) 0.1.1
> ```
> Then · Depois: `claude --telegram`

> [!IMPORTANT]
> 🔄 **Update · Atualizar**
> ```
> bcct update
> ```
> Or, without bcct on the PATH · Ou, sem o bcct no PATH:
> ```
> npx @pedromondek/better-claude-code-telegram update
> ```
> Or in Claude Code · Ou no Claude Code:
> ```
> /bcct:update
> ```

> [!NOTE]
> 🐛 fix · correção

<details><summary>🇺🇸 English</summary>

### 📋 Summary

- **Long sessions no longer run out of memory**: bcct reads only the end of the session on each question and end of turn.
- **Update if your sessions grow large**: `bcct update`, or `/bcct:update` in Claude Code.

### 🧩 Plugin and binary

- 🐛 **Memory on long sessions.** On each question and end of turn, bcct reads only the **end of the session** instead of loading it whole, so a session of several GB no longer gets bcct killed out of memory, along with other programs.

</details>

<details><summary>🇧🇷 Português</summary>

### 📋 Resumo

- **Sessões longas não esgotam mais a memória**: o bcct lê só o fim da sessão a cada pergunta e fim de turno.
- **Atualize se as suas sessões crescem muito**: `bcct update`, ou `/bcct:update` no Claude Code.

### 🧩 Plugin e binário

- 🐛 **Memória em sessões longas.** A cada pergunta e fim de turno, o bcct lê só o **fim da sessão** em vez de carregá-la inteira, e uma sessão de vários GB não faz mais o sistema matar o bcct por falta de memória, junto com outros programas.

</details>
