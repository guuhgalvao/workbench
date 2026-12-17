# Fase 5 — Relatório: gerenciamento de versões

Data: 17/11/2026.

**Resultado:** os três critérios de aceite da fase 5 foram cumpridos com download real, numa raiz falsa (seção 2). O `C:\workbench\bin\php` e o registro não mudaram: a junção continua na 8.4.27-1.

- **Núcleo:** catálogo de versões disponíveis, download com SHA-256 e retomada, instalação atômica com php.ini gerado pelo perfil, atualização de patch, remoção para a Lixeira e a tela de extensões.
- **CLI:** `wb php available|install|update|remove|apply-profile|ext`, tudo simulado sem `--apply`.
- **App:** fila de downloads no processo da bandeja, com progresso na janela e na dica da bandeja. A tela PHP ganhou a fila e as versões disponíveis, e há uma tela nova, "Extensões".
- **Gerador de php.ini:** a porta para Rust do script da fase 1 reproduz byte a byte os php.ini das 6 versões instaladas (o cabeçalho é a única diferença).
- **Testes:** `cargo test --workspace` passa com 130 testes (114 no núcleo, 15 na CLI e 1 no app). Eram 87 no fim da fase 4 (128 antes dos ajustes da seção 6). `cargo clippy … -D warnings`, `cargo fmt --check`, `npm run typecheck` e `npm run build` passam.
- **Dois defeitos achados no teste real**, corrigidos e cobertos por testes (seção 4.4).

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. O que existe

### 1.1 Núcleo (`workbench-core`)

