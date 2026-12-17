# Fase 17 — Interface nova e idiomas

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase;
  - a "Estrutura do código (fase 16)";
  - a regra 7 (dependências).
- **`CONTRIBUTING.md`:** o fluxo de branch, PR e CI.
- **Em `docs/plan.md`:** a seção "Fase 17" e a "Próximas fases — proposta de 03/12/2026", sobretudo a avaliação de quatro itens:
  - "Interface no estilo PowerToys / Ajustes do Windows 11";
  - "Painel como dashboard";
  - "Multilíngue (idioma do sistema)";
  - "Perfil do PHP dentro de PHP".
- **O relatório `docs/reports/phase-16.md`:**
  - a estrutura nova do front (`src/features/<área>/` com `api.ts` e `mock.ts`);
  - por que o `text.ts` ficou inteiro;
  - os `import type` do `lib/api.ts`;
  - os scripts de conferência (`scripts/phase16/check-unchanged.ps1`, `screens.mjs`, `literals.mjs`) e os problemas que eles tiveram.

A interface está só em pt-BR e já usa os tokens do WinUI (`src/styles/tokens.css`), a Mica e a fonte Segoe Fluent Icons (`FluentIcon`). As peças comuns estão em `src/components/Settings.tsx`: `PageHeader`, `SettingsGroup`, `SettingsCard`, `Expander`, `ExpanderRow` e `InfoBar`. A barra lateral (`NavPane.tsx`) é por grupos.

Os textos estão espalhados:
- **no front:** cerca de 40 arquivos com texto em português, mais os 835 linhas do `src/lib/text.ts`;
- **no app Rust:** cerca de 170 textos em 22 arquivos, quase todos no `dialog.rs` (os TaskDialogs), no `tray.rs` e no `tray/menu.rs`;
- **no núcleo:** as mensagens de erro (`thiserror`) são em inglês e chegam à interface.

Esta fase faz quatro coisas juntas, para cada tela ser mexida uma vez só:
- o visual no estilo PowerToys e Ajustes do Windows 11;
- a navegação nova;
- o Painel como dashboard;
- os idiomas, pt-BR e inglês.

A versão sobe para `0.17.0` no fim.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório; criar branches ou tags; abrir PR; mudar nada no GitHub.
- **Pode:** ler o código e o histórico; rodar os testes, os builds e o modo navegador (`npm run dev`, com o Node 24 à frente do PATH); tirar prints; olhar os aplicativos do próprio Windows como referência.

**O mapa de hoje**
- As 20 telas:
  - o que cada uma mostra;
  - que peças usa;
  - onde foge das peças comuns: cartões feitos à mão, espaçamentos e títulos diferentes, diálogos com formatos diferentes.
- A navegação e as dependências dela:
  - os ids de página, que são um contrato entre a bandeja e o front: o `window::open_page`, o evento `navigate`, a página inicial do `window.rs` e os itens da bandeja que abrem telas;
  - os subitens (pnpm, uv, Extensões, MySQL, PostgreSQL);
  - os "em breve";
  - o contador de erros do Diagnóstico.
- O Painel de hoje (`features/dashboard/ServicesPage.tsx`): os cartões e de onde vem cada dado.
- **Os textos:**
  - onde estão: front, app Rust, núcleo;
  - quantos são;
  - como são montados: concatenação, plurais à mão, `title`/`aria-label`, datas, números e tamanhos.
  - Os textos do Diagnóstico já são montados por código (`text.ts`, a partir de `code`, `subject` e `deviation`). Diga se o mesmo vale para os erros do núcleo que chegam à tela, ou como eles aparecem em inglês hoje.
- **A referência visual:** o PowerToys (se estiver instalado) e o app Ajustes do Windows 11, vistos no PC. Inclua:
  - a barra lateral com ícones coloridos por área;
  - o cabeçalho de página com ilustração e descrição;
  - os "SettingsCard" e os "SettingsExpander";
  - as subpáginas com trilha (breadcrumb);
  - a busca;
  - o tema claro e o escuro.

  É **inspiração**: nada de copiar ilustrações, ícones ou outros recursos da Microsoft ou do PowerToys. As ilustrações são nossas, em SVG, e o símbolo é o `public/mark.svg`.

