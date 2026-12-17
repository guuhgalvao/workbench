# Fase 16 — Relatório: estrutura do projeto (reorganização sem mudar comportamento)

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

**Data:** 04/12/2026.

A fase reorganizou as pastas e dividiu os arquivos grandes do núcleo, da CLI, do app e do front, para as fases 17 a 24 mexerem em lugares previsíveis. **Nada no comportamento mudou:** os mesmos testes, o mesmo `--help` de todos os comandos, os mesmos nomes de comandos e eventos do Tauri, as mesmas saídas e os mesmos prints do modo navegador. Foram cinco PRs em sequência, todos com squash e com o CI verde. A versão foi para `0.16.0`.

---

## 1. Investigação e decisões (Etapa 1, resumo)

O plano aprovado está no `docs/plan.md` ("Fase 16") e na proposta da Etapa 1. As decisões:

1. **Um crate só**, com os módulos agrupados por domínio.
   - No build limpo de 117 s, o núcleo leva 16 s, e só 8,7 s são seriais. O caminho crítico é o crate `windows`, com 61 s.
   - Dividir em crates traria `Cargo.toml` novos, um crate base para o `Error` e o `Layout`, e uma perda de cache no CI.
   - Com os ciclos desfeitos (seção 3), um crate `platform` à parte continua possível, se o tempo crescer.
2. **Sem `pub use` temporários.** Cada caminho mudou uma vez só, no PR de mover, e o compilador apontou todos os lugares. Os módulos divididos usam fachadas **permanentes** (`mod parte; pub use parte::*`), então dividir não muda caminho nenhum.
3. **A CLI** tem um módulo por grupo de comandos. **O app** acompanhou o núcleo, e o menu da bandeja foi para um arquivo próprio. **O front** está por funcionalidade, com o `api.ts` e o `mock.ts` divididos.
4. **`docs/` e `scripts/` ficam como estão.** Os caminhos dos scripts aparecem em saídas do app e da CLI (`scripts\phase9\hosts-ADMIN.ps1`, por exemplo), e os relatórios antigos guardam os caminhos da época. Só entrou o `scripts/phase16/`.
5. **Cinco PRs, todos com squash.** O de mover ficou separado do de dividir, para o `git log --follow` achar o histórico.

## 2. O que foi feito

| PR | Merge | O quê |
|---|---|---|
| #5 `refactor(core): group modules by domain` | `8498c0f` | Os 73 módulos soltos do núcleo foram para pastas por domínio, só com `git mv` e caminhos. Entram também os scripts de conferência, em `scripts/phase16/`. |
| #6 `refactor(core): split the large modules` | `bc83fe7` | Os testes de 25 módulos foram para `tests.rs`; os ciclos foram desfeitos; os módulos grandes foram divididos atrás de fachadas. |
| #7 `refactor(wb): one module per command group` | `2db8bc7` | `crates/wb/src/cmd/` e `ctx.rs`; o `main.rs` caiu de 2.917 para 306 linhas. No app, `src-tauri/src/tray/menu.rs`. |
| #8 `refactor(front): features by area` | `8e12df2` | `src/features/<área>`, `src/components`, e o `api.ts` e o `mock.ts` divididos. |
| `chore: release 0.16.0` | — | O `CLAUDE.md`, os READMEs, este relatório, a versão e a correção do `bump-version.ps1` (seção 8). |

### 2.1 Núcleo (`crates/workbench-core/src`)

Na raiz ficam só o `lib.rs`, o `error.rs`, o `layout.rs` e o `appsettings.rs`, que são a base de todos os domínios.

