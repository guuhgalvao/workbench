# Fase 1 — Relatório de saneamento

Data: 29/10/2026. Os scripts estão em `scripts/phase1/`; o [README](../../scripts/phase1/README.md) traz a ordem e o desfazer de cada passo.

**Resultado:** todos os critérios de aceite da fase 1 foram cumpridos.

- As 6 versões PHP são NTS x64 e carregam as 18 extensões do perfil, sem avisos e com HTTPS funcionando.
- A junção `bin\php\current` aponta para a 8.3.36 NTS e é o único `php` no PATH.
- O Composer roda de `bin\composer`, com `COMPOSER_HOME = C:\workbench\data\composer`.
- `C:\composer` saiu de uso. `C:\laragon` continua existindo, mas o Workbench não depende mais dele.
- As versões TS estão em `_archive\php-ts`.
- Nada foi apagado.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. O que foi feito

### 1.1 Antes dos scripts

- **Nomes em inglês** (pedido seu na aprovação do plano):
  - `docs/plano.md` → `docs/plan.md`, `docs/relatorios/` → `docs/reports/`, `docs/prompts/fase-N.md` → `phase-N.md`;
  - `_arquivo` → `_archive`, `scripts\fase1` → `scripts\phase1`;
  - o `CLAUDE.md` ganhou a seção "Idioma": nomes, código e mensagens em inglês; documentos e UI em português.
- **Versão base 8.3** ⚠: em 29/10 você trocou o PHP do PATH do sistema da 8.2.35 TS para a 8.3.36 TS. Por decisão sua, a junção passou a começar na **8.3.36 NTS** (e não na 8.2.35, como estava no plano), e o 05 passou a remover a entrada da 8.3.36. O `plan.md` foi atualizado.

### 1.2 Execução

| Passo | Quando | O que aconteceu | Backup / desfazer |
|---|---|---|---|
| 01 | 12:52 | Fotografia do PATH (usuário e sistema), `COMPOSER_HOME`, 9 `php.ini` das TS e inventário com hash de `C:\composer` e `%APPDATA%\Composer` (1964 arquivos) | `data\backup\20261029-125256-01-backup` |
| 02 | 15:56 | 6 zips NTS baixados com SHA-256 conferido pelo `releases.json`, extraídos em `tmp\staging`, conferidos com `php -v` e movidos para `bin\php`. 6 zips do msgpack 3.0.1 com hash registrado no `manifest.json` | `data\backup\20261029-155621-02-download` |
| 03 | 16:31 | `etc\php\profile.json`, `etc\ssl\cacert.pem` (SHA-256 `796f1389…3cbe`), 6 `php.ini` novos (gerados do `php.ini-development` de cada versão) e `php_msgpack.dll` em cada `ext` | `data\backup\20261029-163159-03-apply-profile` (prévias em `...-155653-03-preview`) |
| 04 | 16:35 | Validação das 6 NTS: tudo OK | não altera nada |
| 05 | 16:38 | Rodado por você, elevado. Saíram do PATH do sistema: `PhpWebStudy-Data\env\nginx`, `C:\workbench\bin\php\php-8.3.36-Win32-vs16-x64` e `C:\composer` | `data\backup\20261029-163848-05-system-path` |
| 06 | 16:46 | Junção `bin\php\current` → `php-8.3.36-1-nts-Win32-vs16-x64`. PATH do usuário: `current` e `bin\composer` no início; `Roaming\Composer\vendor\bin` trocado por `data\composer\vendor\bin`; saíram `C:\workbench\nvm` e `C:\workbench\nodejs`, que continuam no PATH do sistema | `data\backup\20261029-164601-06-user-path` |
| 07 | 17:26 | `C:\composer` movido para `bin\composer`; 10 itens de `%APPDATA%\Composer` (inclusive `auth.json`) movidos para `data\composer`; `COMPOSER_HOME` criado (`REG_SZ`). Hash de todos os arquivos conferido depois de mover | `data\backup\20261029-172623-07-composer` |
| teste | após reiniciar | Laragon fechado, `C:\laragon` renomeado para `C:\laragon.off`, 04 completo OK, nome devolvido | — |
| 08 | 18:55 | As 6 pastas TS movidas para `_archive\php-ts\` | `data\backup\20261029-185521-08-archive-ts` |

### 1.3 Como o `php.ini` foi gerado

Cada `php.ini` é o `php.ini-development` da própria versão, editado no lugar:

- **Chaves:** a linha ativa ou comentada de cada chave do perfil recebe o valor do perfil. Nenhuma chave faltou nos templates, então não houve bloco extra no fim.
- **Caminhos:** absolutos e com barra normal (`C:/workbench/...`); o `extension_dir` aponta para a pasta real da versão.
- **Extensões:** ativadas na ordem do perfil.
  - 7.4: `gd2` no lugar de `gd`.
  - 8.5: `exif` foi inserido logo depois de `mbstring`, porque no template ele vem antes.
- **Embutidos:** o que já aparece em `php -n -m` não ganha linha. É o caso do `zip` na 7.4 e na 8.0 e do OPcache na 8.5. Na 7.4 o template não tem `;zend_extension=opcache`, então a linha foi inserida.
- **Outras linhas:** `extension=msgpack` depois do bloco de extensões; `sendmail_path` ficou comentado.
- **Comparação com as TS antigas:** a única diretiva que saiu foi o `include_path` do PEAR (8.2–8.4), como já estava decidido. Não apareceu nenhuma outra personalização fora do perfil.

---

## 2. Critérios de aceite

Saídas da verificação final, rodada às 18:56 num processo com o PATH e o `COMPOSER_HOME` lidos do registro, como num terminal novo. Os mesmos resultados vieram nas suas execuções em terminal novo após o 07 e no teste com o Laragon renomeado.

### 2.1 As 6 versões são NTS, carregam as 18 extensões sem avisos e têm HTTPS ✓

```
== Summary ==
  v php-8.5.12-1-nts-Win32-vs17-x64      OK
  v php-8.4.27-1-nts-Win32-vs17-x64      OK
  v php-8.3.36-1-nts-Win32-vs16-x64      OK
  v php-8.2.35-1-nts-Win32-vs16-x64      OK
  v php-8.0.30-nts-Win32-vs16-x64        OK
  v php-7.4.33-nts-Win32-vc15-x64        OK
  v environment                          OK
  v composer                             OK

