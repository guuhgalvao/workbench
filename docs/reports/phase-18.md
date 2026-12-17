# Fase 18 — Relatório: Composer e Git

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

O Composer e o Git passam a ser gerenciados pelo Workbench: versões, atualização, diagnóstico, limpeza, tela e CLI. A versão sobe para `0.18.0`. O plano aprovado está na seção "Fase 18" do `docs/plan.md`. O WP-CLI saiu da fase (decisão do mantenedor, 08/12/2026) e ficou para depois.

Decisões do mantenedor: o Git dentro do Workbench, com **uma versão só** (versões e atualização pelo Workbench); o Git do sistema sai da frente por um script elevado que quem está no PC roda.

## 1. O que foi feito, por PR

| PR | O que entrou |
|---|---|
| #28 `feat/phase18-composer` | `Tool::Composer`: versões em `bin\composer\composer-<v>`, junção `current`, catálogo do `getcomposer.org/versions` (estável, LTS 2.2, `--all` com preview), SHA-256 do `.sha256sum`, lançadores fixos que recusam o `self-update`, o resolvedor `phar()`, `wb composer …` com `migrate [--undo]` e `info`, os achados `composer-*`, a correção `migrate-composer`, a Limpeza (`*-old.phar`), a tela Composer (subpágina de PHP), a bandeja e o Painel. |
| #29 `feat/phase18-git` | `Tool::Git`: o PortableGit em `bin\git\git-<v>-win-x64` (uma versão só, `update` manda a anterior para a Lixeira), conferido pelo `digest` e pela assinatura Authenticode antes de rodar; `bin\git\current\cmd` no PATH do usuário; `etc\git\gitconfig` com o `[include]` por versão e a importação dos valores do Git do sistema, com diff; `wb git …`; os achados de versão e de PATH; `scripts\phase18\git-system-ADMIN.ps1`. |
| #30 `feat/phase18-git-config` | A configuração do Git do usuário (identidade, padrões, credenciais mostradas, assinatura por SSH, OpenSSH do Windows), o arquivo de exclusões global e as chaves SSH, na tela Git (subitem de Projetos); `wb git status|config|ignore|ssh`; o módulo `git` do núcleo (`GitEnv`, `FilePlan` com diff mascarado, backup e hash); os achados `git-identity-missing` e `git-ssh-agent-off`; a correção `repair-git`; `scripts\phase18\ssh-agent-ADMIN.ps1`; o `--home`. |
| #31 `feat/phase18-finish` | `scripts\phase18\fake-root.ps1`, o `CLAUDE.md`, os dois READMEs, a versão `0.18.0` e este relatório. |
| #32 `fix/git-install-hint` | `0.18.1`: o `wb git install --apply` não sugere mais um `wb git use` que não existe; o `CLAUDE.md` diz que, num PATH que já existe, o `wb integrate` põe a entrada do Git no início. As duas vieram da aplicação no PC real. |

## 2. Como validar

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, e, com o Node 24 à frente do PATH, `npm run typecheck`, `npm run build`, `node scripts/phase17/texts.mjs check` e `parity` (todos com 0 problemas). O CI passou em cada PR.
- **A raiz falsa** (rodada nesta sessão, com downloads reais): `scripts\phase18\fake-root.ps1 -Action Setup -Apply`, `-Action Scenario -Apply`, `-Action Cleanup -Apply`. O `Launch` quem está no PC roda.
  - Composer: `migrate` (simulado e `--apply`: o phar 2.11.0 vai para `composer-2.11.0` sem download, os lançadores antigos em `data\backup\<ts>-composer`), `composer --version` com o PHP copiado, `self-update` e `selfupdate` recusados, `install lts` (2.2.33, SHA-256 conferido), `use` nos dois sentidos, `remove`, `info`.
  - Git: `install --apply` (PortableGit 2.56.1.2, SHA-256 do `digest` e assinatura), `git --version` e `git lfs version` (3.8.1), o `etc\git\gitconfig` com o `[include]`; uma versão "mais velha" feita só na raiz falsa por renomear a pasta; `update --apply` deixa uma pasta só e manda a antiga para a Lixeira; `repair` sem nada a fazer.
  - A configuração, num `--home` falso: `config set` com o diff e o backup datado (`<ts>-gitconfig`), `ignore add`, `ssh list` sem abrir a isca privada (o conteúdo continua igual), `status` e `doctor` (o `system-path-git` e o `user-path-missing-git` aparecem, como previsto).