| Pasta | Módulos | Divididos (partes) |
|---|---|---|
| `util/` | `jsonfmt`, `textdiff`, `semver`, `hex` | — |
| `platform/` | `winapi`, `winproc`, `junction`, `env`, `pathvar`, `userpath`, `backup`, `secret`, `autostart`, `vcredist`, `exec` | `winapi`: `files`, `crypto`, `console`, `certs`; os testes do `winproc` |
| `install/` | `download`, `archive`, `staging`, `current`, `github` | `download`: `origins`, `fetcher`, `recycle`, `lock`, `manifest`, `hash` |
| `php/` | `mod.rs` (era `php.rs`), `discovery`, `version`, `catalog`, `install`, `remove`, `profile`, `profile_edit`, `overrides`, `ini`, `inigen`, `extensions` | os testes de cada um |
| `tools/` | `mod.rs` (era `tool.rs`), `node`, `pnpm`, `nvm`, `python`, `pep514`, `uv`, `mysql`, `postgres`, `postgis`, `nginx`, `mailpit`, `cloudflared` | `mod`: `spec`, `discover`, `catalog`, `install`, `update` |
| `services/` | `mod.rs` (era `services.rs`), `supervisor` (era `service.rs`), `ipc` | `supervisor`: `def`, `state`, `log` |
| `web/` | `mod.rs` (era `web.rs`), `sites`, `nginxconf`, `ssl`, `dns`, `share` | `dns`: `wire`, `client`, `server`, `owners`, `nrpt`, `status`; `sites`: `laragon` |
| `db/` | `mod.rs` (era `dbtools.rs`), `mysql_client`, `mysql_data`, `postgres_client`, `postgres_data`, `scram`, os testes reais | `mod`: `users`, `create`, `wipe`, `dotenv`, `transfer`, `check`; `postgres_client`: `inventory`, `compare`, `backup`, `migrate` |
| `projects/` | `mod.rs`, `delete`, `newproject`, `wordpress`, `node_project`, `python_project` | `newproject`: `journal`, `plan`, `run` |
| `doctor/` | `mod.rs`, `postgres`, `python`, `services`, `web` | `mod`: `php`, `node`, `path`; `web`: `domains`, `tls` |
| `integration/` | `mod.rs` | `integrate`, `disconnect`, `status`, `system_path` |
| `cleanup/` | como estava | `run` (a seleção e a execução) |
| `testing/` | `mod.rs`, `builds`, `tools` (só nos testes) | — |

- **A regra de `tools/`:** `tools/<x>` diz como se obtém e se confere uma versão de x. O uso de x em funcionamento fica no domínio dele: `services/`, `web/` ou `db/`.
- **Os itens privados** usados entre as partes de um módulo dividido ganharam `pub(super)`. Nada novo ficou público.
- **Os caminhos para quem usa o núcleo** mudaram só no prefixo do domínio: `workbench_core::download::Trash` passou a `workbench_core::install::download::Trash`, por exemplo. Isso afetou a CLI, o app e os testes.

### 2.2 CLI (`crates/wb/src`)

- **`main.rs`** ficou com o `Cli`, o `Global`, o enum `Command` (as mesmas variantes, na mesma ordem) e o `run()`, que só despacha.
- **`ctx.rs`** tem o que todos os grupos usam: o `Ctx`, o `tray_args`/`tray_ctx`, o `print_json`, o `VersionCtx`, o `CliProgress` e o `simulation`.
- **`cmd/`** tem um módulo por grupo: `php`, `php_versions`, `php_profile`, `tools`, `node`, `python`, `service`, `mysql`, `postgres`, `db`, `site`, `web`, `dns`, `clean`, `project`, `new`, `share`, `system` e `doctor`. Os tipos do `clap` mudaram de arquivo com os mesmos comentários e atributos, e o `--help` continua igual.

### 2.3 App (`src-tauri/src`)

- O `build_menu` e o `service_state_text` foram para `tray/menu.rs`, byte a byte iguais. O `tray.rs` caiu de 913 para 411 linhas.
- O resto já estava dividido por área e só mudou nos `use`.

### 2.4 Front (`src/`)

- **`features/<área>/`**: `dashboard`, `projects`, `php`, `node`, `python`, `databases`, `mail`, `web`, `doctor`, `cleanup` e `settings`.
  - Cada área tem as suas telas e o seu `api.ts` (os tipos e as chamadas); o `python` usa as chamadas comuns e não tem `api.ts` próprio.
  - Cada uma também tem o seu `mock.ts` (os dados de exemplo do modo navegador), menos o `python`, que não tem comandos próprios.