All checks passed.
04 exit code: 0
```

O que o 04 confere em cada versão, todas com ✓:

- `php -v` é NTS e a versão certa;
- `php -m` tem as 18 do perfil;
- nenhum `Warning`, `Startup`, `Deprecated` ou `Notice`;
- `php --ini` carrega o `php.ini` da própria pasta;
- os 26 valores de `paths` e `settings` conferem;
- o HTTPS funciona por cURL (HTTP 200) e por stream (openssl), usando o `etc\ssl\cacert.pem`.

Exemplo (8.3):

```
  v php -v: PHP 8.3.36 (cli) (built: Oct 26 2026 09:48:51) (NTS Visual C++ 2019 x64)
  v php -m: 18/18 profile modules (45 modules loaded)
  v php --ini: loaded: C:\workbench\bin\php\php-8.3.36-1-nts-Win32-vs16-x64\php.ini
  v ini values: 26/26 values match
  v https: curl: ok (HTTP 200); stream: ok
  v warnings: none
```

### 2.2 `where php` lista primeiro `current\php.exe`; o PATH do sistema não tem `bin\php` ✓

```
> where.exe php
C:\workbench\bin\php\current\php.exe

  v where php: first: C:\workbench\bin\php\current\php.exe (1 found: C:\workbench\bin\php\current\php.exe)
  v junction: C:\workbench\bin\php\current -> C:\workbench\bin\php\php-8.3.36-1-nts-Win32-vs16-x64
  v system PATH: no PHP or C:\composer entries
