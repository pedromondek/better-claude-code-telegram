# Versionamento

[English](versioning.md)

O bcct tem uma versão só, a mesma no binário, nos pacotes npm e nos três plugins. Ela anda por estágios de teste até a estável, e cada versão sai de uma PR de versão aberta por um workflow: você escolhe o estágio, revisa as notas na descrição da PR, e o merge publica.

## 🔢 A versão

Ela fica em 8 arquivos, que sempre têm o mesmo número: `rust/Cargo.toml`, `rust/Cargo.lock`, os dois `package.json`, o `package-lock.json` e os três `plugin.json`. O `npm run release:version -- check` aponta o arquivo que divergir.

O formato é `X.Y.Z` com um estágio opcional:

| Estágio | Exemplo         | Dist-tag do npm | No GitHub   |
| ------- | --------------- | --------------- | ----------- |
| alpha   | `0.3.0-alpha.2` | `alpha`         | pre-release |
| beta    | `0.3.0-beta.1`  | `beta`          | pre-release |
| rc      | `0.3.0-rc.1`    | `next`          | pre-release |
| stable  | `0.3.0`         | `latest`        | release     |

Até a primeira versão estável, a `latest` acompanha a pré-versão mais nova, então o `npx @pedromondek/better-claude-code-telegram` sem tag instala ela. Depois que existe uma estável, a `latest` fica com as estáveis.

## 🎯 Como a próxima versão é escolhida

No disparo do **Prepare release** você escolhe o estágio num select e pode digitar uma versão exata, que vale no lugar dele.

**De uma pré-versão**, o estágio decide:

| Atual           | Escolha  | Próxima         |
| --------------- | -------- | --------------- |
| `0.3.0-alpha.2` | `alpha`  | `0.3.0-alpha.3` |
| `0.3.0-alpha.2` | `beta`   | `0.3.0-beta.1`  |
| `0.3.0-alpha.2` | `rc`     | `0.3.0-rc.1`    |
| `0.3.0-alpha.2` | `stable` | `0.3.0`         |
| `0.3.0-beta.1`  | `alpha`  | recusada        |

Pular estágio pode (alpha direto para stable); voltar não.

**De uma estável**, o número vem dos commits desde a última versão, pelo git-cliff: `fix`, `perf` e `security` sobem o patch (`0.2.0` → `0.2.1`), um `feat` sobe o minor (`0.2.0` → `0.3.0`). O estágio escolhido completa: `alpha` dá `0.3.0-alpha.1`, `stable` dá `0.3.0` direto. Sem nenhum `feat`, `fix`, `perf` ou `security` desde a última versão, não há o que lançar.

**A versão exata** serve para o que o estágio não calcula: a primeira versão (`0.1.0-alpha.1`) e o próximo major (`1.0.0`). Ela passa pelas mesmas regras.

## 📏 As regras

Toda versão nova, pelo estágio ou digitada, passa por três regras:

1. **Não existe.** Nenhuma tag, Release publicado, versão do npm (inclusive deprecada) ou registro do repositório (as notas em `docs/releases` e o `plugins/telegram-hooks/checksums.txt`) tem esse número. O npm recusa publicar um número já usado, mesmo depois do unpublish, e o Release imutável do GitHub trava o nome da tag. Um Release em rascunho não conta: ele não cria tag, não vai ao npm e não é imutável.
2. **Vem depois de tudo.** Ela é maior que todas as versões que já saíram, pela ordem do semver, em que a pré-versão vem antes da sua estável (`0.3.0-rc.1` < `0.3.0`). Não sai `0.2.0-alpha.1` depois da `0.2.0`, nem um hotfix `0.1.1` depois da `0.2.0`.
3. **Não pula número.** Cada nível sobe de um em um, e os da direita zeram quando um da esquerda muda:

   | Última estável | Pode                      | Não pode         |
   | -------------- | ------------------------- | ---------------- |
   | `0.2.0`        | `0.2.1` (patch)           | `0.2.2`          |
   | `0.2.0`        | `0.3.0` (minor)           | `0.4.0`, `0.3.1` |
   | `0.2.0`        | `1.0.0` (major)           | `2.0.0`, `1.1.0` |
   | `1.4.2`        | `1.4.3`, `1.5.0`, `2.0.0` | `1.6.0`, `3.0.0` |

   A pré-versão segue a mesma base: com a `0.2.0` como última estável, `0.3.0-alpha.1` pode e `0.4.0-alpha.1` não. Uma linha de pré-versão aberta segue até a sua estável: depois de `0.3.0-alpha.1`, a próxima base é `0.3.0` (mais alpha, beta, rc ou a estável), nunca `0.4.0`. Uma correção feita em cima de uma base antiga entra na base maior: se a `0.3.0` saiu enquanto ela era feita, ela sai como `0.3.1` ou `0.4.0-alpha.1`, conforme o caso.