| Módulo | O que faz |
|---|---|
| `inigen` (novo) | php.ini a partir do `php.ini-development` da versão e do perfil. É a porta do `New-PhpIni` do `03-apply-profile.ps1`. Devolve também o que não pôde ser aplicado e por quê (`NotApplied`). |
| `catalog` (novo) | Versões disponíveis: `releases.json` + listagem do `archives`, só NTS x64 de 7.4 a 8.5. Cache em `data\downloads\catalog\`. Estado de cada uma neste PC. |
| `download` (novo) | Origens permitidas, `Fetcher` (HTTP ou pasta local), `.part` com retomada, SHA-256, `manifest.json`, trava por arquivo, Lixeira (`Trash`). |
| `install` (novo) | Instalação atômica e atualização de patch. `PhpRunner` roda o `php.exe` (falso nos testes). |
| `remove` (novo) | Plano com tamanho e número de arquivos; recusa a versão ativa; Lixeira. |
| `extensions` (novo) | Lista de extensões de uma versão, ativar/desativar e "Aplicar perfil", sempre com diff e backup datado. |
| `textdiff` (novo) | Diff de linhas em blocos (o diff mostrado antes de gravar o php.ini). |
| `layout`, `profile`, `winapi`, `error` | Caminhos novos (`tmp\staging`, `data\downloads`…), funções do perfil reaproveitadas, data e hora local, Ctrl+C, erros novos. |

**Catálogo**
- **Fontes:**
  - o `releases.json` traz o SHA-256 da versão atual de cada minor;
  - o `archives` é uma listagem HTML. Só os 18 zips mais recentes de 8.2–8.5 têm SHA-256 publicado, num SBOM `<zip>.spdx.json`.
- **Versões sem checksum:** não são instaláveis e, desde os ajustes de 18/11 (seção 6), também não aparecem na lista.
- **Ordem:** o rebuild conta (`8.3.36-1` > `8.3.36`). Quando a mesma versão está nas duas fontes, vale o `releases.json`.
- **Cache:** fica em `data\downloads\catalog\` e é usado por 12 horas. Sem rede, a lista salva é mostrada com a data e o motivo.

**Download**
- **Origens:** só https em `downloads.php.net`, `windows.php.net`, `pecl.php.net` e `curl.se`, inclusive nos redirecionamentos.
- **`.part` e retomada:**
  - o download vai para `<zip>.part`, com `<zip>.part.json` ao lado (url, SHA-256 esperado, `ETag`);
  - a retomada usa `Range` + `If-Range`;
  - se o servidor manda o arquivo inteiro, o `.part` antigo vai para a Lixeira.
- **SHA-256:** é conferido no fim.
  - Se não bate, o arquivo fica como `.bad-<data>` e nada é instalado.
  - Se bate, ele entra no `manifest.json` no formato da fase 1.
- **PECL:** guarda o hash do primeiro download e confere os seguintes contra ele.
- **Arquivos que o app apaga:** só os temporários que ele mesmo criou na mesma operação, que são a trava (removida pelo Windows ao fechar) e o `.part.json` depois do sucesso. Sobras de operações anteriores vão para a Lixeira.

**Instalação** (tudo em `tmp\staging\<nome>`)
1. Trava `tmp\staging\<nome>.lock`, para a CLI e o app não instalarem a mesma versão ao mesmo tempo.
2. SHA-256 (do `releases.json` ou do SPDX) e download do zip e do PECL, ou reaproveitamento do que já está em `data\downloads`.
3. Extração, recusando caminhos fora da pasta (zip-slip).
4. `php -n -v`: tem de ser NTS e da versão certa. O recurso de versão do `php.exe` também é conferido.
5. DLL do PECL em `ext\` e php.ini gerado pelo perfil com os caminhos finais.
6. `php -c <staging>\php.ini -d extension_dir=<staging>\ext -m`: os 18 módulos do perfil têm de aparecer, sem `Warning`, `Startup`, `Deprecated` ou `Notice`.
7. Rename para `bin\php\<nome>`. Só este passo toca em `bin\php`; uma falha antes deixa o `bin\php` intacto, e a pasta de staging vai para a Lixeira.
8. `php -m` de novo, já na pasta final.

**Atualização de patch**
- Instala a nova ao lado. Desde os ajustes de 18/11 (seção 6), a antiga vai depois para a Lixeira, a não ser que você peça para mantê-la.
- Se a antiga era a ativa, a junção passa para a nova (dá para manter na antiga).
- O plano mostra as personalizações do php.ini antigo que não vão para o novo. O resultado lista as DLLs que existiam no `ext\` antigo e faltam no novo.

**Extensões e "Aplicar perfil"**
- Cada mudança no php.ini vem primeiro como plano: diff, o que não pode ser aplicado e o que sai.
- A aplicação recusa um php.ini que mudou depois do plano.
- Antes de gravar, faz backup em `php.ini.bak-<data>` ao lado e em `data\backup\<data>-<ação>\`. Depois roda `php -m` e mostra os avisos.
- **"O que não pôde ser aplicado e por quê":**
  - DLL ausente em `ext\` (a linha não entra, para o PHP não avisar na inicialização);
  - build PECL inexistente para a versão (404);
  - download do PECL que falhou;
  - `php.ini-development` ausente;
  - `cacert.pem` ausente.

### 1.2 CLI

```
wb php available [--refresh] [--all] [--json]
wb php install <versão> [--apply]
wb php update [<versão>|--all] [--no-use] [--keep-old] [--apply]
wb php remove <versão> [--apply]
wb php apply-profile <versão> [--apply]
wb php ext <versão> on|off <extensão> [--apply]
```

- Sem `--apply`, todos só mostram o plano.
- O progresso vai para o stderr. O primeiro Ctrl+C cancela de forma limpa; o `.part` fica para a próxima vez.
- `available` mostra, por minor, a mais nova e o que já está neste PC. Os estados são `*` ativa, `=` instalada, `v` baixada e `+` disponível (as sem SHA-256 não aparecem). `--all` mostra todos os patches.
- `remove`, `apply-profile` e `ext` exigem uma versão sem ambiguidade (`8.3` serve só se houver uma 8.3 instalada).
- Flags ocultas para testes, só com `--root`: `--catalog-dir <pasta>` (catálogo e zips locais no lugar da rede) e `--trash-dir <pasta>` (no lugar da Lixeira).

### 1.3 App (`src-tauri`)

| Arquivo | O que mudou |
|---|---|
| `jobs.rs` (novo) | Fila: uma thread roda um trabalho por vez, em ordem. Evento `jobs-changed` no máximo 5 vezes por segundo. "Tentar de novo" retoma o download. |
| `versions.rs` (novo) | `get_catalog`, `get_jobs`, `install_version`, `cancel_job`, `retry_job`, `dismiss_job`, `plan_update`/`apply_update`, `plan_remove`/`apply_remove`, `get_extensions`, `plan_ini_edit`/`apply_ini_edit`. |
| `tray.rs` | A dica da bandeja mostra "Baixando PHP 8.3.35: 42%". "Sair" com a fila ocupada pede confirmação. |
| `dialog.rs` | Confirmação de saída: cancela a fila; `bin\php` não muda e o `.part` fica. |
| `state.rs` | A fila e os planos pendentes (atualização, remoção, php.ini). |

- A fila vive no processo da bandeja: fechar a janela não interrompe o download.
- Como antes, a página só manda nomes de versão. A aplicação usa exatamente o plano que foi mostrado.
- A remoção roda numa thread própria, por causa do COM da Lixeira.

### 1.4 Janela (`src/`)

- **PHP:**
  - **Versões instaladas:** o cartão ganha "Atualizar para x.y.z" quando há patch mais novo e, expandido, "Mover para a Lixeira…", desabilitado na versão ativa, com o motivo.
  - **Downloads:** a fila, com etapa, barra de progresso, "Cancelar", "Tentar de novo" e o que não pôde ser aplicado.
  - **Disponíveis para baixar:** um bloco por minor. Cada patch mostra o estado:
    - "Instalada · pronta para uso" (ou "· ativa");
    - "Baixada · falta instalar (não precisa de rede)", com "Instalar";
    - "Não baixada · cerca de 33 MB", com "Baixar e instalar";
- **Extensões** (nova, abaixo de PHP na barra lateral):
  - grade com as 18 extensões do perfil × as versões instaladas;
  - para uma versão, todas as extensões de `ext\`, com chave liga/desliga e a marca "Perfil";
  - "Aplicar perfil…".
- **Diálogos** (`VersionDialogs.tsx`), no estilo ContentDialog, com "Cancelar" como padrão:
  - atualizar, com as personalizações que não vão para a versão nova e a opção de usar a nova;
  - mover para a Lixeira, com pasta, tamanho e número de arquivos;
  - php.ini, com o diff colorido, o que não pode ser aplicado, o que sai e o backup.
- **Dados de exemplo:** o `mock.ts` ganhou catálogo, fila, extensões e planos. Conferi o layout num navegador com `npm run dev`: estados das versões, fila com progresso, grade do perfil, chaves por extensão e diálogo do perfil.

### 1.5 Script (`scripts/phase5/fake-root.ps1`, PowerShell 5.1)

- `-Action Setup|Launch|Wb|Cleanup`. `Setup` e `Cleanup` só simulam sem `-Apply`.
- **Setup:** cria `%TEMP%\workbench-tests\phase5`, com cópias de `etc\php\profile.json` e `etc\ssl\cacert.pem`, um `bin\php` vazio e as chaves falsas `HKCU\Software\WorkbenchTest\phase5\…`. Com elas, o app aberto pelo `Launch` nunca grava no seu ambiente real.
- **Launch:** abre o `Workbench.exe` contra essa raiz.
- **Wb:** roda o `wb.exe` contra essa raiz.
- **Cleanup:** manda a raiz para a Lixeira e apaga as chaves falsas.

### 1.6 Versões usadas (novas na fase)

| Crate | Versão | Observação |
|---|---|---|
| `reqwest` | 0.13.5 | `blocking` + `rustls`, sem as features padrão |
| `zip` | 9.6.1 | só `deflate` |
| `sha2` | 0.11.1 | |
| `trash` | 5.4.0 | |

Vieram junto `rustls` 0.23.46, `aws-lc-rs` 1.19.0 e `rustls-platform-verifier` 0.7.1, que usa o repositório de certificados do Windows. Nenhum pacote npm novo.

---

## 2. Critérios de aceite

Rodados em 17/11 com o `wb.exe` de release, numa raiz falsa em `%TEMP%\workbench-tests\phase5`, com sua autorização para o download real. A raiz tinha cópias de `profile.json` e `cacert.pem` e um `bin\php` vazio.

### 2.1 O download termina com o checksum conferido e `php -m` igual ao perfil ✓

```
> wb php install 8.3.35 --apply
  zip:     https://downloads.php.net/~windows/releases/archives/php-8.3.35-nts-Win32-vs16-x64.zip, ~32.0 MB  [to download; SHA-256 from the SPDX file]
  PECL:    msgpack 3.0.1  [to download] https://downloads.php.net/~windows/pecl/releases/msgpack/3.0.1/php_msgpack-3.0.1-8.3-nts-vs16-x64.zip
  ...
  php -m against the profile
  moving into bin\php
