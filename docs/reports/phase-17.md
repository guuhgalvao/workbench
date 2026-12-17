# Fase 17 — Relatório: interface nova e idiomas

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

A interface ganhou o visual do PowerToys e dos Ajustes do Windows 11, a navegação nova (com o "Perfil do PHP" dentro de PHP), o Painel como dashboard e os idiomas: pt-BR e inglês na janela, na bandeja, nos TaskDialogs e no título. A CLI continua em inglês e com as mesmas saídas, e nenhum id de página, comando ou evento do Tauri que já existia mudou de nome. Entraram três comandos (`set_language`, `set_theme`, `set_dashboard`) e três chaves no `data\settings.json` (`language`, `theme`, `dashboard`), todas só gravadas quando mudam.

O plano aprovado está na seção "Fase 17" do `docs/plan.md` e no plano da Etapa 1 (05/12/2026). As decisões do mantenedor:
- **Sem dependência nova:** um runtime próprio de i18n no front e no app, com os catálogos no formato i18next JSON v4 (pronto para as plataformas de tradução e para outros idiomas). Só a *feature* `Win32_Globalization` do crate `windows`, que já era usado.
- **O seletor de tema em Ajustes** (o do Windows, Claro, Escuro), pedido como acréscimo.
- **O corte em 9 PRs**, numa fase só.
- A busca na barra lateral, os erros do núcleo em inglês embaixo de um título traduzido e o "0 erros" do pt-BR (pela forma `_zero`).

## 1. O que foi feito, por PR

| PR | O que entrou |
|---|---|
| #14 `feat/i18n-base` | O runtime do front (`src/lib/i18n.ts`: chaves tipadas a partir do pt-BR, plurais do CLDR pelo `Intl.PluralRules` com o `_zero`, o inglês como reserva, os outros idiomas por `import()`); o `src/lib/format.ts` (datas, números e tamanhos pelo `Intl`); o `src-tauri/src/i18n.rs` com o `app.json` (a bandeja, os TaskDialogs, o título e os erros do app) e a `struct Texts` gerada pelo `scripts/i18n/app-texts.mjs`; as chaves `language` e `theme`, os comandos `set_language` e `set_theme`; os tokens com `light-dark()` e `data-theme`; Idioma e Tema em Ajustes; o modo navegador (`?lang`, `?theme`, `?page` e a barra de desenvolvimento); os scripts `texts.mjs` e `screens.mjs`. |
| #15 `feat/ui-foundation` | O registro das páginas (`src/lib/pages.ts`), a barra lateral nova (ícones nas cores de área, a busca "Localizar uma configuração", Ctrl+F ou Ctrl+E), a trilha, as ilustrações próprias (SVG em TSX, nas cores de área e no tema), as peças comuns em `src/components/settings/` (`SettingsList`, `DataTable`, `EmptyState`, `LoadingState`, `StickyBar`, `Segmented`) e o `ConfirmDialog`; o foco duplo do WinUI, o link "Pular para o conteúdo", o bloco `forced-colors` e as propriedades lógicas (para um idioma da direita para a esquerda). |
| #16 `feat/ui-languages` | PHP, Extensões, Perfil do PHP, Node, pnpm, Python e uv, com o `Downloads`, o `VersionDialogs` e o `ToolParts`: o visual e os textos juntos. Os estágios da fila foram para `src/lib/stages.ts` e os problemas do perfil para `src/features/php/text.ts`. |
| #17 `feat/ui-services` | Bancos, MySQL, PostgreSQL e E-mail, com o `ServiceCard` e o `StatusIcon`. |
| #18 `feat/ui-web-projects` | Sites, Domínios e HTTPS, Nginx, Compartilhar, Projetos, Novo projeto e Excluir projeto; o `PageHeader` passou a quebrar as ações para baixo do título numa janela estreita. |
| #19 `feat/ui-system` | Diagnóstico, `FixDialog`, Limpeza e Ajustes. O `src/lib/text.ts` saiu: os achados do Diagnóstico são montados em `src/features/doctor/text.ts`, com o catálogo `doctor`. |
| #20 `feat/dashboard` | O Painel novo (seção 3), a chave `dashboard` e o `set_dashboard`; o `SettingsCard` passou a descer os controles para baixo do texto num cartão estreito. Com ele, o `texts.mjs check`, o `parity` e o `compare` saem com 0. |
| `docs/phase-17` | Os prints do README, os dois READMEs, o `CLAUDE.md`, este relatório e o `contrast.txt` do `screens.mjs`; as correções que os prints e o app compilado pediram (o contraste do `--fg-3`, os ícones de estado no alto contraste, o idioma e o tema lidos ao abrir a janela, o erro no cartão `Versões ativas`) e a limpeza de fim de fase. |
| `chore/release-0.17.0` | A versão `0.17.0` (seção 9). |
| `feat/nav-icons` | Os ícones coloridos das páginas e a barra lateral em accordion, pedidos antes da tag (seção 14). |

