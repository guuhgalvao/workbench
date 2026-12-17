# Fase 3 — App na bandeja

Leia `CLAUDE.md`, a seção "Fase 3" de `docs/plan.md` e os relatórios em `docs/reports/`.

## Etapa 1 — Investigação e plano (somente leitura)

- Consulte a documentação atual do Tauri 2 para: ícone e menu de bandeja, criar e destruir janelas em tempo de execução, `data_directory` do WebView, plugin `single-instance`, e como impedir que o app encerre quando a última janela fecha.
- Proponha a estrutura (`src-tauri` usando `workbench-core`; front React 19 + Vite + TS), os comandos Tauri expostos e como o menu se atualiza após uma troca.
- Diga como vai medir a memória em repouso (processos e working set).

Pare e espere minha aprovação.

## Etapa 2 — Execução

- Crie o app, implemente a bandeja e os itens do menu do plano.
- "Integrar a este PC" e "Desconectar deste PC" usam o núcleo, com confirmação.
- Gere o build de release e copie para `C:\workbench\Workbench.exe` só depois de eu aprovar.

## Critérios de aceite

Os da Fase 3 em `docs/plan.md`, com as medições registradas no README.

## Limites

- Nenhum dado em `%APPDATA%` ou `%LOCALAPPDATA%`; confira essas pastas antes e depois de rodar o app.
- Sem bibliotecas de UI além das listadas no CLAUDE.md.

## Entrega

`docs/reports/phase-3.md`. Commits em inglês. Pare.