Installed ...\phase5\bin\php\php-8.3.35-nts-Win32-vs16-x64 (downloaded).
  sha256 25a8e2ac9ff30f1d768d1447c09a600617fa6e6082729f6e95f008b59c91fe45 (spdx)
  php -m: 46 modules, the profile ones included
```

Conferido à parte, com o `php.exe` instalado:

```
PHP 8.3.35 (cli) (built: Sep 22 2026 11:14:27) (NTS Visual C++ 2019 x64)
Loaded Configuration File: ...\phase5\bin\php\php-8.3.35-nts-Win32-vs16-x64\php.ini
profile modules: 18, missing: none
warnings: none
```

- O hash do msgpack 3.0.1 para a 8.3, gravado no primeiro download desta raiz (`fb8e4a65…97af`), é o mesmo que a fase 1 gravou no `manifest.json` real.
- A atualização para a 8.3.36-1 (2.2) também terminou com o SHA-256 do `releases.json` conferido (`1a097d52…10d4`, igual ao da fase 1) e os 18 módulos.

### 2.2 Rede caindo no meio não deixa nada pela metade em `bin\php` ✓

`wb php update 8.3 --apply` interrompido com `Stop-Process` aos 1,9 MB:

```
.part = 1932093 bytes of 34179998
bin\php: current, php-8.3.35-nts-Win32-vs16-x64
tmp\staging: []
```

A mesma atualização, rodada de novo, continuou de onde parou e terminou:

```
  downloading php-8.3.36-1-nts-Win32-vs16-x64.zip: 1.9 MB of 32.6 MB (5%)
  ...