## 2. Idiomas

- **Onde ficam os textos:** `src/locales/<idioma>/<área>.json`, uma área por feature (`cleanup`, `dashboard`, `databases`, `doctor`, `mail`, `node`, `php`, `projects`, `python`, `settings`, `versions`, `web`), mais `common` (barra lateral, peças, fila, estados) e `app` (o Rust). São 2.172 chaves no front, todas nos dois idiomas.
- **O idioma:** sem escolha, o do Windows (`GetUserDefaultUILanguage`; o português dá pt-BR, o resto dá inglês). Ajustes > Aparência > Idioma grava `language` e troca a janela, o menu da bandeja e o título sem reiniciar; a janela recebe o idioma antes de pintar (o `init_script` grava `__WB_LANG` e o `<html lang>`), sem piscar em português.
- **O tema:** Ajustes > Aparência > Tema grava `theme`; a Mica e a barra de título acompanham pelo `window.set_theme`. O menu da bandeja e os TaskDialogs são nativos e seguem o Windows.
- **Os erros do núcleo** continuam em inglês, no detalhe (`<code>` que se pode copiar) de uma barra com o título traduzido. Os erros que o **app** monta estão no `app.json`.
- **Datas, números e tamanhos** pelo `Intl`, no idioma escolhido: não sobrou `'pt-BR'` fixo no código.
- **Um idioma novo** é uma pasta em `src/locales` com os mesmos arquivos (o que faltar cai para o inglês) e o idioma na lista do `i18n.ts` e do `i18n.rs`; o `texts.mjs parity` mostra a cobertura.

## 3. O Painel

- **Faixa de estado:** os serviços rodando, os erros do Diagnóstico e os trabalhos na fila, cada pílula abrindo a sua tela.
- **Acesso rápido:** Novo projeto, Terminal (com o PHP, o Node e o Python ativos), Sites, Diagnóstico, Analisar o espaço e Caixa de e-mails (só com o Mailpit instalado). Todos usam comandos que já existiam. "Abrir a pasta `www`", que estava no plano, ficou de fora: não há comando para abrir uma pasta qualquer, e um comando novo só para isso não valia a mudança no contrato.
- **Cartões** (`features/dashboard/cards.tsx`), em duas colunas a partir de ~770 px de largura (uma, abaixo disso): serviços do Workbench (a largura toda, com Iniciar/Parar todos), versões ativas, sites (com os compartilhados agora), projetos com pendências, a fila, Diagnóstico, espaço, DNS e os serviços do Windows.
- **Personalizar:** cada cartão ganha "Mover para cima", "Mover para baixo" e "Ocultar"/"Mostrar" (acessíveis pelo teclado, com `aria-label` próprio) e pode ser arrastado (drag-and-drop do HTML, sem biblioteca). "Restaurar padrão" volta à ordem do app.
- **A ordem:** `data\settings.json`, chave `dashboard` (`order` e `hidden`, os ids dos cartões). Um arquivo antigo, sem a chave, lê a ordem do app e fica igual ao ser salvo; um id desconhecido (de um Workbench mais novo) fica guardado e é ignorado na tela; um cartão novo que a ordem salva não cita entra no lugar padrão (`layout.ts`, `arrange`). Teste: `dashboard_order_round_trip`.

## 4. As garantias

