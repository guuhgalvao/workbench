# Fase 0 — Relatório de diagnóstico

Data: 28/10/2026. Tudo foi feito só com leitura: registro, listagens de pasta, `php.exe` chamado pelo caminho completo (com `-d log_errors=0`, para não escrever no log em `C:\laragon\tmp`), `releases.json`, listagens HTTP, arquivos de checksum e `HEAD` nos zips. Nenhum zip foi baixado, nada foi instalado, nenhum comando pediu administrador.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. PATH, `where`, Composer

### 1.1 O PATH mudou durante a investigação ⚠

Os dois PATHs foram alterados entre a primeira e a segunda leitura (você confirmou que foi esperado). Mudanças observadas:

- **Usuário:** o tipo passou de `REG_EXPAND_SZ` para **`REG_SZ`**; as entradas foram reordenadas; entrou a pasta de um utilitário fora do escopo do Workbench.
- **Sistema:** saiu a entrada vazia do fim; entraram a pasta de um complemento do editor e `C:\Program Files\nodejs\` (Node.js 16.20.2 MSI, instalado durante a investigação); a ordem mudou.

A **segunda leitura é a fotografia oficial** (abaixo). A primeira fica no apêndice A.

### 1.2 PATH do usuário — `HKCU\Environment\Path`

Tipo: **`REG_SZ`**. Nenhuma `%VAR%` não expandida. Nenhuma entrada de PHP.

| # | Entrada | Obs. |
|---|---|---|
| 1 | `%USERPROFILE%\AppData\Local\pnpm` | |
| 2 | `%USERPROFILE%\scoop\shims` | scoop: só o MySQL e outro CLI, sem PHP/Composer |
| 3 | `%USERPROFILE%\AppData\Local\Microsoft\WindowsApps` | |
| 4 | `%USERPROFILE%\AppData\Roaming\Composer\vendor\bin` | ⚠ globais do Composer (sai na fase 1) |
| 7 | `C:\Program Files\PostgreSQL\17\bin` | |
| 9 | `%USERPROFILE%\.local\bin` | |
| 11 | `C:\workbench\nvm` | ⚠ duplicada (também no sistema, #16) |
| 12 | `C:\workbench\nodejs` | ⚠ duplicada (também no sistema, #17) |
| 13 | `%USERPROFILE%\AppData\Local\Python\bin` | |
| 14 | `%USERPROFILE%\AppData\Local\Python\pythoncore-3.14-64` | |
| 19 | `%USERPROFILE%\AppData\Local\Programs\DockerDesktop\resources\bin` | |
| 20 | `%USERPROFILE%\AppData\Roaming\npm` | |

Os números que faltam (9 entradas) são de programas fora do escopo do Workbench (um editor, CLIs de nuvem e utilitários). Todas as pastas existem.

Outras variáveis do usuário: `NVM_HOME` e `NVM_SYMLINK` (`REG_EXPAND_SZ`, `C:\workbench\nvm` / `C:\workbench\nodejs`), `PNPM_HOME`, `ANDROID_*`, `GRADLE_USER_HOME`, `OneDrive`, `TEMP`, `TMP`, `ChocolateyLastPathUpdate`. **Não existe `COMPOSER_HOME`** (nem no usuário, nem no sistema, nem no processo).

### 1.3 PATH do sistema — `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment\Path`

Tipo: **`REG_SZ`** ⚠ (o padrão do Windows é `REG_EXPAND_SZ`; os scripts da fase 1 devem preservar o tipo encontrado).

| # | Entrada | Obs. |
|---|---|---|
| 1 | `C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot\\bin` | barra dupla, mas funciona |
| 2 | `%USERPROFILE%\AppData\Local\Temp\PhpWebStudy-Data\env\nginx` | ⚠ **morta** (pasta não existe) |
| 3 | `C:\Program Files\Microsoft VS Code\bin` | |
| 4 | `C:\workbench\bin\php\php-8.2.35-Win32-vs16-x64` | ⚠ PHP (sai na fase 1, script 05) |
| 5 | `C:\composer` | ⚠ Composer (sai na fase 1, script 05) |
| 6 | `C:\Program Files (x86)\dotnet\` | |
| 7 | `C:\ProgramData\chocolatey\bin` | |
| 8 | `C:\Windows\System32` | |
| 10 | `C:\Program Files\dotnet\` | |
| 12 | `C:\WINDOWS` | |
| 13 | `C:\WINDOWS\System32\Wbem` | |
| 14 | `C:\WINDOWS\System32\WindowsPowerShell\v1.0\` | |
| 15 | `C:\WINDOWS\System32\OpenSSH\` | |
| 16 | `C:\workbench\nvm` | |
| 17 | `C:\workbench\nodejs` | |
| 18 | `C:\Android\Sdk\platform-tools` | |
| 19 | `C:\Android\Sdk\emulator` | |
| 20 | `C:\Android\Sdk\cmdline-tools\latest\bin` | |
| 21 | `C:\Program Files\Git\cmd` | |
| 23 | `C:\Program Files\GitHub CLI\` | |
| 25 | `C:\Program Files\nodejs\` | ⚠ nova; Node 16.20.2 MSI fora do nvm (sai na fase 1) |

Os números que faltam (5 entradas) são de programas fora do escopo do Workbench (drivers, CLIs e utilitários).

Só a #4 é de PHP; não há outras entradas de PHP no sistema. Nenhuma outra variável do sistema menciona PHP, Composer ou Laragon.

### 1.4 `where` e Composer

```
where php       → C:\workbench\bin\php\php-8.2.35-Win32-vs16-x64\php.exe
where composer  → C:\composer\composer
                  C:\composer\composer.bat
