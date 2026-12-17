# Fase 19 — Gerenciadores de pacotes do Node: Yarn, Bun e Deno

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase;
  - a "Estrutura do código (fase 16)", o bloco "Fase 17 (interface nova e idiomas)" e os de Node e pnpm (fase 7) e de Composer e Git (fase 18);
  - as regras 1 a 8, sobretudo a 2 (nada é apagado), a 4 (nada elevado), a 5 (origens de download) e a 7 (dependências e software novos).
- **`CONTRIBUTING.md`:** o fluxo de branch, PR e CI.
- **Em `docs/plan.md`:** a "Fase 19" na "Ordem recomendada" e a "Próximas fases — proposta de 03/12/2026": a linha "Gerenciadores de pacotes do Node (Yarn, Bun, Deno)" da tabela, o item 1 da lista do que entra, a varredura do PC (o Yarn 1.22 MSI no PATH do sistema, os 15 projetos com `yarn.lock`) e a "Manutenção do PC" (o Yarn ficou à espera desta fase). Não há ainda uma seção "Fase 19" com tarefas e critérios de aceite: ela sai da sua proposta, depois da minha aprovação.
- **Os relatórios:**
  - `docs/reports/phase-7.md` (o Node e o pnpm: o modelo que esta fase repete) e `docs/reports/phase-14.md` (o mesmo modelo no Python e no uv);
  - `docs/reports/phase-18.md` (o Git: uma ferramenta do sistema que sai da frente por um script elevado, a raiz falsa com `--home`, as lições do PC real);
  - `docs/reports/phase-17.md`, seção 15 (revisão 0.17.x): as telas novas seguem o padrão dela.

Hoje o Workbench gerencia o Node e o pnpm (`bin\node`, `bin\pnpm`, as junções `current`, os caches em `data`). O pnpm é o padrão do Novo projeto, e o npm é a opção. O Yarn 1.22 está no PC como MSI (`Program Files (x86)\Yarn`, no PATH do sistema, à frente de qualquer Yarn do usuário); o Bun e o Deno não estão instalados. A tela Projetos acha o gerenciador pelo lockfile, e a Limpeza já conhece as pastas de dependências.

Esta fase faz quatro coisas:
- o **Yarn** gerenciado em **todas as versões**: o 1.x (clássico) e o 2+ (Berry), instalados e trocados pelo Workbench, com o `packageManager` de cada projeto respeitado (decisão minha, 08/12/2026, que muda a linha do plano, onde o 2+ era só detectado);
- o **Bun** e o **Deno** gerenciados, que também são runtimes;
- o **gerenciador padrão** (o pnpm continua o recomendado), usado pelo Novo projeto e pelos projetos sem lockfile;
- o **Yarn MSI fora do sistema**, por um script elevado que eu rodo, depois de o Yarn do Workbench estar instalado.

A versão sobe para `0.19.0` no fim.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório, nem em `C:\workbench`, nem no `%USERPROFILE%`; criar branches ou tags; abrir PR; mudar nada no GitHub; instalar ou desinstalar programas.
- **Pode:** ler o código e o histórico; rodar `yarn --version`, `yarn config list` e as consultas de versão, sem imprimir valores pessoais (tokens do `.npmrc` e do `.yarnrc`); rodar os testes, os builds e o modo navegador (`npm run dev`, com o Node 24 à frente do PATH); consultar as origens de download só por leitura, para ver o formato (sem baixar binários); tirar prints.

**O mapa de hoje**
- **O modelo do pnpm** (`tools::pnpm`, `install::github`, o `ToolSpec`/`Hooks`): o que se repete para cada ferramenta nova e o que é próprio dela.
- **O Yarn do PC:**
  - onde está, quem o instalou (MSI do Chocolatey, visto pelo winget como `Yarn.Yarn`) e a ordem do PATH;
  - onde ele guarda o cache e os globais hoje (`yarn cache dir`, `yarn global dir`, o `.yarnrc`), sem imprimir valores pessoais;
  - os projetos com `yarn.lock` em `www` e `apps`: quantos são Yarn 1 e quantos são Yarn 2+ (o `packageManager` do `package.json`, o `.yarnrc.yml`, o `.yarn\releases`), e quais versões do 2+ eles pedem.
- **O Corepack:** o que o Node de cada linha instalada traz (o Corepack saiu do Node 25+), e se ele já é usado por algum projeto.
- **O que já conhece um gerenciador:** a tela Projetos (`projects::list`, o lockfile, o "Rodar"), o Novo projeto (`pnpm create` e `npm exec`), a Limpeza (`deps`, os caches), o Diagnóstico e o `run_project_dev`.
- **A interface de hoje:** onde as telas novas entram (o pnpm é subpágina do Node em `src/lib/pages.ts`), a bandeja (o submenu Node, com o pnpm dentro), o Painel (o `VersionsCard`) e a busca.

