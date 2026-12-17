# Fase 2 — Relatório: núcleo e CLI

Data: 12/11/2026.

**Resultado:** todos os critérios de aceite da fase 2 foram cumpridos.

- `cargo test --workspace` passa: 66 testes, usando registro e pastas falsas. Eram 61 na entrega e passaram a 66 com o `wb path ensure` (seção 6).
- `cargo clippy --workspace --all-targets -- -D warnings` não dá nenhum aviso.
- `wb php use 8.3` trocou a versão, e o `php -v` mudou num terminal que já estava aberto.
- `wb doctor` apontou o conflito simulado no PATH do sistema.

A junção terminou na **8.4.27**, que é como estava no início da fase.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. O que existe

### 1.1 Workspace

```
Cargo.toml              workspace (resolver 3, edition 2024, clippy::all = deny)
rust-toolchain.toml     stable, x86_64-pc-windows-msvc, clippy + rustfmt
.gitattributes          .rs/.toml/.lock e fixtures com LF
crates/workbench-core/  biblioteca, sem UI
crates/wb/              CLI (clap), com wb.manifest embutido e testes da CLI
```

Crates usados, nas versões aprovadas:

| Crate | Versão | Uso |
|---|---|---|
| `windows` | 0.62.2 | APIs do Windows |
| `winreg` | 0.56.0 | registro |
| `junction` | 2.1.0 | junções |
| `serde` | 1.0.229 | serialização |
| `serde_json` | 1.0.154 | JSON |
| `regex` | 1.13.1 | nomes das pastas |
| `thiserror` | 2.0.21 | erros |
| `clap` | 4.6.7 | só no `wb` |

Ficam para a fase 5: `reqwest`, `zip`, `sha2` e `trash`.

### 1.2 Módulos de `workbench-core`

