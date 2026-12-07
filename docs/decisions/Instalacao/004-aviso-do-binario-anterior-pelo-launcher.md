# 004. O launcher responde o início da sessão de um binário anterior à 0.1.2

> **Versão:** 1 · **Decidido por:** pedromondek
> **Card:** [#100](https://github.com/pedromondek/better-claude-code-telegram/issues/100)
> **Branch:** `0100-session-start-shows-the-old-binarys`
> **Criado em:** 2026-12-07 09:53 · **Atualizado em:** —
> **Âncoras:** `plugins/telegram-hooks/scripts/bcct` (`announce_update`, `setup_locale`, `running`, `RECORD_READER_VERSION`) · `plugins/bcct/scripts/bcct` · `rust/crates/bcct/src/session_start.rs` (`version_notice`, `render`) · `rust/crates/bcct/src/setup.rs` (`setup_locale`, `LOCALE_VARIABLES`) · `rust/crates/bcct/src/launcher_update.rs`

**Decisão:** no hook `session-start`, quando o launcher do plugin começa o download do binário da versão do plugin, ou encontra outra chamada com a trava (`update.lock`) e o `update.json` em `running` sem motivo, e o binário em uso é anterior à 0.1.2 (`RECORD_READER_VERSION`, a primeira versão que lê o `update.json`), o próprio launcher imprime a saída do hook com a mensagem "o binário está sendo atualizado" e sai com 0, sem chamar o binário. A mensagem e o contexto do Claude são os de `binary_updating` e `binary_updating_context` do catálogo, no idioma da chave `language` da `better-cc-telegram.json` ou, sem ela, do primeiro entre `LC_ALL`, `LC_MESSAGES` e `LANG`, como o `setup_locale` do binário, e em en-us no resto. Na nova tentativa depois de uma falha, e nos outros hooks, quem responde é o binário em uso. Um binário 0.1.2 ou mais novo responde sempre ele mesmo, com o motivo da falha e os outros avisos.

**Porquê:** o texto que um binário já instalado imprime não muda. Um binário 0.1.1 com o plugin mais novo dizia "rode `bcct update`" enquanto o plugin já baixava o binário certo em segundo plano. Só o launcher, que vem com o plugin, alcança essas versões. Testes do Rust amarram os textos e as fontes do idioma do launcher ao catálogo, para os dois não divergirem.

**Descartado:**

- **Capturar a saída do binário velho e trocar o JSON no `sh`:** exigiria analisar JSON em `sh`, com risco de quebrar a saída inteira do hook.
- **Mudar só o Rust:** já vale da 0.1.2 em diante e não alcança quem está numa versão anterior.
- **Responder também na nova tentativa, com o motivo da falha:** copiaria para o `sh` os textos dos motivos nos dois idiomas. Uma falha que se repete (sem `curl` nem `wget`, plataforma sem binário) deixaria o binário velho sem rodar no início de cada sessão, sem o aviso de opções novas e sem a conferência diária de versão. Nesse caso, o "rode `bcct update`" do binário velho é verdade.
- **Responder no lugar de qualquer binário mais velho que o plugin:** um binário 0.1.2 ou mais novo já dá a mensagem certa, junto com os outros avisos do início da sessão, que o launcher perderia.