COMPOSER_HOME   → (não definido)
```

`C:\composer`: `composer` (script sh, 329 B), `composer.bat` (128 B), `composer.phar` (3 642 137 B, 23/10/2026).

- `composer.bat` executa `php "%~dp0composer.phar" %*` — **sem caminho fixo para o PHP**, usa o `php` do PATH. O script sh faz o mesmo (`php "${dir}/composer.phar"`).
- `C:\composer` aparece **só no PATH do sistema** (#5).

`%APPDATA%\Composer` (`%USERPROFILE%\AppData\Roaming\Composer`):

| Item | Tamanho | Data |
|---|---|---|
| `vendor\` (bin: `carbon`, `laravel` + `.bat`) | | 25/09/2025 |
| `composer.json` (`laravel/installer ^5.18`) | 64 | 25/09/2025 |
| `composer.lock` | 73 920 | 25/09/2025 |
| `config.json` (`{"config": {}}`) | 21 | 15/02/2023 |
| `auth.json` ⚠ credencial `http-basic` para um repositório privado de pacotes (valores não lidos) | 318 | 15/02/2023 |
| `2022-08-16_16-10-48-2.4.0-old.phar` | 2 807 411 | 25/09/2025 |
| `2025-09-19_13-41-59-2.8.12-old.phar` | 3 125 332 | 23/10/2026 |
| `keys.dev.pub`, `keys.tags.pub`, `.htaccess` | | 2022 |

Outros lugares checados: perfis do PowerShell e `.bashrc`/`.bash_profile` não existem; a config do cmder não referencia PHP/Composer/Laragon (só o histórico do clink).

---

## 2. Inventário de `C:\workbench\bin\php`

Confirma a seção "Estado atual" do plano: as 6 versões são **TS x64**.

| Pasta | Versão | TS | Compilador | Build | `extension_dir` | `.ini` presentes |
|---|---|---|---|---|---|---|
| `php-7.4.9-Win32-vc15-x64` | 7.4.9 | TS | VC15 (VC++ 2017) | 04/08/2020 | `ext` (relativo) | `php.ini`, `php.ini-production` |
| `php-8.0.9-Win32-vs16-x64` | 8.0.9 | TS | VS16 (VC++ 2019) | 29/07/2021 | `ext` (relativo) | `php.ini`, `php.ini-production` |
| `php-8.2.35-Win32-vs16-x64` | 8.2.35 | TS | VS16 | 20/10/2026 | absoluto | `php.ini`, `-development`, `-production`, `php.ini.bak-antes-mescla` |
| `php-8.3.36-Win32-vs16-x64` | 8.3.36 | TS | VS16 | 20/10/2026 | absoluto | `php.ini`, `-development`, `-production`, `php.ini.bak-antes-mescla` |
| `php-8.4.27-Win32-vs17-x64` | 8.4.27 | TS | VS17 (VC++ 2022) | 20/10/2026 | absoluto | `php.ini`, `-development`, `-production`, `php.ini.bak-antes-mescla` |
| `php-8.5.12-Win32-vs17-x64` | 8.5.12 | TS | VS17 | 20/10/2026 | absoluto | `php.ini`, `-development`, `-production` |

Nenhuma usa `PHPRC` ou `PHP_INI_SCAN_DIR`; cada uma carrega o `php.ini` da própria pasta.

### 2.1 As 18 extensões do perfil por versão (carregadas em `php -m`)

✓ carregada · ✗ não carregada (entre parênteses: se a DLL existe em `ext`)

| Extensão | 7.4 | 8.0 | 8.2 | 8.3 | 8.4 | 8.5 |
|---|---|---|---|---|---|---|
| curl | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| fileinfo | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| gd (`gd2` na 7.4) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| intl | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| mbstring | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| exif | ✗ (DLL existe) | ✗ (DLL existe) | ✓ | ✓ | ✓ | ✓ |
| mysqli | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ (DLL existe) |
| openssl | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| pdo_mysql | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| pdo_pgsql | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ (DLL existe) |
| pdo_sqlite | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| pgsql | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ (DLL existe) |
| sodium | ✗ (DLL existe) | ✓ | ✓ | ✓ | ✓ | ✓ |
| sqlite3 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| xsl | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ (DLL existe) |
| zip | ✓ (embutido) | ✓ (embutido) | ✓ | ✓ | ✓ | ✓ |
| opcache (Zend) | ✗ (DLL existe) | ✗ (DLL existe) | ✓ | ✓ | ✓ | ✓ (embutido) |
| msgpack (PECL) | ✗ (sem DLL) | ✗ (sem DLL) | ✗ (sem DLL) | ✗ (sem DLL) | ✓ **3.0.0** | ✗ (sem DLL) |
| **Total do perfil** | **14/18** | **15/18** | **17/18** | **17/18** | **18/18** | **13/18** |

Observações:
- Confirma o plano: só a 8.4 tem as 18.
- ⚠ O msgpack da 8.4 é a versão **3.0.0** (DLL compilada contra 8.4.1, 57 856 B, de 22/10/2026), não a 3.0.1 do perfil. Como é TS, não serve para as NTS de qualquer forma.
- Na 7.4 e na 8.0, `zip` carrega mesmo com `php -n`: está embutido nessas builds, sem `extension=zip`.
- Na 8.5, `lexbor` e `uri` aparecem como módulos novos embutidos.

### 2.2 DLLs em `ext`

- **7.4.9:** bz2, com_dotnet, curl, dba, enchant, exif, ffi, fileinfo, ftp, gd2, gettext, gmp, imap, intl, ldap, mbstring, mysqli, oci8_12c, odbc, opcache, openssl, pdo_firebird, pdo_mysql, pdo_oci, pdo_odbc, pdo_pgsql, pdo_sqlite, pgsql, phpdbg_webhelper, shmop, snmp, soap, sockets, sodium, sqlite3, sysvshm, tidy, xmlrpc, xsl, zend_test, zip
- **8.0.9:** bz2, com_dotnet, curl, dba, enchant, exif, ffi, fileinfo, ftp, gd, gettext, gmp, imap, intl, ldap, mbstring, mysqli, oci8_19, odbc, opcache, openssl, pdo_firebird, pdo_mysql, pdo_oci, pdo_odbc, pdo_pgsql, pdo_sqlite, pgsql, phpdbg_webhelper, shmop, snmp, soap, sockets, sodium, sqlite3, sysvshm, tidy, xsl, zend_test, zip
- **8.2.35 / 8.3.36:** bz2, com_dotnet, curl, dba, dl_test, enchant, exif, ffi, fileinfo, ftp, gd, gettext, gmp, imap, intl, ldap, mbstring, mysqli, odbc, opcache, openssl, pdo_firebird, pdo_mysql, pdo_odbc, pdo_pgsql, pdo_sqlite, pgsql, shmop, snmp, soap, sockets, sodium, sqlite3, sysvshm, tidy, xsl, zend_test, zip
- **8.4.27:** igual à 8.3, sem imap, **com msgpack**
- **8.5.12:** igual à 8.4, sem msgpack e **sem opcache** (embutido)

---

## 3. Personalizações de cada `php.ini`

Método: comparação das diretivas ativas (linhas não comentadas) do `php.ini` contra o template da mesma versão. Os valores efetivos foram conferidos com `ini_get()`.

- **7.4 e 8.0 não têm `php.ini-development`** ⚠ — foram comparados com o `php.ini-production`. As NTS novas trazem o `-development`, que será a base (`iniBase` do perfil).
- 8.2, 8.3 e 8.4 têm um `php.ini.bak-antes-mescla` de 22/10/2026 (uma mescla anterior). Diferença do bak para o atual: na 8.2, os valores de limites e os caminhos do Laragon; na 8.3, só `opcache.enable_cli = 0`; na 8.4, nenhuma.

Legenda da coluna "Perfil": **coberto** = o perfil define (o valor pode mudar); **template** = é o valor do `php.ini-development`; **FORA** = não está no perfil.

### 3.1 PHP 7.4.9 (vs `php.ini-production`)

| Diretiva | Template | `php.ini` | Perfil |
|---|---|---|---|
| `display_errors` / `display_startup_errors` | Off | On | coberto |
| `error_reporting` | `E_ALL & ~E_DEPRECATED & ~E_STRICT` | `E_ALL` | coberto |
| `zend.assertions` | -1 | 1 | coberto |
| `mysqlnd.collect_memory_statistics` | Off | On | template (`-development`) |
| `zend.exception_ignore_args` | On | Off | template (`-development`) |
| `extension_dir` | — | `"ext"` | coberto |
| `error_log` | — | `C:/laragon/tmp/php_errors.log` | coberto |
| `session.save_path` | — | `C:/laragon/tmp` | coberto |
| `curl.cainfo` | — | `C:\laragon\etc\ssl\cacert.pem` | coberto |
| `extension=` | — | curl, fileinfo, gd2, intl, mbstring, mysqli, openssl, pdo_mysql, pdo_pgsql, pdo_sqlite, pgsql, sqlite3, xsl | coberto |

Nenhuma personalização FORA do perfil.

### 3.2 PHP 8.0.9 (vs `php.ini-production`)

Igual à 7.4, mais:

| Diretiva | Template | `php.ini` | Perfil |
|---|---|---|---|
| `zend.exception_string_param_max_len` | 0 | 15 | template (`-development`) |
| `extension=` | — | + sodium; `gd` em vez de `gd2` | coberto |

Nenhuma personalização FORA do perfil.

### 3.3 PHP 8.2.35 (vs `php.ini-development`)

| Diretiva | Template | `php.ini` | Perfil |
|---|---|---|---|
| `memory_limit` | 128M | 512M | coberto (→ 2048M) |
| `max_execution_time` | 30 | 36000 | coberto |
| `post_max_size` / `upload_max_filesize` | 8M / 2M | 2G / 2G | coberto |
| `session.gc_maxlifetime` | 1440 | 36000 | coberto |
| `opcache.enable` | — | 1 | coberto |
| `zend_extension` | — | opcache | coberto |
| `extension_dir` | — | absoluto da pasta | coberto |
| `error_log` / `session.save_path` / `curl.cainfo` | — | `C:\laragon\...` | coberto |
| **`include_path`** | — | **`".;C:/laragon/etc/php/pear"`** | **FORA** (decidido: não entra) |
| `extension=` | — | as 16 do perfil (exif depois de mbstring) | coberto |

### 3.4 PHP 8.3.36 (vs `php.ini-development`)

Igual à 8.2, com estas diferenças:

| Diretiva | `php.ini` | Perfil |
|---|---|---|
| `memory_limit` | 2048M | coberto |
| `opcache.enable_cli` | 0 | coberto |
| `sendmail_path` | `C:/laragon/bin/mailpit/1.22.3/mailpit.exe sendmail` | coberto (fica comentado) |
| **`include_path`** | **`".;C:/laragon/etc/php/pear"`** | **FORA** (decidido: não entra) |

### 3.5 PHP 8.4.27 (vs `php.ini-development`)

Igual à 8.2 (`memory_limit = 512M`), mais:

| Diretiva | `php.ini` | Perfil |
|---|---|---|
| `opcache.memory_consumption` | 128 | coberto (→ 256) |
| `opcache.max_accelerated_files` | 10000 | coberto (→ 20000) |
| `sendmail_path` | mailpit do Laragon | coberto (fica comentado) |
| `extension=msgpack` | — | coberto (PECL) |
| **`include_path`** | **`".;C:/laragon/etc/php/pear"`** | **FORA** (decidido: não entra) |

Obs.: o `php.ini` da 8.4 tem ~4 KB a mais de comentários que o `-development` atual (veio de um template mais antigo); as diretivas ativas são só as listadas.

### 3.6 PHP 8.5.12 (vs `php.ini-development`)

| Diretiva | Template | `php.ini` | Perfil |
|---|---|---|---|
| `memory_limit` | 128M | **-1** | coberto (decidido: 2048M) |
| `extension_dir` | — | absoluto da pasta | coberto |
| `curl.cainfo` / `openssl.cafile` | — | `C:\laragon\etc\ssl\cacert.pem` | coberto |
| `extension=` | — | curl, exif, fileinfo, gd, intl, mbstring, openssl, pdo_mysql, pdo_sqlite, sodium, sqlite3, zip | coberto |

⚠ Diferente do que o plano diz, a 8.5 **não define** `error_log` nem `session.save_path`.

### 3.7 Valores efetivos que o perfil vai mudar (resumo)

- `max_input_vars`: hoje 1000 em todas → 5000.
- `date.timezone`: hoje vazio (7.4/8.0) ou UTC padrão → `America/Sao_Paulo`.
- `opcache.revalidate_freq`: hoje 2 → 0.
- `error_reporting`: já é `E_ALL` em todas (32767 até a 8.3; 30719 na 8.4/8.5, porque o `E_STRICT` deixou de existir). Sem mudança.

### 3.8 Personalizações FORA do perfil

Só uma: `include_path = ".;C:/laragon/etc/php/pear"` (8.2, 8.3, 8.4). A pasta tem PHPMailer e `memcached.php`. **Decisão: não entra no perfil.**

---

## 4. Pré-requisitos

| Item | Estado | Versão / detalhe |
|---|---|---|
| VC++ Redistributable 2015–2022 x64 | ✓ instalado | 14.51.36247 (também x86). Atende vc15, vs16 e vs17 |
| WebView2 Runtime | ✓ instalado | 156.0.4314.50 (por máquina) |
| `rustup` / `cargo` / `rustc` | ✗ **ausente** | sem `~\.cargo` e `~\.rustup` |
| VS Build Tools com C++ | ✗ **ausente** | `vswhere.exe` não existe; sem Windows SDK (`Windows Kits\10\Include` vazio) |
| Node | ✓ | 24.16.0 via nvm (`C:\workbench\nodejs` → `nvm\v24.16.0`); nvm também tem 16.20.2 |
| Node fora do nvm | ⚠ | 16.20.2 MSI em `C:\Program Files\nodejs` (instalado hoje), `OpenJS.NodeJS.16` |
| npm / pnpm | ✓ | 12.0.2 / 11.22.0 |
| git | ✓ | 2.55.0.windows.1 (nome e e-mail globais configurados) |
| winget | ✓ | 1.29.380 |

### O que você precisa instalar ou remover (não executado)

```powershell
# Rust (rustup + toolchain MSVC estável)
winget install --id Rustlang.Rustup -e

