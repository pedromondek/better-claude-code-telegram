# ✨ Funcionalidades

Toda funcionalidade que as versões lançaram, como as notas a descrevem. O release escreve este arquivo a partir de `docs/releases` com `npm run docs:features`; a doc de [versionamento](../versioning/versioning.pt-br.md) traz o fluxo.

## 💬 Canal do Telegram

- ✨ **Responda pelo Telegram.** As perguntas do Claude chegam como **botões** no celular; um toque responde no terminal.

  Não precisa voltar ao computador para destravar uma sessão.

  [▶ Demonstração](https://github.com/user-attachments/assets/5a7ec6d6-8c50-4ff5-92d0-664f07e7508a)

- ✨ **Saiba quando o Claude está esperando.** Se o Claude espera você por alguns minutos, o Telegram avisa, com a **última mensagem** dele.

  Quando ele para no **limite de uso** ou num erro da API, um cartão diz por quê e quando ele volta.

  [▶ Demonstração](https://github.com/user-attachments/assets/39aa371d-6078-491c-929f-b892de609fed)

- ✨ **Todas as sessões, um bot.** Rode **várias sessões do Claude Code** e fale com todas por um bot só.

  Cada mensagem leva o **nome da sessão**, então você sempre sabe quem está perguntando.

  [▶ Demonstração](https://github.com/user-attachments/assets/5a7c5aa6-06ac-4ff8-9bcb-9855ae1ad605)

- ✨ **Tabelas legíveis.** Quando o Claude responde com uma tabela, ela chega no Telegram em **colunas alinhadas**, e não num monte de barras.

  Mensagem longa continua nas seguintes, com negrito e código preservados.

  [▶ Demonstração](https://github.com/user-attachments/assets/5a9e79ce-7a40-4094-88d8-8ce64b9e3ec9)

- ✨ **Veja a ideia antes de construir.** Com as ilustrações ligadas, o Claude mostra a **ideia visual** num quadro, o hoje ao lado de cada proposta, e pergunta qual construir.

  [▶ Demonstração](https://github.com/user-attachments/assets/c3b2413a-6336-4ec0-811a-58d380221746)

- ✨ **Permita ou negue pelo celular.** Os pedidos de permissão chegam com os botões **See more**, **Allow** e **Deny**, segurados enquanto você está ativo no terminal.

  [▶ Demonstração](https://github.com/user-attachments/assets/11c3b732-b656-4aca-9b1b-fc50dfd6395d)

- ✨ **Mensagens na hora que você quer.** Escolha um **atraso**, um só ou um por tipo, e um **horário de silêncio** que segura as mensagens; o `bcct release` manda na hora o que está segurado.

- ✨ **Um lembrete para escolhas pela metade.** A pergunta de escolha múltipla com opções marcadas e sem Concluir ganha **um lembrete**, em resposta a ela.

- ✨ **O seu idioma.** Mensagens em **inglês ou português do Brasil**, escolhido no setup.

- ✨ **Tabelas nativas.** A tabela de uma resposta ou edição do Claude chega como **tabela nativa do Telegram**: cabeçalho, bordas e listras, números alinhados à direita. Uma tabela longa é dividida e repete o cabeçalho.

  Leia os resultados no celular, sem um monte de barras.

  [▶ Demonstração](https://github.com/user-attachments/assets/0bac35c3-3192-4430-a177-702f0801e956)

- ✨ **Citar um trecho.** Selecione parte de uma mensagem do bot antes de responder, e **só esse trecho** chega ao Claude como contexto.

  Aponte o passo que você quer dizer, sem copiá-lo de volta.

  [▶ Demonstração](https://github.com/user-attachments/assets/c2e2bb90-3988-4cb6-858b-0e34faa0c809)

## 🎙️ Transcrição de voz

- ✨ **Fale em vez de digitar.** Mande um **áudio**; ele é transcrito **na sua máquina** e chega ao Claude como texto.

  Nada vai para um serviço de transcrição.

  [▶ Demonstração](https://github.com/user-attachments/assets/7db93347-1fcc-4f46-8ba1-0492ae663c19)

## 🧰 Setup, saúde e atualização

- ✨ **Configure com um comando.** O `npx @pedromondek/better-claude-code-telegram` guia você pelo idioma, o token do bot e o pareamento.

  No fim, ele confere tudo, e cada etapa roda de novo sozinha (`bcct setup delay`) ou pelos comandos `/bcct:`.

  [▶ Demonstração](https://github.com/user-attachments/assets/3ae10c55-24f1-43c1-b1f7-3a34b005b43c)

- ✨ **Telegram só quando você pede.** O `claude --telegram` abre a sessão com o Telegram, e o `claude` comum segue como antes; o `/resume` troca de conversa sem desligar.

- ✨ **Confira e conserte.** O `bcct health` confere a instalação, o bot, o pareamento e a proteção do token, e o `bcct health --fix` conserta o que dá.

- ✨ **Atualize e remova sem sobra.** O `bcct update` atualiza os plugins e o binário, mostrando o que muda e perguntando antes; o `bcct uninstall` remove só o que o setup pôs.

- ✨ **Linux, macOS e Windows.** Linux e macOS em x64 e arm64, e Windows nativo com suporte básico.

- ✨ **Atualize sem o bcct no PATH.** O `npx @pedromondek/better-claude-code-telegram update` atualiza os plugins e o binário, como o `bcct update`.

- ✨ **Guias e a lista de funcionalidades.** O README e os guias explicam **setup, atualização, como o bcct funciona e o Windows**, e a página de Funcionalidades lista **todas as funcionalidades**, com a demonstração quando ela existe.

- ✨ **Instale sem Node.** Um **comando de uma linha** baixa o binário da sua plataforma, confere com o `checksums.txt` do Release e roda o setup: `curl … | sh` no Linux, no macOS e no WSL, e um do PowerShell no Windows.

  O alerta de instalação de cada Release mostra o comando daquela versão, e o README o lista com o download manual.

## 📊 Status line

- ✨ **O Telegram na sua status line.** Um indicador opcional mostra se o Telegram está **conectado, conectando ou fora**.

  [▶ Demonstração](https://github.com/user-attachments/assets/f3b6a992-3425-469c-a48a-c0435dc2a57d)

## 🧰 Setup, health e atualização

- ✨ **Atualizações automáticas.** O setup liga a **atualização automática do Claude Code** para o bcct, e o plugin traz o **binário da mesma versão** em segundo plano, conferido pelo hash que ele carrega.

  Um download que falha é tentado de novo depois, e o início da sessão diz o motivo.

  [▶ Demonstração](https://github.com/user-attachments/assets/aacf4e6c-8ad9-495f-86d2-aa4e66d94b7a)

- ✨ **Modo de atualização.** Escolha **só as versões estáveis** (padrão) ou **toda versão nova** (alpha, beta, rc e estável), no setup ou com o `/bcct:update-mode`.

  Voltar para estável numa versão de teste mais nova volta para a estável mais nova, com um aviso antes.

- ✨ **Só escopo de usuário.** O bcct funciona no **escopo de usuário**: o `bcct update` para antes de trocar o canal quando um plugin do bcct está instalado num projeto, e diz como mover.

- ✨ **Aviso de opções novas.** Depois de uma atualização, o bcct diz **quais opções do setup ainda não têm resposta**: o `bcct setup --pending` lista quais são, e o `bcct setup <etapas>` pergunta só essas.

  [▶ Demonstração](https://github.com/user-attachments/assets/1d4fd15f-fc88-4100-bed1-2cae10940f56)

- ✨ **Aviso de versão nova.** Uma vez por dia, fora da sessão, o bcct confere se há **versão nova no seu modo** e avisa no Telegram uma vez, com o resumo e o link da Release; o `bcct health` também mostra.

  [▶ Demonstração](https://github.com/user-attachments/assets/0d5ee841-51ce-4874-9f79-b181d9fd821e)

- ✨ **Prévia de links.** Uma etapa nova do setup, **desligada por padrão**: os links das mensagens do bot e das respostas do Claude deixam de abrir uma prévia grande. Ligue com `/bcct:link-previews`.

  O chat fica curto, e o link continua a um toque.

- ✨ **Aviso de opções novas como anúncio.** Depois de uma atualização, o início da sessão mostra **uma linha por opção** sem resposta, com o que ela faz e o comando `/bcct:` dela, depois o comando do terminal e como desligar o aviso.

  Escolha só o que é novo, direto pelo comando da linha.

  [▶ Demonstração](https://github.com/user-attachments/assets/0239d33e-7b8f-47dc-8454-af1c32e4c844)
