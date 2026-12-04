<!-- opening @bcct_tips: https://github.com/user-attachments/assets/382d7609-ede7-4077-91ba-5bb4da99a54c -->
<!-- opening @bcct_tips_br: https://github.com/user-attachments/assets/be480349-3cb7-4142-ab84-c1ec011fd817 -->
<!-- opening @bcct_tips_prereleases: https://github.com/user-attachments/assets/382d7609-ede7-4077-91ba-5bb4da99a54c -->
<!-- opening @bcct_tips_prelancamentos: https://github.com/user-attachments/assets/be480349-3cb7-4142-ab84-c1ec011fd817 -->

![v0.1.2](https://github.com/user-attachments/assets/adf4e98d-6131-462d-bb07-95739efa3c35)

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
> npx @pedromondek/better-claude-code-telegram@0.1.2
> ```
> 📦 **Native install · Instalação nativa**
> ```
> curl -fsSL https://github.com/pedromondek/better-claude-code-telegram/releases/download/v0.1.2/install.sh | sh -s 0.1.2
> ```
> Windows (PowerShell):
> ```
> & ([scriptblock]::Create((irm https://github.com/pedromondek/better-claude-code-telegram/releases/download/v0.1.2/install.ps1))) 0.1.2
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
> ✨ new · novo&emsp;&emsp;🐛 fix · correção

<details><summary>🇺🇸 English</summary>

### 📋 Summary

- **bcct updates on its own**: Claude Code brings the new plugins and the plugin brings the binary of the same version.
- **Choose which versions come**: stable ones only, or every new one.
- bcct **tells you on Telegram** about a new version and the new setup options.

### 💬 Telegram channel

- 🐛 **Every stable opens with its summary.** Each stable version now opens on **every release channel**, the pre-release ones included, with its summary, instead of a short "is stable" notice.

### 🧰 Setup, health and update

- ✨ **Automatic updates.** The setup turns on **Claude Code's automatic update** for bcct, and the plugin brings the **binary of the same version** in the background, checked against the hash it carries.

  A download that fails is tried again later, and the session start says why.

  ![Automatic updates](https://github.com/user-attachments/assets/aacf4e6c-8ad9-495f-86d2-aa4e66d94b7a)
  <!-- telegram: https://github.com/user-attachments/assets/b9579f8c-75b4-4667-aee0-3aca48cbf8b8 -->

- ✨ **Update mode.** Choose **stable versions only** (default) or **every new version** (alpha, beta, rc and stable), in the setup or with `/bcct:update-mode`.

  Going back to stable on a newer test version returns to the newest stable, with a warning first.

- ✨ **User scope only.** bcct works at the **user install scope**: `bcct update` stops before switching the channel when a bcct plugin is installed for a project, and says how to move it.

- ✨ **New options notice.** After an update, bcct tells **which setup options have no answer yet**: `bcct setup --pending` lists them, and `bcct setup <steps>` asks only those.

  ![New options notice](https://github.com/user-attachments/assets/1d4fd15f-fc88-4100-bed1-2cae10940f56)
  <!-- telegram: https://github.com/user-attachments/assets/cd277ddf-5040-4780-b06c-acb91f30cf70 -->

- ✨ **New version notice.** Once a day, apart from the session, bcct checks for a **new version of your mode** and tells it on Telegram once, with its summary and the Release link; `bcct health` shows it too.

  ![New version notice](https://github.com/user-attachments/assets/0d5ee841-51ce-4874-9f79-b181d9fd821e)
  <!-- telegram: https://github.com/user-attachments/assets/abbd93e0-281d-456a-94ef-af616223a9a1 -->

</details>

<details><summary>🇧🇷 Português</summary>

### 📋 Resumo

- **O bcct se atualiza sozinho**: o Claude Code traz os plugins novos e o plugin traz o binário da mesma versão.
- **Escolha quais versões chegam**: só as estáveis ou toda versão nova.
- O bcct **avisa no Telegram** de uma versão nova e das opções novas do setup.

### 💬 Canal do Telegram

- 🐛 **Toda estável abre com o resumo.** Cada versão estável agora abre em **todos os canais de lançamentos**, inclusive os de pré-versões, com o resumo dela, em vez de um aviso curto de "está estável".

### 🧰 Setup, health e atualização

- ✨ **Atualizações automáticas.** O setup liga a **atualização automática do Claude Code** para o bcct, e o plugin traz o **binário da mesma versão** em segundo plano, conferido pelo hash que ele carrega.

  Um download que falha é tentado de novo depois, e o início da sessão diz o motivo.

  ![Atualizações automáticas](https://github.com/user-attachments/assets/aacf4e6c-8ad9-495f-86d2-aa4e66d94b7a)
  <!-- telegram: https://github.com/user-attachments/assets/7e70c7ba-b424-49b6-a40e-751908d43cfe -->

- ✨ **Modo de atualização.** Escolha **só as versões estáveis** (padrão) ou **toda versão nova** (alpha, beta, rc e estável), no setup ou com o `/bcct:update-mode`.

  Voltar para estável numa versão de teste mais nova volta para a estável mais nova, com um aviso antes.

- ✨ **Só escopo de usuário.** O bcct funciona no **escopo de usuário**: o `bcct update` para antes de trocar o canal quando um plugin do bcct está instalado num projeto, e diz como mover.

- ✨ **Aviso de opções novas.** Depois de uma atualização, o bcct diz **quais opções do setup ainda não têm resposta**: o `bcct setup --pending` lista quais são, e o `bcct setup <etapas>` pergunta só essas.

  ![Aviso de opções novas](https://github.com/user-attachments/assets/1d4fd15f-fc88-4100-bed1-2cae10940f56)
  <!-- telegram: https://github.com/user-attachments/assets/e646450a-a655-4593-9b50-2778c090bcd0 -->

- ✨ **Aviso de versão nova.** Uma vez por dia, fora da sessão, o bcct confere se há **versão nova no seu modo** e avisa no Telegram uma vez, com o resumo e o link da Release; o `bcct health` também mostra.

  ![Aviso de versão nova](https://github.com/user-attachments/assets/0d5ee841-51ce-4874-9f79-b181d9fd821e)
  <!-- telegram: https://github.com/user-attachments/assets/dfe07717-a79a-453f-a175-c7b4b55a7190 -->

</details>