| Módulo | O que faz |
|---|---|
| `error` | `Error` (thiserror) e `Result`. Cada erro diz o caminho ou a chave envolvida. |
| `layout` | Todos os caminhos derivam da raiz (`C:\workbench` ou uma raiz falsa). `expand` troca `{root}`/`{versionDir}` usando barra normal. |
| `version` | Interpreta `php-<versão>[-<rebuild>][-nts]-Win32-<vc15\|vs16\|vs17>-<arch>`. Consultas aceitas: `8`, `8.3`, `8.3.36`, `8.3.36-1`. A ordenação considera o rebuild. |
| `discovery` | Varre `bin\php` (detalhe abaixo da tabela). `resolve` aceita o nome exato da pasta; senão, escolhe a versão mais nova que casa com a consulta. |
| `junction` | `read` devolve o estado da junção: `Missing`, `Junction`, `Dangling` ou `NotAJunction`. `switch` reescreve o alvo no lugar. `ensure` cria a junção com `current.new` + rename, só quando ela falta. |
| `php` | `active` lê a versão ativa pelo alvo da junção. `use_version` resolve a consulta e troca. Não mexe no registro. |
| `env` | Lê e grava valores brutos, sem expandir `%VARS%`, preservando `REG_SZ`/`REG_EXPAND_SZ`. Relê depois de gravar. **Recusa gravar em `HKLM`.** `EnvKey::test` só aceita `HKCU\Software\WorkbenchTest\…`. |
| `pathvar` | Lógica pura do PATH: dividir e juntar sem perder nada, normalizar para comparar, posição, "está dentro de". |
| `backup` | Grava `data\backup\<ts>-path-<scope>\` com `path.json` e `path.reg` (UTF-16, para restaurar por duplo clique). A restauração detalha abaixo da tabela. |
| `ini` | Lê `php.ini`: aspas, comentário na mesma linha, linhas comentadas, e o último valor vence. Os nomes de extensão são normalizados (`php_gd2.dll` → `gd2`). |
| `profile` | Modelo do `profile.json` e regras por versão: `gd2` antes da 8.0, OPcache embutido a partir da 8.5, PECL. Compara o `php.ini` com o perfil (detalhe abaixo da tabela). |
| `vcredist` | Lê o VC++ x64 em `HKLM\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64`, só leitura. |
| `doctor` | Checagens, com códigos estáveis (tabela 1.4). |
| `winapi` | Todo o `unsafe` fica aqui: recurso de versão, `FSCTL_SET_REPARSE_POINT`, `WM_SETTINGCHANGE` e o carimbo de data. |
| `testing` | Só existe em testes ou com a feature `testing`. Traz `TestDir`, `TestKey`, `fake_build` e `install_profile`. |

Detalhes de três módulos:

- **`discovery`:**
  - Ignora `current` e `current.new`, e informa as demais pastas ignoradas com o motivo: links, nome fora do padrão, TS/x86, sem `php.exe`, ou com `php*ts.dll`.
  - Confere a versão do nome da pasta com o recurso de versão do `php.exe`.
- **`backup` (restauração):**
  - Primeiro mostra a diferença.
  - Recusa se o PATH mudou depois do plano.
  - Faz backup do valor atual antes de gravar.
- **`profile` (comparação):**
  - Os módulos embutidos vêm de `php -n -m`, por trás do trait `ModuleProbe`; nos testes, o probe é falso.
  - Os desvios possíveis são: extensão faltando, Zend faltando, `zend_extension` para algo embutido, valor diferente, linha que deveria estar comentada, e extensão fora do perfil (este último só informativo).

### 1.3 CLI `wb`

```
wb php list [--json]        builds NTS x64 (* = ativa) e pastas ignoradas
wb php current [--json]     versão ativa (sai com 1 se a junção estiver ausente ou quebrada)
wb php use <versão>         troca a junção; avisa se o PATH do usuário não tem current
wb doctor [--json]          achados; sai com 1 se houver erro
wb path backup [--scope user|system]
wb path restore [<pasta>|--latest] [--scope user|system] [--apply]
wb path ensure [--apply]    põe bin\php\current no início do PATH do usuário, se faltar
```

- **Registro:** só `path restore --apply` e `path ensure --apply` gravam nele, e só no PATH do usuário, com backup antes. Com `--scope system`, a CLI recusa e indica o `path.reg` do backup.
- **Mensagens:** em inglês.
- **Flags ocultas para testes:** `--root`, `--user-env-key` e `--system-env-key`.

### 1.4 Checagens do `doctor`

| Código | Severidade |
|---|---|
| `system-path-php`, `system-path-composer` | erro |
| `user-path-missing-current` | erro |
| `user-path-shadowed` | aviso |
| `junction-missing`, `not-junction`, `junction-dangling`, `junction-not-nts`, `junction-unknown-target` | erro |
| `junction-leftover` (`current.new`) | aviso |
| `vcredist-missing`, `vcredist-old` (mínimo por compilador: vc15 14.10, vs16 14.20, vs17 14.30) | erro |
| `no-builds` | erro |
| `version-mismatch`, `no-version-resource` | aviso |
| `profile-missing`, `profile-invalid` | erro |
| `profile-deviation` | aviso |
| `ini-extra-extension`, `ignored-folder` | info |

Cada achado pode trazer um campo `fix`, com a correção automática que o app oferece como ação. Hoje há uma: `user-path-missing-current` → `add-current-to-user-path` (seção 6).

---

## 2. Critérios de aceite

### 2.1 `cargo test` passa com registro e pastas falsas ✓

```
Running tests\cli.rs          test result: ok. 7 passed; 0 failed
Running unittests src\lib.rs  test result: ok. 59 passed; 0 failed
```

Depois da execução:

- `reg query HKCU\Software\WorkbenchTest` diz que a chave não existe (os guards apagam cada subchave de teste);
- `%TEMP%\workbench-tests` está vazio.

### 2.2 `cargo clippy` sem avisos ✓

`cargo clippy --workspace --all-targets -- -D warnings` sai com código 0. `cargo fmt --all --check` também passa.

### 2.3 `wb php use 8.3` troca a versão e `php -v` muda num terminal já aberto ✓

Abri um terminal antes da troca. Nele rodou um script que imprime `php -v`, espera a troca e imprime de novo, no mesmo processo e com o mesmo ambiente:

```
PATH has current: True
== before (14:52:49) ==
PHP 8.4.27 (cli) (built: Oct 26 2026 09:50:21) (NTS Visual C++ 2022 x64)
== after switch to 8.3 (14:53:04) ==
PHP 8.3.36 (cli) (built: Oct 26 2026 09:48:51) (NTS Visual C++ 2019 x64)
== after switch back to 8.4 (14:53:27) ==
PHP 8.4.27 (cli) (built: Oct 26 2026 09:50:21) (NTS Visual C++ 2022 x64)
```

```
> wb php use 8.3
PHP 8.3.36-1 is now active.
  C:\workbench\bin\php\current -> C:\workbench\bin\php\php-8.3.36-1-nts-Win32-vs16-x64
  (was php-8.4.27-1-nts-Win32-vs17-x64)