# Visual Studio Build Tools 2026 com a carga de C++ (inclui MSVC e Windows SDK)
winget install --id Microsoft.VisualStudio.BuildTools -e --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# Remover o Node 16 MSI (fica só o nvm). Rodar num PowerShell elevado.
winget uninstall --id OpenJS.NodeJS.16 -e
```

Os dois primeiros são necessários antes da fase 2. Depois de instalar, abrir um terminal novo e conferir com `rustc --version`, `cargo --version` e `vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64`.

---

## 5. Downloads

Todos os itens existem. O `releases.json` traz as mesmas versões da tabela do plano (**nenhum patch mais novo** para 8.2–8.5). Os SHA-256 do `releases.json` são idênticos aos do `releases/sha256sum.txt`. Tamanhos pelo `Content-Length` (HEAD, HTTP 200).

### 5.1 PHP NTS x64

| Alvo | URL | Tamanho (bytes) | SHA-256 |
|---|---|---|---|
| 8.5.12-1 vs17 | `https://downloads.php.net/~windows/releases/php-8.5.12-1-nts-Win32-vs17-x64.zip` | 36 310 917 | `2a36a2edcb7a5b9252f638fd5e4cf84d7f6e066092654220dc0b63e5cf4e9723` |
| 8.4.27-1 vs17 | `https://downloads.php.net/~windows/releases/php-8.4.27-1-nts-Win32-vs17-x64.zip` | 35 296 081 | `dbae154a0a89791f36c3d48e68bae797878333e7d6cb5721e74617de59b63ab7` |
| 8.3.36-1 vs16 | `https://downloads.php.net/~windows/releases/php-8.3.36-1-nts-Win32-vs16-x64.zip` | 34 179 998 | `1a097d52b7a68622cdc723073b61cc70caf79c941218ff65b2d8441dbc6b10d4` |
| 8.2.35-1 vs16 | `https://downloads.php.net/~windows/releases/php-8.2.35-1-nts-Win32-vs16-x64.zip` | 33 780 725 | `ebe75134c03869826cb1714d31fd5eb96afefa6d9fd35d786971c03020e7bce2` |
| 8.0.30 vs16 | `https://downloads.php.net/~windows/releases/php-8.0.30-nts-Win32-vs16-x64.zip` | 26 766 957 | `dfb70498ffa2c617f2f655a155564697e3c9cca41709938fd1a5997d1d5b0785` |
| 7.4.33 vc15 | `https://downloads.php.net/~windows/releases/php-7.4.33-nts-Win32-vc15-x64.zip` | 26 132 214 | `14ae3250d4447c8ccfc4c45a70d90adfbcd61e728d85f0be56a7ddf8f9c8aace` |

