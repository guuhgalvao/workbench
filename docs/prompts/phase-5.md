# Fase 5 — Gerenciamento de versões

Leia `CLAUDE.md`, a seção "Fase 5" de `docs/plan.md`, `docs/spec/profile.json` e os relatórios em `docs/reports/`.

## Etapa 1 — Investigação e plano (somente leitura)

- Releia o formato atual do `releases.json` e da pasta `archives`, e onde obter o SHA-256 de cada arquivo.
- Proponha o fluxo de download (fila, progresso, cancelamento, retomada ou não), a extração atômica e a geração do php.ini pelo perfil, reaproveitando o que os scripts da fase 1 já fazem.
- Proponha o fluxo de "apagar" (confirmação, Lixeira) e de "atualizar patch".

Pare e espere minha aprovação.

## Etapa 2 — Execução

- Implemente no núcleo primeiro (com testes usando arquivos locais de exemplo), depois na CLI (`wb php install|update|remove`), depois na janela.
- Download real só para validar no fim, e com a minha confirmação.

## Critérios de aceite

Os da Fase 5 em `docs/plan.md`.

## Limites

- Apagar sempre para a Lixeira, nunca a versão ativa, sempre com confirmação na interface.
- Downloads só das origens oficiais listadas no CLAUDE.md.

## Entrega

`docs/reports/phase-5.md`. Commits em inglês. Pare.