"Tudo o que já saiu" é a união das fontes acima: basta o número estar em uma delas. Quando as tags, os Releases e o npm discordam (uma tag apagada com a versão no npm, um Release sem npm porque a publicação falhou), a execução avisa, e o número continua queimado.

## ✋ Quando a versão espera a sua aprovação

A **base** é a parte `X.Y.Z` da versão: `0.3.0-beta.2` tem a base `0.3.0`. Uma base nova abre com a primeira versão daquele número, em qualquer estágio (`0.3.0-alpha.1`, `0.3.0-beta.1` ou direto a `0.3.0`), e as seguintes andam dentro dela, mesmo trocando de estágio.

O salto é medido contra a última estável: um patch nunca para; um minor ou major para em dois momentos, quando abre a base e quando ela sai estável.

| Última estável `0.2.0`            | Salto | Para?                       |
| --------------------------------- | ----- | --------------------------- |
| `0.2.1` ou `0.2.1-alpha.1`        | patch | não                         |
| `0.3.0-alpha.1` (abre a base)     | minor | sim                         |
| `0.3.0-alpha.2`, `beta.1`, `rc.1` | minor | não, a base já foi aprovada |
| `0.3.0` (a estável da base)       | minor | sim                         |
| `0.3.0` direto, sem pré-versão    | minor | sim, uma vez só             |
| `1.0.0-beta.1` (abre a base)      | major | sim                         |

A primeira versão do projeto, sem nenhuma estável antes, também abre uma base e para.

O workflow só roda a partir da `main` e tem três jobs:

1. **Compute the version** calcula a versão, confere as regras e escreve no resumo da execução uma tabela com a maior versão já lançada (From), a nova (To), o salto (Bump) e o que vem a seguir (Next): abrir a PR direto ou esperar a sua aprovação.
2. **Approve the minor or major** só roda quando a versão precisa de aprovação, e espera em **Review deployments**, no environment `release-approval`.
3. **Open the version pull request** roda quando a aprovação não era necessária ou foi dada. Recusar não cria branch nem PR.

## 🔀 A PR de versão

O workflow abre a PR `release/v<versão>`, com o título `Release v<versão>` e um commit que grava a versão nos 8 arquivos. Entre `<!-- notes -->` e `<!-- /notes -->`, a descrição traz o layout das notas: uma linha `<!-- draft -->`, um comentário `<!-- opening @canal: -->` vazio por canal do Telegram em que a versão é anunciada (os dois de pré-lançamento numa pré-versão, os quatro numa estável), o TIP com os canais do Telegram, o IMPORTANT com os comandos de instalação, o IMPORTANT com os comandos de atualização, numa versão que junta outras o NOTE 📦 de inclusões com o link do Release de cada uma (a primeira beta junta as alphas da sua base, a primeira rc as betas, uma estável todas as pré-versões da sua base), o NOTE da legenda, o bloco em inglês (`<details><summary>` English) com o rascunho que o git-cliff gera a partir dos commits e um bloco em português vazio:

```
<!-- notes -->
<!-- draft -->
<!-- opening @bcct_tips_prereleases: -->
<!-- opening @bcct_tips_prelancamentos: -->

> [!TIP]
> ...
<details><summary>🇺🇸 English</summary>

### Features
- ...

</details>
<details><summary>🇧🇷 Português</summary>

</details>
<!-- /notes -->
```