⚠ O plano diz que 7.4.33 e 8.0.30 vêm de `releases/archives/`. Elas estão **também no `releases.json` e em `releases/`** (com SHA-256 no `sha256sum.txt`). Todos os 6 zips respondem 200 também em `archives/`, mas `archives/sha256sum.txt` não existe (404). Recomendação: usar `releases/` + `releases.json` para todas.

### 5.2 msgpack 3.0.1 NTS x64

Base: `https://downloads.php.net/~windows/pecl/releases/msgpack/3.0.1/`

| PHP | Arquivo | Tamanho (bytes) | SHA-256 |
|---|---|---|---|
| 8.5 | `php_msgpack-3.0.1-8.5-nts-vs17-x64.zip` | 188 676 | ⚠ não publicado |
| 8.4 | `php_msgpack-3.0.1-8.4-nts-vs17-x64.zip` | 188 101 | ⚠ não publicado |
| 8.3 | `php_msgpack-3.0.1-8.3-nts-vs16-x64.zip` | 142 935 | ⚠ não publicado |
| 8.2 | `php_msgpack-3.0.1-8.2-nts-vs16-x64.zip` | 142 975 | ⚠ não publicado |
| 8.0 | `php_msgpack-3.0.1-8.0-nts-vs16-x64.zip` | 138 521 | ⚠ não publicado |
| 7.4 | `php_msgpack-3.0.1-7.4-nts-vc15-x64.zip` | 150 399 | ⚠ não publicado |

