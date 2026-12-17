# Fase 11 — Relatório: Limpeza (projetos, caches e temporários)

Data: 28/11/2026 (investigação e plano), 29 e 30/11/2026 (código, raiz falsa e PC real).

**Resultado: fase concluída. Os critérios de aceite passaram na raiz falsa e no PC real (seções 3 e 5), você aprovou a tela no app rodando (30/11/2026), o build final está instalado e a limpeza de fim de fase foi feita (seção 7).**

- **O que a fase traz:**
  - o módulo `cleanup` no núcleo: a análise, a medição com hard links e a remoção segura;
  - `wb clean scan|run`;
  - a tela "Limpeza" e o cartão "Espaço" do Painel;
  - a raiz falsa da fase com o cenário do critério de aceite.
- **Testes automáticos:** todos passam (núcleo, CLI e app), com o clippy sem avisos e o `cargo fmt` em dia.
  - Os 17 testes da limpeza usam raízes falsas em `%TEMP%\workbench-tests`.
  - O arquivo travado é aberto pelo próprio teste e fechado no fim.
  - Nenhum teste toca `www`, `apps`, `data` ou `tmp` reais.
- A simulação de `wb php apply-profile` nas 6 versões reais continua "Nothing to do".

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. Investigação (Etapa 1, resumo)

O plano aprovado tem os achados completos; as decisões estão em `docs/plan.md` ("Decidido em 28/11/2026").

- **Projetos:** 24 sites em `www` e 16 pastas em `apps` (o Workbench fica de fora).
  - O grosso estava em saídas de build: o `android\app\build` (4,3 GB) e o `.cxx` (787 MB) de um app React Native, e o `.next` de um app Next.js (1,4 GB).
  - Num `node_modules` do pnpm quase tudo é hard link do store: 887 MB aparentes liberam 57 MB.
  - Muitos `public\build`, `lang\vendor` e `resources\views\vendor` são versionados, o que confirmou a regra do `git check-ignore` + `git ls-files`.
- **Caches do Workbench:** `npm-cache` 421 MB, `pnpm-cache` 744 MB, `composer\cache` 181 MB, zips de versões não instaladas 133 MB, WebView2 51 MB (só ~10 MB de cache).
- **Temporários, logs, backups:** pouca coisa (`tmp` ~1 MB, backups 6 MB).
- **A Lixeira:** ver a seção 6, item 1.
- **Arquivos em uso** (teste no `%TEMP%`):
  - com um arquivo aberto (com ou sem `FILE_SHARE_DELETE`), a pasta sendo a atual de um processo ou um vigia, o rename da pasta falha;
  - com uma DLL carregada (o caso do `.node`), o rename funciona e só a remoção do arquivo falha.
- **Desempenho:** 65 mil arquivos medidos com os hard links em 1,3 s (8 threads). A análise completa no PC levou 14,6 s.
- ⚠ O `git status` que rodei na medição da Etapa 1 pode ter regravado o `.git\index` de alguns projetos (o refresh do índice; o conteúdo não muda). O núcleo usa `--no-optional-locks`.

## 2. O que existe

### 2.1 Núcleo (`workbench-core`)

- `cleanup` (`mod.rs`):
  - os tipos (`Category`, `Item`, `Removal`, `Target`, `Scan`, `Selection`, `RunReport`);
  - `scan` (projetos em paralelo, depois as medições);
  - `select` e `run` (item por item: removido, em parte ou ficou, com o motivo);
  - `save_scan`/`load_scan`, `save_report`/`load_report` e `forget_removed` (`data\cleanup`).
- **As fontes**, uma por arquivo:
  - `projects` (sites, raízes, exclusões; dependências, saídas de build, caches do Laravel);
  - `caches` (npm, pnpm, Composer, downloads, WebView2);
  - `temp` (`tmp`, o log do PHP, os logs rotacionados);
  - `backups` (retenção);
  - `versions` (sugestões);
  - `leftovers` (`etc\ssl\sites`).