- **`components/`** guarda as peças comuns: `Downloads`, `VersionDialogs`, `ToolParts` e `ServiceCard`. O `ServiceCard` saiu do Painel, que o dividia com seis telas.
- **`lib/api.ts`** caiu de 1.556 para 414 linhas. Ele guarda o `call`, o `on`, o estado, a fila, as versões, os ajustes do app e os eventos.
- **`lib/mock.ts`** caiu de 2.194 para 638 linhas.
  - Guarda o estado que mais de uma área usa e os `case` dele.
  - O `mockInvoke` carrega os `mock.ts` das features por `import()`. Por isso o `lib/mock.ts` continua o único módulo que o app importa de forma dinâmica, e só no `npm run dev`; o build de produção segue com um chunk só, sem o mock.
  - Cada `mock.ts` de feature tem um `switch` com os seus `case`, movidos sem mudança, que devolve `UNHANDLED` para os comandos dos outros.
  - As duas atribuições feitas por outro módulo (`jobs` e `userPathOk`) passaram por `setJobs` e `setUserPathOk`.
- Os nomes dos arquivos não mudaram (o `ServicesPage` continua sendo o Painel), e os imports continuam relativos, sem alias.
- O `text.ts` fica inteiro no `lib/`: a fase 17 (i18n) vai reorganizar os textos.

## 3. Ciclos entre módulos

| Ligação | O que era | O que ficou |
|---|---|---|
| `winapi` → `download::hex` | uma camada baixa usando uma alta | o `hex` foi para `util` |
| `exec` → `install::Output` (PHP) | o runner genérico dependia do instalador do PHP | o `Output` foi para `platform::exec` |
| `cloudflared`, `mailpit`, `uv` → `pnpm::{release_of, digest_expect}` | ajudantes do GitHub dentro do pnpm | foram para `tools` (`tools/catalog.rs`); seção 4 |
| `sites` ↔ `doctor` (`composer_range`) | ciclo | o `composer_range` foi para `web::sites`, com o teste |
| `integration` ↔ `doctor` (`SystemConflict`, `system_path_conflicts`) | ciclo | os dois foram para `integration` (`system_path.rs`), com o `ConflictKind` |
| `install::download` → `cleanup::walk::measure` | o tamanho de um item antes de mandá-lo para a Lixeira | **fica**: é a mesma medição da Limpeza, e duplicá-la seria pior |
| `error` → `download`, `env` | o texto de um erro e o `env::Scope` | **fica**: são tipos usados nas variantes do `Error` |
| `php::install` → `web::ssl::write_bundle` | o bundle da CA, regravado depois de instalar uma versão | **fica**: é o gancho da fase 10 |

## 4. Desvios do plano

- **O PR 1 saiu em um commit só**, e não em um por domínio. As renomeações e os caminhos dependiam uns dos outros: um domínio sozinho não compilava. O squash dá o mesmo resultado.
- **O `release_of` e o `digest_expect` foram para `tools`**, e não para `install::github`. Eles montam um `ToolRelease`; em `install`, a camada de baixo dependeria da de cima.
- **A parte do `download` que cuida da Lixeira se chama `recycle`**, e não `trash`. Um módulo `trash` esconderia o crate `trash`.
- **A CLI ganhou também `cmd/node.rs` e `cmd/python.rs`**, tirados do `cmd/tools.rs`. Sem eles, o `tools.rs` teria 1.034 linhas; agora tem 729.
- **O git registra o `services_cmd.rs` como renomeado para `cmd/mysql.rs`**, e não para `cmd/service.rs`, porque a parte do MySQL era a maior. O `git log --follow cmd/mysql.rs` acha o histórico antigo.
- **A bandeja não foi aberta num app compilado no PR 3** (seção 10). As funções do menu movidas foram comparadas byte a byte com as antigas.

## 5. Arquivos acima de ~800 linhas

**Núcleo**, o critério de aceite:

| Arquivo | Linhas | Motivo |
|---|---|---|
| `services/supervisor.rs` | 855 | É quase todo o `impl Supervisor`, a máquina de estados (iniciar, parar, reiniciar, vigiar), uma unidade. A definição, o estado e o log já saíram para `def`, `state` e `log`. |
| `cleanup/tests.rs` | 844 | Os testes de um módulo só (a Limpeza), que usam a mesma raiz falsa. |

**CLI:**
- `cmd/postgres.rs` (986), `cmd/mysql.rs` (864) e `cmd/db.rs` (839). Cada um é um grupo de comandos só: os tipos do `clap` e os handlers, um por subcomando.
- `tests/cli.rs` (1.112). São os testes de ponta a ponta do binário; o plano os deixou como estavam.

**App** (`databases.rs` 821, `jobs.rs` 805) e **front** (`DatabasesPage.tsx` 884, `CleanupPage.tsx` 843, `text.ts` 826): o plano os manteve. As telas serão refeitas na fase 17, e os textos irão para os catálogos do i18n.

**Totais:** núcleo 51.839 linhas, CLI 10.835, app 9.112 e front 16.620, contando os testes. É praticamente o mesmo código de antes, só em outros lugares.

## 6. As garantias de "nada mudou"

O `scripts/phase16/check-unchanged.ps1` (ASCII, Windows PowerShell 5.1) guardou o "antes" na `main` original (`82a184c`), em `%TEMP%\workbench-phase16\before`. A cada PR ele comparou o "depois" com esse "antes"; a última comparação foi na `main` final (`8e12df2`).

| Conferência | Resultado |
|---|---|
| **Testes** (`cargo test --workspace -- --list` e `--ignored`): a contagem por binário e os nomes | **iguais**: 340 do núcleo, 22 de `cli.rs`, 2 do `wb` e 1 do app rodam; 6 ignorados |
| **`wb --help`** recursivo (210 comandos), `--version` e o erro de um comando inválido | **iguais**, byte a byte |
| **Nomes do Tauri:** `generate_handler!`, `#[tauri::command]`, eventos, e os `call`, `on` e `case` do front | **iguais** (veja a nota sobre o `emit`) |
| **Saídas reais da CLI** (16 comandos só de leitura no `C:\workbench`) | **iguais**, fora os dias restantes do `ssl status`, que mudam com a data |
| **`wb php apply-profile`** simulado nas 6 versões reais | "Nothing to do" em todas |
| **Prints do modo navegador** (20 telas, 1280×820, pixel a pixel) | **iguais** |
| **Avisos do `cargo doc`** | 5 (antes 6): sumiu o "`env` is both a module and a macro", porque o `env` agora é `platform::env` |
| **`git log --follow`** (`-Action Follow`, depois de cada merge) | o histórico foi achado em todas as renomeações: 75 no núcleo e 30 no front |

**Diferenças esperadas, que não vêm de código:**
- **Literais do Rust:** os caminhos de `include_str!` no `testing` ganharam um `../`, e o filtro `--exact` dos dois testes que rodam o próprio binário (`services::supervisor::tests::fake_service`, `platform::winproc::tests::detacher`) acompanhou o caminho novo. As asserções não mudaram.
- **Literais do front:** o extrator do script se perde com as crases dos comentários (`` `npm run dev` ``) e acusa trechos que não são literais. Os `mock.ts` foram conferidos à parte, por um lexer que respeita comentários e templates. Os literais são os mesmos; só entram os 10 caminhos dos `import()` das features e o nome do `Symbol`. As linhas também foram conferidas como multiconjunto: só mudam os `import`, os `export`, os setters e o esqueleto dos `switch`.
- **`names`:** a regex do `.emit(STATE_CHANGED, …)` pega a primeira string que vem depois, e essa string mudou quando o menu foi para outro arquivo. Os comandos, os eventos e as chamadas do front são os mesmos.

**Testes instáveis, de antes desta fase:** alguns testes do DNS (`child_processes_do_not_keep_the_sockets`, `server_answers_udp_and_tcp` e outros) às vezes falham numa execução completa neste PC. Eles falham do mesmo jeito na `main` antiga, num worktree à parte, e passaram em todos os runs do CI. Não foram mexidos; ficam como pendência (seção 10).