**A proposta**
1. **A navegação:**
   - a árvore nova, com os grupos e o "Perfil do PHP" dentro de PHP, ao lado de Extensões;
   - as subpáginas e a trilha;
   - uma busca, se valer a pena;
   - o que muda na bandeja para acompanhar;
   - como os ids de página continuam valendo, ou como são mapeados, sem quebrar o `navigate` e a página inicial.
2. **As peças comuns:**
   - o conjunto padronizado: cabeçalho de página, cartão, expander, barra de aviso, listas, diálogos, estados vazios e de carregamento;
   - onde ficam e o que muda em cada tela;
   - se alguma peça precisa de um pacote novo (Radix ou outro). Isso é dependência nova e passa por mim.
3. **O Painel como dashboard:**
   - os cartões por área: serviços, versões ativas, sites e compartilhados, projetos com pendências, espaço, downloads em andamento;
   - as ações rápidas;
   - a ordem dos cartões salva em `data\settings.json`. Diga a chave e como um arquivo antigo continua lendo.
4. **Os idiomas:**
   - **A biblioteca do front:** compare `i18next` + `react-i18next`, outra biblioteca e um catálogo próprio sem dependência, que teria de cobrir as tipagens das chaves no TypeScript, a interpolação e os plurais pelo `Intl.PluralRules`. Pese o tamanho, os plurais, as tipagens e a manutenção, e traga a recomendação. Uma biblioteca é dependência nova e precisa da minha aprovação.
   - **O Rust do app:** um catálogo para a bandeja, os TaskDialogs e o título da janela. Diga se é um módulo próprio ou um crate (dependência nova).
   - **O idioma:**
     - vem do Windows (`GetUserDefaultUILanguage`), com a troca em Ajustes;
     - fica em `data\settings.json`;
     - a bandeja e a janela trocam juntas, sem reiniciar (se possível; diga como).
   - **Onde ficam os catálogos:** por feature (`features/<área>/`) ou num lugar só, e a convenção dos nomes das chaves.
   - **Datas, números e tamanhos** pelo `Intl`, no idioma escolhido.
   - **A CLI continua em inglês** e com as mesmas saídas.
   - **Os erros do núcleo:** como aparecem nos dois idiomas. Por código (como os achados do Diagnóstico) ou mostrados como estão, em inglês; recomende.
5. **O modo navegador:**
   - o `mock.ts` e a troca de idioma e de tema para conferir as telas;
   - os prints do `screens.mjs` nos dois idiomas e nos dois temas.
6. **O README:** os prints novos (`docs/images`). Em inglês no `README.md` e em português no `README.pt-BR.md`, ou um conjunto só; recomende.
7. **Acessibilidade:**
   - teclado (a ordem do Tab e o foco visível);
   - os `aria-label` traduzidos;
   - o contraste nos dois temas;
   - o modo de alto contraste do Windows, se a Mica e os tokens o respeitam.
8. **O corte:**
   - uma fase só ou duas partes (por exemplo, interface e navegação primeiro, idiomas depois); o corte em PRs; o custo de CI com a cota medida nas fases 15 e 16.
   - Cada PR tem de deixar o app usável e o CI verde.

**As garantias** (diga como cada uma é conferida, de preferência por script, reaproveitando o `scripts/phase16`):
- os comandos e os eventos do Tauri, o `wb --help` e as saídas da CLI iguais aos de antes (o `check-unchanged.ps1`);
- os testes das fases anteriores passando sem mudar as asserções;
- **nenhum texto esquecido fora dos catálogos:**
  - um script que acha literais em português (e em inglês visíveis) no front e no app;
  - use um lexer de verdade: o `literals.mjs` se perdia com as crases dos comentários;
- **nenhum texto do pt-BR perdido na mudança para o catálogo:** o conjunto dos textos de antes comparado com o catálogo pt-BR de depois, com a lista das mudanças de propósito;
- os prints de todas as telas nos dois idiomas e nos dois temas, olhados um a um, sem texto cortado ou estourado (o inglês e o português têm tamanhos diferentes).

