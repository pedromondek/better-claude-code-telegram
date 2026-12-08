![v0.1.3-beta.1](https://github.com/user-attachments/assets/4d464bb8-fdb6-486f-bde9-8688dedbe326)
<!-- opening @bcct_tips_prereleases: https://github.com/user-attachments/assets/c1b7d4b8-18a0-433c-b5fa-476a13bc9c31 -->
<!-- opening @bcct_tips_prelancamentos: https://github.com/user-attachments/assets/920b9047-5681-4f3e-998f-8b59916ad750 -->

> [!TIP]
> 📣 **Follow the releases on Telegram · Acompanhe os lançamentos no Telegram**\
> 🇺🇸 [@bcct_tips](https://t.me/bcct_tips) (stable) · [@bcct_tips_prereleases](https://t.me/bcct_tips_prereleases) (every version)\
> 🇧🇷 [@bcct_tips_br](https://t.me/bcct_tips_br) (estáveis) · [@bcct_tips_prelancamentos](https://t.me/bcct_tips_prelancamentos) (todas as versões)

> [!IMPORTANT]
> 🚀 **Install · Instalar**
> ```
> npx @pedromondek/better-claude-code-telegram@beta
> ```
> 📌 **This exact version · Esta versão exata**
> ```
> npx @pedromondek/better-claude-code-telegram@0.1.3-beta.1
> ```
> 📦 **Native install · Instalação nativa**
> ```
> curl -fsSL https://github.com/pedromondek/better-claude-code-telegram/releases/download/v0.1.3-beta.1/install.sh | sh -s 0.1.3-beta.1
> ```
> Windows (PowerShell):
> ```
> & ([scriptblock]::Create((irm https://github.com/pedromondek/better-claude-code-telegram/releases/download/v0.1.3-beta.1/install.ps1))) 0.1.3-beta.1
> ```
> Then · Depois: `claude --telegram`

> [!IMPORTANT]
> 🔄 **Update · Atualizar**
> ```
> bcct update
> ```
> Or, without bcct on the PATH · Ou, sem o bcct no PATH:
> ```
> npx @pedromondek/better-claude-code-telegram@beta update
> ```
> Or in Claude Code · Ou no Claude Code:
> ```
> /bcct:update
> ```

> [!NOTE]
> ✨ new · novo&emsp;&emsp;🐛 fix · correção

<details><summary>🇺🇸 English</summary>

### 📋 Summary
- Claude's **tables arrive as native Telegram tables**, and you can **quote just a part** of a bot message in your reply.
- A reply **survives a rate limit or a Telegram error**: the call is tried again.
- **Link previews are off** by default, with a setup option to turn them on.
- The session start **tells the truth during an automatic update**, and the new options notice lists **one option per line**.

### 💬 Telegram channel
- ✨ **Native tables.** A table in Claude's reply or edit arrives as a **native Telegram table**: a header, borders and stripes, numbers aligned to the right. A long table is split and repeats its header.

  Read the results on your phone without a wall of pipes.

  ![Native tables on Telegram](https://github.com/user-attachments/assets/0bac35c3-3192-4430-a177-702f0801e956)
  <!-- telegram: https://github.com/user-attachments/assets/39809676-783d-43f6-8aa4-5b47fd9c8110 -->
- ✨ **Quote a part.** Select part of a bot message before replying, and **only that part** reaches Claude as the context.

  Point at the one step you mean, without copying it back.

  ![Quoting a part of a message](https://github.com/user-attachments/assets/c2e2bb90-3988-4cb6-858b-0e34faa0c809)
  <!-- telegram: https://github.com/user-attachments/assets/14875c4a-6402-428c-855d-c7d5266c6ef6 -->
- 🐛 **Replies are no longer lost** when Telegram rate limits the bot or fails for a moment: the call is tried again, up to three times.

### 🧰 Setup, health and update
- ✨ **Link previews.** A new setup step, **off by default**: links in the bot's messages and in Claude's replies no longer open a large preview. Turn it on with `/bcct:link-previews`.

  The chat stays short, and a link is still one tap away.
- ✨ **New options notice as an announcement.** After an update, the session start lists **one line per option** without an answer, with what it does and its `/bcct:` command, then the terminal command and how to stop the notice.

  Set only what is new, straight from the command on its line.

  ![The new options notice at the session start](https://github.com/user-attachments/assets/0239d33e-7b8f-47dc-8454-af1c32e4c844)
  <!-- telegram: https://github.com/user-attachments/assets/3c6bfae6-7137-4aa5-b4d3-2870218ea7b1 -->
- 🐛 **Updating message for older binaries.** The first session after an automatic update from a version before 0.1.2 no longer asks you to run `bcct update`: it says the binary is being updated in the background and applies from the next session.

</details>

<details><summary>🇧🇷 Português</summary>

### 📋 Resumo
- As **tabelas do Claude chegam como tabelas nativas** do Telegram, e dá para **citar só um trecho** de uma mensagem do bot na resposta.
- Uma resposta **sobrevive a um limite de envio ou a um erro do Telegram**: a chamada é repetida.
- A **prévia de links vem desligada** por padrão, com uma opção no setup para ligar.
- O início da sessão **diz a verdade durante uma atualização automática**, e o aviso de opções novas mostra **uma opção por linha**.

### 💬 Canal do Telegram
- ✨ **Tabelas nativas.** A tabela de uma resposta ou edição do Claude chega como **tabela nativa do Telegram**: cabeçalho, bordas e listras, números alinhados à direita. Uma tabela longa é dividida e repete o cabeçalho.

  Leia os resultados no celular, sem um monte de barras.

  ![Tabelas nativas no Telegram](https://github.com/user-attachments/assets/0bac35c3-3192-4430-a177-702f0801e956)
  <!-- telegram: https://github.com/user-attachments/assets/65ff87bc-2b57-4ce0-a608-6b9aeb74fbf0 -->
- ✨ **Citar um trecho.** Selecione parte de uma mensagem do bot antes de responder, e **só esse trecho** chega ao Claude como contexto.

  Aponte o passo que você quer dizer, sem copiá-lo de volta.

  ![Citando um trecho da mensagem](https://github.com/user-attachments/assets/c2e2bb90-3988-4cb6-858b-0e34faa0c809)
  <!-- telegram: https://github.com/user-attachments/assets/828d2a41-0d39-47fc-bcae-39893dcc5b0b -->
- 🐛 **Respostas não se perdem mais** quando o Telegram limita o bot ou falha por um instante: a chamada é repetida, até três vezes.

### 🧰 Setup, health e atualização
- ✨ **Prévia de links.** Uma etapa nova do setup, **desligada por padrão**: os links das mensagens do bot e das respostas do Claude deixam de abrir uma prévia grande. Ligue com `/bcct:link-previews`.

  O chat fica curto, e o link continua a um toque.
- ✨ **Aviso de opções novas como anúncio.** Depois de uma atualização, o início da sessão mostra **uma linha por opção** sem resposta, com o que ela faz e o comando `/bcct:` dela, depois o comando do terminal e como desligar o aviso.

  Escolha só o que é novo, direto pelo comando da linha.

  ![O aviso de opções novas no início da sessão](https://github.com/user-attachments/assets/0239d33e-7b8f-47dc-8454-af1c32e4c844)
  <!-- telegram: https://github.com/user-attachments/assets/f54d14ab-0cea-4b22-b49d-c47fa31d152a -->
- 🐛 **Mensagem de atualização para binários antigos.** A primeira sessão depois de uma atualização automática vinda de uma versão anterior à 0.1.2 não pede mais para rodar o `bcct update`: avisa que o binário está sendo atualizado em segundo plano e vale a partir da próxima sessão.

</details>