| Garantia | Resultado |
|---|---|
| Testes, `wb --help`, saídas da CLI, perfil, `cargo doc` | `scripts\phase16\check-unchanged.ps1 -Action Compare -Skip literals,screens` contra o "antes" (`fa50d21`): **iguais** o `help`, o `outputs`, o `profile` e o `doc`. Os testes só ganharam os novos (`closest_language`, `complete_catalogs_have_every_text`, `fill_and_plurals` no app; `language_and_theme` e `dashboard_order_round_trip` no núcleo): 1 → 4 e 352 → 354, nenhum sumiu. |
| Nomes do Tauri | Entraram `set_language`, `set_theme` e `set_dashboard`. O resto da diferença no `names.txt` é ruído da heurística do script da fase 16, que também recolhe literais (ids dos cartões, "Idioma", trechos de texto que saíram para os catálogos). Nenhum comando ou evento existente mudou. |
| Nenhum texto fora dos catálogos | `node scripts/phase17/texts.mjs check`: **0** (o front pelo parser oxc do `rolldown`; o Rust pelo tokenizador). As exceções (nomes próprios, caminhos, comandos, ids) estão no `scripts/phase17/allow.txt`. |
| Nenhum texto pt-BR perdido | `texts.mjs compare` contra o `texts-before.json` da `fa50d21`: **0** fora do catálogo pt-BR ou do `scripts/phase17/changes.txt`, que lista cada texto que mudou de forma e o que ficou no lugar (frases inteiras no lugar de pedaços concatenados, plurais no lugar de "item(ns)", o carregamento que virou o esqueleto). |
| O inglês completo | `texts.mjs parity`: **100% de 2.172 chaves, 0 problemas** (as mesmas chaves, os mesmos `{{parâmetros}}`, as formas de plural que o CLDR pede); e o teste `complete_catalogs_have_every_text` do app. |
| Prints sem texto cortado | Seção 5. |
| A ordem do Painel sobrevive | O teste do núcleo e o app compilado (seção 6). |
| A bandeja e a janela trocam juntas | O app compilado (seção 6). |

O `texts.mjs compare` precisou de um acerto no PR 7: o "antes" do Rust foi capturado com os escapes do código (`bin\\php`), as strings raw (`r"etc\ssl"`) e o `\n` trocado por espaço (`bin\\node` virou `bin\ ode`). O `compare` aceita agora as duas formas (a capturada e a lida como o compilador lê), e uma linha do `changes.txt` que começa com `#` se escreve `\#`.

## 5. Os prints

`node scripts/phase17/screens.mjs --forced` com o Vite em `localhost:1420`: as 20 telas em pt-BR e em inglês, nos temas claro e escuro, mais uma passada com o `forced-colors` emulado; a janela (1280×820) e a página inteira.

- **Texto cortado:** `overflow.txt` vazio nas 4 combinações e na passada do alto contraste. Os textos `.sr-only` (só para leitores de tela) ficam fora da conta.
- **Contraste:** `contrast.txt` com **0 pares abaixo da meta**. O único que ficava abaixo era o `--fg-3` (texto terciário: legendas, dicas) no tema claro, com 3,3:1. Ele passou de `rgba(0,0,0,0.446)` (o do WinUI) para `rgba(0,0,0,0.56)`, que dá cerca de 4,8:1 sobre a camada. O escuro já passava (5,4:1).
- **Alto contraste:** os pontos das pílulas de estado do Painel e os ícones de estado (`StatusIcon`: serviços, Diagnóstico, InfoBars) sumiam. A placa de fundo que o navegador põe atrás de cada texto cobria o círculo. Agora o círculo usa `CanvasText` e o glifo usa `Canvas`, com `forced-color-adjust: none` só no ícone (`src/index.css`).
- **Olhados um a um:** os prints das 20 telas nas 4 combinações e no alto contraste, mais os do README. A barra de desenvolvimento não aparece em nenhum (`[data-devbar]`).

O `screens.mjs` ganhou nesta fase o `contrast.txt` (a razão WCAG dos pares de tokens: os textos sobre a camada e sobre o cartão, meta 4,5:1; os ícones de área e o contorno forte dos controles, meta 3:1), medido pintando cada cor num canvas, e passou a fechar o Edge pelo DevTools (`Browser.close`) e a encerrar todo processo do perfil temporário dele no fim: um filho que sobrava prendia a porta do DevTools na rodada seguinte.

