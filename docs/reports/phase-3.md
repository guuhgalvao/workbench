# Fase 3 — Relatório: app na bandeja

Datas: 12 e 13/11/2026.

**Resultado:** todos os critérios de aceite da fase 3 foram cumpridos.

- **Executáveis:**
  - `C:\workbench\Workbench.exe` fica residente na bandeja, com menu nativo, e troca a versão do PHP sem janela.
  - `wb.exe` está em `C:\workbench\bin\wb\`, que agora está no PATH do usuário.
- **Integrar e Desconectar:** a lógica fica no núcleo, e os comandos existem na CLI (`wb integrate`, `wb disconnect`) e no menu, com confirmação nativa.
- **Testes:**
  - `cargo test --workspace` passa com 78 testes: 69 no núcleo e 9 na CLI. Eram 66 no fim da fase 2.
  - `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` e `npm run build` passam.
- **Testes de bandeja e janela:** você fez os 7 testes, em 13/11, e todos passaram. O único problema encontrado (o menu demorava a refletir um `wb php use`) foi corrigido e retestado (seção 4.3).
- **Estado final:** a junção terminou na **8.4.27**, como estava no começo da fase.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. O que existe

### 1.1 Núcleo (`workbench-core`)

| Módulo | Novidade |
|---|---|
| `integration` (novo) | Integrar/Desconectar com plano (só leitura) e aplicação com backup (detalhe abaixo da tabela). |
| `layout` | `wb_dir`, `composer_home`, `composer_vendor_bin`, `webview_dir`, `integration_entries`. |
| `env` | `remove(key, name)`: apaga um valor e recusa `HKLM`; relê para conferir. |
| `userpath` | `prepend` e `remove` puros. `plan_prepend` passou a usar `prepend`. `remove` tira só as entradas pedidas, e o resto fica byte a byte igual. |
| `backup` | `backup_environment(layout, label, key, names)` (detalhe abaixo da tabela). |
| `doctor` | Checagens e correções novas (detalhe abaixo da tabela). |
| `error` | `EnvChanged { name }`: a variável mudou depois do plano. |

- **`integration`:**
  - Integrar põe no início do PATH do usuário, nesta ordem e só se faltarem, `bin\php\current`, `bin\composer`, `data\composer\vendor\bin` e `bin\wb`.
  - Também grava o `COMPOSER_HOME` e cria a junção se ela faltar.
  - Desconectar retira essas entradas e o `COMPOSER_HOME` que aponta para `data\composer`.
  - Os dois recusam `HKLM` e recusam valores que mudaram depois do plano.
  - Um `COMPOSER_HOME` com outro valor só é trocado com `replace_composer_home`.
  - `status` diz o que está presente; o menu usa isso para habilitar os itens.
- **`backup_environment`:**
  - Grava em `data\backup\<ts>-<label>\` o `environment.json`, com o valor de cada variável ou `null` se ela não existia.
  - Grava também o `environment.reg`, que restaura tudo por duplo clique e usa `"X"=-` para apagar o que não existia.
  - Se havia `Path`, grava ainda `path.json`/`path.reg`, e com isso o `wb path restore` aceita a pasta.
- **`doctor`:**
  - Checagens novas, todas como aviso: `user-path-missing-composer`, `user-path-missing-composer-vendor`, `user-path-missing-wb`, `composer-home-missing`, `composer-home-other`.
  - Correção nova: `Fix::Integrate` (`wb integrate --apply`).
  - O campo `fix` virou `fixes` (lista). O achado `user-path-missing-current` oferece `[add-current-to-user-path, integrate]`.
  - `system_path_conflicts` devolve os conflitos do PATH do sistema como dados (tipo + entrada), para o diálogo descrevê-los em português.

### 1.2 CLI

```
wb integrate [--apply] [--version <v>] [--replace-composer-home]
wb disconnect [--apply]
```

- Sem `--apply`, os dois mostram o plano e não gravam nada.
- Com `--apply`, gravam com backup e mandam um único `WM_SETTINGCHANGE`, que é pulado em chave de teste.
- Neste PC, os dois respondem `Nothing to do: …` quando não há o que mudar.

### 1.3 App (`src-tauri`, binário `Workbench`)

| Arquivo | O que faz |
|---|---|
| `main.rs` | Registra o single-instance primeiro e cria a bandeja e o vigia no `setup`. Impede o `ExitRequested` sem código (a última janela fechou); "Sair" chama `exit(0)`. |
| `tray.rs` | Ícone e menu nativo. O menu é refeito por `refresh` (detalhe abaixo da tabela). |
| `watch.rs` | Thread que lê a cada 2 s o alvo da junção, os nomes em `bin\php` e o `Path`/`COMPOSER_HOME` do usuário. Só chama `refresh` quando algo muda; não roda `php.exe`. |
| `window.rs` | Foca a janela `main` ou a cria no runtime assíncrono, porque no Windows criar o WebView no laço de eventos trava. Usa `data_directory = C:\workbench\data\webview2`. O X destrói a janela. |
| `dialog.rs` | TaskDialog nativa (`TaskDialogIndirect`), numa thread própria, com uma trava contra dois diálogos (detalhe abaixo da tabela). |
| `commands.rs` | `get_state`, `use_version(name)` (também atualiza a bandeja) e `doctor` (assíncrono). |
| `state.rs` | Estado gerenciado e o `Snapshot` (versões, ativa, integração), que a bandeja e a janela leem. |

- **`tray.rs`:**
  - Itens: cabeçalho "PHP x ativo", uma `CheckMenuItem` por versão, "Abrir Workbench", "Integrar a este PC…", "Desconectar deste PC…" e "Sair".
  - `refresh` roda no início, depois de cada ação, quando o cursor entra no ícone e quando o vigia vê uma mudança.
  - Depois de refazer o menu, ele emite `state-changed` para a janela.
- **`dialog.rs`:**
  - A confirmação mostra o plano, com botões de opção para a versão quando a junção falta e uma caixa para trocar o `COMPOSER_HOME`.
  - Os conflitos do PATH do sistema aparecem com a instrução do script elevado.
  - O botão padrão é Cancelar.

`tauri.conf.json`:
- `identifier: local.workbench`;
- `app.windows: []` (nenhuma janela ao iniciar);
- `bundle.active: false`;
- `appDirectoriesOverride: C:\workbench\data\app`;
- CSP restrita;
- capability só com `core:default` para a janela `main`.

### 1.4 Front (`src/`)

Uma página mínima em português: a versão ativa, a lista com "Usar esta" e o estado da integração. Ela usa TanStack Query e escuta `state-changed`. O visual Windows 11 é a fase 4.

### 1.5 Versões usadas

| Rust | Versão | npm | Versão |
|---|---|---|---|
| `tauri` | 2.12.5 | `@tauri-apps/cli` / `api` | 2.12.4 |
| `tauri-build` | 2.7.4 | `react` / `react-dom` | 19.3.1 |
| `tauri-plugin-single-instance` | 2.5.5 | `vite` | 8.3.8 |
| `wry` / `tao` | 0.57.2 / 0.37.2 | `typescript` | 7.0.2 |
| `tray-icon` / `muda` | 0.25.1 / 0.20.0 | `tailwindcss` + `@tailwindcss/vite` | 4.3.5 |
| | | `@tanstack/react-query` | 5.107.1 |
| | | `lucide-react` | 1.72.0 |

Já existem versões 3.0 alfa do `tauri` no crates.io. O app ficou no Tauri 2, como diz a stack.

### 1.6 Scripts (`scripts/phase3/`, só leitura, PowerShell 5.1)

- `measure-idle.ps1`: processos, working set e private bytes do Workbench e dos seus WebView2, com a mediana das amostras.
- `appdata-snapshot.ps1`: fotografa e compara `%APPDATA%` e `%LOCALAPPDATA%`.

---

## 2. Critérios de aceite

### 2.1 Integrar e Desconectar com registro e pastas falsos ✓

Testes em `integration.rs` (6) e `cli.rs` (2):

| Critério | Teste |
|---|---|
| PATH vazio → as 4 entradas, `COMPOSER_HOME` e a junção | `empty_path_gets_everything_and_a_second_run_changes_nothing` |
| A 2ª execução não muda nada (nem cria backup) | o mesmo, e `integrate_and_disconnect` (CLI) |
| Desconectar remove só o que a integração pôs; o resto fica byte a byte igual | `disconnect_removes_only_what_integrate_added`, com `REG_EXPAND_SZ`, `%VARS%` e entrada vazia |
| `COMPOSER_HOME` com outro valor não é sobrescrito sem confirmação | `another_composer_home_is_kept_without_confirmation`, `integrate_keeps_another_composer_home_unless_asked` (CLI) |

Também testado:
- PATH alterado depois do plano;
- `COMPOSER_HOME` alterado depois do plano;
- `HKLM` recusado;
- valor `Path` ausente, criado como `REG_EXPAND_SZ`;
- versão inexistente, que não grava nada;
- conflito no PATH do sistema relatado;
- os achados do `doctor` somem depois de integrar.

Depois dos testes, `HKCU\Software\WorkbenchTest` não existe e `%TEMP%\workbench-tests` está vazio.

### 2.2 Neste PC, `wb integrate` responde que não há nada a fazer ✓

Com a decisão de pôr o `wb.exe` em `bin\wb`, faltava essa 4ª entrada:

1. Eu copiei `wb.exe` para `C:\workbench\bin\wb\`, com o hash conferido.
2. **Você integrou pelo menu.** O diálogo mostrou só `+ C:\workbench\bin\wb`, e o backup ficou em `data\backup\20261113-192545-integrate\`.
3. Conferi depois:
   - o PATH novo é exatamente `C:\workbench\bin\wb;` + o valor do backup, ainda `REG_SZ`;
   - o `COMPOSER_HOME` não mudou.

```
> C:\workbench\bin\wb\wb.exe integrate
...
Nothing to do: this PC is already integrated.