```

### 2.3 `composer diagnose` passa com `C:\laragon` e `C:\composer` fora do lugar ✓

Saída da sua execução com `C:\laragon` renomeado (`C:\composer` já não existia desde o 07):

```
  C:\laragon exists: False; C:\composer exists: False
    Checking Composer version: OK
    Composer version: 2.11.0
    PHP version: 8.3.36
    PHP binary path: C:\workbench\bin\php\current\php.exe
    Checking platform settings: OK
    Checking https connectivity to packagist: OK
  v composer home: C:\workbench\data\composer
  v composer diagnose: exit code 0
```

### 2.4 O resto do PATH está idêntico ao backup do 01 ✓

```
User: kind String (backup String), 22 entries (backup 22)
  - %USERPROFILE%\AppData\Roaming\Composer\vendor\bin
  - C:\workbench\nvm
  - C:\workbench\nodejs
  + C:\workbench\bin\php\current
  + C:\workbench\bin\composer
  + C:\workbench\data\composer\vendor\bin
  unchanged entries in the same order: True
System: kind String (backup String), 23 entries (backup 26)
  - %USERPROFILE%\AppData\Local\Temp\PhpWebStudy-Data\env\nginx
  - C:\workbench\bin\php\php-8.3.36-Win32-vs16-x64
  - C:\composer
  unchanged entries in the same order: True
```

Só saíram ou entraram as entradas previstas nos scripts 05 e 06; o tipo do valor (`REG_SZ`) foi mantido nos dois.

### 2.5 Nada foi apagado; as TS estão em `_archive\php-ts` ✓

```
### bin\php
  current -> C:\workbench\bin\php\php-8.3.36-1-nts-Win32-vs16-x64
  php-7.4.33-nts-Win32-vc15-x64
  php-8.0.30-nts-Win32-vs16-x64
  php-8.2.35-1-nts-Win32-vs16-x64
  php-8.3.36-1-nts-Win32-vs16-x64
  php-8.4.27-1-nts-Win32-vs17-x64
  php-8.5.12-1-nts-Win32-vs17-x64
### _archive\php-ts (files per folder)
  php-7.4.9-Win32-vc15-x64: 88 files
  php-8.0.9-Win32-vs16-x64: 76 files
  php-8.2.35-Win32-vs16-x64: 83 files
  php-8.3.36-Win32-vs16-x64: 83 files
  php-8.4.27-Win32-vs17-x64: 83 files
  php-8.5.12-Win32-vs17-x64: 80 files
### Composer data moved (inventory from 01 vs now)
  files from the 01 inventory missing now: 0 (of 1964)
  %APPDATA%\Composer items left: 0
