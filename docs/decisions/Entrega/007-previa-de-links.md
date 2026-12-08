# 007. Prévia de links desligada por padrão em todas as mensagens do bot

> **Versão:** 1 · **Decidido por:** pedromondek
> **Card:** [#50](https://github.com/pedromondek/better-claude-code-telegram/issues/50)
> **Branch:** `0049-retry-the-telegram-calls-that-fail-on-a`
> **Criado em:** 2026-12-07 06:22 · **Atualizado em:** —
> **Âncoras:** `rust/crates/bcct/src/config.rs` (`Switch::LinkPreviews`, `default_on`, `read_switch`, `LINK_PREVIEWS_KEY`) · `rust/crates/bcct/src/setup_ask.rs` (`ask_switch`) · `rust/crates/bcct/src/setup_run.rs` (`Section::LinkPreviews`) · `plugins/telegram/extensions/config.ts` (`readLinkPreviews`, `linkPreviewOptions`) · `plugins/telegram/extensions/waiting-ping.ts` · `plugins/telegram/server.ts` · `NOTICE`

**Decisão:** a opção `link-previews` do setup (chave `linkPreviews` em `better-cc-telegram.json`) vem desligada: só o `true` salvo liga a prévia (`read_switch` com `default_on` falso para `Switch::LinkPreviews`; `readLinkPreviews` no canal), e a pergunta mostra Off (Recomendado) primeiro (`ask_switch`), logo depois do silêncio. Ela vale em toda mensagem do bot, o card de versão nova, o de opções novas, o aviso de espera e o card de falha (`waiting-ping.ts`), e nas respostas e edições do Claude pelo `reply` e pelo `edit_message`, um patch do `server.ts` registrado no `NOTICE`; todas mandam `link_preview_options` com `linkPreviewOptions`. O canal relê a config a cada envio, então a troca vale na próxima mensagem, sem reiniciar. A resposta com tabela sai como Rich Message, que não tem `link_preview_options` na API, e segue como o Telegram mostra. O `bcct health` não mostra a opção.

**Porquê:** a prévia da página da Release dobra a altura do card de versão nova, e uma resposta do Claude com um link abria a mesma prévia grande no meio da conversa. Quem quer a prévia a religa no setup. A opção não tem estado errado a apontar no health, como o silêncio, que também não tem check.

**Descartado:** prévia ligada por padrão — mantém os cards altos para todo mundo. Sem opção, sempre desligada — quem quer a prévia não teria como voltar. Só os avisos do bot, deixando as respostas do Claude de fora — a resposta com link seguiria abrindo a prévia grande. Uma linha no `bcct health` — não há o que consertar.