Installed ...\phase5\bin\php\php-8.3.36-1-nts-Win32-vs16-x64 (downloaded).
  sha256 1a097d52b7a68622cdc723073b61cc70caf79c941218ff65b2d8441dbc6b10d4 (releases.json)
  php -m: 46 modules, the profile ones included
  PHP 8.3.36-1 is now active.
bin\php: current, php-8.3.35-nts-Win32-vs16-x64, php-8.3.36-1-nts-Win32-vs16-x64
```

- **A primeira tentativa** (com `taskkill`) cortou tarde: o download já tinha chegado ao fim, mas o `.part` ainda não tinha sido renomeado. Também ali o `bin\php` ficou igual. Esse caso revelou o defeito do 416 (seção 4.4).
- **Nos testes automáticos**, o mesmo critério é coberto com arquivos locais:
  - queda no meio do download;
  - servidor que ignora o `Range`;
  - `.part` completo;
  - checksum errado;
  - `php -v` que não é NTS;
  - aviso na inicialização;
  - destino que já existe;
  - trava ocupada.
  - Em todos, o `bin\php` não muda.

### 2.3 Apagar recusa a versão ativa e manda para a Lixeira ✓

```
> wb php remove 8.3.36-1 --apply
error: php-8.3.36-1-nts-Win32-vs16-x64 is the active version (bin\php\current); switch to another version first
> wb php remove 8.3.35 --apply
Move PHP 8.3.35 to the Recycle Bin: ...\phase5\bin\php\php-8.3.35-nts-Win32-vs16-x64 (86.9 MB, 84 files)
Moved to the Recycle Bin: ...\phase5\bin\php\php-8.3.35-nts-Win32-vs16-x64
```

A Lixeira do Windows mostrou o item `php-8.3.35-nts-Win32-vs16-x64`, com a origem `...\phase5\bin\php`. Na janela, o botão fica desabilitado na versão ativa, e a confirmação mostra a pasta e o tamanho.

### 2.4 "Aplicar perfil" mostra o que não pôde ser aplicado e por quê ✓

Na 8.3.36-1 da raiz falsa:
1. Ativei `sockets` com `wb php ext 8.3 on sockets --apply`.
2. Troquei `memory_limit` para 512M à mão.
3. Tirei `ext\php_xsl.dll` da pasta.

```
> wb php apply-profile 8.3 --apply
  ! not applied: extension=xsl: php_xsl.dll is not in ext\
  - goes away (outside the profile): memory_limit = 512M (profile: 2048M)
  - goes away (outside the profile): extension=sockets
