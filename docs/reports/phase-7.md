# Fase 7 — Relatório: Node.js (Node, npm e pnpm)

Data: 20/11/2026.

**Resultado:** o Node e o pnpm seguem agora o mesmo modelo do PHP. Os dois primeiros critérios de aceite foram cumpridos com download real numa raiz falsa (seção 2), e a bandeja ainda espera o seu clique. O terceiro (PC real) depende de você: as etapas, na ordem, estão na seção 5. O `C:\workbench`, o seu PATH e o nvm não foram tocados.

- **Núcleo comum:** o que a fase 5 tinha dentro do PHP virou peça comum: `archive` (zip), `staging` (instalação atômica) e `current` (junções). O PHP passou a usá-las sem mudar de comportamento: os testes da fase 5 e da fase 6 passam, e a simulação de "Aplicar perfil" nas 6 versões reais continua em "Nothing to do".
- **Node e pnpm:**
  - versões em `bin\node` e `bin\pnpm`, com as junções `current`;
  - catálogo com SHA-256 (o `SHASUMS256.txt` do `nodejs.org` e o `digest` do GitHub);
  - instalação atômica, atualização de patch e remoção para a Lixeira.
- **npm:** os globais ficam na pasta de cada versão, e o cache vai para `data\npm-cache`, pelo `etc\npmrc` da versão.
- **pnpm:** fica à parte do Node (decisão (a)), com `PNPM_HOME`, store, cache e estado em `data\`.
- **Integração, Diagnóstico e migração do nvm:**
  - "Integrar a este PC" põe Node e pnpm no PATH do usuário e grava as variáveis do pnpm;
  - o Diagnóstico ganhou o grupo "Node e pnpm";
  - `wb node migrate-nvm` e o script elevado `nvm-system-ADMIN.ps1` tiram o nvm-windows.
- **CLI, janela e bandeja:**
  - `wb node …` e `wb pnpm …`;
  - a tela Node, com versões, fila, disponíveis, pnpm, terminal num projeto e integração;
  - o submenu Node na bandeja.
- **Testes:** `cargo test --workspace` passa com 172 testes (154 no núcleo, 17 na CLI e 1 no app). Eram 147 no fim da fase 6. `cargo clippy … -D warnings`, `cargo fmt --check`, `npm run typecheck` e `npm run build` passam.
- **Dependências:** nenhuma nova, nem no Rust nem no npm. O crate `windows` (já na lista) ganhou as features `Win32_System_Com`, `Win32_UI_Shell` e `Win32_UI_Shell_Common`, para o seletor de pasta.
- **Origens novas** (aprovadas por você na revisão do plano): `nodejs.org`, `api.github.com`, `github.com`, `release-assets.githubusercontent.com` e `objects.githubusercontent.com`. A regra 5 do `CLAUDE.md` mudou no mesmo commit (`9fbaf9d`).

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. O que existe

### 1.1 Núcleo (`workbench-core`)

| Módulo | O que faz |
|---|---|
| `archive` (novo) | `extract_all` com proteção contra zip-slip e a opção de tirar a pasta-raiz do zip (o do Node tem `node-v…-win-x64\`); `extract_one`. Saíram de `install`. |
| `staging` (novo) | `reserve` (trava `tmp\staging\<nome>.lock` e recusa destino existente), `Slot::build` (sobra para a Lixeira, staging novo, Lixeira no erro) e `commit` (rename). O `install::install` do PHP usa. |
| `current` (novo) | `Active<T>` e `active`/`switch` sobre a junção, comuns ao PHP, ao Node e ao pnpm. `php::Active` é um alias. |
| `tool` (novo) | Node e pnpm: descoberta, versão ativa, `use_version`, catálogo em cache, `entries`, `plan_install`/`install`, `plan_update`/`apply_update`, `plan_remove`/`apply_remove`. |
| `node` (novo) | `index.json` (só estáveis com `win-x64-zip`, a partir do Node 16), linhas LTS e Current, SHA-256 do `SHASUMS256.txt`, conferências (`node -v`, recurso de versão, `npm -v`, `npm config get cache`), `etc\npmrc` e globais. |
| `pnpm` (novo) | Releases do GitHub (sem pré-releases, com o `pnpm-win32-x64.zip` e o `digest`), `pnpm -v` com o ambiente do Workbench, `env_vars`. |
| `node_project`, `semver` (novos) | `.nvmrc`, `.node-version` e `engines.node`, na pasta e nas de cima; faixas do semver (`^`, `~`, `>=`, `x`, `||`, hífen), `lts/*`, `lts/<codinome>`. Sem o crate `semver`. |
| `nvm` (novo) | Plano e aplicação da migração do lado do usuário (seção 1.5). |
| `exec` (novo) | `Runner` (roda um programa com variáveis extras e lê o recurso de versão); `RealRunner`. |
| `integration`, `doctor`, `layout`, `download`, `error` | Seções 1.3 e 1.4; caminhos novos; origens em lista; `DirFetcher` serve caminhos aninhados; erros `ToolVersionNotFound`, `ActiveTool`, `Migration`. |

**Catálogo do Node** (`data\downloads\catalog\node\`, 12 h)
- Uma linha por major. É LTS quando alguma versão dela tem codinome (`Krypton`), e a linha inteira leva o codinome.
- "Current" é só a linha sem LTS mais nova que a LTS mais nova. Hoje não há nenhuma: a 25 parou em março e a 27 só tem alpha.
- As linhas antigas sem LTS (17, 19, 21, 23, 25) não aparecem, a não ser que estejam instaladas.
- O `SHASUMS256.txt` de cada versão é baixado na instalação e guardado em `catalog\node\shasums\`. Sem a linha do zip, a versão não é instalável.

**Instalação do Node**
1. Trava.
2. SHA-256 do `SHASUMS256.txt` e download para `data\downloads\node\` (com `.part`, retomada e `manifest.json`).
3. Extração sem a pasta-raiz, em `tmp\staging\node-v<x>-win-x64`.
4. Recurso de versão do `node.exe` e `node -v`.
5. `etc\npmrc` com `cache=<raiz>\data\npm-cache`.
6. `npm -v` e `npm config get cache` (com `--no-update-notifier`).
7. Rename para `bin\node`.
8. `node -v` e `npm -v` de novo, na pasta final.

**Instalação do pnpm:** a mesma, com o SHA-256 do `digest` e `pnpm -v` rodado com `PNPM_HOME` e as pastas de `data\`. O zip traz `pnpm.exe` (59,8 MB) e uma pasta `dist` quase vazia.

**Atualização de patch** (mesma major):
- como no PHP, a anterior vai para a Lixeira por padrão (`--keep-old` a mantém) e nunca sai enquanto for a ativa;
- o plano lista os globais do npm da anterior, que não passam para a nova;
- as linhas próprias do `etc\npmrc` antigo vão para o novo.

### 1.2 CLI

```
wb node list | current | use <versão>
wb node available [--refresh] [--all] [--json]
wb node install <versão>|lts|lts/<codinome>|latest [--apply]
wb node update [<versão>|--all] [--no-use] [--keep-old] [--apply]
wb node remove <versão> [--apply]
wb node which [<pasta>] [--json]
wb node migrate-nvm [--apply]
wb pnpm list | current | use | available | install | update | remove   (mesmas opções)
wb integrate [--apply] [--version <php>] [--node-version <v>] [--pnpm-version <v>]
             [--replace-composer-home] [--replace <VARIÁVEL>]…
```

Tudo simulado sem `--apply`. O progresso sai no stderr com as etapas de cada ferramenta.

### 1.3 Integração ("Integrar a este PC" e "Desconectar")

- **Entradas do PATH do usuário, nesta ordem:**
  - as do PHP: `bin\php\current`, `bin\composer`, `data\composer\vendor\bin`, `bin\wb`;
  - as novas: **`bin\pnpm\current`, `bin\node\current` e `data\pnpm`**.
  - Como antes, as que faltam entram no início, e as que existem ficam onde estão.
  - Neste PC, as três novas entram antes de `bin\wb` (a simulação no PC real mostra isso).
  - O pnpm gerenciado vem antes do Node, para ganhar de um `pnpm.cmd` instalado por `npm i -g pnpm`.
- **Variáveis do usuário:**
  - `PNPM_HOME = data\pnpm`, `pnpm_config_cache_dir = data\pnpm-cache` e `pnpm_config_state_dir = data\pnpm-state`;
  - um valor diferente do nosso (o `PNPM_HOME` de hoje aponta para `%LOCALAPPDATA%\pnpm`) só é trocado com confirmação: `--replace PNPM_HOME` na CLI, ou a caixa no diálogo da bandeja e da janela.
- **Junções:** `bin\node\current` e `bin\pnpm\current` são criadas quando faltam e há versão instalada (padrão: a mais nova; na CLI, `--node-version` e `--pnpm-version`).
- **Backup:** o `HKCU\Environment` (PATH, `COMPOSER_HOME` e as três variáveis) vai para `data\backup\<ts>-integrate\` antes de gravar.
- **Desconectar:** tira só as entradas e as variáveis com o nosso valor.

### 1.4 Diagnóstico

- **Grupo novo "Node e pnpm"** (códigos `node-…` e `pnpm-…`). As checagens só valem quando há uma versão em `bin\node` ou `bin\pnpm`; por isso o `wb doctor` deste PC continua em 0 erros e 0 avisos.
- **Achados:**
  - junções ausentes ou quebradas;
  - `bin\node\current` fora do PATH do usuário, ou com outro `node.exe` antes dele;
  - pastas do pnpm fora do PATH;
  - variáveis do pnpm ausentes ou com outro valor;
  - o pnpm avulso ainda no PATH;
  - sobras do nvm (`node-nvm-leftover`, com a correção nova **`migrate-nvm`**).
- **PATH do sistema** (com Node instalado):
  - `system-path-node`: uma entrada do nvm ou com `node.exe`;
  - `system-path-nvm-vars`: `NVM_HOME`/`NVM_SYMLINK` no sistema.
  - Os dois indicam o script elevado.

### 1.5 Migração do nvm-windows

| O quê | Para onde | Quem |
|---|---|---|
| `C:\workbench\nvm` (v16, v24, `nvm.exe`…) | `_archive\nvm\nvm` (rename) | `wb node migrate-nvm --apply` |
| `C:\workbench\nodejs` (symlink) | `_archive\nvm\nodejs` (rename do próprio link) | idem |
| `NVM_HOME`, `NVM_SYMLINK` do usuário | saem, com backup | idem |
| `%LOCALAPPDATA%\pnpm` no PATH do usuário | sai do PATH (a pasta fica) | idem, só com o pnpm do Workbench instalado |
| `C:\workbench\nvm` e `C:\workbench\nodejs` no PATH do sistema; `NVM_HOME`, `NVM_SYMLINK` do sistema | saem | `scripts\phase7\nvm-system-ADMIN.ps1` (**você, elevado**) |

- **`migrate-nvm` recusa:**
  - enquanto o sistema ainda tiver o nvm;
  - enquanto não houver Node em `bin\node`, para o `node` nunca sumir no meio.
- **Se uma pasta não puder ser movida** (um `node.exe` dela rodando), o que já foi movido volta, e nada é gravado no registro.
- **O script elevado:**
  - segue o modelo do `05-system-path-ADMIN.ps1`: sem `-Apply` só mostra o plano, e `-Apply` recusa sem elevação;
  - preserva a ordem, o tipo e as `%VARS%`;
  - faz backup JSON + `.reg` em `data\backup\<ts>-nvm-system\` e manda `WM_SETTINGCHANGE`;
  - `-Undo <pasta> -Apply` só desfaz se o PATH for o que ele gravou;
  - para se sobrar outro `node.exe` no PATH do sistema;
  - o parâmetro `-TestKey` (só para testes) troca o `HKLM` por uma chave em `HKCU\Software\WorkbenchTest\`. Com ele conferi aplicar e desfazer sem admin: o PATH voltou byte a byte, com o tipo `REG_EXPAND_SZ` e as `%VARS%`.

### 1.6 App e janela

- **`src-tauri`:**
  - `tools.rs` (novo): catálogo, troca, instalação pela fila, atualização, remoção, pasta, terminal da versão, caminhos, seletor de pasta (`IFileOpenDialog`) e a detecção e o terminal do projeto;
  - `jobs.rs`: a fila roda PHP, Node e pnpm (`Job.tool`), e a dica da bandeja diz "Baixando Node 24.22.3: 42%";
  - `tray.rs`: submenu **Node 24.22.3** ▸ versões, separador, **pnpm 12.22.0** ▸ versões e "Versões do Node…". A dica da bandeja passa a "Workbench — PHP 8.4.28 · Node 24.22.3";
  - `state.rs`: o estado ganhou `node` e `pnpm` (versões, npm, globais), sem rodar programas;
  - `watch.rs`: acompanha `bin\node`, `bin\pnpm`, as junções e o `PNPM_HOME`;
  - `actions.rs`: o terminal aceita qualquer lista de pastas;
  - `dialog.rs`: os diálogos de integrar e desconectar mostram as variáveis e as junções novas.
- **Janela:**
  - **Node** saiu do "em breve" na barra lateral;
  - a tela Node (`NodePage.tsx`) segue o visual da tela PHP. Tem as versões do Node e do pnpm (cartão expansível com pasta, globais, terminal, atualizar e Lixeira), as pastas do npm e do pnpm, a fila, as disponíveis (Node por linha LTS/Current e pnpm por major), o projeto ("Escolher pasta…", a versão detectada e de onde veio, "Abrir terminal" ou "Baixar e instalar") e a integração;
  - a fila (`Downloads.tsx`) agora é comum e filtrada por tela;
  - os diálogos de correção (`FixDialog.tsx`) mostram a migração do nvm e as variáveis do pnpm.
- **Conferido no navegador** com os dados de exemplo (`npm run dev`), nos temas claro e escuro, sem erros no console: a tela, "Escolher pasta…", "Baixar e instalar" com a fila, e a tela PHP sem os trabalhos do Node.

### 1.7 Scripts (`scripts/phase7/`, PowerShell 5.1, só ASCII)

- `nvm-system-ADMIN.ps1` (seção 1.5).
- **`fake-root.ps1`** (`-Action Setup|Scenario|Launch|Wb|Cleanup`):
  - **Setup:** monta a raiz falsa com um nvm falso (pasta e junção) e chaves falsas com a forma deste PC: o pnpm avulso no PATH, o `PNPM_HOME` antigo e o nvm nos dois ambientes;
  - **Scenario:** roda os critérios com download real (seção 2).

---

## 2. Critérios de aceite

Rodados em 20/11 com o `wb.exe` de release, numa raiz falsa em `%TEMP%\workbench-tests\phase7`, com a sua autorização para o download real (`fake-root.ps1 -Action Setup -Apply` e `-Action Scenario -Apply`).

### 2.1 Instalar a LTS mais nova numa raiz falsa, com SHA-256 conferido; `node -v`, `npm -v` e `pnpm -v` funcionam ✓

```
> wb node install 26 --apply
  zip:     https://nodejs.org/dist/v26.13.1/node-v26.13.1-win-x64.zip  [to download; SHA-256 from SHASUMS256.txt]
  ...
Installed ...\phase7\bin\node\node-v26.13.1-win-x64 (downloaded).
  sha256 e2edda75bfb089654705cf65a13b58933bfd5f57148e8ebda916f58a2474f1f7 (SHASUMS256.txt)
  v26.13.1, npm 11.20.0
```

| Versão | SHA-256 conferido | Saída |
|---|---|---|
| Node 26.13.1 | `e2edda75…f1f7` | `v26.13.1`, npm 11.20.0 |
| Node 24.22.3 | `e612af99…7d9f` | `v24.22.3`, npm 11.19.1 |
| Node 16.20.2 | `f8bb35f6…0ec3` | `v16.20.2`, npm 8.19.4 |
| pnpm 12.22.0 | `0a9c1bc1…8ffe` (`digest` do GitHub) | `12.22.0` |

Os hashes da 26.13.1 e da 16.20.2 são os mesmos lidos no `SHASUMS256.txt` durante a investigação.

Depois de `wb integrate --apply --replace PNPM_HOME` (nas chaves falsas), numa sessão com o PATH do usuário falso:

```
  where.exe node             ...\phase7\bin\node\current\node.exe
  node -v                    v24.22.3
  npm -v                     11.19.1
  npm config get cache       ...\phase7\data\npm-cache
  where.exe pnpm             ...\phase7\bin\pnpm\current\pnpm.exe | C:\Users\...\AppData\Local\pnpm\pnpm.exe
  pnpm -v                    12.22.0
  pnpm store path            ...\phase7\data\pnpm\store\v11
  pnpm config get cacheDir   ...\phase7\data\pnpm-cache
  pnpm config get stateDir   ...\phase7\data\pnpm-state
```

- **pnpm 12 com o Node 16:** um projeto sem dependências, com o script `"hello": "node -v"`, rodou `pnpm install` ("Already up to date") e `pnpm run hello` → `v16.20.2`.
- **Nada em `%LOCALAPPDATA%` ou `%APPDATA%` por obra do Workbench.** Conferi `npm-cache`, `pnpm`, `pnpm-cache`, `pnpm-state`, `node`, `node-gyp`, `Roaming\npm` e `Roaming\npm-cache`.
  - Os únicos arquivos novos eram logs em `%LOCALAPPDATA%\npm-cache\_logs`, todos do npm do **nvm** (`C:\workbench\nodejs`), das minhas compilações (`npx tauri build`, `npm run typecheck`), anteriores ao cenário.
- **Defender:** não bloqueou o `pnpm.exe`.

### 2.2 Trocar a versão muda o `node -v` num terminal já aberto (pela junção) ✓ (pela CLI); bandeja: falta o seu clique

Na mesma sessão, sem reler o PATH:

```
The same session, after wb node use 26 (PATH not reread):
  node -v                    v26.13.1
  node -v (after use 16)     v16.20.2
  pnpm -v (Node 16)          12.22.0
  node -v (back to 24)       v24.22.3
```

- A bandeja chama o mesmo `tool::use_version` que o `wb node use`.
- A bandeja real não pode ser clicada pelo meu shell, e as chaves falsas gravadas por ele não aparecem para o `Workbench.exe` da sua sessão (fase 4, seção 4.7).
- O teste da bandeja fica com você: roteiro na seção 3.

### 2.3 No PC real: `where.exe node` lista primeiro `C:\workbench\bin\node\current\node.exe` e o nvm saiu do PATH do sistema; nada apagado — **pendente** (seção 5)

- **Na raiz falsa,** com o script elevado rodando contra a chave falsa do sistema (`-TestKey`), a sequência completa funcionou:
  - `migrate-nvm` recusou antes do script e passou depois;
  - `_archive\nvm` ficou com `nodejs` e `nvm`;
  - o PATH do sistema ficou `C:\Windows\System32;C:\Windows`;
  - o PATH do usuário perdeu só o `%LOCALAPPDATA%\pnpm`.
- **No PC real, só em simulação:**
  - `wb node migrate-nvm` lista o plano e recusa ("the system environment still points at nvm" e "no Node version in bin\node");
  - `wb integrate` mostra as três entradas novas, as duas variáveis a criar e o `PNPM_HOME` mantido sem `--replace`.

### 2.4 Regressão no PC real ✓

- `wb php apply-profile` (simulação) nas 6 versões: "Nothing to do".
- `wb doctor`: 0 erros, 0 avisos, 0 observações.
- Nada foi gravado no `C:\workbench`, no registro real ou nas pastas do nvm. Todas as conferências no PC real foram leituras ou simulações.

---

## 3. Como rodar e validar

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run typecheck
npm run build
cargo build --release -p wb                 # target\release\wb.exe
npx tauri build --no-bundle                 # target\release\Workbench.exe

# Raiz falsa com download real (num PowerShell seu; feche antes o Workbench da bandeja):
.\scripts\phase7\fake-root.ps1 -Action Setup -Apply
.\scripts\phase7\fake-root.ps1 -Action Scenario -Apply    # opcional: os critérios pela CLI
.\scripts\phase7\fake-root.ps1 -Action Launch
.\scripts\phase7\fake-root.ps1 -Action Cleanup -Apply

# Tela no navegador, com dados de exemplo:
npm run dev
```

**Para o critério 2.2 na bandeja**, depois do `Setup` e do `Scenario`, com o `Launch`:
1. Abra um PowerShell e rode `$env:Path = "$env:TEMP\workbench-tests\phase7\bin\node\current;" + $env:Path; node -v`.
2. Troque a versão pelo submenu **Node** da bandeja.
3. Rode `node -v` de novo no mesmo terminal.

---

## 4. Divergências e ocorrências

1. ⚠ **`COMPOSER_HOME` continua com o tipo próprio.** O plano falava em transformar `ComposerHome` numa lista `OwnedVar`. Para não mexer no que o PHP já fazia, o `COMPOSER_HOME` ficou como estava e as três variáveis do pnpm entraram numa lista nova (`IntegratePlan.vars`). Na CLI, `--replace COMPOSER_HOME` também funciona, como sinônimo de `--replace-composer-home`.
2. ⚠ **Ordem do PATH num PC já integrado.** As entradas novas entram no início, antes das que já estavam (regra da fase 3). Num PC novo, ficam depois de `bin\wb`. Nos dois casos o pnpm gerenciado vem antes do Node.
3. ⚠ **Checagens do Node condicionais.** O grupo "Node e pnpm" e o conflito do nvm no PATH do sistema só aparecem quando há Node ou pnpm em `bin\node`/`bin\pnpm`. Sem isso, o nvm no sistema não é um conflito, e o Diagnóstico deste PC continua limpo até a migração começar.
4. ⚠ **Linhas antigas sem LTS ficam de fora** da lista (17, 19, 21, 23, 25), como as versões sem checksum do PHP. Pedidas pela CLI (`wb node install 25`), elas instalam normalmente.
5. ⚠ **SHA-256 do pnpm pelo `digest` da API do GitHub.** A release não publica arquivo de checksum. O `digest` é calculado pelo GitHub no upload: protege contra corrupção e troca no caminho, como o SHA-256 do PHP e do Node, mas não contra uma release adulterada na origem.
6. ⚠ **`devdir` do node-gyp não conferido.** A ideia de pôr os headers do node-gyp em `data\` pelo `etc\npmrc` (`devdir`) não foi testada, porque precisaria compilar um módulo nativo (mais downloads). Hoje eles iriam para `%LOCALAPPDATA%\node-gyp`, por obra do node-gyp e só quando um módulo nativo for compilado. Fica nas pendências.
7. ⚠ **Store do pnpm 12 em `store\v11`.** É o formato da store, não a versão do pnpm.
8. **Primeira rodada do cenário falhou** por um defeito do script, não do Workbench (commit `1e00283`). No PowerShell 5.1, com `ErrorActionPreference = Stop`, uma linha de progresso do `wb` no stderr redirecionado parava o script. A segunda rodada retomou o download e passou.
9. **Seletor de pasta:** `IFileOpenDialog` pelo crate `windows`, numa thread própria (COM), com a janela como dona. Não pede plugin novo do Tauri.
10. **Erros por ferramenta:** `ToolVersionNotFound` ("no Node version matches…") e `ActiveTool` ("…is the active Node version (bin\node\current)…"). As mensagens do PHP não mudaram (os testes da CLI as conferem).
11. **Teste do symlink do nvm:** criar um symlink pede admin ou o Modo Desenvolvedor. Nos testes, uma junção faz o papel do `nodejs`. O rename move o próprio link nos dois casos.

## 5. Pendências

### 5.1 Migração no PC real

1. ✓ **Feito em 20/11, com o seu ok (download real):**
   - instalados no `C:\workbench`, com o SHA-256 conferido: Node 26.13.1 (`e2edda75…f1f7`), 24.22.3 (`e612af99…7d9f`) e 16.20.2 (`f8bb35f6…0ec3`), e pnpm 12.22.0 (`0a9c1bc1…8ffe`);
   - ativos: `bin\node\current` → 24.22.3 e `bin\pnpm\current` → 12.22.0;
   - cada versão tem o `etc\npmrc` com `cache=C:\workbench\data\npm-cache`.
   - A primeira tentativa da 26 falhou no rename final (seção 5.4); a segunda, com a correção, passou sem baixar de novo.
2. ✓ **Executáveis trocados:**
   - `C:\workbench\Workbench.exe` (`899D2E86…`) e `C:\workbench\bin\wb\wb.exe` (`C729B8C1…`) são os da fase 7 com a correção do rename, com o hash conferido contra o `target\release`;
   - os da fase 6 foram para `_archive\workbench-exe-phase6\` e `_archive\wb-exe-phase6\`;
   - os da fase 7 anteriores à correção (de minutos antes) foram para `_archive\workbench-exe-phase7-0\` e `_archive\wb-exe-phase7-0\`;
   - o Workbench estava rodando: o processo aberto continua com a versão da fase 6 até você sair e abrir de novo.
3. **Integrar — falta (seu):** a gravação no seu `HKCU\Environment` não foi coberta pelo seu ok e ficou para você. Faça pela bandeja ("Integrar a este PC…", marcando a caixa que troca o `PNPM_HOME`) ou por:

   ```powershell
   wb integrate --apply --replace PNPM_HOME
   ```

   Com backup em `data\backup\<ts>-integrate\`. Até o passo 4, o nvm do PATH do sistema continua ganhando, então o `node` dos terminais não muda.
   - Hoje o `wb doctor` mostra 3 erros e 8 avisos, que são exatamente estes passos: integrar, o script elevado e o `migrate-nvm`.
4. **Você, num PowerShell elevado:**

   ```powershell
   C:\workbench\apps\workbench\scripts\phase7\nvm-system-ADMIN.ps1
   ```

   ```powershell
   C:\workbench\apps\workbench\scripts\phase7\nvm-system-ADMIN.ps1 -Apply
   ```

5. **`wb node migrate-nvm --apply`** (eu, com o seu ok, ou você pelo Diagnóstico, "Tirar o nvm-windows…"): move `nvm` e `nodejs` para `_archive\nvm`, tira `NVM_HOME`/`NVM_SYMLINK` do usuário e o `%LOCALAPPDATA%\pnpm` do PATH.
6. **Terminal novo:** `where.exe node`, `node -v`, `npm -v`, `pnpm -v` e `wb doctor`.

### 5.2 Depois da migração

- **Reinstalar os globais:**
  - os do npm da v24.16.0 do nvm (`eas-cli`, `neon` e o `npm@12`, que você tinha atualizado): `npm i -g eas-cli neon npm@12`;
  - os do pnpm avulso (`eas` e `tsc`), se ainda forem usados: `pnpm add -g …`.
- **O que fica onde está, fora do `C:\workbench`, sem o Workbench mexer:**
  - `%LOCALAPPDATA%\npm-cache` (9,4 GB) e `%APPDATA%\npm-cache` (53 MB);
  - `%APPDATA%\npm` (255 MB de globais da época do MSI);
  - `%LOCALAPPDATA%\pnpm` (pnpm 10.10.0, store de 7,4 GB e `.tools`);
  - `%LOCALAPPDATA%\pnpm-cache`, `pnpm-state` e `node\corepack`.
  - Dá para limpar à mão quando quiser.

### 5.4 Defeito achado na instalação real (corrigido)

- **O que aconteceu:**
  - a primeira instalação da Node 26.13.1 no `C:\workbench` falhou no último passo: o rename de `tmp\staging\node-v26.13.1-win-x64` para `bin\node` deu "Acesso negado" (erro 5), logo depois de o `node.exe` e o npm rodarem dentro da pasta;
  - o antivírus (ou o carregador do Windows) ainda segurava o executável por um instante, e por isso a pasta de staging também não foi para a Lixeira;
  - o `bin\node` não mudou, e o zip ficou guardado.
  - Na raiz falsa, em `%TEMP%`, isso não aconteceu.
- **Correção** (commit `9cb12b9`):
  - o rename final da instalação (`staging::commit`, comum ao PHP, ao Node e ao pnpm) tenta de novo por cerca de 8 s quando recebe os erros 5 ou 32;
  - um teste novo segura um arquivo da pasta por 0,5 s e confere que a instalação espera e termina.
  - Na segunda tentativa, a sobra de `tmp\staging` foi para a Lixeira, e a instalação passou.
- **Testes:** 171 naquele momento (153 no núcleo); 172 (154 no núcleo) depois da correção do pnpm, na seção 6.2.

### 5.3 Outras

- **Bandeja e janela no app:** a aprovação final da tela é sua, no app rodando (raiz falsa com `Launch`, ou o PC real depois do passo 2).
- **`devdir` do node-gyp** (seção 4, item 6).
- **Lixeira:** a raiz falsa `phase7`, com os zips baixados (cerca de 150 MB), está lá até você esvaziá-la.
- **Fase 8:** não começada.

## 6. Verificação depois das suas pendências (20/11/2026, à noite)

### 6.1 O que está certo

- **Ordem dos passos:** você rodou o script elevado (22:32), a integração (22:32) e o `migrate-nvm` (22:33). Cada um deixou o seu backup em `data\backup\` (`…-nvm-system`, `…-integrate`, `…-migrate-nvm`).
- **PATH do sistema:** perdeu só `C:\workbench\nvm` e `C:\workbench\nodejs`. As outras 21 entradas ficaram iguais e na mesma ordem (`REG_SZ`). `NVM_HOME` e `NVM_SYMLINK` saíram do sistema e do usuário.
- **PATH do usuário (`REG_SZ`):** começa com `bin\pnpm\current`, `bin\node\current`, `data\pnpm`, `bin\wb`, `bin\php\current`, `bin\composer`. O `%LOCALAPPDATA%\pnpm` saiu, e o resto ficou igual.
- **Variáveis:** `PNPM_HOME`, `pnpm_config_cache_dir` e `pnpm_config_state_dir` apontam para `data\`.
- **Pastas:** `C:\workbench\nvm` e `C:\workbench\nodejs` estão em `_archive\nvm\`. Nada foi apagado.
  - O link `_archive\nvm\nodejs` ainda aponta para `C:\workbench\nvm\v24.16.0`, que agora está em `_archive\nvm\nvm\v24.16.0`. Ficou um link quebrado, inofensivo.
- **Junções:** PHP 8.4.28, Node 24.22.3 e pnpm 12.22.0.
- **Num terminal novo** (PATH do sistema + usuário, lido do registro):

  ```
  where node           C:\workbench\bin\node\current\node.exe
  where pnpm           C:\workbench\bin\pnpm\current\pnpm.exe
  where php            C:\workbench\bin\php\current\php.exe
  node -v              v24.22.3
  npm -v               12.2.3
  npm prefix -g        C:\workbench\bin\node\current
  npm config get cache C:\workbench\data\npm-cache
  pnpm -v              12.22.0
  pnpm store path      C:\workbench\data\pnpm\store\v11
  npm ls -g            corepack, eas-cli@27.11.0, neon@9.9.0, npm@12.2.3
  wb doctor            0 erros, 0 avisos
  ```

- **Globais do npm:** os que você reinstalou estão na pasta da Node 24, como planejado.
- **Workbench aberto:** é o executável da fase 7 com a correção do rename (`899D2E86`), iniciado às 22:29.

### 6.2 Defeito achado: os atalhos globais do pnpm ficam em `data\pnpm\bin` (corrigido no código)

- **O que acontece:** o pnpm 12 põe os atalhos dos pacotes globais em `PNPM_HOME\bin`, e não em `PNPM_HOME`. O próprio pnpm confirma (`pnpm bin -g` → `C:\workbench\data\pnpm\bin`).
  - Com `data\pnpm` no PATH, `pnpm root -g` e `pnpm add -g` falham com `ERR_PNPM_GLOBAL_BIN_DIR_NOT_IN_PATH`.
  - O Diagnóstico não pegava isso, porque conferia `data\pnpm`.
- **Correção** (commit `48ac90e`):
  - a entrada da integração passou a ser `data\pnpm\bin`;
  - um `data\pnpm` já existente é **trocado no lugar**, então a ordem continua: pnpm, Node e depois os atalhos;
  - "Desconectar" tira as duas;
  - o Diagnóstico confere `data\pnpm\bin` e ganhou o aviso `pnpm-path-obsolete`;
  - a CLI e os diálogos mostram a troca.
  - Teste novo com o PATH deste PC.
- **No PC real** (simulação): `wb integrate` mostra só `~ C:\workbench\data\pnpm -> C:\workbench\data\pnpm\bin (no longer used; replaced in place)`.
- **Falta aplicar** (seção 6.4).

### 6.3 Ocorrência: terminais abertos antes da migração

- Terminais e programas abertos antes da migração (inclusive o app Claude e o meu shell) ainda têm o PATH antigo, com `C:\workbench\nodejs`, que agora está no `_archive`. Neles, `node`, `npm` e `npx` não são achados.
- É esperado: os terminais novos já veem o Node do Workbench. Reabra os terminais (e o app Claude, se ele usar o Node).
- Por causa disso, um `npm run typecheck` meu, logo depois da migração, não chegou a rodar. Com o Node do Workbench no PATH ele achou um erro de tipos nos dados de exemplo (`mock.ts`), já corrigido; agora o typecheck e o build passam.

### 6.4 Aplicado com o seu ok (20/11, 22:53)

1. ✓ **Executáveis trocados:**
   - `C:\workbench\Workbench.exe` (`4383E556…`) e `C:\workbench\bin\wb\wb.exe` (`7FAA7A74…`) têm a correção do pnpm;
   - os anteriores foram para `_archive\workbench-exe-phase7-1\` e `_archive\wb-exe-phase7-1\`;
   - o Workbench aberto (desde 22:29) continua com a versão anterior até você sair e abrir de novo.
2. ✓ **`wb integrate --apply`:**
   - trocou `C:\workbench\data\pnpm` por `C:\workbench\data\pnpm\bin` no mesmo lugar do PATH do usuário, com backup em `data\backup\20261120-225327-integrate\` e `WM_SETTINGCHANGE`;
   - o resto do PATH e as variáveis não mudaram.
3. ✓ **Conferido num terminal novo:** `pnpm bin -g` → `C:\workbench\data\pnpm\bin`, e `pnpm root -g` → `C:\workbench\data\pnpm\global\v11` (antes falhava). O `wb doctor` dá 0 erros e 0 avisos.
4. **Falta só com você:** testar a troca de versão pela bandeja e aprovar a tela Node, no app reaberto.

### 6.5 Pronto para a fase 8?

Levantamento só de leitura, em 20/11:

| Item | Estado |
|---|---|
| Prompt `docs/prompts/phase-8.md` | **não existe ainda** (os das outras fases são seus) |
| MySQL do Laragon | `C:\laragon\bin\mysql\mysql-8.4.3-winx64`; `my.ini` com `port=3306`, `bind-address=0.0.0.0`, `datadir="C:/laragon/data/mysql-8.4"` |
| Dados do MySQL | `C:\laragon\data\mysql-8.4`: 312 MB (o plano dizia 311), 23 bancos de projetos, além de `mysql`, `sys` e `performance_schema` |
| Mailpit do Laragon | `bin\mailpit\1.22.3` |
| Redis do Laragon | `bin\redis\redis-x64-5.0.14.1` (porta antiga e não oficial; decisão pendente no plano) |
| Processos | Laragon, `mysqld`, `mailpit`, `nginx` e `httpd` **parados**. Isso é bom para copiar os dados do MySQL, que pede o servidor parado. |
| Portas | 80, 443, 3306, 33060, 1025, 8025, 6379 e 8080 **livres**. A 5432 é do PostgreSQL 17. |
| PostgreSQL 17 | serviço `postgresql-x64-17` rodando, início automático, ouvindo em `0.0.0.0:5432` |
| Disco C: | 38,5 GB livres (os dados do MySQL e os binários cabem com folga) |
| Repositório | limpo e com os commits; `cargo test` (172), `clippy`, `fmt`, `typecheck` e `build` passam |

- **Decisões que a fase 8 traz** (seção "Fase 8" do `plan.md`):
  - o checksum do MySQL: a Oracle publica MD5 e GPG, sem SHA-256;
  - o Redis: Memurai, Garnet ou deixar para depois.
- **Origens novas da fase 8,** que precisam da sua aprovação: `dev.mysql.com`/`cdn.mysql.com` e as releases do Mailpit no GitHub.
  - Hoje a regra 5 só libera o GitHub para as releases do pnpm.
  - ⚠ A lista de origens no código (`download::ALLOWED_HOSTS`) é por host, então já aceitaria `github.com`. A regra 5 continua valendo: o Mailpit só entra com a sua aprovação, e a fase 8 deve restringir o GitHub por caminho (`/pnpm/pnpm/`, `/axllent/mailpit/`).
- **Antes de começar a fase 8:** o seu teste da bandeja e da tela Node (seção 6.4, item 4) e o prompt da fase 8.

### 6.6 Ajuste depois do seu teste (23/11)

- **Troca de versão do Node:** você testou e funciona.
- **Tela Node:** a pedido seu, o pnpm saiu dela e ganhou uma tela própria (`PnpmPage.tsx`), como subitem de "Node" na barra lateral, do mesmo jeito que "Extensões" fica sob "PHP".
  - Cada tela mostra só as próprias versões, a própria fila, as disponíveis e a própria integração. O cache do npm fica na tela Node, e as pastas do pnpm na tela pnpm.
  - As partes comuns foram para `ToolParts.tsx`, sem cópia de código.
  - Na bandeja, o submenu do pnpm continua dentro de Node e ganhou "Versões do pnpm…", que abre a tela nova.