- `walk`: a varredura em paralelo, que nunca segue reparse points, conta os links e diz o que sai de fato pelo `nNumberOfLinks` e pela identidade do arquivo.
- `remove`:
  - renomeia a pasta para `<nome>.wb-removing-<ts>` antes de apagar;
  - apaga com `FILE_DISPOSITION_INFO_EX` (POSIX, ignorando o somente leitura) e caminhos `\\?\`;
  - um link sai como link;
  - um programa carregado (`winproc::loaded_modules`) segura a pasta;
  - uma remoção interrompida aparece na próxima análise e termina.
- `download::recycle_bin_refuses`: a Lixeira do Workbench recusa o que não cabe (seção 6, item 1).
- `appsettings::Cleanup`: `roots`, `exclude` (padrão: `apps\workbench`), `idleDays` 30, `backupDays` 30, `reminderGb` 5.
- **Os comandos dos gerenciadores**, pelo `exec`, com o ambiente do Workbench e a pasta exata na linha de comando:
  - `npm cache clean --force --cache <data\npm-cache>`: apaga o `_cacache` inteiro;
  - `pnpm store prune --store-dir <data\pnpm\store>`: tira do store os pacotes sem referência;
  - `composer clear-cache`, com `COMPOSER_CACHE_DIR`: esvazia `files`, `repo` e `vcs`.
  - A medição antes e depois é a da pasta (confiável para os três); a do disco sofre com o que mais grava ao mesmo tempo.

### 2.2 CLI

- `wb clean scan [--category <c>]… [--project <pasta>]… [--idle-days N] [--json]`: a análise completa fica em `data\cleanup\last-scan.json`.
- `wb clean run [os mesmos filtros] [--include-without-lock] [--item <id>]… [--apply]`: simulado sem `--apply`. O código de saída é 1 quando algum item fica.
- `--item` (incluído no passo 3 do PC real): exatamente os itens escolhidos, como a tela faz.

### 2.3 App e tela

- **Fila:** `Work::CleanScan` e `Work::CleanRun` numa segunda thread, para uma análise não esperar atrás de um download. Têm o mesmo `jobs-changed`, cancelamento e progresso (`Stage::Scanning`, `Stage::Cleaning`), e a dica da bandeja mostra a limpeza.
- **Comandos** (`cleanup.rs`): `get_cleanup`, `start_clean_scan`, `apply_clean`, `set_cleanup_settings`, `open_cleanup_folder`; evento `cleanup-changed`. O cache do WebView2, marcado com a janela aberta, sai quando ela fecha (`RunEvent::WindowEvent::Destroyed`).
- **Tela "Limpeza"** (grupo Sistema), no modelo de "Domínios e HTTPS":
  - um expander por parte, com o total e o marcado no cabeçalho;
  - uma linha por projeto nas dependências, nas saídas de build e nos caches do Laravel;
  - a visão "por projeto" e o filtro "só projetos parados há N dias";
  - as versões sem uso com "Abrir a tela …";
  - o `_archive` só com o tamanho e "Abrir pasta";
  - os ajustes num expander;
  - a barra fixa com o marcado e uma confirmação que separa o definitivo da Lixeira;
  - o resultado da última limpeza, com o que ficou e por quê, e "Abrir terminal" nos projetos que voltam a precisar de instalação.
- **Cartão "Espaço" no Painel:** a última análise, em destaque a partir de 5 GB.

### 2.4 Script (`scripts\phase11\`, PowerShell 5.1, só ASCII, simulação por padrão)

- `fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`.
- Os projetos pnpm, npm, yarn e Composer instalam pacotes locais (`npm pack` e um repositório `path` do Composer), com o registro apontado para uma porta local fechada: **sem rede**.
- `bin\node`, `bin\pnpm` e `bin\php` são junções para as versões reais, só executadas; o `Cleanup` as remove como links antes de mandar a raiz para a Lixeira.

## 3. Critérios de aceite

- **Raiz falsa (✓ 29/11/2026):** `fake-root.ps1 -Action Scenario -Apply` passou inteiro.
  - A análise lista o esperado: pnpm (`pnpm install`), npm (`npm ci`) e yarn (`yarn install`); o `.next` ignorado sim e o `dist` versionado não; o `vendor` do Composer sim; o `public\vendor` (sem `composer.json`) e o `vendor` versionado não; o projeto sem lockfile listado e desmarcado.
  - Com um arquivo de `npm-app\node_modules` aberto sem compartilhamento, a limpeza deixou esse item intacto e "NOT removed", com o motivo, e removeu o resto (código de saída 1). A pasta de fora, para onde aponta uma junção dentro do `node_modules`, ficou intacta; a junção quebrada saiu como link.
  - A reinstalação pelo comando mostrado funcionou nos quatro, offline. Com o arquivo fechado, o `npm-app` saiu.
  - `npm cache clean`, `pnpm store prune` e `composer clear-cache` limparam os caches da raiz falsa, e os reais não mudaram de tamanho.
- **PC real (seção 5):** os caches e o `pnpm store prune` liberaram o estimado (com margem), e os backups mais recentes de cada tipo continuam em `data\backup`.

## 4. Como rodar e validar

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run typecheck
.\scripts\phase11\fake-root.ps1 -Action Setup -Apply
.\scripts\phase11\fake-root.ps1 -Action Scenario -Apply
wb clean scan
wb clean run --category deps --idle-days 30
```