Os prints do README (`docs/images/<idioma>/<tela>-<tema>.png`: Painel, Projetos, Sites, PHP e Bancos) saem do mesmo script (`--readme docs\images`), com dados de exemplo. Cada README mostra os do seu idioma num `<picture>`, e o GitHub escolhe o claro ou o escuro pelo tema de quem lê.

## 6. O app compilado

O `target\release\Workbench.exe` foi aberto pelo mantenedor numa raiz falsa (`%TEMP%\workbench-tests\p17-app`, com `--root` e as chaves de teste), com a bandeja real fechada. A conferência foi pelo controle da tela; os menus da bandeja vieram por prints do mantenedor.

| O que | Resultado |
|---|---|
| Sem escolha, o idioma do Windows | A janela, o título ("Workbench (teste)") e o menu da bandeja em pt-BR; Ajustes mostra "Usar o idioma do Windows (Português (Brasil))". |
| Trocar o idioma em Ajustes | A janela, o título ("Workbench (test)") e o menu da bandeja ("Open Workbench", "Tools", "Quit") trocam juntos, sem reiniciar. Voltar para "Usar o idioma do Windows" tira a chave `language` do `settings.json`. |
| O tema | Claro e escuro, com a Mica e a barra de título acompanhando; a escolha volta ao reabrir a janela. |
| A ordem do Painel | Mover um cartão e ocultar outro gravou `dashboard.order` e `dashboard.hidden`; depois de fechar a janela e abrir pela bandeja, o Painel voltou na mesma ordem e sem o cartão oculto. |
| A busca | "Theme" + Enter abre Ajustes. |

Dois defeitos achados e corrigidos neste PR:

- **O idioma ao reabrir:** com o inglês escolhido, a janela reaberta pela bandeja veio em português (o título, em inglês). A página não viu o `__WB_LANG` do script que o app injeta antes dela (o Rust estava certo: o título usa o mesmo idioma). Agora a página também lê os ajustes salvos ao abrir (`getAppSettings` em `App.tsx`) e aplica o idioma e o tema; no modo navegador, o `?lang` e a barra continuam mandando. Conferido de novo no app: reabre em inglês.
- **O cartão "Versões ativas" vazio:** quando a leitura das versões falha (na raiz falsa, pelas chaves de teste do ambiente, que não existem na sessão do mantenedor), o cartão ficava em branco. Agora mostra "Não foi possível ler as versões." (`dashboard.versions.readFailed`).

O aviso "Não foi possível ler o ambiente" ao abrir e o menu curto da bandeja vêm das chaves de teste que faltam (as gravadas pelo shell do agente não aparecem para o app aberto na sessão do mantenedor) e não são defeitos.

## 7. Desvios do plano