**A proposta** (um item de cada vez, com a sua recomendação e o motivo):
1. **O Yarn, todas as versões** (o 1.x e o 2+ no mesmo `Tool`, ou em dois: recomende):
   - o catálogo de cada linha e o pacote de cada uma: o 1.x (as releases do `yarnpkg/yarn` no GitHub ou o tarball do registry do npm) e o 2+ (o `yarn.js` de um arquivo só, das releases do `yarnpkg/berry` ou do pacote `@yarnpkg/cli-dist` do registry), e como se confere cada um (checksum publicado, `integrity` do registry, assinatura, ou o SHA-256 do primeiro download no manifesto);
   - o formato em `bin\yarn\yarn-<v>`, a junção `current`, o lançador fixo e com qual Node ele roda (o 2+ é um `.js` rodado pelo `node`);
   - o cache e os globais em `data`, que são diferentes no 1.x (`yarn cache dir`, `yarn global`) e no 2+ (`YARN_CACHE_FOLDER`/`enableGlobalCache`, `YARN_GLOBAL_FOLDER`), com as variáveis no `integrate` e no `disconnect`;
   - **a versão por projeto:** o `packageManager` do `package.json` e o `yarnPath` do `.yarnrc.yml` (o `.yarn\releases` do projeto) vencem a versão ativa; como o lançador do Workbench escolhe a versão certa (a do projeto, se instalada; se não, o aviso e a instalação oferecida), e o que acontece num projeto sem `packageManager`;
   - o `yarn set version` e o `yarn self-update` (o 1.x tem `self-update`; o 2+ grava no projeto): o que é recusado, o que é só do projeto e não é mexido;
   - o papel do Corepack (saiu do Node 25+): se o Workbench o usa, o ignora ou o desliga.
2. **O Bun e o Deno:**
   - os zips oficiais nas releases do GitHub (`oven-sh/bun`, `denoland/deno`), o checksum publicado de cada um e a assinatura, se houver;
   - as versões em `bin\bun\bun-<v>-win-x64` e `bin\deno\deno-<v>-win-x64`, as junções `current`, o PATH, os caches e os globais em `data` (`BUN_INSTALL`, `DENO_DIR`, `DENO_INSTALL_ROOT`);
   - o `self-update` de cada um (`bun upgrade`, `deno upgrade`) desligado ou detectado, como o do Composer na fase 18;
   - a versão do projeto (`.bun-version`, o `engines`, o `deno.json`), só lida;
   - se o Bun e o Deno entram nesta fase ou só o Yarn (recomende, sem decidir por mim).
3. **O gerenciador padrão:** a chave nova no `data\settings.json` (lida também de um arquivo antigo), onde ela aparece na interface e o que ela muda: o Novo projeto (os apps de `apps` e os kits do Laravel), o "Rodar" de um projeto sem lockfile.
4. **Os projetos:** o gerenciador pelo lockfile (`yarn.lock`, `bun.lock`/`bun.lockb`, `deno.json`/`deno.lock`) na tela Projetos, no "Rodar", na Limpeza (as dependências e os caches novos) e no Diagnóstico (um lockfile de um gerenciador não instalado, dois lockfiles no mesmo projeto).
5. **O Yarn do sistema fora da frente:** um script elevado (`scripts\phase19\yarn-system-ADMIN.ps1`, simulação por padrão, `-Apply` e `-Undo <pasta>`), como o `git-system-ADMIN.ps1` da fase 18, e o `winget uninstall Yarn.Yarn` com o meu ok, só depois de o Yarn do Workbench estar conferido.
6. **As origens novas de download** (regra 5), uma por uma, com host, caminho e como se confere. Diga se o Workbench baixa ou só consulta, e o que vai para `install::download::ORIGINS` e para a regra 5 do `CLAUDE.md`.
7. **A CLI e a bandeja:** `wb yarn …`, `wb bun …` e `wb deno …` no modelo do pnpm (`list|current|use|available|install|update|remove`, tudo simulado sem `--apply`); o padrão (`wb node manager [<nome>] [--apply]` ou outro nome); o que a bandeja mostra.
8. **O Diagnóstico e a Limpeza:** as checagens novas (as junções, o PATH, o Yarn do sistema à frente, as variáveis, os lockfiles) e quais têm correção; o que entra na Limpeza (os caches, os downloads, as versões antigas).
9. **Os testes e a raiz falsa:**
   - os testes com raiz e registro falsos (`%TEMP%\workbench-tests`) e um catálogo local; nada toca o `%USERPROFILE%` nem o Yarn do sistema;
   - o `scripts\phase19\fake-root.ps1`, no modelo do da fase 18 (downloads reais, projetos com cada lockfile instalados de pacotes locais ou do registry, o "Rodar" de cada um).