## 5. PC real, um passo por vez, cada um com o seu ok

1. **Trocar os executáveis** (✓ 29/11/2026). A bandeja já estava fechada.
   - Os anteriores estão em `_archive\workbench-exe-phase11-f2970a7` (`f35edc20…`) e `_archive\wb-exe-phase11-f2970a7` (`fa1cdc5d…`).
   - Os novos (`c573c8d1…` e `1b8dd64f…`) eram iguais aos de `target\release`.
   - ✓ (30/11/2026) Build final (commit `7b21448`, com o `--item` e a estimativa corrigida do `prune`): `Workbench.exe` `6a722e0e…` e `wb.exe` `705b8fad…`, iguais aos de `target\release`. Os do passo 1 estão em `_archive\workbench-exe-phase11-f2970a7-replaced-7b21448` e `_archive\wb-exe-phase11-f2970a7-replaced-7b21448`.
2. **A primeira análise** (✓ 29/11/2026, só leitura): 14,6 s, e cerca de 8,4 GB com o que vem marcado.
   - Os números batem com a Etapa 1 (`android\app\build` 4,19 GB, `.next` 1,41 GB, `.cxx` 787,5 MB, `node_modules` do pnpm 887/57 e 846/2,7 MB, os dois `vendor` 196 e 153 MB).
   - Ficaram de fora, como devem: o repositório do Workbench, um projeto sem git, os `public\build` e `lang\vendor` versionados.
   - A análise mostrou três ajustes de texto na CLI (commit `39a45bf`).
3. **Os caches do Workbench** (✓ 30/11/2026), com `--item`, sem o store do pnpm. Nenhum item ficou.

   | Item | Estimado | Resultado |
   |---|---|---|
   | `npm cache clean` | 410,4 MB | 410,4 MB (ficaram `_npx` e `_logs`, 10,9 MB) |
   | `data\pnpm-cache` | 651,5 MB | vazio (744 MB aparentes; 92 MB eram links do store) |
   | `composer clear-cache` | 181,2 MB | 181,2 MB |
   | zips de versões não instaladas | 133,1 MB | removidos; ficaram o `manifest.json` e os 19 zips das instaladas |
   | catálogo em cache | 6,0 MB | removido |
   | cache do WebView2 | 11,0 MB | removido; as preferências ficaram |

   - ⚠ O disco ganhou 1,17 GB para 1,36 GB estimados, embora item por item o que saiu bata com a estimativa. A diferença parece vir de outras gravações no disco ao mesmo tempo, mas não foi verificada.
4. **O `pnpm store prune`** (✓ 30/11/2026): saiu com código 0 e liberou 10,5 MB, contra 57,8 MB estimados.
   - ⚠ A estimativa contava o `index.db` (25,1 MB, o índice, que nunca sai) e 22,2 MB de arquivos que o pnpm 12 mantém porque os lockfiles dos 2 projetos que ele conhece se referem a eles.
   - Corrigido no commit `3775920`: a estimativa conta só `store\v*\files` e é mostrada como máxima ("até 22,2 MB" depois do prune).
5. **Os projetos parados** (✓ 30/11/2026, "só os parados", 30 dias): 29 itens, estimado 124,3 MB, e o disco ganhou 127,5 MB. Nenhum ficou.
   - O `git status` dos projetos limpos não mostra mudanças.
   - Nenhuma dependência saiu (só saídas de build e caches do Laravel), então não houve reinstalação no PC real; ela foi testada na raiz falsa.
   - Ficaram por escolha sua: um app React Native (`android\app\build` + `.cxx`, 4,98 GB, 20 dias) e um app Next.js (`.next`, 1,41 GB, 4 dias).
