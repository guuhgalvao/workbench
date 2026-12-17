# Fase 1 — Saneamento

Leia `CLAUDE.md`, a seção "Fase 1" de `docs/plan.md`, `docs/spec/profile.json` e `docs/reports/phase-0.md`.

## Etapa 1 — Investigação e plano (somente leitura)

- Releia o relatório da fase 0 e liste qualquer divergência que afete esta fase (download ausente, checksum, personalização de php.ini fora do perfil, outras entradas de PHP no PATH do sistema).
- Abra o `php.ini-development` de cada versão-alvo (depois do download, na etapa 2) e confirme os nomes das chaves que o perfil vai alterar.
- Apresente o desenho dos 8 scripts: parâmetros, o que cada um imprime em modo simulação, como desfaz e onde guarda o backup.

Pare e espere minha aprovação antes de escrever os scripts.

## Etapa 2 — Execução, passo a passo

- Escreva os scripts em `scripts\phase1\`, com simulação por padrão e `-Apply` para aplicar, compatíveis com Windows PowerShell 5.1.
- Rode cada script primeiro em simulação e me mostre a saída. Rode com `-Apply` só depois do meu "ok", um script por vez, na ordem do plano.
- Para cada `php.ini` gerado, mostre o diff contra o arquivo antigo antes de gravar.
- O script `05-system-path-ADMIN.ps1` eu executo num PowerShell elevado. Você me passa o comando exato e espera eu colar a saída.
- Depois do script 06, peça para eu abrir um terminal novo e rodar o `04-validate-php.ps1` e um `where php`.
- Antes do script 08, peça para eu renomear `C:\laragon` e `C:\composer` (ex.: `C:\laragon.off`) e validar de novo.

## Critérios de aceite

Os da Fase 1 em `docs/plan.md`, todos verificados com saída de comando no relatório.

## Limites

- Nada é apagado. "Tirar de uso" = mover para `C:\workbench\_archive\`.
- Não toque no PATH do sistema: isso é só pelo script 05, que eu rodo.
- Pare e pergunte nos casos listados em "Pare e pergunte se" da Fase 1.

## Entrega

`docs/reports/phase-1.md` com o que foi aplicado, a saída das validações, como desfazer cada passo e as pendências. Commits em inglês (ex.: `feat(scripts): add phase 1 sanitization scripts`). Pare.