Todos com `Last-Modified` 01/06/2026. A pasta não tem arquivo de checksum (só os zips e `logs/`). **Decisão:** aceitar sem checksum oficial e gravar o SHA-256 calculado no download num manifesto em `C:\workbench\data\downloads`, para conferir nas próximas vezes.

### 5.3 `cacert.pem`

| URL | Tamanho (bytes) | Data | SHA-256 (de `cacert.pem.sha256`) |
|---|---|---|---|
| `https://curl.se/ca/cacert.pem` | 200 116 | 20/10/2026 | `796f1389bfea13c0ed78f663b765baaff54a508e5483786bd6ece73c5e3e3cbe` |

### 5.4 Itens ausentes

Nenhum. Só falta o checksum oficial do msgpack (5.2).

---

## 6. Divergências com o plano, perguntas e decisões

### 6.1 Divergências encontradas

1. O PATH do sistema e o do usuário são `REG_SZ` (o do usuário era `REG_EXPAND_SZ` na primeira leitura). A regra 1 fala em preservar `REG_EXPAND_SZ`; como não há `%VARS%` em nenhum dos dois, os scripts devem **preservar o tipo encontrado** em cada um.
2. PHP 8.5: não define `error_log` nem `session.save_path` (o plano diz que todas apontam para `C:\laragon`); tem `memory_limit = -1`.
3. 7.4.33 e 8.0.30 estão no `releases.json`, não só em `archives/`.
4. 7.4 e 8.0 não têm `php.ini-development` na instalação atual (as NTS novas têm).
5. msgpack da 8.4 é 3.0.0, não 3.0.1. O msgpack 3.0.1 não tem SHA-256 publicado.
6. **Laragon estava rodando** durante a investigação (nginx 1.27.4, mysqld 8.4.3, 10 × php-cgi de `C:\laragon\bin\php\php-8.3.36-nts-Win32-vs16-x64`). Ele tem suas próprias versões: 7.4.9 TS e 8.2.35/8.3.36/8.4.27/8.5.12 NTS, e usa o `cacert.pem` e o PEAR de `C:\laragon\etc`.
7. Entradas mortas ou duplicadas: `PhpWebStudy-Data\env\nginx` (sistema, morta); `C:\workbench\nvm` e `C:\workbench\nodejs` (nos dois PATHs); `C:\Program Files\nodejs\` (Node fora do nvm).
8. A entrada `...\AppData\Roaming\Composer\vendor\bin` no PATH do usuário não é tratada no plano (o script 06 só adiciona a nova).
9. Itens em `C:\workbench` que não estão no mapa do `CLAUDE.md`: `romhacks\`, `heidiSQL.config.txt`, `etc\certs\supabase-ca-2021.crt`, `bin\mysql-8.4.4-winx64.zip`, `bin\nginx-1.27.5.zip`. Ainda não existem `data\`, `tmp\` e `_archive\`. Nada disso foi tocado.

### 6.2 Decisões (respostas de 28/10/2026)

| Tema | Decisão |
|---|---|
| Laragon | Continua em uso para servir projetos até o Workbench amadurecer. Na fase 1: fechar o Laragon antes de renomear `C:\laragon` para o teste e devolver o nome logo depois. |
| Entradas mortas/duplicadas | Saem do PATH na fase 1: `PhpWebStudy-Data\env\nginx` e `C:\Program Files\nodejs\` (sistema, script 05); `C:\workbench\nvm` e `C:\workbench\nodejs` do usuário (script 06), mantendo as do sistema. |
| Node 16 MSI | Desinstalar (`winget uninstall --id OpenJS.NodeJS.16 -e`, elevado). Fica só o nvm. |
| PATH do Composer | Trocar `...\Roaming\Composer\vendor\bin` por `C:\workbench\data\composer\vendor\bin`. |
| `auth.json` | Vai junto com o conteúdo de `%APPDATA%\Composer` para `COMPOSER_HOME`. |
| `memory_limit` | 2048M em todas as versões (como no perfil). |
| `include_path` do PEAR | Não entra no perfil. |
| msgpack sem checksum | Aceitar; registrar o SHA-256 calculado num manifesto em `data\downloads`. |
| Tipo do valor do PATH | Preservar o tipo encontrado (hoje `REG_SZ` nos dois). |
| Build Tools | 2026 (`Microsoft.VisualStudio.BuildTools`). |

Essas decisões foram levadas para o `docs/plan.md` (estado atual e fase 1).

### 6.3 Pendências antes das próximas fases

- Você: instalar Rustup e Build Tools 2026; desinstalar o Node 16 MSI (seção 4).
- Fase 1: começa com o PATH já mudado — o script 01 vai fotografar o estado do dia em que rodar, não o deste relatório.

---

## Como validar este relatório

```powershell
# PATH bruto e tipo
$k = Get-Item 'HKCU:\Environment'; $k.GetValueKind('Path'); $k.GetValue('Path',$null,'DoNotExpandEnvironmentNames')
$k = Get-Item 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'; $k.GetValueKind('Path'); $k.GetValue('Path',$null,'DoNotExpandEnvironmentNames')