```

Os scripts nunca apagam: arquivos com checksum errado viram `.bad-<ts>`, sobras viram `.old-<ts>`, e o que um `-Undo` tira do lugar vai para uma pasta `...-undo` em `data\backup`. Nenhum desses casos ocorreu.

---

## 3. Como validar

Num terminal novo:

```powershell
where.exe php
where.exe composer
C:\workbench\apps\workbench\scripts\phase1\04-validate-php.ps1 -Environment -Composer
```

No PowerShell, use `where.exe`: `where` sozinho é apelido do `Where-Object` e não retorna nada.

## 4. Como desfazer

Cada `-Undo` recebe a pasta de backup da tabela 1.2 e só simula sem `-Apply`. Ordem inversa:

```powershell
cd C:\workbench\apps\workbench\scripts\phase1
.\08-archive-ts.ps1        -Undo C:\workbench\data\backup\20261029-185521-08-archive-ts -Apply
.\07-composer.ps1          -Undo C:\workbench\data\backup\20261029-172623-07-composer -Apply
.\06-junction-user-path.ps1 -Undo C:\workbench\data\backup\20261029-164601-06-user-path -Apply
.\05-system-path-ADMIN.ps1 -Undo C:\workbench\data\backup\20261029-163848-05-system-path -Apply   # elevado
.\03-apply-profile.ps1     -Undo C:\workbench\data\backup\20261029-163159-03-apply-profile -Apply
.\02-download-php-nts.ps1  -Undo C:\workbench\data\backup\20261029-155621-02-download -Apply
```

- **05 e 06:** só restauram se o PATH não mudou depois da aplicação. Se mudou, a restauração é manual, pelos `.reg`/`.json` do backup.
- **07:** como você rodou `composer self-update`, o `composer.phar` de `bin\composer` agora é o 2.11.0; o `-Undo` devolve essa versão para `C:\composer`. A 2.10.3 está em `data\composer\2026-08-27_13-34-23-2.10.3-old.phar`.
- **01:** é a referência; o `env-user.reg` e o `env-system.reg` restauram o registro inteiro por duplo clique (o de sistema pede admin).

---

## 5. Divergências e ocorrências

1. ⚠ **Versão base 8.3.36 em vez de 8.2.35** (seção 1.1).
2. ⚠ **O PATH mudou entre a investigação e o 01**, sem afetar a fase:
   - o tipo do PATH do usuário foi de `REG_EXPAND_SZ` para `REG_SZ`;
   - entraram `.cargo\bin` e as duas entradas do Yarn;
   - saiu `Roaming\npm`; foi intencional, porque o npm vem pelo nvm.
   - O 01 fotografou o estado do dia, e os scripts preservaram o tipo encontrado.
3. **Correções no validador** (commit `7fbd96c`):
   - o PHP CLI força `max_execution_time = 0` e `max_input_time = -1`, tanto em `ini_get()` quanto em `get_cfg_var()`; o 04 passou a conferir essas duas chaves direto no `php.ini` carregado (`parse_ini_file`), onde estão 36000 e 600;
   - o PHP 8.5 imprime o caminho em `php --ini` entre aspas.
4. **`C:\laragon` travado:** a pasta não renomeava, por estar em uso. Não havia processo nem serviço do Laragon rodando, e sem admin não deu para identificar quem segurava a pasta. Você reiniciou o PC e o rename funcionou.
5. **`where php` no PowerShell** não retorna nada, porque é o `Where-Object`. As instruções foram corrigidas para `where.exe` (commit `2ba9de5`).
6. **Composer 2.11.0:** você rodou `composer self-update` durante a fase. Funcionou com o `COMPOSER_HOME` novo: a versão anterior foi guardada em `data\composer`.
7. **Testes automáticos:** as funções que gravam registro e criam junção foram testadas numa chave falsa (`HKCU\Software\WorkbenchTest`, apagada no fim) e em pastas temporárias. O gerador de `php.ini` foi testado contra os templates das TS antes de rodar nas NTS. Esses testes ficaram fora do repositório; a fase 2 traz os testes definitivos em Rust.

## 6. Pendências

- ~~Cache do Composer~~ **resolvido** em 29/10:
  - Correção: a versão anterior deste relatório dizia que o cache continuava em `%LOCALAPPDATA%\Composer`, e isso estava errado. Com `COMPOSER_HOME` definido, o Composer usa `COMPOSER_HOME\cache`, então desde o 07 ele já grava em `C:\workbench\data\composer\cache` (`composer config --global cache-dir` → `C:\workbench\data\composer/cache`).
  - O cache antigo (`%LOCALAPPDATA%\Composer`, 960 MB, última gravação em 23/10) ficou órfão. Por decisão sua, foi para a **Lixeira**, e não para o novo cache. Antes conferi que nenhuma variável nem processo o usava; depois, `composer global show` continuou OK.
  - Ele fica na Lixeira até você esvaziá-la.
- **`%APPDATA%\Composer`** ficou vazia, sem ser apagada (regra de não apagar).
- **Laragon:** continua usando as versões, o `cacert.pem` e o PEAR dele, em `C:\laragon`. Nada dele foi alterado.
- **Arquivos fora do mapa do `CLAUDE.md`** (já listados na fase 0): `romhacks\`, `heidiSQL.config.txt`, `etc\certs\`, `bin\mysql-8.4.4-winx64.zip`, `bin\nginx-1.27.5.zip`. Não foram tocados.
- **Antes da fase 2:**
  - o rustup já aparece no PATH (`.cargo\bin`); falta confirmar o Build Tools com C++ (`vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64`);
  - a troca de versão pela junção (`wb php use`) é tarefa da fase 2. Por enquanto, trocar de versão exige recriar a junção à mão: o 06 recusa mexer numa `current` que já existe.