Open terminals see the change at once: the user PATH has C:\workbench\bin\php\current.
```

Com a 8.3 ativa:

- o validador da fase 1 passou: `04-validate-php.ps1 -Only 8.3 -Environment -ExpectedCurrent php-8.3.36-1-nts-Win32-vs16-x64` deu "All checks passed";
- `Get-Item` e `dir /AL` leem o alvo novo;
- a junção continua com a data de 11/11 15:02, o que mostra que é o mesmo link, reescrito no lugar.

Depois, `wb php use 8.4` voltou ao estado encontrado.

### 2.4 `wb doctor` aponta o conflito simulado no PATH do sistema ✓

A chave falsa `HKCU\Software\WorkbenchTest\Accept\SystemEnvironment` recebeu o PATH real do sistema mais a pasta da 8.3:

```
> wb doctor --system-env-key HKCU\Software\WorkbenchTest\Accept\SystemEnvironment
x error   system-path-php: system PATH has a PHP entry: C:\workbench\bin\php\php-8.3.36-1-nts-Win32-vs16-x64 (it wins over bin\php\current in the user PATH)
          remove it from the system PATH in an elevated PowerShell (see scripts\phase1\05-system-path-ADMIN.ps1)

VC++ runtime x64: 14.51.36247
1 error(s), 0 warning(s), 0 note(s).
exit 1
```

Sem a entrada, deu `0 error(s), 0 warning(s), 0 note(s).` e código 0. A chave de teste foi apagada no fim.

### 2.5 Ambiente real (somente leitura)

```
> wb php list
  8.5.12-1   vs17  php-8.5.12-1-nts-Win32-vs17-x64
* 8.4.27-1   vs17  php-8.4.27-1-nts-Win32-vs17-x64
  8.3.36-1   vs16  php-8.3.36-1-nts-Win32-vs16-x64
  8.2.35-1   vs16  php-8.2.35-1-nts-Win32-vs16-x64
  8.0.30     vs16  php-8.0.30-nts-Win32-vs16-x64
  7.4.33     vc15  php-7.4.33-nts-Win32-vc15-x64

> wb doctor
VC++ runtime x64: 14.51.36247
0 error(s), 0 warning(s), 0 note(s).
```

Isso confirma três coisas:

- os 6 `php.exe` têm recurso de versão igual ao nome da pasta;
- os 6 `php.ini` estão iguais ao perfil, o que valida o leitor de ini contra os arquivos gerados na fase 1;
- não há nada de PHP no PATH do sistema.

`wb path backup` criou `data\backup\20261112-145356-path-user\` (`REG_SZ`, 22 entradas). `wb path restore --latest` respondeu "No changes", e o PATH do usuário ficou idêntico (conferido byte a byte).

---

## 3. Como rodar e testar

Na raiz do repositório:

```powershell
cargo build --release -p wb
.\target\release\wb.exe php list
.\target\release\wb.exe doctor
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

O `wb.exe` ainda não está no PATH. Ele fica em `target\release\` (ver pendências).

---

## 4. Divergências e ocorrências

1. ⚠ **A junção estava na 8.4.27**, e não na 8.3.36 do relatório da fase 1: foi a sua troca manual de 11/11, cujo backup está em `data\backup\20261111-150210-switch-php-8.4`. Por decisão sua, a fase terminou de volta na 8.4.27.
2. ⚠ **Troca no lugar** em vez de `current.new` + rename, como você aprovou.
   - O motivo: no Windows, um rename não substitui uma pasta existente.
   - O `CLAUDE.md` foi atualizado com isso e com o `clap`.
3. **Testes dentro dos módulos.** O plano previa `crates/workbench-core/tests/`. Os testes de integração do núcleo ficaram nos próprios módulos (`#[cfg(test)]`), e os utilitários de teste viraram o módulo `testing`, que o `wb` usa nos testes dele pela feature `testing`. A cobertura é a do plano; mudou só o lugar.
4. **"Mentira de versão" do Windows.**
   - Num processo sem manifesto, `GetFileVersionInfo` informa 6.2 como versão dos arquivos do próprio Windows (o `cmd.exe` apareceu como 6.2.26100). O teste aceita isso.
   - O `wb.exe` embute um manifesto com `supportedOS` do Windows 10/11 (via `build.rs`, sem crate novo), que faz o Windows reportar as versões reais.
   - Os `php.exe` não são afetados.
