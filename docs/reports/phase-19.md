# Fase 19 — Relatório: Yarn, Bun e Deno

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

O Workbench passa a gerenciar o Yarn (1.x e 2+, respeitando a versão de cada projeto), o Bun e o Deno, ganha um gerenciador de pacotes padrão e tira o Yarn do sistema da frente do PATH. A versão sobe para `0.19.0`. O plano aprovado está na seção "Fase 19" do `docs/plan.md`.

Decisões do mantenedor: Bun e Deno entram nesta fase; o `yarn.lock` vence o `package-lock.json`; o Yarn 2+ de um projeto novo ganha `nodeLinker: node-modules`; os kits do Laravel feitos com outro gerenciador que não o npm perdem o `package-lock.json` do kit (Lixeira, no `tmp\staging`).

## 1. O que foi feito, por PR

| PR | O que entrou |
|---|---|
| #35, #36 | O plano da fase, as origens novas (regra 5) e os caches novos (regra 2) no `CLAUDE.md`. |
| #37 | `Tool::Yarn` com as majors 1 a 4 lado a lado, do registry do npm (`Expect::Sha512`, `util::base64`, caminho exato em `ORIGINS`); `bin\yarn\yarn-<v>`; os lançadores fixos e `wb yarn exec`/`which`; o `resolve` por projeto (`yarnPath`, `packageManager`); cache e globais por major só no processo do Yarn; `integrate`/`disconnect`; Diagnóstico (`yarn-*`, `system-path-yarn`, `node-corepack-shims`); Limpeza; `scripts\phase19\yarn-system-ADMIN.ps1`. |
| #38 | O gerenciador padrão (`node.packageManager`, `wb node manager`, `set_package_manager`), `Request.manager` e `wb new --manager`, a detecção por `packageManager` e lockfiles (o `package-lock.json` por último), as pendências `lockfiles-multiple`, `yarn-version-missing`, `yarn-missing`, o "Rodar" com Yarn, `node-manager-missing`. |
| #39 `feat/phase-19-bun-deno` | `tools::bun` e `tools::deno` (digest SHA-256 e assinatura Authenticode; o `-baseline` sem AVX2; o `bunx.exe`), o selo do exe (`tools::seal`), PATH e variáveis, `wb bun`/`wb deno`, Diagnóstico (`bun-*`, `deno-*`, `*-modified`), Limpeza e pendências `bun-missing`/`deno-missing`. |
| `feat/phase-19-ui` | As telas Yarn, Bun e Deno (subpáginas de Node), o cartão "Gerenciador padrão" e a escolha no Novo projeto, as linhas do Painel, a bandeja, os ícones, os textos nos dois idiomas, os comandos do app (`yarn_which`, os caminhos), `scripts\phase19\fake-root.ps1`, o `CLAUDE.md`, os READMEs, a versão `0.19.0` e este relatório. |

## 2. Como validar

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (417 testes do núcleo, 26 da CLI, 4 do app), e, com o Node 24 à frente do PATH, `npx tsc --noEmit`, `npm run build`, `node scripts/phase17/texts.mjs check` e `parity` (0 problemas).
- **A raiz falsa** (rodada nesta sessão, com downloads reais do registry do npm e do GitHub): `scripts\phase19\fake-root.ps1 -Action Setup -Apply`, `-Action Scenario -Apply`, `-Action Cleanup -Apply`. O `Launch` quem está no PC roda.
  - Yarn 1.22.22, 3.8.7 e 4.19.0 instalados (a `integrity` SHA-512 conferida); `use`, `remove`; uma versão que não existe recusada.
  - Por projeto: `yarn --version` deu 1.22.22 (sem configuração e com dois lockfiles), 4.19.0 (`packageManager`), 3.8.7 (o `yarnPath` do projeto), e recusou o `packageManager` de outro gerenciador e uma major não instalada, com o comando que instala. O `self-update` e o `selfupdate` foram recusados. Nenhum arquivo dos projetos mudou (hash antes e depois).
  - Cache e globais: `data\yarn\cache`, `data\yarn\global` e `data\yarn\berry`, sem nenhuma `YARN_*` no registro.
  - Bun 1.4.5 e Deno 2.9.9: `--version`, `bunx`, as variáveis só depois da instalação e removidas no `disconnect`; um byte a mais no `bun.exe` apareceu como `bun-modified`.
  - `wb node manager` (auto, yarn, bun), `wb new … --manager` simulado, `wb project list`, `wb clean scan` das categorias novas, o `doctor`.
