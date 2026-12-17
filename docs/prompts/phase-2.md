# Fase 2 — Núcleo e CLI

Leia `CLAUDE.md`, a seção "Fase 2" de `docs/plan.md`, `docs/spec/profile.json` e os relatórios em `docs/reports/`.

## Etapa 1 — Investigação e plano (somente leitura)

- Confira o estado real depois do saneamento: nomes das pastas em `bin\php`, alvo da junção, PATH do usuário (bruto + tipo).
- Proponha a estrutura do workspace Cargo, os módulos de `workbench-core` com as assinaturas públicas principais, o tratamento de erros e a estratégia de testes (registro falso em `HKCU\Software\WorkbenchTest\Environment`, pastas temporárias).
- Liste as versões dos crates que pretende usar.

Pare e espere minha aprovação.

## Etapa 2 — Execução

- Implemente módulo a módulo, com testes antes de passar para o próximo.
- Implemente a CLI `wb` com os comandos do plano. Nenhum comando grava no registro real sem uma flag explícita.
- Preencha a seção "Comandos" do `CLAUDE.md` (build, test, lint).

## Critérios de aceite

Os da Fase 2 em `docs/plan.md`, mais `cargo clippy` sem avisos.

## Limites

- Dependências fora da lista do CLAUDE.md: pergunte antes.
- Testes nunca tocam o PATH real nem `bin\php` real.

## Entrega

`docs/reports/phase-2.md` (o que existe, como rodar, como testar, pendências). Commits em inglês. Pare.