# PHP de cada pasta
Get-ChildItem C:\workbench\bin\php -Directory | ForEach-Object { & "$($_.FullName)\php.exe" -d log_errors=0 -v }

# Checksums oficiais
curl.exe -s https://downloads.php.net/~windows/releases/sha256sum.txt
curl.exe -s https://curl.se/ca/cacert.pem.sha256
```

---

## Apêndice A — Primeira leitura do PATH (antes das mudanças)

**Usuário** (`REG_EXPAND_SZ`, 20 entradas): pnpm; scoop\shims; WindowsApps; Roaming\Composer\vendor\bin; Roaming\npm; PostgreSQL\17\bin; .local\bin; `C:\workbench\nvm`; `C:\workbench\nodejs`; Python\bin; DockerDesktop\resources\bin; Python\pythoncore-3.14-64; e mais 8 de programas fora do escopo.

**Sistema** (`REG_SZ`, 24 entradas + 1 vazia no fim): jdk-17\\bin; PhpWebStudy-Data\env\nginx; VS Code\bin; `C:\workbench\bin\php\php-8.2.35-Win32-vs16-x64`; `C:\composer`; dotnet (x86); chocolatey\bin; `C:\Windows\System32`; dotnet; `C:\WINDOWS`; System32\Wbem; WindowsPowerShell\v1.0; OpenSSH; `C:\workbench\nvm`; `C:\workbench\nodejs`; Git\cmd; GitHub CLI; Android platform-tools; Android emulator; Android cmdline-tools\latest\bin; (vazia); e mais 4 de programas fora do escopo.