5. **`junction::exists` não serve como teste.** Ele dá erro numa pasta comum e devolve `false` para uma junção quebrada. O núcleo usa o atributo `FILE_ATTRIBUTE_REPARSE_POINT` e `junction::get_target`.
6. ⚠ **Um `restore --apply` real a mais.** Na verificação, rodei também `wb path restore --latest --apply` no registro real, o que não estava no plano. Como o PATH batia com o backup, o comando parou em "No changes" antes de gravar, e o PATH continuou idêntico. Mesmo assim, não deveria ter rodado.
7. O PATH do usuário tem 22 entradas. No plano escrevi 23 por erro de contagem.

## 5. Pendências

- O `wb.exe` não foi copiado para nenhum lugar do PATH. Onde ele deve morar (ao lado do `Workbench.exe`? numa pasta `bin`?) fica para você decidir, junto com a fase 3.
- O `doctor` não confere `COMPOSER_HOME` nem o Composer, porque o plano da fase 2 não pede. O `04-validate-php.ps1 -Composer` continua cobrindo isso.
- ~~Não existe comando para adicionar `current` ao PATH do usuário.~~ **Resolvido** em 12/11 (seção 6).
- O `doctor` roda `php -n -m` uma vez por versão para saber o que é embutido. Leva menos de 1 s com as 6 versões.
- Ficam em `data\backup`:
  - o link antigo da troca manual de 11/11 (`20261111-150210-switch-php-8.4\current`, uma junção para a 8.3);
  - o backup de hoje (`20261112-145356-path-user`).

  Nada foi apagado.
- Fase 3 (app na bandeja): não começada.

---

## 6. Acréscimo de 12/11: `wb path ensure`

Pedido seu depois da entrega. A tela de diagnóstico do app (fase 4) vai checar se `current` está no PATH e oferecer uma ação para corrigir. Por isso a lógica ficou no núcleo, e a CLI só a chama.

- **Núcleo, módulo `userpath`:**
  - `plan_prepend(key, entries)` planeja (só leitura) a inclusão das entradas que faltam, no início e na ordem dada. As demais entradas ficam exatamente como estão, inclusive `%VARS%` e entradas vazias, e o tipo do valor é preservado.
  - `plan_ensure_current(layout, key)` é o caso de `bin\php\current`.
  - `apply(layout, edit)` grava. Antes, recusa `HKLM` e recusa um PATH que mudou depois do plano. Faz backup em `data\backup\<ts>-path-user\` e depois grava. Se não há nada a fazer, não grava nem cria backup.
- **`doctor`:** o achado `user-path-missing-current` traz `fix: add-current-to-user-path` (enum `doctor::Fix`), com a dica `run: wb path ensure --apply`. O app vai usar esse campo para mostrar o botão de correção.
- **CLI:** `wb path ensure` só simula; `--apply` grava e avisa o Windows (`WM_SETTINGCHANGE`). O aviso do `wb php use` passou a sugerir esse comando.
- **Testes novos (4 no núcleo, 1 na CLI):**
  - inclusão preservando `REG_EXPAND_SZ` e `%VARS%`;
  - entrada já presente, com outra grafia, fica no lugar;
  - PATH vazio;
  - PATH que mudou depois do plano;
  - `HKLM` recusado;
  - a correção some do `doctor` depois de aplicada;
  - fluxo completo da CLI: simulação, `--apply`, segunda execução sem mudança.
- **Ambiente real (só simulação):** `wb path ensure` respondeu `No changes: the user PATH already has C:\workbench\bin\php\current.`
- **`plan.md`:** a fase 2 cita o comando. A fase 4 ganhou a tela de diagnóstico com botões de correção e um critério de aceite para ela.

## 7. Antes da fase 3

**Decidido em 12/11/2026:** "Integrar a este PC" e "Desconectar deste PC" seguem a proposta. A definição completa, com os critérios de aceite, está na seção "Fase 3" do `docs/plan.md`. Em resumo:

- **Integrar:** acrescenta ao PATH do usuário, só o que faltar, `bin\php\current`, `bin\composer` e `data\composer\vendor\bin`. Também grava o `COMPOSER_HOME` e cria a junção se ela faltar. Tudo com plano, confirmação e backup.
- **Desconectar:** retira só essas entradas e o `COMPOSER_HOME` que aponta para `data\composer`. Faz backup e não mexe em `C:\workbench`.

Fica para perguntar no início da fase 3: onde mora o `wb.exe` e se ele entra no PATH.