O que fica entre `<!-- notes -->` e `<!-- /notes -->` é o corpo do Release. As notas finais entram pela `/release-notes`, que parte das patch notes das PRs mergeadas desde a última tag ou, numa versão que junta outras, desde a tag anterior à primeira que ela junta (`npm run release:patch-notes`), então a primeira beta traz as alphas e o que a beta mudou, e as betas seguintes só o que mudou desde a anterior, escreve as notas públicas em en-us e pt-br e aprova cada parte com você, ou editando a descrição na tela e apagando a linha `<!-- draft -->`. A animação de abertura da versão entra junto com as notas: o MP4 que cada canal recebe, no comentário `<!-- opening @canal: <url> -->` dele, e o GIF em inglês acima dos alertas, como `![v<versão>](<url>)`, que o Release mostra no topo. Cada um é anexado na descrição como as demos dos itens ✨. Depois, `npm run release:pr -- show-media`, com a PR em `PR_NUMBER`, mostra as mídias num comentário, já que o GitHub só serve um anexo sem login depois que um texto publicado o mostra. O check Release notes rodou na edição, antes desse comentário, e um comentário não o roda de novo: quando ele falhou, rode de novo com `gh run rerun <id> --failed` na última run do `Release pull request` da branch, ou edite a descrição de novo.

Dois checks seguram a PR, a cada push e a cada edição da descrição:

- **Release notes** fica vermelho enquanto a linha `<!-- draft -->` estiver entre os marcadores, as notas estiverem vazias ou sem o bloco 🇧🇷, de que o release precisa para gerar o `docs/features`, enquanto um canal da versão estiver sem o MP4 da abertura (ou com um que não é um `.mp4` https nem uma URL https sem extensão, como o anexo) ou o GIF em inglês não estiver no topo (o render do próprio GitHub das notas precisa ter, acima do primeiro alerta ou `<details>`, na forma exata de uma imagem Markdown num parágrafo do primeiro nível, uma imagem com o alt `v<versão>`, e toda imagem nessa forma precisa ser um `.gif` https ou uma URL https sem extensão), enquanto a legenda de uma abertura ou de um item ✨ com demo passar dos 1024 caracteres que o Telegram aceita (contados em code points, como o servidor de bots do Telegram conta) (montadas como o anúncio as monta, com um link do Telegram para cada versão incluída, para os posts de uma versão publicada nunca falharem por isso, enquanto o ensaio com `DRY_RUN` soma a linha `[@canal]` e pode recusar uma legenda perto do limite), enquanto uma mídia das notas (o GIF do topo, cada MP4 de abertura, cada GIF ✨ e MP4 `<!-- telegram: … -->`) não responder sem login, ou os marcadores faltarem ou se repetirem, então o rascunho cru nunca é publicado.
- **Release version** confere de novo as três regras, para o caso de outra versão ter saído enquanto a PR estava aberta, e que os 8 arquivos têm a versão da branch.

A PR abre uma vez só. Para preparar de novo a mesma versão, feche a PR e apague a branch. Uma versão que junta outra sem Release publicado, deixada por uma run do release que parou antes de publicá-lo, é recusada até esse release terminar.

## 🚀 O merge publica

```mermaid
flowchart TD
    A["Actions ▸ Prepare release<br/>estágio ou versão exata"] --> B["Calcula a próxima versão"]
    B --> C{"Existe em alguma fonte?<br/>Vem depois de tudo?<br/>Pula número?"}
    C -- "falha" --> C1["Recusa com o motivo"]
    C -- "passa" --> D{"Minor ou major que abre a base<br/>ou que é a estável dela?"}
    D -- "não" --> F["Abre a PR release/v&lt;versão&gt;<br/>com o rascunho das notas"]
    D -- "sim" --> E{"Você aprova em<br/>Review deployments?"}
    E -- "não" --> E1["Nada é criado"]
    E -- "sim" --> F
    F --> G["Check Release notes vermelho<br/>enquanto houver o rascunho"]
    G --> H["/release-notes ou edição na tela"]
    H --> I["Release notes, Release version e CI verdes"]
    I --> J["Merge"]
    J --> K["Build dos 6 binários no commit do merge"]
    K --> L{"A main ainda está nele?"}
    L -- "não" --> L1["Aborta sem publicar"]
    L -- "sim" --> M["Commit do App: checksums.txt,<br/>docs/releases/&lt;x.y.z&gt;/&lt;estágio&gt;.md e docs/features"]
    M --> N["Tag v&lt;versão&gt; e Release imutável<br/>com as notas da descrição"]
    N --> O["Stage dos 7 pacotes do npm<br/>na dist-tag do estágio"]
    O --> O1["Você aprova no npmjs.com<br/>e depois o npm-approved"]
    O1 --> O2["Aponta a latest para a pré-versão<br/>enquanto não há estável"]
    O2 --> P["Confere o Release e o npm<br/>contra o checksums.txt"]
    P --> U["Branch unstable avança para esse commit<br/>e confere que tem a versão"]
    P --> Q{"Estável?"}
    Q -- "sim" --> R["Branch stable avança para esse commit"]
    Q -- "não" --> S["Fim: pre-release publicada"]
```

