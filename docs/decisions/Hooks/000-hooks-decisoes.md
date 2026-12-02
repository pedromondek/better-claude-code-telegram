# Hooks — Decisões

## Resumo

Fonte **canônica** das decisões do plugin `telegram-hooks`: como as instâncias do Claude Code da máquina chegam ao Telegram e como a resposta volta ao terminal. Cada arquivo descreve a decisão **no estado atual** — o que foi decidido, por quê e o que foi descartado — sem histórico cronológico.

Convenção: **um arquivo por decisão** (`NNN-slug.md`), no formato **Decisão · Porquê · Descartado**. Este arquivo (`000`) é o índice.

## Decisões

| #                                                    | Decisão                                                             | Versão | Por         | Criado           | Atualizado       |
| ---------------------------------------------------- | ------------------------------------------------------------------- | ------ | ----------- | ---------------- | ---------------- |
| [001](001-askuserquestion-pelo-permissionrequest.md) | AskUserQuestion respondido pelo Telegram via hook PermissionRequest | 2      | pedromondek | 2026-10-19 01:16 | 2026-11-15 20:22 |
| [002](002-leitura-do-fim-da-transcricao.md)          | Hooks leem só o fim da transcrição, numa janela que cresce          | 1      | pedromondek | 2026-12-02 13:49 | —                |
