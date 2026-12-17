# Fase 6 — Identidade, bandeja e perfil editável

Leia `CLAUDE.md`, a seção "Fase 6" de `docs/plan.md` (e "Fases seguintes", acima dela), `docs/spec/profile.json` e os relatórios em `docs/reports/` (sobretudo `phase-4.md` para o visual e o ícone, e `phase-5.md` para o gerador de php.ini e a tela de extensões).

## Etapa 1 — Investigação e plano (somente leitura)

- O ícone e o símbolo já foram aprovados: as fontes estão em `docs/design/icon/` (leia o README). Proponha a paleta do projeto a partir do gradiente do ícone: tokens `--brand-*` para os temas claro e escuro, com o contraste conferido.
- Confira na documentação do Tauri 2 como abrir a janela com o clique direito na bandeja e o menu com o esquerdo. Se o Tauri não permitir, proponha o caminho nativo (`TrackPopupMenu`).
- Proponha a estrutura dos grupos da bandeja e da barra lateral.
- Proponha o formato do arquivo de ajustes por versão (`etc\php\overrides\<versão>.json`), como o gerador de php.ini passa a combinar perfil + ajustes, e a migração das diferenças que existem hoje.
- Esboce (texto ou ASCII) a tela "Perfil do PHP" e o diálogo "Salvar e aplicar a todas".
- Traga as decisões marcadas como **Decidir** na fase 6, com a sua recomendação.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Núcleo primeiro (perfil editável, ajustes por versão, gerador combinado), com testes em raiz falsa; depois a CLI; depois a janela e a bandeja.
- O ícone e as cores: me peça para conferir no app rodando antes de seguir.

## Critérios de aceite

Os da Fase 6 em `docs/plan.md`.

## Limites

- Nenhum php.ini é gravado sem backup datado e sem o diff antes (regra 3), inclusive no "Salvar e aplicar a todas".
- Nenhuma dependência nova sem me perguntar.
- O visual final é aprovado por mim.

## Entrega

`docs/reports/phase-6.md`. Commits em inglês. Pare.