- **A ordem dos PRs:** a base do i18n (#14) veio antes da fundação da interface (#15), para as telas novas já nascerem com os catálogos.
- **"Abrir a pasta `www`"** saiu das ações rápidas (seção 3).
- **O `SettingsCard` e o `PageHeader` quebram linha** numa largura estreita (os controles descem para baixo do texto). Não estava no plano; apareceu nos prints da janela estreita e na meia coluna do Painel, e vale para todas as telas.
- **O `contrast.txt`** entrou só no PR de docs (o plano o punha no PR 1). Por isso, as correções de contraste e de alto contraste (o `--fg-3`, os ícones de estado) também vão nele. Esse PR mexe em `src/` e roda o CI.
- **O aviso de tamanho de chunk do Vite** continua (o `index` passa de 500 kB, com os catálogos pt-BR e inglês embutidos); os outros idiomas virão em chunks próprios.

## 8. Fora do escopo

- Os erros do núcleo por código, traduzidos (mudaria a API de erro e a CLI).
- A página "Site não configurado" do Nginx (`web/nginxconf.rs`) e o comentário do `etc\nginx\extra\<site>.conf`, que são arquivos gerados, continuam em português.
- O menu da bandeja e os TaskDialogs não seguem o tema escolhido no app (são nativos e seguem o Windows).

## 9. Versão `0.17.0`

No PR `chore/release-0.17.0`: `scripts\release\bump-version.ps1 -Version 0.17.0 -Apply` (o `Cargo.toml`, o `Cargo.lock`, o `package.json` e o `package-lock.json`). A tag `v0.17.0` é criada só com o ok do mantenedor.

## 10. CI e custo

Os 7 PRs com código e os pushes na `main`: 14 runs (7 PRs + 7 pushes na `main`), todos verdes, com **~59 min de Windows** (3.532 s no job "clippy and tests"), cerca de **US$ 0,59**, abaixo do previsto (80 a 100 min). Mais o run deste PR e o da `main` depois dele.

## 11. Pendências

- **O script inicial da janela:** por que a página não viu o `__WB_LANG` ao reabrir não está explicado (o mesmo `init_script` leva o `data-accent`, o `data-theme` e a página inicial). A leitura dos ajustes ao abrir cobre o idioma e o tema, mas a primeira pintura pode sair no idioma do Windows por um instante. Vale investigar junto com a página inicial pedida pela bandeja (`__WB_START_PAGE`).
- **O alto contraste no app**, com um tema de contraste do Windows de verdade: conferido só pela emulação do `forced-colors` nos prints (mudar o tema do Windows mexe na tela do mantenedor).
- **O aviso de tamanho de chunk do Vite** (seção 7).

## 12. Como validar

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# Com o Node 24 à frente do PATH:
npm run typecheck
npm run build
node scripts/phase17/texts.mjs check
node scripts/phase17/texts.mjs parity
node scripts/phase17/texts.mjs compare <texts-before.json>   # o "antes" da fa50d21 (texts.mjs extract num worktree dela)
# Com o Vite em localhost:1420 (a configuração vite-node24):
node scripts/phase17/screens.mjs --out <pasta> --forced
# A folha dos ícones: http://localhost:1420/?sheet=icons&theme=light (ou dark)
```

No modo navegador: `http://localhost:1420/?page=services&lang=en&theme=dark`, e a barra de desenvolvimento no canto troca o idioma, o tema e a página.

## 13. Limpeza de fim de fase

Com o ok do mantenedor para todos os itens (05/12/2026):

| Item | Motivo | Como saiu |
|---|---|---|
| `docs/images/dashboard.png`, `databases.png`, `doctor.png`, `php.png`, `projects.png`, `sites.png` | Os prints antigos; os READMEs usam os de `docs/images/{en,pt-BR}/` (o `doctor.png` já estava solto) | `git rm` |
| `formatRelative` (`src/lib/format.ts`) | Sem uso | Removida |
| `target\` (14,3 GB) | Saídas do build | `cargo clean` |
| `%LOCALAPPDATA%\Temp\workbench-phase17` (37 MB) | O "antes" do `check-unchanged`, o `texts-before.json` e os prints de conferência | Lixeira |
| `%TEMP%\workbench-tests\p17-app` (35 MB) | A raiz falsa do teste do app | Lixeira |

Ficaram os `scripts/phase17/*` (citados no `CLAUDE.md`, servem às próximas mudanças de texto), o `dist/` (saída do `npm run build`) e o `src-tauri/gen/` (gerado pelo Tauri), os dois ignorados pelo git.

## 14. Ícones e barra lateral (complemento, 05/12/2026)

Pedido do mantenedor antes da tag `v0.17.0`: ícones preenchidos e coloridos, no estilo dos de Configurações do Windows e do PowerToys, sem desenho mal feito nem detalhe sem sentido, e a barra lateral com accordion, como no PowerToys.

**Decisões do mantenedor:**
- Linguagens, Serviços e Web recolhem; Sistema fica sempre aberto no rodapé, com o contador do Diagnóstico à vista.
- As subpáginas (Extensões, Perfil do PHP, pnpm, uv, MySQL e PostgreSQL) saem da barra e abrem pelos cartões "Nesta área" da página pai, como em Configurações.
- Ícones coloridos, com metáforas próprias e sem os logotipos (são marcas registradas). Aprovados na folha de conferência, com 20 px na barra lateral.

**Os ícones** (`src/components/icons/AppIcon.tsx`, SVG próprio, nenhuma dependência):
- **24 desenhos** numa grade 20×20: os 23 do plano mais `downloads` (a bandeja com a seta, para o cartão "Na fila" do Painel), acrescentado depois da aprovação, nas mesmas regras.
- **As regras de desenho** estão no topo do arquivo: no máximo 3 formas e 1 detalhe, nenhum traço ou vão com menos de 1,5 unidade, nenhum texto, degradê vertical suave, borda um tom mais escura e uma sombra curta feita com uma forma deslocada (sem `filter`).
- **Os degradês** são montados uma vez (`IconDefs`, no `App`), e cada ícone os cita pelo tom; os ids não se repetem com o mesmo ícone várias vezes na tela.
- **No alto contraste**, a base fica no `CanvasText` e o detalhe no `Canvas`, sem a sombra (bloco `forced-colors` do `index.css`).
- **Onde entram:** a barra lateral e a busca, os cartões "Nesta área", os cabeçalhos dos cartões do Painel e o cartão "Versões ativas". Os ícones das ações (botões, ações rápidas, linhas dos cartões) continuam na Segoe Fluent Icons, como no próprio Windows. O glifo `home`, sem uso, saiu do `G`.
- **A folha de conferência:** `src/dev/IconSheet.tsx`, só no `npm run dev` (`?sheet=icons&theme=light|dark`): cada ícone em 16, 20, 24, 32 e 96 px, sobre o cartão, ao lado do glifo que substituiu, e a prévia da barra. Fica fora do app e do `texts.mjs`.
- **Três desvios da tabela do plano,** aceitos na aprovação: o MySQL e o PostgreSQL são cilindros que se distinguem pela cor, sem o selo de servidor; "Bancos" são dois cilindros; o Nginx é o servidor atravessado pela seta.

**A barra lateral** (`src/components/NavPane.tsx`, `FOLDING` e `navPageOf` em `src/lib/pages.ts`):
- **O estado:** ao abrir a janela, só o grupo da página atual fica aberto; ir a uma página de um grupo recolhido (pela busca, pelo Painel ou pela bandeja) abre o grupo; mais de um grupo pode ficar aberto; o estado vale enquanto a janela está aberta, sem chave nova no `settings.json`.
- **A seleção:** a barra marca a página pai de uma subpágina; com o grupo recolhido, a seleção aparece no cabeçalho dele.
- **O teclado:** Enter e Espaço alternam o grupo; a seta para a direita abre o grupo e, com ele aberto, leva o foco à primeira página; a seta para a esquerda recolhe o grupo ou, numa página dele, volta ao cabeçalho. O grupo recolhido fica `inert`.
- **O movimento:** a altura anima em 150 ms (as linhas do grid), e não anima com `prefers-reduced-motion`.
- **A janela estreita** (só os ícones): o grupo abre um menu flutuante ao lado, com o foco na primeira página; Esc ou um clique fora fecham, e o foco volta ao cabeçalho.
- **Os cartões "Nesta área"** (`SubpageLinks`), que só a tela PHP tinha, entraram também nas telas Node (pnpm), Python (uv) e Bancos (MySQL e PostgreSQL).
- **Sem textos novos:** o `aria-expanded` e o nome visível do grupo bastam. Os `common.nav.expandGroup` e `collapseGroup` do plano não foram acrescentados.

**O que não mudou:** os ids das páginas, o `navigate`, a página inicial, a bandeja, a CLI e o Rust; as ilustrações dos cabeçalhos.

**Conferido:**
- `npm run typecheck`, `npm run build`, `texts.mjs check` e `parity` com 0. O `allow.txt` ganhou as peças dos desenhos (`translate`, `rotate`, o caminho da engrenagem) e a media query da barra estreita.
- No Browser pane: abrir e recolher pelo mouse e pelo teclado; `?page=pnpm` abre Linguagens com Node marcado; a busca até o PostgreSQL abre Serviços com Bancos marcado; o cartão Extensões; a janela estreita com o menu flutuante; o console sem erros.
- `screens.mjs --forced` completo: overflow e contraste com 0, os prints olhados nos dois temas e no alto contraste. Os prints do README foram refeitos.

## 15. Revisão 0.17.x (07/12/2026)

Pedido do mantenedor depois da `v0.17.0`: o Painel estava bagunçado e pouco intuitivo, e as ações que eram submenus da bandeja ficaram espalhadas pelas telas. É uma correção da fase 17 (0.17.x), sem fase nova.

**Decisões do mantenedor (07/12/2026):**
- As subpáginas voltam como subitens da barra lateral; os cartões "Nesta área" (`SubpageLinks`) saem.
- Painel "Estado + listas".
- Barra de comandos sob o título e menu "..." nas linhas, com a dependência `@radix-ui/react-dropdown-menu` aprovada (regra 7).

**O que mudou** (só o front: nenhum comando do Tauri, nada na CLI nem no Rust):
- **Barra lateral:** subitens recuados (PHP → Extensões e Perfil do PHP; Node → pnpm; Python → uv; Bancos → MySQL e PostgreSQL), chevron próprio no pai, o pai só marcado quando recolhido e o filho é a página atual; no menu da janela estreita, os subitens aparecem recuados.
- **Peças comuns:** `CommandBar`, `MoreMenu` (com o clique direito) e `ui/dropdown-menu.tsx`; o `PageHeader` ganhou `commands`.
- **Painel:** barra de comandos (Novo projeto, Terminal, "..."), cartão de estado com um só botão (Iniciar ou Parar todos), serviços em linhas compactas com interruptor e "...", os grupos do PHP como sublinha do Nginx, duas colunas de cartões e a troca de versão pelo "..." de "Versões ativas" (PHP, Node, pnpm, Python e uv). O cartão "Serviços do Windows" abre o Diagnóstico, e não mais a tela PostgreSQL.
- **Personalizar:** um diálogo com um interruptor por cartão. Saíram o mover e o arrastar. O `dashboard.order` salvo é regravado como está, e `doctor` segue como id aceito.
- **Ações:** PHP, Node, pnpm, Python, uv, Sites, Projetos, Bancos, MySQL, PostgreSQL, Nginx, E-mail, Diagnóstico e Limpeza têm a barra de comandos; as linhas de versão, site, projeto, banco e serviço têm uma ação principal e o resto no "...", com as destrutivas por último.

**Desvios do plano:**
- A troca de versão no Painel cobre só PHP, Node, pnpm, Python e uv; as de MySQL, PostgreSQL, Mailpit e Nginx exigem o serviço parado e ficam nas telas deles.
- O cartão de DNS fica sempre à mostra (pode ser ocultado no Personalizar).
- Nos serviços (MySQL, PostgreSQL, Nginx, E-mail), a barra tem o Terminal ou o Abrir/Aplicar; Iniciar e Parar ficam no `ServiceCard`, com o Reiniciar e o log no "...".

**Saiu:** o modo de arrastar do Painel, o `SubpageLinks` e a chave `common.nav.subpages`.

**Conferido:** `npm run typecheck`, `npm run build`, `texts.mjs check` e `parity` com 0; `screens.mjs` com overflow e contraste com 0 nas páginas mexidas. O `package-lock.json` ganhou o pacote novo (o diff não foi lido linha a linha).

**0.17.2 (08/12/2026), achados do teste no app real:**
- O menu "..." deixou de ser modal. Aberto como modal, um item que abre um diálogo (Personalizar, as exclusões) deixava `pointer-events: none` no `body` e a janela parava de responder até ser reaberta.
- A barra de comandos ficou à direita do cabeçalho, em todas as telas.
- O menu da bandeja começa em "Abrir Workbench": a linha "PHP x.y ativo" saiu, por repetir o submenu PHP. Com o ambiente ilegível, a mensagem de erro aparece como item desativado abaixo dele.
- Não conferido: os menus "..." pelo teclado e o clique direito num navegador.

**Limpeza da revisão 0.17.x (08/12/2026):** saíram as chaves `common.nav.soon`, `common.nav.soonTitle` (sem uso desde antes) e `common.service.restartTitle` (a dica do botão Reiniciar, que foi para o "..."), nos dois idiomas; `graphify-out/` entrou no `.gitignore`; `cargo clean` esvaziou o `target\` (5,7 GB, recriado pelo build). Nenhum arquivo órfão.