## 7. Tempos (build limpo num `target` à parte, no PC)

| Etapa | Antes da fase | Depois do PR 2 | No fim |
|---|---|---|---|
| `cargo build --workspace` | 117 s | 107 s | 117 s |
| `cargo test --workspace --no-run` | 31 s | 30 s | 38 s |
| `cargo test --workspace` (só a execução) | 23 s | 22 s | 26 s |

- Cada valor é **uma medição só**, num notebook com outras coisas abertas.
- O build ficou igual. A compilação dos testes subiu 7 s no fim, mas não tinha subido depois do PR 2. Ela pode vir dos módulos de teste a mais na CLI, ou ser só variação.
- Não investiguei mais: o caminho crítico continua sendo o crate `windows`, que não mudou.

## 8. Versão `0.16.0`

- `scripts\release\bump-version.ps1 -Version 0.16.0 -Apply` mudou o `Cargo.toml`, o `Cargo.lock` (só os três crates do workspace), o `package.json` e o `package-lock.json`. O `-Check` confirmou que todos concordam.
- **Correção no script:** no Windows PowerShell 5.1, com `$ErrorActionPreference = 'Stop'`, a linha de progresso que o `cargo update` escreve no stderr ("Locking …") virava um erro que encerrava o script, e o `Cargo.lock` ficava para trás.
  - Agora a chamada do cargo roda com `'Continue'`, imprime o que o cargo diz e confere o código de saída.
  - Na fase 15 o erro não apareceu, provavelmente porque o cargo não imprimiu nada naquela vez.

## 9. CI e custo

Até o PR 4 foram 8 runs, todos verdes: 4 dos PRs e 4 da `main` depois de cada merge. Não houve correção nem rerun.

| Job | Tempo por run |
|---|---|
| `fmt, typecheck, front build` (Ubuntu) | 16 a 30 s |
| `clippy and tests` (Windows) | 214 a 359 s |

- O `Cargo.lock` não mudou até o PR 4, então todos os runs usaram o cache da `main`.
- Com o run da `main` depois do PR 4, são cerca de 38 min de Windows (arredondados por job), a US$ 0,010/min: uns **US$ 0,40**. O Ubuntu fica abaixo de US$ 0,05. Somando o PR 5 e a release, a fase deve ficar perto de US$ 1, dentro da estimativa do plano (US$ 1 a 1,5).

## 10. Pendências

- ~~**Abrir o app 0.16.0 e conferir a bandeja.**~~ Feito em 04/12/2026, na parte 2 (seção 13.3). O executável 0.16.0 foi trocado no PC, e o mantenedor reabriu a bandeja. Até ali, eu não tinha aberto um `Workbench.exe` compilado: ele dividiria o pipe e os serviços com a bandeja que roda no PC. O menu movido tinha sido comparado byte a byte com o antigo, e as telas, pelos prints.
- **Os testes do DNS instáveis no PC** (seção 6). Eles merecem um critério de "pronto" no lugar das esperas fixas, como a fase 15 já recomendou para o runner. É assunto para uma fase com mudança de código.
- **O extrator de literais** (`scripts/phase16/literals.mjs`) se perde com as crases dos comentários em TypeScript. Para uma próxima reorganização do front, vale trocá-lo pelo lexer usado na seção 6.
- **O `lib/api.ts` importa tipos das features** (`ServiceStatus` e `ExternalService` do `dashboard`, `Deviation` do `doctor`, `NewStep` e `DeleteStep` do `projects`), porque o estado e a fila comuns os usam. São só `import type`: não criam ciclo em tempo de execução.