No merge, o release:

1. Constrói os 6 binários (Linux, macOS e Windows, x64 e arm64) no commit do merge e atesta cada um, empacota e atesta do mesmo jeito os 2 scripts de instalação (`install.sh` e `install.ps1`), e aborta se a `main` andou nesse meio-tempo.
2. Faz, pelo App, um commit com o `checksums.txt` (que só cresce), as notas em `docs/releases/<x.y.z>/<estágio>.md` (`0.3.0-alpha.2` em `docs/releases/0.3.0/alpha.2.md`, a estável em `docs/releases/0.3.0/stable.md`) e a [doc de funcionalidades](../features/features.pt-br.md), que o `npm run docs:features` refaz a partir dos itens ✨ de todas as versões.
3. Cria a tag `v<versão>` e o Release imutável nesse commit, com as notas da descrição da PR.
4. Põe em stage os 7 pacotes do npm, por trusted publishing, na dist-tag do estágio. Eles ficam privados até o mantenedor aprová-los na aba Staged Packages do npmjs.com, os 7 com um desafio de 2FA só.
5. Espera no environment `npm-approved`. O npm não manda evento quando os pacotes são aprovados, então o mantenedor aprova também a run, depois de aprovar no npm.
6. Aponta a dist-tag `latest` dos 7 pacotes para a pré-versão enquanto não há versão estável no npm, por trusted publishing; nunca leva a `latest` de volta de uma versão mais nova. Antes, confere que o npm serve a versão nos 7 pacotes: quando o environment `npm-approved` foi aprovado antes dos pacotes no npmjs.com, não move nenhuma, nomeia os pacotes que ainda esperam e segue depois que eles são aprovados e os jobs que falharam rodam de novo. Cada pacote precisa da opção "Allow npm dist-tag" do trusted publisher dele, que só as configurações do pacote no npmjs.com ligam.
7. Confere a versão publicada (`verify-release.yml`): o Release é imutável e traz exatamente os binários e os scripts de instalação, os `.sha256` e o `checksums.txt`; cada binário e cada script passa no `gh release verify-asset` e no `gh attestation verify`; cada pacote do npm tem a versão na dist-tag do estágio, a `latest` nessa versão ou numa mais nova enquanto não há estável, um tarball que bate com a integridade dele, a proveniência do trusted publishing e os arquivos daquele commit; e o `npm audit signatures` passa numa instalação de cada uma das 6 plataformas.
8. Avança as branches do marketplace para o commit conferido. Em toda versão, estável ou pré-versão, a branch `unstable` vai para lá, e o job depois confere que ela tem a versão. A `unstable` é a ref do marketplace do modo de atualização instável, que acompanha a versão publicada mais nova. Ela nasce na primeira versão e só anda para a frente: uma run refeita a encontra já ali, e quando uma versão mais nova já a levou além desta, ela fica onde está. Só numa estável, a branch `stable` vai para lá também, e também só para a frente. A `stable` é a ref do marketplace do modo de atualização estável. O setup e o `bcct update` registram a ref do modo de atualização, `stable` ou `unstable`, e a atualização automática de plugins do Claude Code a segue, com o launcher do plugin levando o binário para a mesma versão; só o `bcct update` com um canal ou versão (`stable`, `beta`, `alpha` ou `<versão>`) que não é o mais novo do modo fixa o marketplace na tag dela, `v<versão>`, e das versões estáveis ele só leva os plugins para a mais nova, recusando uma estável mais antiga a não ser que os plugins já estejam nela. Como funciona cada jeito de atualizar está em [Atualizações](../setup/setup.pt-br.md#-atualizações).
9. Anuncia a versão nos canais do Telegram (`announce-release.yml`). Cada abertura é a animação da versão para aquele canal, com o texto da abertura na legenda, e um canal sem o MP4, uma abertura sem nenhum item no resumo ou uma legenda acima dos 1024 caracteres que o Telegram aceita são recusados antes de qualquer post. Uma pré-versão posta nos canais de pré-lançamento a abertura 🧪 e, em resposta a ela, a demo de cada item ✨ que nenhuma pré-versão anterior da versão postou. Uma versão estável posta a mesma abertura 🚀 em todos os canais, com o resumo; em resposta a ela, os canais estáveis recebem a demo de todo item ✨, e os de pré-lançamento só as demos que nenhuma pré-versão da versão postou. A demo é a identidade do item, então um item reescrito com a mesma demo não sai de novo, e um item sem demo não posta nada. Uma versão que junta outras lista essas versões na abertura, em `Inclui:`, cada uma com o seu Release e, quando o Release dela registra a abertura daquele canal ou a do canal de pré-lançamento do mesmo idioma, a abertura postada para ela no Telegram. Depois, o job `link` grava no fim do Release um comentário escondido `<!-- 📣 Telegram: … -->` com o link da abertura de cada canal, então o Release não mostra nada do Telegram além do TIP.

O release também roda à mão (Actions ▸ Release ▸ Run workflow) numa PR de versão mergeada, para quando o merge não o disparou ou uma run parou no meio. Até o Release ser publicado, ele retoma de onde a última parou: o registro já na `main` e o rascunho do Release são reaproveitados, não refeitos. Com o Release já publicado (uma run que parou no stage do npm, na aprovação dele, no passo da `latest` ou na conferência), o disparo comum a recusa com `v<versão> is already published`: refaça os jobs que falharam daquela run, cujo stage do npm pula o pacote já no npm. Com o **only_latest** marcado, o disparo numa versão publicada roda só o passo da `latest`, a conferência e o avanço da `unstable`, sem build, publicação nem anúncio. Quando a run que publicou a versão parou antes do anúncio, rode depois o `announce-release.yml` à mão na mesma PR. O `verify-release.yml` também roda sozinho, à mão, numa PR de versão mergeada, e aí confere também que a `unstable` tem a versão.

## ⌨ Comandos

| Comando                                             | O que faz                                                                                                                                                                                                                                                                                                                                                  |
| --------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `npm run release:version -- check`                  | Aponta o arquivo cuja versão diverge                                                                                                                                                                                                                                                                                                                       |
| `npm run release:version -- next <estágio>`         | Mostra a próxima versão daquele estágio                                                                                                                                                                                                                                                                                                                    |
| `npm run release:version -- swap-stage`             | Grava o outro estágio da versão atual (`0.2.0` vira `0.2.0-alpha.1`, e uma pre-release vira a base estável dela); o CI usa para rodar os testes Rust num binário de cada estágio                                                                                                                                                                           |
| `npm run release:cliff -- --unreleased`             | Mostra o rascunho das notas desde a última versão                                                                                                                                                                                                                                                                                                          |
| `npm run release:pr -- plan <estágio ou versão>`    | Calcula a próxima versão, confere as regras e diz o salto e se pede aprovação                                                                                                                                                                                                                                                                              |
| `npm run release:pr -- prepare <estágio ou versão>` | Confere de novo, grava a versão na branch `release/v<versão>` e abre a PR (é o que o workflow roda, com o token do App)                                                                                                                                                                                                                                    |
| `npm run release:pr -- check-version`               | Confere a versão da branch em `PR_BRANCH`, como o check Release version                                                                                                                                                                                                                                                                                    |
| `npm run release:pr -- check-notes`                 | Confere as notas da descrição em `PR_BODY`, para a versão da branch em `PR_BRANCH`, como o check Release notes, com cada mídia respondendo sem login                                                                                                                                                                                                       |
| `npm run release:pr -- show-media`                  | Comenta na PR de `PR_NUMBER` toda mídia https das notas (o check Release notes nomeia as outras) que nem o texto visível da descrição nem um comentário anterior mostra, também a que já responde, e confere todas, saindo com 1 e nomeando as que ainda não respondem sem login, já que o GitHub só serve um anexo depois que um texto publicado o mostra |
| `/release-notes [<versão>]`                         | Escreve as notas públicas na descrição da PR de versão                                                                                                                                                                                                                                                                                                     |
