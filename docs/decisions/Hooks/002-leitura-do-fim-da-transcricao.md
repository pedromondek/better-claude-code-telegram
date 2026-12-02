# 002. Hooks leem só o fim da transcrição, numa janela que cresce

> **Versão:** 1 · **Decidido por:** pedromondek
> **Card:** [#79](https://github.com/pedromondek/better-claude-code-telegram/issues/79)
> **Branch:** `0079-read-only-the-tail-of-the-transcript-in`
> **Criado em:** 2026-12-02 13:49 · **Atualizado em:** —
> **Âncoras:** `rust/crates/bcct/src/hook.rs` (`TRANSCRIPT_WINDOW`, `WINDOW_GROWTH`, `transcript_entries`, `read_tail_until`, `holds_the_turn_start`, `holds_the_name`)

**Decisão:** os hooks `permission`, `stop` e `stop-failure` leem só o fim do `transcript_path`, numa janela de 256 KiB que cresce 4 vezes a cada passo até 64 MiB, ou até o início do arquivo, enquanto falta nela o que o hook usa: o começo do turno (uma entrada `user`, para o contexto da pergunta) e um título (`agent-name`, `custom-title` ou `ai-title`, para o nome da sessão), que a instância `--telegram` não usa. O buffer tem o tamanho exato da janela, a leitura fica limitada ao tamanho que o arquivo tinha no início (o Claude Code acrescenta linhas enquanto o hook lê) e a linha cortada no começo da janela é descartada antes da decodificação.

**Porquê:** carregar o arquivo inteiro na memória fez o kernel matar o hook `stop` cinco vezes numa máquina com transcripts de 8 GB, levando outros processos junto. Medido em transcripts reais de 90 MB a 3,5 GB: o que o hook usa fica a menos de 20 KB do fim, e o Claude Code regrava os três tipos de título juntos, a cada turno. Com a janela, o pico do hook fica em cerca de 11 MB em transcripts de 200 MB, 3,5 GB e 10 GB, e em cerca de 235 MB no pior caso real (os últimos 119 MB de uma sessão sem nenhum título). A doc oficial de hooks do Claude Code não fixa limite para ler o transcript e indica o `last_assistant_message` no `Stop`, que o hook já usa para a mensagem; só o `PermissionRequest` não traz a conversa na entrada.

**Descartado:** ler o arquivo inteiro — a memória acompanha o tamanho da sessão até o OOM. Os últimos 4 MB fixos — um turno que grava mais de 4 MB de saída depois do título perde o nome da sessão e o começo do turno. 1 MB fixo — o mesmo, com linhas reais de até 1,3 MB. Ler linha a linha de trás para frente — mais código para o mesmo resultado que a janela já dá.