- **Prints:** `screens.mjs` completo (as três páginas novas, nos dois idiomas e nos dois temas), contra um baseline tirado da `main` antes de qualquer edição do front. Só mudaram, pixel a pixel, o que devia: Node (o cartão e os subitens da barra), pnpm (a barra), Painel (as linhas), Limpeza (os itens novos); `overflow.txt` vazio e `contrast.txt` igual.
- **Nada do que existe muda:** `check-unchanged.ps1 -Action Compare -Skip screens`. As diferenças são acréscimos: os testes novos (as únicas linhas "removidas" são as contagens de testes, que cresceram), `wb yarn|bun|deno`, `wb node manager` e as opções novas no `--help`, os comandos novos do Tauri, os textos novos; `profile` e `doc` iguais.
  - Asserções mudadas nos testes antigos: `layout::paths_derive_from_root` (as entradas do PATH da fase) e `manager: None` nos dois `Request` de `newproject/tests.rs`.

## 3. Segurança e regras

- Nada foi instalado nem integrado na raiz real `C:\workbench`: os downloads reais foram para `%TEMP%\workbench-tests\phase19` (já removida). Nenhum `yarn global`, `bun upgrade`, `deno upgrade`, `corepack enable` nem `yarn set version` foi rodado; o `.npmrc`, o `.yarnrc` e o `%LOCALAPPDATA%\Yarn` do usuário não foram tocados, e os testes e a raiz falsa usam `HOME`, `USERPROFILE` e `npm_config_userconfig` falsos.
- Origens novas só as aprovadas: `registry.npmjs.org` (caminhos exatos de consulta e os `.tgz`), `api.github.com`/`github.com` para o Bun e o Deno. Nenhuma dependência nova.
- O Yarn do sistema (MSI) só sai do PATH do sistema pelo script elevado que quem está no PC roda; o programa continua instalado.

## 4. Pendências e o que ficou para depois

- **Assinaturas e atestados do registry do npm** não são conferidos (pediriam um crate de criptografia); vale a `integrity` SHA-512.
- **Pré-releases** do Yarn não são oferecidas; o `available` mostra a mais nova de cada linha (4, 3, 2 e 1) e o `--all` os patches.
- **O Yarn 1 do PC já falha com o `.npmrc` do perfil** (`${GITHUB_PACKAGES_TOKEN}` sem valor no ambiente): o Yarn do Workbench lê o mesmo arquivo e falha do mesmo jeito; o `.npmrc` é do usuário e fica como está.
- Os nomes que mudaram em relação ao plano: o achado é `system-path-yarn`; entrou `yarn-launcher-missing`/`-other` (os lançadores do Composer como modelo).
- Os signers aceitos: o Bun, "Codeblog" ou "Oven" (o certificado é da Codeblog CORP); o Deno, "Deno Land" (Deno Land Inc.).
- **Troca de versão por projeto** para o Bun e o Deno fica para a fase 22 (só leitura nesta).
- **Ainda com o ok de quem está no PC** (nada disso foi feito): `wb yarn install`/`wb bun install`/`wb deno install` e `wb integrate --apply` na raiz real; `scripts\phase19\yarn-system-ADMIN.ps1` (elevado); `winget uninstall Yarn.Yarn`; e a release `v0.19.0` (a tag é do mantenedor).

## 5. Limpeza de fim de fase

Levantamento no repositório, com o ok do mantenedor (09/12/2026):

| # | Item | Motivo |
|---|---|---|
| 1 | `target\` (≈ 18,4 GB, não versionado) | `cargo clean` o regenera pelo build. **Removido** (24 454 arquivos). |
| 2 | Branches locais já mergeadas: `docs/phase-19-plan`, `feat/phase-19-yarn`, `-manager`, `-bun-deno`, `-ui` | Estão na `main` pelos squash merges. **Apagadas** (as remotas o GitHub já apagou). |

Sem código morto, tela ou componente órfão, script substituído, fixture sem teste nem sobra não versionada fora do `.gitignore`.

## 6. Release

`v0.19.0` criada pelo agente com o ok do mantenedor (tag no commit do PR #40).
