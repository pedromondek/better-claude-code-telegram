# 016. As mídias das notas ficam anexadas na PR de versão e são conferidas sem login

> **Versão:** 1 · **Decidido por:** pedromondek
> **Card:** [#26](https://github.com/pedromondek/better-claude-code-telegram/issues/26)
> **Branch:** `0026-announcement-fails-on-demo-videos-that`
> **Criado em:** 2026-12-05 01:07 · **Atualizado em:** —
> **Âncoras:** `scripts/release-opening.mjs` (`mediaUrls`, `privateMediaProblem`, `secureMediaUrls`) · `scripts/release-pr.mjs` (`notesProblem`, `mediaStatus`, `showMedia`) · `scripts/release-publish.mjs` (`mergedRelease`) · `.claude/skills/release-notes/SKILL.md` (passo 10)

**Decisão:** as mídias das notas (o GIF do topo, cada MP4 de abertura, cada GIF ✨ e MP4 `<!-- telegram: … -->`) são anexos do GitHub na PR de versão. O check Release notes e o `plan`, o `record` e o `release` da publicação (`notesProblem`, chamado pelo `mergedRelease`) buscam cada uma sem login (`mediaStatus`: `curl --disable`, uma requisição por mídia, injetado nos testes) e recusam, nomeando cada uma, a mídia que não é URL https ou não responde 2xx (`privateMediaProblem`). `npm run release:pr -- show-media` comenta na PR as mídias que ainda não respondem e confere de novo por alguns segundos (`showMedia`, só com URLs https); o passo 10 da `/release-notes` grava a descrição, roda o `show-media` e faz o check rodar de novo.

**Porquê:** o GitHub documenta que o arquivo enviado num repositório público é acessível sem autenticação, mas não fala do anexo que nenhum texto publicado mostra: esse responde 404 sem login, e os MP4 ficam dentro de comentários ocultos. O anúncio baixa as mídias sem login, depois da Release imutável e da aprovação do `telegram-announce`; foi assim que o anúncio da 0.1.0-alpha.2 e o da 0.1.2 falharam depois do merge. O GitHub não recomenda nada para automação, então o pipeline confere a parte que a doc não cobre, e a falha aparece na PR de versão. O `--disable` impede que o `~/.curlrc` do dev troque o pedido anônimo.

**Descartado:** as mídias como assets da Release — mudança grande no publish, no verify e no anúncio, e a PR de versão deixaria de mostrar os vídeos antes do merge. As mídias no repositório — cerca de 5 MB a mais por versão, para sempre (a [008](008-anuncio-das-releases-no-telegram.md) já descarta as mídias versionadas em `docs/releases`). Só o comando, sem o check — uma edição à mão que esqueça o comentário quebraria o anúncio de novo depois do merge. Aceitar só 200 — o pedido com `--range` responde 206.