@@ -443,7 +443,7 @@
-memory_limit = 512M
+memory_limit = 2048M
@@ -967,11 +967,11 @@
-extension=sockets
+;extension=sockets
-extension=xsl
+;extension=xsl
Written.
  backup: ...\php.ini.bak-20261117-195553
  backup: ...\data\backup\20261117-195553-apply-profile
  php -m: no startup warnings
```

Com a DLL de volta, um novo "Aplicar perfil" reativou `xsl`, e a simulação seguinte respondeu "Nothing to do". No PC real, a simulação de `wb php apply-profile` nas 6 versões instaladas também responde "Nothing to do".

### 2.5 Limpeza

A raiz falsa foi para a Lixeira com `fake-root.ps1 -Action Cleanup -Apply`. Ela e a 8.3.35 estão lá até você esvaziar.

Foram baixados cerca de 96 MB, todos de `downloads.php.net`: 8.3.35 (32,3 MB), msgpack (0,15 MB) e a 8.3.36-1 duas vezes (32,6 MB e o restante de 30,8 MB, por causa da primeira tentativa de corte).

---

## 3. Como rodar e validar

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run typecheck
cargo build --release -p wb
npx tauri build --no-bundle

# Consultas no PC real (só leitura; a primeira cria o cache em data\downloads\catalog):
wb php available
wb php install 8.1          # simulação
wb php update --all         # simulação: tudo atualizado hoje
wb php apply-profile 8.4    # simulação: "Nothing to do"

# Raiz falsa com downloads reais (num PowerShell seu):
.\scripts\phase5\fake-root.ps1 -Action Setup -Apply
.\scripts\phase5\fake-root.ps1 -Action Wb -WbArgs php,install,8.3.35,--apply
.\scripts\phase5\fake-root.ps1 -Action Launch      # feche antes o Workbench da bandeja
.\scripts\phase5\fake-root.ps1 -Action Cleanup -Apply

# Layout no navegador, com dados de exemplo:
npm run dev
```

---

## 4. Divergências e ocorrências

1. ⚠ **`wb php update` troca a junção por padrão** quando a versão antiga é a ativa (`--no-use` mantém). O plano falava em `--use`. A janela faz o mesmo, com uma caixa "Usar a versão nova assim que terminar", marcada.
2. ⚠ **Comando a mais: `wb php ext <versão> on|off <extensão>`.** Ele é o par da chave liga/desliga da tela de Extensões. Também há as flags ocultas `--catalog-dir` e `--trash-dir`, só com `--root`, para os testes rodarem sem rede e sem a Lixeira.
3. ⚠ **TLS com `aws-lc-rs`, não `ring`.** No `reqwest` 0.13, a feature `rustls` usa o `aws-lc-rs`; usar o `ring` exigiria pôr o `rustls` como dependência direta, fora da lista. O `aws-lc-rs` compilou sem CMake nem NASM neste PC. Os certificados vêm do repositório do Windows.
4. **Dois defeitos achados no teste real**, os dois corrigidos com testes novos:
   - **HTTP 416 na retomada** (commit `5d56f99`):
     - um download interrompido depois do último byte, mas antes do rename, pedia na retomada uma faixa além do fim, e o servidor respondia 416;
     - agora o `.part` completo é conferido pelo SHA-256 e usado, ou vai para a Lixeira e o download recomeça.
   - **`php.ini.bak` sobrescrito** (commit `726db93`):
     - duas mudanças no php.ini no mesmo segundo gravavam o mesmo `php.ini.bak-<data>`, e o primeiro backup era perdido (a cópia em `data\backup` ficava, porque as pastas têm nomes únicos);
     - agora o segundo ganha o sufixo `-2`.