10. **O corte:** uma fase só ou partes (por exemplo, o Yarn e o padrão primeiro, o Bun e o Deno depois); o corte em PRs e o custo de CI com a cota.
11. **A interface e os idiomas:** as telas seguem o padrão 0.17.x (`PageHeader.commands` com a `CommandBar`; uma ação principal por linha e o resto no `MoreMenu`; os expanders só para configuração); os textos nos dois idiomas, com `texts.mjs check` e `parity` saindo com 0; os ids de página novos como contrato com a bandeja.

Fora desta fase, a não ser que eu decida: as pendências do Composer da fase 18 (o `composer-php-too-old`, a marcação no `available` das versões que não rodam no PHP ativo, as correções de `composer-modified` e `composer-launcher-other`). Se achar que alguma cabe aqui, proponha à parte.

**As garantias** (diga como cada uma é conferida, de preferência por script, reaproveitando o `scripts/phase16` e o `scripts/phase17`):
- os comandos e os eventos do Tauri e as saídas da CLI que já existem iguais aos de antes (o `check-unchanged.ps1 -Action Capture` antes do primeiro commit e `Compare` em cada PR); só entram os novos, ditos no plano;
- os testes das fases anteriores passando sem mudar as asserções;
- o `integrate` e o `disconnect` com e sem as ferramentas novas; o Node e o pnpm se comportando como antes;
- o Novo projeto com o pnpm igual ao de hoje quando o padrão não muda;
- os prints de todas as telas novas e mexidas, nos dois idiomas e nos dois temas, olhados um a um, sem texto cortado (o `overflow.txt` e o `contrast.txt` limpos).

**Decidir:** traga a sua recomendação para cada item (1 a 11), com as dependências novas que pedir, uma por uma, e o motivo. Escreva também a seção "Fase 19" do `docs/plan.md` (tarefas e critérios de aceite) como parte do plano, para eu aprovar junto.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. a seção "Fase 19" no `docs/plan.md` e as origens novas na regra 5 do `CLAUDE.md`;
  2. o núcleo do Yarn (`tools::yarn`, o 1.x e o 2+, com a versão por projeto), a CLI, o Diagnóstico, a Limpeza e o script do Yarn do sistema;
  3. o gerenciador padrão e os projetos (o lockfile, o "Rodar", o Novo projeto);
  4. o Bun e o Deno, no mesmo modelo;
  5. as telas, a bandeja e o Painel;
  6. o `scripts\phase19\fake-root.ps1`, os testes, os prints;
  7. o `CLAUDE.md` (a "Estrutura do código", o "Mapa de C:\workbench", os comandos novos e a regra 5), os READMEs;
  8. a versão `0.19.0`.
- **No GitHub** (o `CLAUDE.local.md` vale): o agente faz sem pedir o push de um branch novo, abre o PR com o Auto-fix ligado e faz o squash merge com o CI verde. **Continuam com o meu ok:** criar tag e release, apagar branch, tag ou release, mudar as configurações do repositório. O classificador de permissões tem barrado a criação de tags pelo agente: quando for a hora, me passe o comando. Um comando bloqueado não se contorna: pare e me diga o que ia fazer.
- Os testes das fases anteriores têm de continuar passando no PC e no CI, sem mudar as asserções. Se um teste precisar mudar além de um texto da interface, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real, e este é o PC real: nunca rode `yarn global add`, `bun upgrade`, `deno upgrade`, `wb clean run --apply` ou um `install`/`integrate` com `--apply` nele sem o meu ok para aquele passo;
  - um `npx tauri dev` com a raiz real dividiria o pipe e os serviços com o app aberto;
  - para ver o app compilado, use uma raiz falsa (`--root` e `--home`, a janela "Workbench (teste)"), ou me peça para fechar a bandeja: o `Access denied` ao compilar é o `.exe` aberto, e eu o fecho pela bandeja;
  - a maior parte da conferência é no modo navegador.