## 11. Como validar

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck          # com o Node 24 à frente do PATH
npm run build
# O "antes" foi apagado na limpeza (seção 12): capture-o de novo num worktree da 82a184c,
# com -Action Capture, antes de comparar.
# Os prints precisam do Vite em localhost:1420 (a configuração vite-node24 do .claude\launch.json).
.\scripts\phase16\check-unchanged.ps1 -Action Compare
.\scripts\phase16\check-unchanged.ps1 -Action Follow
.\scripts\phase16\check-unchanged.ps1 -Action Times     # apague antes o target-times
```

## 12. Limpeza de fim de fase

O levantamento não achou nada versionado sem uso:
- **Front:** todo arquivo de `src/` é importado por outro. A pasta `src/pages` não existe mais.
- **Scripts:** os três do `scripts/phase16/` são usados entre si e citados no `CLAUDE.md`.
- **Rust:** o código morto o `clippy -D warnings` já apontaria.

O mantenedor aprovou os quatro itens abaixo, em 04/12/2026:

| Item | Motivo | Como saiu |
|---|---|---|
| `target\` (12,9 GiB, 17.027 arquivos) | builds, regenerados pelo próximo `cargo build` | `cargo clean` |
| `tsconfig.tsbuildinfo` (não versionado) | é gravado pelo TypeScript 7 a cada typecheck e aparecia no `git status` | Lixeira; `*.tsbuildinfo` entrou no `.gitignore` |
| Branches locais `refactor/core-domains`, `refactor/core-split`, `refactor/cli-app`, `refactor/front-features` | já estão na `main` pelos squashes #5 a #8; os do GitHub saíram no merge (`delete_branch_on_merge`) | `git branch -D`, só no PC |
| `%TEMP%\workbench-phase16` (o worktree da `main` antiga, os `target` das medições, o "antes" e o "depois") e o `target` das medições no scratchpad do agente (cerca de 14 GB) | temporários desta fase, fora do Workbench | `git worktree remove --force` (só tinha a cópia não versionada do `scripts/phase16`), depois apagados |

Ficaram de fora: `bin\`, `etc\`, `data\`, `tmp\`, `_archive\`, `C:\laragon` e `C:\composer` (regra 2). Para comparar de novo com o "antes" da fase, é preciso capturá-lo outra vez (`-Action Capture` num worktree da `82a184c`).

---

## 13. Parte 2: as pastas de `C:\workbench` (04/12/2026)

A parte 1 reorganizou só o repositório; a ideia do mantenedor era também reavaliar a raiz do Workbench. Esta parte **muda caminhos de propósito** (aprovado), com os outros princípios da parte 1: nada apagado, só movido; sem dependência nova; sem admin; `www`, `apps`, `bin` e `etc` como estão. O plano está em `docs/plan.md`, "Fase 16 — parte 2".

### 13.1 O que a investigação achou (só leitura)

- **Na raiz:** `heidiSQL.config.txt` solto, `tools\cmder` (310 MB) sem nenhuma referência no código e, em `_archive`, 24 cópias de executáveis soltas (`wb-exe-*` e `workbench-exe-*`).
- **Em `tmp`:** 44 arquivos soltos do PHP (40 `sf_proc_*`, os caches do Pint e as sessões) ao lado do `php_errors.log` e do `workbench-window.log`.
- **Em `data`:** 17 entradas misturadas, com os caches (`npm-cache`, `pnpm-cache`, `pnpm-state`, `uv-cache`, e as variáveis do `pip-cache` e do `python-user`) ao lado das pastas das ferramentas.
- **Fora do Workbench nada dependia desses caminhos:**
  - nenhum `.env` dos projetos cita `data` ou `tmp`, e a raiz do `sites.json` é `www`;
  - o PATH do usuário não muda;
  - a única ligação é um venv que aponta para `bin\python`, que fica.
- **`etc\certs\supabase-ca-2021.crt`** é de quem usa e ficou.
- A linha do mapa do `CLAUDE.md` que dizia "depois em `_archive\nvm`" estava desatualizada: o `_archive` não tem `nvm`.

### 13.2 O que entrou (PR #10, `2b2b0b6`)

| Antes | Depois |
|---|---|
| `data\npm-cache` | `data\npm\cache` |
| `data\pnpm-cache`, `data\pnpm-state` | `data\pnpm\cache`, `data\pnpm\state` (o `PNPM_HOME` fica: o store guarda o caminho) |
| `data\uv-cache` | `data\uv\cache` |
| `data\pip-cache`, `data\python-user` | `data\python\pip-cache`, `data\python\user` |
| `tmp\` (sessões, uploads e `sys_temp_dir` do PHP) | `tmp\php` |
| `tmp\php_errors.log`, `tmp\workbench-window.log` | `data\logs\` |
| `heidiSQL.config.txt`, `tools\` | `_archive\heidisql\`, `_archive\tools\` |
| `_archive\wb-exe-*`, `_archive\workbench-exe-*` | `_archive\builds\` |

- **`Layout`** ganhou os caminhos novos e o `Layout::old_locations`. O perfil do repositório, a fixture do php.ini e o mock do front usam os quatro caminhos novos do PHP.
- **Integração:** uma variável com o valor antigo do Workbench é `VarState::Obsolete`. Ela é trocada no lugar, sem pedir, e o "Desconectar" também a tira. No estado da integração ela conta como presente, porque o Diagnóstico cuida dela.
- **`wb layout migrate [--apply] [--undo <pasta>]`** (`integration::layout_migrate`):
  - renomeia as pastas sem nunca substituir nada: com a pasta antiga e a nova existindo as duas, recusa; um log que já existe no lugar novo faz o antigo ir ao lado, como `*-from-tmp.log`;
  - leva os temporários do PHP para `tmp\php`, e os que estão em uso ficam;
  - acerta as variáveis do usuário, mantendo o tipo do valor, e o npmrc de cada Node;
  - no perfil, troca só os caminhos que ainda têm o padrão antigo, e os mudados à mão ficam, com aviso;
  - grava todos os php.ini pelo `plan_apply_all`/`apply_apply_all`, com diff e backup (regra 3);
  - guarda o backup em `data\backup\<ts>-layout`, de onde o `--undo` desfaz;
  - por fim, reinicia os grupos do PHP.
- **Diagnóstico:** o achado `layout-old` (grupo "PATH do usuário") oferece a correção `migrate-layout`, também no app, que mostra o diff de cada php.ini no diálogo. Os achados `pnpm-env-other`, `python-env-other` e `uv-env-other` deixam de lado um valor antigo, para não dizer a mesma coisa duas vezes. O `plan_fix` e o `apply_fix` do app viraram async, porque a migração roda o `php -m`.
- **Limpeza:** olha `tmp\php` e o log novo do PHP, e continua lendo os lugares antigos.
- **`scripts\phase16\root-tidy.ps1 [-Root] [-Apply] [-Undo <moves.json>]`:** simula por padrão, recusa destino que existe e grava `data\backup\<ts>-root-tidy\moves.json`.
- **Regra nova:** as releases do GitHub substituem as cópias de executáveis em `_archive`. Depois desta fase, não se guardam mais.
- **Testes:**
  - só uma asserção antiga mudou, e só no caminho: o texto do npmrc em `tools/node.rs`;
  - 6 testes novos: a migração (aplicar e desfazer; o valor do perfil mudado à mão; o conflito recusado antes de mover qualquer coisa), o achado, a variável antiga no integrar e no desconectar, e a Limpeza de `tmp\php`;
  - total de 346 no núcleo, mais 6 ignorados.
- O `wb --help` ganhou o comando `layout`, e a descrição do Node cita `data\npm\cache`.

### 13.3 No PC real (04/12/2026, cada passo com o ok do mantenedor)

1. **"Antes", com a bandeja aberta:** a árvore, as variáveis e o hash de cada php.ini foram guardados. O `wb doctor` só tinha o `layout-old`.
2. **Executáveis:** com a bandeja fechada pelo mantenedor, os anteriores (`Workbench.exe` `ECC39F5E…`; e o `wb.exe` `08186836…`, que ainda dizia `0.1.0`) foram para `_archive\builds\workbench-exe-before-phase16-part2` e `wb-exe-before-phase16-part2`. Eles não estão em nenhuma release, por isso ficou esta última cópia. Os novos (`5F44A5D9…` e `909B29E5…`, a 0.16.0) batem com o `target\release`.
3. **`wb layout migrate --apply`:**
   - moveu 4 pastas e 2 logs e levou 42 temporários para `tmp\php`;
   - acertou 5 variáveis e 3 npmrc;
   - mudou no perfil os 4 caminhos, que ainda estavam no padrão antigo;
   - gravou os php.ini das 6 versões, sem aviso ao iniciar.

   Os backups estão em `data\backup\20261204-192932-layout` e `20261204-192932-apply-all`, mais os `php.ini.bak-20261204-192932`.
4. **`root-tidy.ps1 -Apply`:** moveu 25 de 25 itens; a lista está em `data\backup\20261204-192937-root-tidy\moves.json`.
5. **"Depois":**
   - a raiz ficou com `apps`, `bin`, `data`, `etc`, `tmp`, `www`, `_archive` e o `Workbench.exe`;
   - o `tmp` ficou com `mysql`, `nginx`, `php` e `staging`;
   - o `_archive` ficou com `builds`, `heidisql`, `laragon` e `tools`;
   - os php.ini, o npmrc dos Node e as 5 variáveis estão nos lugares novos;
   - o `PNPM_HOME` e o `COMPOSER_HOME` são os mesmos de antes;
   - uma nova simulação do `wb layout migrate` diz "Nothing to do".
6. **Com a bandeja 0.16.0 aberta pelo mantenedor:**
   - MySQL, Nginx e os grupos do PHP 8.4 e 8.5 estão rodando, e o `wb doctor` não tem avisos;
   - os 25 sites responderam 200 por HTTPS;
   - o PHP e a janela gravam em `data\logs`, e nada novo apareceu solto em `tmp`.

   Isto também cumpre a pendência da seção 10 de abrir o app 0.16.0.

O `curl.exe` do Windows recusa os sites por HTTPS sem `--ssl-no-revoke`, porque não consegue checar a revogação de uma CA local (`CRYPT_E_NO_REVOCATION_CHECK`). Os navegadores e o PHP não fazem essa checagem, e isso não tem relação com a migração.

**Desfazer:**

```powershell
wb layout migrate --undo "C:\workbench\data\backup\20261204-192932-layout" --apply
powershell -File scripts\phase16\root-tidy.ps1 -Undo "C:\workbench\data\backup\20261204-192937-root-tidy\moves.json" -Apply
```

### 13.4 CI

O run do PR #10 e o da `main` depois do merge foram verdes: o Ubuntu levou de 18 a 21 s, e o Windows, de 264 a 270 s. São cerca de 10 min de Windows, uns US$ 0,10. O PR #11 (este relatório) só mudou documentação e não rodou o CI.

**A release:** o mantenedor criou a tag `v0.16.0` no `bff6a71` em 04/12/2026. O workflow de release (run 47440642596) passou em 16 min, uns US$ 0,16. A release v0.16.0 traz o `Workbench.exe`, o `wb.exe` e o `SHA256SUMS`. A fase inteira ficou perto de US$ 1,3, dentro da estimativa do plano (US$ 1 a 1,5).

### 13.5 Limpeza de fim da parte 2

O mantenedor aprovou os três itens abaixo, em 04/12/2026:

| Item | Motivo | Como saiu |
|---|---|---|
| `target\` (11,5 GiB, 16.705 arquivos) | builds, regenerados pelo próximo `cargo build` | `cargo clean` |
| Branches locais `feat/data-layout` e `docs/phase-16-part-2` | já estão na `main` pelos squashes #10 e #11; os do GitHub saíram no merge | `git branch -D`, só no PC |
| A pasta `layout-before` no scratchpad do agente | o "antes" do PC real, já comparado (seção 13.3) | apagada; estava fora do Workbench |

Ficam, pela regra 2:
- os `php.ini.bak-20261204-192932` de cada versão, em `bin\`;
- os backups `data\backup\20261204-192932-*` e `20261204-192937-root-tidy`, que são os que desfazem a migração;
- as cópias dos executáveis de antes, em `_archive\builds`.