6. **Os temporários e os logs** (✓ 30/11/2026, "tudo"): 30 itens, 19,1 MB.
   - Os caches do Pint e do Symfony saíram de vez.
   - Foram para a Lixeira (que passou de 696,6 para 715,5 MB): as sobras `tmp\icon-new`, `tmp\icon-options` e `tmp\phase9-accept`, o `php_errors.log` e os logs e sessões do Laravel.
   - Os `sf_proc_00.*` ficaram: um processo PHP os tem abertos, e a análise os pulou.
7. **A retenção dos backups** (✓ 30/11/2026): nada a remover. Os de 29/10 são o único do seu tipo, e os outros têm menos de 30 dias; o mesmo vale para os `php.ini.bak-*`.
8. **As versões sem uso** (✓ 30/11/2026): PHP 7.4, 8.0, 8.2 e 8.3 (311 MB) aparecem como sugestão, e você escolheu não remover nenhuma. O Node 26 e o Node 16 aparecem com os projetos que os pedem.

**Total liberado no PC real** (fora a Lixeira): cerca de 1,6 GB. Dá para liberar mais 5,4 GB com os dois projetos que ficaram e 311 MB com as versões.

## 6. Divergências e ocorrências

1. **A Lixeira com um item grande demais.**
   - **O que acontece:** o crate `trash` 5.4.0 (`FOF_NO_UI | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING`) não falha nem apaga sozinho. Ele abre o diálogo "Este arquivo é muito grande para a Lixeira. Deseja excluí-lo permanentemente?" e espera. Visto num teste com um arquivo esparso de 2 GB na Lixeira de D: (capacidade de 1,6 GB); o teste foi encerrado sem responder.
   - **Correção:** antes de chamar o crate, a `RecycleBin` compara o tamanho com a capacidade do disco (`BitBucket\Volume\{guid}\MaxCapacity`, ou 5 % do disco sem ajuste) e recusa também com `NukeOnDelete`. O item fica, com o motivo. Isso vale também para as remoções de versão das fases anteriores.
   - ⚠ **Pendente seu:** remover a pasta `D:\wb-trash-test-42d852c4` (o ambiente me bloqueou na raiz de D:) e o item de 1 KB do teste na Lixeira de D:.
2. **Um `.node` carregado** deixa a pasta ser renomeada e só falha ao apagar o arquivo; sem tratamento, sobraria um `node_modules` pela metade. A lista de módulos dos processos (Toolhelp) é conferida antes, e o item fica com "em uso por node.exe (pid …)".
3. **O motivo de um rename recusado** chegava como HRESULT (`-2147024891`); o `winapi::io_err` devolve o código Win32.
4. **Decisão 8 (nova):** `.expo`, `.cxx` e `.gradle` entraram na lista das saídas de build, só quando o git as ignora.

## 7. Limpeza de fim de fase (30/11/2026)

Com o seu ok item por item:

- **Saiu:**
  - `scripts\maintenance\clear-dependencies.ps1` (`git rm`; fica no histórico). O `wb clean` o substitui, como o plano previa. A pasta `scripts\maintenance` ficou vazia e sumiu. O `CLAUDE.md` deixou de citá-lo; as menções em `docs/plan.md`, no prompt da fase e no relatório da fase 9 são históricas e ficam.
  - `target\` (12,6 GB, 18.649 arquivos) com `cargo clean`, depois da troca pelo build final; ele é regenerado pelo build.
  - A raiz falsa da fase (`%TEMP%\workbench-tests\phase11` e `phase11-outside`): as 5 junções foram desfeitas como links e o resto foi para a Lixeira. As versões reais (`bin\node`, `bin\pnpm`, `bin\php`) continuam intactas.
- **Nenhum outro arquivo versionado ficou sem uso**, e não há sobras não versionadas fora do `.gitignore`.
- **Ficou:** `scripts\phase11\fake-root.ps1` (o teste da fase, citado aqui e no `CLAUDE.md`).
- **Fora do repositório (regra 2):** os executáveis anteriores em `_archive\*-phase11-*`, a análise em `data\cleanup` e, com você, a pasta `D:\wb-trash-test-42d852c4` e o item do teste na Lixeira de D: (seção 6, item 1).