5. ⚠ **Faixa 7.4–8.5 fixa no código** (`catalog::MIN_MINOR`/`MAX_MINOR`). Uma 8.6 só aparece depois de conferir o perfil com ela e mudar a constante.
6. **Cache do catálogo no PC real.** As consultas e simulações que rodei aqui criaram `C:\workbench\data\downloads\catalog\` (`releases.json`, `archives.html`, `fetched.json`). É o cache normal do app; nada mais em `C:\workbench` mudou.
7. **O que o app apaga.** Ele só apaga temporários que criou na mesma operação: a trava (o Windows a remove ao fechar o arquivo) e o `.part.json` depois do sucesso. Sobras de operações anteriores e versões removidas vão para a Lixeira. Arquivos com checksum errado ficam como `.bad-<data>`.
8. **Saída da CLI no PowerShell.** Ao capturar o stderr do `wb` com `2>&1`, o PowerShell 5.1 escreve linhas `System.Management.Automation.RemoteException` no meio. É do PowerShell, não do `wb`, e no terminal não aparece.

## 5. Pendências

- ~~Janela no app de verdade~~ **feito** em 18/11: você testou a janela contra a raiz falsa (instalar, cancelar, tentar de novo, atualizar, mover para a Lixeira, extensões e "Aplicar perfil"), e tudo funcionou como esperado. Os ajustes que você pediu estão na seção 6.
- ~~Executáveis em `C:\workbench`~~ **feito** em 17/11, com o seu ok:
  - `C:\workbench\Workbench.exe` e `C:\workbench\bin\wb\wb.exe` são os da fase 5, com o hash conferido contra o `target\release`;
  - os da fase 4 foram movidos para `_archive\workbench-exe-phase4\` e `_archive\wb-exe-phase4\`;
  - o Workbench não estava rodando na troca. Ele abre com a versão nova no próximo início (ou pelo "Iniciar com o Windows", se estiver ligado).
- **Lixeira:** a raiz de teste `phase5` e a pasta `php-8.3.35-nts-Win32-vs16-x64` ficam lá até você esvaziá-la.

## 6. Ajustes depois do seu teste (18/11/2026)

1. **Atualizar apaga a versão anterior por padrão.**
   - Depois de instalar e conferir a versão nova, a anterior vai para a Lixeira.
   - No diálogo, a caixa "Mover a versão anterior para a Lixeira" vem marcada; desmarcada, as duas versões ficam.
   - Na CLI, `wb php update` faz o mesmo, e `--keep-old` mantém a anterior.
   - A anterior nunca sai enquanto for a ativa: se você desmarcar "Usar a versão nova", a caixa de apagar fica desabilitada, e o núcleo recusa a combinação antes de baixar qualquer coisa.
   - Se a ida para a Lixeira falhar (pasta em uso, por exemplo), a atualização continua valendo: a fila mostra o aviso, e a anterior fica em `bin\php`.
   - No núcleo, `install::apply_update` recebe `UpdateOptions { use_new, remove_old }`. Três testes cobrem o padrão, a recusa e a falha da Lixeira.
2. **Versões sem SHA-256 publicado não aparecem mais** na lista da janela nem no `wb php available`. O `catalog::entries` as deixa de fora (a não ser que já estejam instaladas). Pedir uma delas pela CLI (`wb php install 8.1.33`) continua respondendo que ela não tem checksum publicado.
3. **Diálogos centralizados desde o início.**
   - A causa: o Tailwind v4 centraliza o diálogo com a propriedade CSS `translate`, e a animação de entrada usava `transform: translate(-50%, -50%) scale(…)`. Durante os 167 ms da animação, o deslocamento era aplicado duas vezes, e o diálogo começava acima e à esquerda.
   - A animação agora só mexe em `scale`. Conferi no navegador, medindo a posição a cada quadro desde a abertura: o centro do diálogo coincide com o centro da janela desde o primeiro quadro.
   - A correção vale para todos os diálogos (correções do Diagnóstico, Ajustes e os da fase 5).
4. **Executáveis trocados de novo** em 18/11, com o seu ok:
   - `C:\workbench\Workbench.exe` e `C:\workbench\bin\wb\wb.exe` têm estes ajustes, com o hash conferido contra o `target\release`;
   - os de 17/11 foram para `_archive\workbench-exe-phase5-0\` e `_archive\wb-exe-phase5-0\`;
   - o Workbench estava rodando na troca: o processo aberto continua com a versão de 17/11 até você sair e abrir de novo.