**Decidir:** traga a sua recomendação para cada item da proposta (1 a 8), com as dependências novas que pedir, uma por uma, e o motivo.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. o "antes": os prints e os textos de hoje;
  2. as peças comuns e a navegação;
  3. as telas, uma área por vez;
  4. o Painel;
  5. a base do i18n (front e Rust) e a troca de idioma em Ajustes;
  6. os textos, uma área por vez;
  7. a bandeja e os diálogos;
  8. os prints do README;
  9. o `CLAUDE.md`:
     - a seção "Idioma", em que a UI deixa de ser só pt-BR;
     - a "Stack", com o que eu aprovar;
     - a "Estrutura do código";
     - as telas e os comandos novos;
  10. o README;
  11. a versão `0.17.0` e a release `v0.17.0`.
- **Cada passo no GitHub é confirmado por mim, um por um:**
  - o primeiro push de um branch;
  - abrir cada PR;
  - o merge de cada PR (o merge é meu, ou seu só com o meu ok para aquele PR);
  - criar a tag da release.
  - Não apague branch, tag ou release sem o meu ok.
- Os testes das fases anteriores têm de continuar passando no PC e no CI, sem mudar as asserções. Se um teste precisar mudar além de um texto da interface, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real;
  - um `npx tauri dev` com a raiz real dividiria o pipe e os serviços com ele;
  - para ver o app compilado, use uma raiz falsa (`--root`, a janela "Workbench (teste)"; os `fake-root.ps1` das fases anteriores) ou me peça para fechar a bandeja e trocar o executável;
  - a maior parte da conferência é no modo navegador.
- **Lições das fases anteriores:**
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - não dê a funções nomes de aliases;
    - no 5.1, um array JSON de um elemento vem como objeto: desenrole com `ForEach-Object`;
    - um `| Select-Object -First N` mata o processo filho.
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Python estragam barras invertidas: para strings com `\`, use o Edit ou o Write;
    - `git status` regrava o índice: use `git --no-optional-locks status` (a opção é do `git`, antes do subcomando);
    - o `curl.exe` do Windows precisa de `--ssl-no-revoke` para os sites com a CA local.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`, não o caminho;
    - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa);
    - o Node ativo no PC é o 16: o `npm run typecheck`, o `npm run dev` e o `npm run build` rodam com o Node 24 à frente do PATH do comando (ou com a configuração `vite-node24` do `.claude\launch.json`), sem trocar o `current`.
  - **O CI:**
    - o runner tira os arquivos com `core.autocrlf=true`, e o runner é lento e compartilhado: teste que depende de tempo precisa de um critério de "pronto";
    - um run sem cache custa ~16 min de Windows; com o cache da `main`, ~4 min;
    - um PR só de `docs/` e `*.md` não roda o CI;
    - junte os commits antes do push e evite reruns à toa.
  - **Conferência:**
    - confira no próprio programa e no próprio GitHub, não pela documentação;
    - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
    - não imprima conteúdo pessoal na saída: senhas, tokens, valores de `.env`.
  - **Build:**
    - depois de trocar os ícones, rode `cargo clean --release -p workbench-app`, porque o Cargo não percebe a troca;
    - o build no PC deixa o `target\` grande: diga o tamanho na limpeza de fim de fase.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, e só o que eu aprovar sai;
  - o `CLAUDE.md` e os dois READMEs atualizados.

## Critérios de aceite

Os da Fase 17 em `docs/plan.md`.

## Limites

- **Comportamento:** nada muda fora da interface.
  - A CLI continua em inglês, com as mesmas saídas.
  - Os comandos e eventos do Tauri mantêm os nomes. Um novo, só para o idioma ou a ordem do Painel, e dito no plano.
  - Os formatos de arquivo só ganham chaves novas no `data\settings.json`, lidas também de um arquivo antigo.
- Nenhuma dependência nova (crates, pacotes npm, Actions, fontes) e nenhuma origem de download nova sem me perguntar.
- Nenhum recurso copiado de produtos da Microsoft ou de terceiros: ilustrações, ícones e textos são nossos. A fonte Segoe Fluent Icons é a do Windows, como hoje.
- Nada que exija administrador.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-17.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