- **Prints:** `screens.mjs --pages composer,git,php,projects,dashboard,services,doctor --langs --themes`: `overflow.txt` e `contrast.txt` com 0.
- **Nada do que existe muda:** `check-unchanged.ps1 -Action Compare` (contra o estado anterior à fase 18). As únicas diferenças são acréscimos:
  - `tests.txt`: os testes novos (e nenhum teste sumiu ou mudou de nome);
  - `help.txt`: `wb composer …` e `wb git …`, e as opções novas do `integrate` e do `--home`;
  - `names.txt`: os comandos novos do Tauri;
  - `literals.txt`: os textos novos;
  - `outputs`, `profile` e `doc`: iguais.
  A única asserção que mudou nos testes antigos foi a lista do `layout::paths_derive_from_root` (a entrada `bin\git\current\cmd`) e um teste do `integration` que passou a não depender da posição das entradas.

## 3. Segurança (regra 8)

- Só os `.pub` são lidos (a impressão digital sai do `ssh-keygen -lf`); do arquivo privado só se vê se ele existe (`metadata`). Um teste usa uma isca bloqueada que falharia se fosse aberta.
- A frase-senha nunca passa pelo Workbench: `ssh-keygen` roda num console próprio, sem `-N`; um nome que já existe é recusado antes e de novo na hora de gerar.
- Toda gravação no `%USERPROFILE%` mostra o diff (com os segredos mascarados por seção: `url`, `credential`, `http`, `extraheader`, senhas, logins em URLs, linhas de continuação), faz o backup datado e confere o hash do original ao aplicar. Só o diff mascarado chega ao front; o plano fica no Rust.
- Nenhum teste toca o `%USERPROFILE%`: o `GitEnv` fixa `GIT_CONFIG_GLOBAL`, `GIT_CONFIG_NOSYSTEM`, `HOME` e `XDG_CONFIG_HOME`, e recusa, num ambiente isolado, o `.gitconfig`, o `.ssh` e o `.config\git` reais. Uma raiz falsa sem `--home` usa `<raiz>\tmp\home`.
- O agente não rodou `git config --global`, `ssh-keygen`, `composer self-update` nem nenhum script elevado no PC real. Uma tentativa de rodar o `ssh-agent-ADMIN.ps1 -Apply` sem elevação foi barrada e não foi repetida.

## 4. Pendências e o que ficou para depois

- **Composer:** o achado `composer-php-too-old` (o `min-php` da versão contra o PHP ativo); marcar no `available` as versões que não rodam no PHP ativo; correções reais para `composer-modified` e `composer-launcher-other` (hoje só aparecem, com a dica).
- **Aplicado no PC real em 08/12/2026, com o ok do mantenedor:** `wb composer migrate --apply` (o 2.11.0 em `composer-2.11.0`, backup em `data\backup\20261208-173918-composer`), `wb git install --apply` (2.56.1.2, com o `git lfs`), `wb integrate --apply` (`bin\git\current\cmd`, backup em `data\backup\20261208-173938-integrate`) e o `git-system-ADMIN.ps1 -Apply`, que o mantenedor rodou elevado; o `where git` e o `wb doctor` conferidos por ele (sobrou só a nota `hosts-names-missing`, esperada com o DNS local ligado). O `composer self-update` não foi rodado no PC real (regra 8).
- **Ainda com o ok de quem está no PC:** o `winget uninstall Git.Git`, se quiser; o `ssh-agent-ADMIN.ps1`, só para usar o OpenSSH do Windows; qualquer gravação no `.gitconfig`; gerar uma chave.
- **Releases:** `v0.18.0` e `v0.18.1` publicadas (a `v0.18.0` criada pelo agente com o ok do mantenedor; a `v0.18.1`, pelo mantenedor). O `Workbench.exe` e o `wb.exe` de `C:\workbench` são os da 0.18.1.
- **Branches locais** já mergeadas (`feat/phase18-*`, `fix/git-install-hint`): ficam até o ok do mantenedor para apagar; as remotas o GitHub já apagou.
- `wb git status` procura o `git` no PATH do próprio processo (visto na raiz falsa, onde apontou para o Git do sistema); ele não lê o PATH gravado no registro.

## 5. Limpeza de fim de fase

Levantamento no repositório (`C:\workbench\apps\workbench`):

| # | Item | Motivo |
|---|---|---|
| 1 | `target\` (≈ 11,5 GB, não versionado) | `cargo clean` o regenera pelo build. **Removido** com o ok do mantenedor (16 289 arquivos, 11,5 GiB). |

Sem código morto, tela ou componente órfão, script substituído, fixture sem teste, arquivo de design superado nem sobra não versionada fora do `.gitignore`. O worktree temporário que a fase usou para o baseline do `check-unchanged` (fora do repositório, no `%TEMP%`) já foi removido. Os scripts `*-ADMIN.ps1` e as raízes falsas das fases anteriores ficam, como o `CLAUDE.md` manda.