> C:\workbench\bin\wb\wb.exe doctor
VC++ runtime x64: 14.51.36247
0 error(s), 0 warning(s), 0 note(s).
```

Você também conferiu `wb integrate` num terminal novo, já com o `wb` no PATH.

### 2.3 Trocar a versão pelo menu reflete num terminal aberto ✓

Seu teste de 13/11:

- `php -v` num terminal aberto antes mostrou 8.4.27.
- Clique em "PHP 8.3.36-1 · vs16": o mesmo terminal passou a mostrar 8.3.36, e o tooltip mudou.
- Por fim, `wb php use 8.4` num terminal novo voltou à 8.4. O menu e a janela aberta acompanharam a troca em até 2 s (depois da correção da seção 4.3).

### 2.4 Com a janela fechada, nenhum `msedgewebview2.exe` do Workbench; memória medida ✓

As medições estão no `README.md`. Mediana de 3 amostras, com `C:\workbench\Workbench.exe`:

| Cenário | Processos | WebView2 | Working set | Privado |
|---|---|---|---|---|
| A: 60 s após iniciar, sem janela | 1 | 0 | 15,6 MB | 2,8 MB |
| B: janela aberta | 7 | 6 | 339,5 MB | 149,4 MB |
| C: 30 s após fechar a janela | 1 | 0 | 28,2 MB | 5,9 MB |

- **Ciclos:** em 3 ciclos seguidos de abrir e fechar (com o build de `target\release`), o cenário C deu 28,1, 30,4 e 30,5 MB de working set, sempre com 0 WebView2.
- **Fechamento:** a janela foi fechada com `WM_CLOSE`, a mesma mensagem do X.

### 2.5 Nada é criado em `%APPDATA%` ou `%LOCALAPPDATA%` ✓

- **Comparação:** `appdata-snapshot.ps1` antes de rodar o app pela primeira vez (12/11 17:14) e depois de todos os testes, com o app encerrado (13/11 19:41):

```
New first-level entries: 0
New entries named workbench/local.workbench/EBWebView: 0
```

- **Pastas do Tauri:** `%LOCALAPPDATA%\local.workbench` e `%APPDATA%\local.workbench` não existem.
- **WebView2:** os dados ficaram em `C:\workbench\data\webview2`.
- **`data\app`:** não chegou a ser criada, porque nada usa as pastas do Tauri. Ela é só a garantia do `appDirectoriesOverride`.

### 2.6 Segunda cópia só foca a primeira ✓

Uma 2ª cópia sai com código 0. Continua havendo um só `Workbench.exe`, e a primeira cópia abre a janela "Workbench" (ou a foca, se já estiver aberta). Testei 4 vezes: 3 com o build de `target\release` e 1 com `C:\workbench\Workbench.exe`.

---

## 3. Como rodar e validar

```powershell
npm install
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run typecheck
npx tauri build --no-bundle                  # target\release\Workbench.exe
cargo build --release -p wb                  # target\release\wb.exe
wb integrate                                 # simulação; neste PC: Nothing to do
.\scripts\phase3\measure-idle.ps1 -Label "repouso"
.\scripts\phase3\appdata-snapshot.ps1 -Out C:\workbench\tmp\appdata.json
```

---

## 4. Divergências e ocorrências

1. ⚠ **4 entradas na integração, não 3.** É a sua decisão de pôr o `wb.exe` em `bin\wb` e essa pasta no PATH. Também foram atualizados o `plan.md` e o `CLAUDE.md`.
2. ⚠ **`fix` virou `fixes`** no JSON do `doctor`, para o achado do `current` oferecer as duas correções. Ninguém consumia o campo ainda.
3. ⚠ **Vigia de 2 s, que não estava no plano.**
   - O plano atualizava o menu quando o cursor entrava no ícone.
   - No seu teste, depois de um `wb php use`, o menu demorou a mudar, e a janela aberta não mudava.
   - Agora uma thread confere o ambiente a cada 2 s e só refaz o menu quando algo mudou. A memória em repouso não mudou (14,9 MB) e a CPU ficou em 0,08 s nos primeiros 75 s.
   - Você retestou e aprovou.
4. **O app sumiu da bandeja entre as sessões.**
   - A cópia que eu tinha aberto era filha do terminal da sessão e foi encerrada junto com ela. Não foi falha do app: o log de Aplicativo não tem nada.
   - Desde então eu inicio o app via WMI, na sua sessão de área de trabalho (sessão 1).
5. **Um commit refeito.**
   - O PowerShell 5.1 quebrou as aspas da mensagem do primeiro commit, e o núcleo e a CLI foram juntos num commit só.
   - Desfiz com `git reset --soft` (commit local, nunca enviado) e refiz os dois com a mensagem em arquivo.
6. **`npm run tauri -- build --no-bundle` não funciona no PowerShell:** o `npm.ps1` engole o `--`. O comando documentado passou a ser `npx tauri build --no-bundle`.
7. ⚠ **Ícones a mais.**
   - O `tauri icon` também gerou ícones de Android, iOS, macOS e da Store em `src-tauri\icons\`.
   - Pela regra 2, não os apaguei. Em 16/11, por decisão sua, os 46 arquivos foram movidos para `C:\workbench\_archive\workbench-unused-icons\`.
   - As linhas do `.gitignore` ficam, porque o `tauri icon` da fase 4 gera esses arquivos de novo.
8. **Commits do app juntos.** Os 3 commits previstos para o app (estrutura, bandeja, diálogo) viraram um, `feat: add the Tauri tray app`, porque o crate não compila em partes. Mais um commit, `refactor: expose system PATH conflicts as data`, saiu da necessidade de descrever os conflitos em português no diálogo.
9. **Memória depois da 1ª janela:** cerca de 28 MB em vez de 15,6 MB, porque as DLLs do WebView2 continuam carregadas no processo. A medição está registrada; não é vazamento, porque fica estável em ciclos seguidos.
10. **Manifesto:**
    - O manifesto que o `tauri-build` embute traz o Common Controls v6, que a TaskDialog exige. Conferi no exe.
    - Ele não traz o `supportedOS`, o que não afeta a leitura da versão dos `php.exe`.
11. **`lucide-react` 1.x:** o import individual é `lucide-react/icons/<nome>`.
12. **Desconectar não foi aplicado no PC real.** Você abriu o diálogo e cancelou, como combinado. O fluxo completo está coberto pelos testes com chaves falsas.

## 5. Pendências

- **Ícone provisório:** um "W" branco num quadrado azul, gerado de `src-tauri\icons\source.svg`. O definitivo (bancada de trabalho em tons de madeira) entrou na fase 4 do plano.
- **Iniciar com o Windows:** não estava no plano da fase 3, e hoje você abre o `C:\workbench\Workbench.exe` à mão. A opção entrou na tela de Ajustes da fase 4 (decidido em 16/11).
- **Testes do app:** o crate do app não tem testes automáticos. Bandeja, janela e diálogo foram testados à mão (seção 2); a lógica que eles usam está testada no núcleo.
- **Janela:** é provisória. A fase 4 traz o visual Windows 11, o shadcn/ui e a tela de diagnóstico com os botões das `fixes`.
- **Backups novos em `data\backup`:** `20261113-192545-integrate\`, da integração feita pelo menu. Nada foi apagado.
- **Fase 4:** não começada.