- **Lições das fases anteriores:**
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - não dê a funções nomes de aliases;
    - no 5.1, um array JSON de um elemento vem como objeto: desenrole com `ForEach-Object`;
    - um `| Select-Object -First N` mata o processo filho;
    - uma raiz falsa que roda de novo depois de uma falha não refaz o que já está lá (confira antes de instalar).
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Node com strings literais estragam barras invertidas: para strings com `\`, use o Edit ou o Write, ou um marcador trocado por `String.fromCharCode(92)`;
    - desde a fase 18, o Git do sistema saiu do PATH: o Git é o do Workbench (`C:\workbench\bin\git\current\cmd`). Se o Bash do Claude Code não abrir, use o PowerShell e, para o `gh`, ponha o Git do Workbench à frente do PATH do comando;
    - `git status` regrava o índice: use `git --no-optional-locks status`;
    - um squash merge deixa a branch local "não mergeada" para o `git branch -d`: confira o `headRefOid` do PR antes de um `-D`, e só com o meu ok;
    - o `curl.exe` do Windows precisa de `--ssl-no-revoke` para os sites com a CA local;
    - no PowerShell 5.1, o stderr de um comando nativo (como o `git push`) aparece como erro mesmo com sucesso: confira o código de saída e o resultado, não a cor.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`, não o caminho;
    - chaves de `HKCU\Software` gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (o `HKCU\Environment` aparece);
    - o Node ativo no PC é o 16: o `npm run typecheck`, o `npm run dev` e o `npm run build` rodam com o Node 24 à frente do PATH do comando;
    - um texto de ajuda da CLI genérico pode não servir a uma ferramenta diferente (a fase 18 sugeria um `wb git use` que não existe): leia a saída de cada comando novo no PC real.
  - **A interface:**
    - um menu do Radix que abre um diálogo não pode ser modal (`modal={false}` no `MoreMenu`), senão o `body` fica com `pointer-events: none` e a janela trava;
    - as ações de uma tela vão na `CommandBar`, à direita do cabeçalho; uma linha mostra uma ação principal e o resto no `MoreMenu`;
    - o que acontece só no app compilado (a bandeja, o travamento de um diálogo) o modo navegador não mostra: peça o teste a mim.
  - **O CI:**
    - o runner tira os arquivos com `core.autocrlf=true`; um arquivo lido por teste com `include_str!` que precise de LF entra no `.gitattributes`;
    - um run sem cache custa ~16 min de Windows; com o cache da `main`, ~4 min;
    - os testes do DNS (`web::dns`, `doctor::tests::dns_*`) às vezes falham por porta ocupada no runner: rode de novo só o job que falhou (`gh run rerun <id> --failed`), e só esses;
    - um PR só de `docs/` e `*.md` não roda o CI;
    - `gh pr checks --watch` pode sair antes do fim: confira o resultado com `gh pr checks` antes do merge;
    - junte os commits antes do push e evite reruns à toa.
  - **Conferência:**
    - confira no próprio programa e no próprio GitHub, não pela documentação;
    - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
    - não imprima conteúdo pessoal na saída: senhas, tokens, chaves, valores de `.env`, do `.npmrc`, do `.yarnrc` e do `.gitconfig`.
  - **Build:**
    - depois de trocar os ícones, rode `cargo clean --release -p workbench-app`;
    - o build no PC deixa o `target\` grande (11,5 GB na fase 18): diga o tamanho na limpeza de fim de fase.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, e só o que eu aprovar sai;
  - o `CLAUDE.md` e os READMEs atualizados;
  - os executáveis de `C:\workbench` atualizados, com o meu ok e com a bandeja fechada;
  - os passos no PC real (instalar, integrar, o script do Yarn do sistema) só com o meu ok, passo a passo; os elevados, eu rodo.

## Critérios de aceite

Os da Fase 19 em `docs/plan.md`, escritos na etapa 1 e aprovados por mim.

## Limites

- **Comportamento:** nada muda fora do que a fase descreve.
  - Os comandos e eventos do Tauri e da CLI que já existem mantêm os nomes e as saídas.
  - Os formatos de arquivo só ganham chaves novas no `data\settings.json`, lidas também de um arquivo antigo.
  - O pnpm continua o padrão do Novo projeto enquanto eu não trocar.
- Nenhuma dependência nova (crates, pacotes npm, Actions) e nenhuma origem de download nova sem me perguntar, uma por uma.
- O Yarn do sistema fica como está até o script elevado que eu rodo; o `PATH` do sistema nunca é escrito pelo Workbench.
- Os projetos não mudam: o Workbench lê o `package.json`, os lockfiles, o `.yarnrc.yml` e o `.yarn\releases`, e não os reescreve (nem o `packageManager`, nem um `yarn set version` sozinho).
- Nada que exija administrador: o que precisar vira um script com simulação por padrão, `-Apply` e `-Undo`, que eu rodo.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-19.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
