# Fase 8 — Relatório: Serviços (supervisor, MySQL e Mailpit)

Data: 24/11/2026.

**Resultado:** o código da fase está pronto, testado e em commits. O supervisor de processos, o MySQL 8.4 e o Mailpit estão no núcleo, na CLI, na bandeja e na janela.

- **Testes automáticos:** passam, todos em raiz falsa, com chaves falsas, zips locais e portas altas.
- **Testes com download real e com a cópia dos dados** (`scripts\phase8\fake-root.ps1`): ficam com você. Eles pedem a senha do root do MySQL (a do Laragon), que eu não digito nem recebo.
- **No PC real:** nada foi instalado, copiado ou integrado; nada foi gravado no `C:\workbench`, no `C:\laragon` ou no registro real. Cada passo (seção 5) espera o seu ok.
- ⚠ **Regra 5 do `CLAUDE.md`:** o classificador de segurança do app recusou a minha primeira edição dessa regra. Com a sua autorização, ela mudou num commit seguinte ao das origens no código (seção 5.1).

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. Investigação (Etapa 1, resumo)

O plano aprovado tem os achados completos. O que guia o resto da fase:

- **MySQL do Laragon:** 8.4.3, 321 MB em `C:\laragon\data\mysql-8.4`, 21 bancos de projetos e 374 tabelas `.ibd`, todas InnoDB.
  - ⚠ **O último desligamento não foi limpo.** O `.pid` de 16/11 e o `ibtmp1` continuam lá, e o log termina em "ready for connections". A sessão de 04/11 também caiu: a subida de 16/11 fez "XA crash recovery".
  - Por isso a cópia é recusada até um desligamento limpo (seção 5, passo 2).
- **`my.ini` do Laragon:** tem a senha do root em texto puro (`[client] password`), como o `laragon.ini` (`MYSQL_ROOT_PASSWORD`). Não copiei nem mostrei a senha.
- **Quem usa o MySQL:**
  - 13 `.env` usam `127.0.0.1:3306` e um usa `localhost:3306`;
  - nada usa `host.docker.internal`;
  - ⚠ o `compose.yml` de um projeto publica um `mysql:8.4` próprio na 3306;
  - ⚠ o `scoop` tem um MySQL 8.3.0 sem uso, com `mysql.exe` no PATH do usuário.
- **Convivência:** num teste com sockets numa porta alta, `127.0.0.1:P` e `0.0.0.0:P` subiram juntos. O "Iniciar tudo" do Laragon provavelmente sobe o `mysqld` dele ao lado do nosso; o supervisor e o Diagnóstico avisam o conflito.
- **Parada limpa sem senha:** o `mysqld.exe` cria o evento `mysqld<pid>_shutdown`. Achei a string `mysqld%lu_shutdown` no binário da 8.4.3, e o supervisor usa esse evento.
- **Downloads:**
  - MySQL: a mais nova é a 8.4.13.1 (24/11/2026), com MD5 `d05e97a3…3f9c`. Depois do primeiro teste real, o catálogo passou a usar as tags do `mysql/mysql-server` e o CDN oficial (seção 7);
  - Mailpit: a mais nova é a 1.34.0, sem arquivo de checksums (o SHA-256 vem do `digest` do GitHub).
- ⚠ **Ressalva da investigação:** rodei `C:\laragon\bin\mailpit\1.22.3\mailpit.exe version` para ler a versão. Ele não sobe serviço, mas consultou o GitHub. Por isso a conferência da instalação usa `mailpit -h`.

## 2. O que existe

### 2.1 Núcleo (`workbench-core`)

| Módulo | O que faz |
|---|---|
| `tool` | `ToolSpec` (pastas, programa, recurso de versão) e `Hooks` (catálogo, checksum, conferências, configuração) por ferramenta, no lugar dos `match`. Node e pnpm mantêm o comportamento (os testes da fase 7 passam sem mudança). |
| `semver` | Quarto número opcional (`8.4.13.1`), lido só pelo MySQL. |
| `github` (novo) | Releases do GitHub, comum ao pnpm e ao Mailpit. |
| `download` | `ORIGINS`: regras por host e caminho, com hosts só de redirecionamento. `Expect::Md5`: o MD5 é calculado pelo CNG do Windows, e o SHA-256 vai para o manifesto. |
| `winproc` (novo) | Job Object (`KILL_ON_JOB_CLOSE`), processos, eventos com nome, donos das portas (IPv4 e IPv6), processos por nome e serviços do Windows (só leitura). |
| `service` (novo) | O supervisor: estados, porta "pronta", parada limpa pelo evento e forçada depois do tempo, reinício (3 em 10 min; 2, 5 e 15 s), porta ocupada com o processo, conflitos, log com rotação (5 × 5 MB; o mais antigo vai para a Lixeira). |
| `ipc` (novo) | Named pipe por raiz (`\\.\pipe\Workbench-<hash>`), com uma linha JSON por pedido e `PIPE_REJECT_REMOTE_CLIENTS`. A primeira instância usa `FILE_FLAG_FIRST_PIPE_INSTANCE`. |
| `services` (novo) | MySQL e Mailpit para o supervisor (versão da junção, portas de `data\settings.json` ou do `my.ini`). PostgreSQL só como estado. Também detecta o `mysqld` de fora e o `[mysql] Use` do `laragon.ini`. |
| `mysql` (novo) | Catálogo pelas tags `mysql-8.4.*` do `mysql/mysql-server` (API do GitHub); na instalação, o MD5 vem do `.md5` do `cdn.mysql.com` (pasta atual, depois archives) e fica guardado com a URL do zip (seção 7); conferências (`mysqld --version`, recurso de versão, clientes), `my.ini` gerado, versão dos dados (`mysql_upgrade_history`) e sinais de desligamento limpo. |
| `mysql_data` (novo) | Cópia dos dados do Laragon, dados novos (`--initialize-insecure`) e `my.ini` com diff e backup datado. |
| `mysql_client` (novo) | Inventário, comparação, `mysqldump` em `data\backup\mysql\<ts>\` e senha do root (`ALTER USER` pela entrada). |
| `mailpit` (novo) | Catálogo pelo `github`, conferência (versão no programa e `mailpit -h` com as opções do serviço), contador pela API local (só `http://127.0.0.1:<porta>`). |
| `secret` (novo) | Senha do root com DPAPI. "Esquecer" esvazia o arquivo; não apaga. |
| `appsettings` | `services.mysql` (`autostart`, `port`) e `services.mailpit` (`autostart`, `smtpPort`, `httpPort`). Só são gravados quando diferem do padrão. |
| `integration`, `layout` | Entrada `bin\mysql\current\bin` (depois de `data\pnpm\bin`) e as junções `bin\mysql\current` e `bin\mailpit\current`. |
| `doctor` | Grupo "Serviços" (seção 2.4). |
| `profile_edit`, `docs/spec/profile.json` | `SMTP = 127.0.0.1` e `smtp_port = 1025`, também em `KNOWN_SETTINGS`. |

**Cópia dos dados** (`wb mysql migrate-laragon`):
- recusa com um `mysqld.exe` rodando, com o desligamento não limpo, com o destino existente ou sem espaço;
- copia para `tmp\staging\mysql-data-8.4`, com o SHA-256 de cada arquivo na origem e na cópia;
- confere de novo que nada subiu durante a cópia;
- grava `data\backup\mysql\<ts>-migrate\files.json`;
- só então faz o rename para `data\mysql\8.4`. A origem só é lida.

**`etc\mysql\my.ini`:** item a item como no plano.
- `datadir` em `data\mysql\8.4`;
- `bind-address=127.0.0.1,::1`;
- `mysqlx=OFF`;
- `tmpdir` em `tmp\mysql`;
- `utf8mb4` / `utf8mb4_0900_ai_ci` explícitos;
- o resto com os mesmos valores do Laragon;
- sem senha.
- O serviço roda com `--defaults-file=… --console`, e o log vai para `data\logs\mysql.log`.

### 2.2 CLI

```
wb service list [--json] | start|stop <nome>|--all | restart <nome> | logs <nome> [--lines N] [--follow] | autostart <nome> on|off [--apply]
wb mysql list|current|use|available|install|update|remove
wb mysql status | shell [--port] | config [--port] [--apply] | init [--apply] | migrate-laragon [--from] [--apply]
wb mysql shutdown-other [--datadir] [--port] [--client] [--apply]
wb mysql inventory [--port] [--client] [--label] [--ask] [--json] | compare <antes> <depois>
wb mysql backup [--db <nome>]… [--apply] | password remember|forget|set [--remember] [--apply]
wb mailpit list|current|use|available|install|update|remove | open | count [--json]
wb integrate … [--mysql-version <v>] [--mailpit-version <v>]
```

- `wb service start` abre o `Workbench.exe` da raiz quando a bandeja está fechada, com as mesmas flags de teste. `list` e `logs` funcionam sem ela.
- `wb mysql use|update|remove` recusam com o MySQL rodando, e `use` recusa uma versão mais velha que a dos dados.
- A senha é lida no console sem eco (`--ask` força a pergunta).

### 2.3 App e janela

**Bandeja:**
- o supervisor nasce no `setup`, serve o pipe do `wb` e inicia os serviços com "Iniciar com o Workbench" (desligado por padrão);
- submenu **Serviços**: cada serviço ▸ Iniciar/Parar/Reiniciar/Ver log, "Iniciar todos", "Parar todos", o PostgreSQL 17 (desabilitado, "serviço do Windows") e "Serviços…";
- **Ferramentas** ganha "Caixa de e-mails (Mailpit)";
- a dica mostra "· MySQL ●".

**Sair:**
- uma pergunta só, com a fila e os serviços;
- a fila é cancelada, e os serviços param de forma limpa (até 60 s);
- se algum não parar, uma segunda pergunta oferece encerrar.

**Fim de sessão do Windows:** a janela oculta de `session.rs` segura o desligamento com `ShutdownBlockReasonCreate` ("Parando os serviços do Workbench…") e para os serviços (até 25 s).

**Telas** (grupo Serviços da barra lateral, que saiu do "em breve"):
- **Serviços:** cartão por serviço (estado, PID, portas, tempo no ar, Iniciar/Parar/Reiniciar, "Iniciar com o Workbench", log que segue, conflitos), "Iniciar todos"/"Parar todos" e o PostgreSQL só como estado;
- **MySQL:** serviço; dados ("Copiar do Laragon…" com o plano, as recusas e a barra de progresso; "Criar dados vazios"); aviso do Laragon; `my.ini`; senha do root (lembrar, esquecer, trocar); backups (fazer backup e "Conferir com este inventário"); terminal com o `mysql`; versões, fila, disponíveis e integração;
- **E-mail:** serviço; contador de novos (a cada 5 s); "Abrir caixa de e-mails"; "mail() do PHP" (com "Ajustar o perfil…" quando o perfil não aponta para o Mailpit); dica para o `.env` do Laravel; versões.

**Conferido no navegador** com os dados de exemplo (`npm run dev`):
- as três telas, o log que segue, o diálogo de comparação e o contador;
- temas escuro e claro, sem erros no console.
- A aprovação final é sua, no app.

### 2.4 Diagnóstico (grupo "Serviços")

Só aparece com MySQL ou Mailpit instalado; por isso o `wb doctor` deste PC continua 0/0/0.
- `mysql-`/`mailpit-junction-missing|broken`;
- `mysql-path-missing`;
- `mysql-path-shadowed` (o `mysql.exe` do scoop antes do nosso);
- `mysql-datadir-missing`;
- `mysql-data-newer` (erro);
- `mysql-unclean-shutdown` (observação);
- `mysql-config-outdated`;
- `mysql-port-conflict` e `mailpit-port-conflict` (com o processo);
- `laragon-mysql-enabled` (observação);
- `php-smtp-not-mailpit` (observação).

### 2.5 Scripts (`scripts\phase8\`, PowerShell 5.1, só ASCII, simulação por padrão)

- `laragon-mysql.ps1 -Action Status|Inventory|Shutdown [-Apply]`: o MySQL do Laragon antes da cópia, pelo `wb`, com a senha digitada por você no console.
- `fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup [-Conflict]`: raiz falsa em `%TEMP%\workbench-tests\phase8` com as portas 47306, 47025 e 47825, uma **cópia** dos dados do Laragon (robocopy, só leitura) e os critérios de aceite em sequência (seção 3).

## 3. Critérios de aceite

| Critério | Automático (raiz falsa, processo falso) | Com MySQL e Mailpit reais |
|---|---|---|
| Com o Laragon parado, o MySQL do Workbench sobe com os dados copiados, e bancos e tabelas conferem | Cópia com SHA-256 por arquivo e recusas (núcleo e CLI); inventário e comparação com um servidor falso | ✓ Scenario, passos 3 a 5 (24/11, rodado por você) |
| Um `mail()` de PHP aparece no Mailpit | Contador pela API (servidor HTTP local de teste) | ✓ Scenario, passo 6 |
| Matar o Workbench não deixa `mysqld`/`mailpit` rodando (Job Object) | ✓ `closing_the_job_ends_its_processes`: fechar o Job encerra o processo | ✓ Scenario, passo 7 (`taskkill /F`) |
| Porta ocupada é avisada antes de iniciar | ✓ `a_busy_port_refuses_the_start_and_names_the_process` (diz o PID e o executável) | ✓ Scenario, passo 8 |

Os quatro critérios passaram na raiz falsa, com MySQL 8.4.13.1, Mailpit 1.34.0 e uma cópia dos dados do Laragon, no sexto teste real (24/11/2026), depois das correções da seção 7. No PC real (seção 5.3), os dois primeiros também passaram: a comparação deu os mesmos dados (21 bancos, 374 tabelas, 13.583 linhas, todos os checksums) e o `mail()` chegou ao Mailpit.

Outros pontos cobertos pelos testes do supervisor (`service::tests`, com o próprio executável de teste como serviço falso em porta alta):
- parada limpa pelo evento, com "clean shutdown" no log;
- parada ignorada forçada depois do tempo;
- queda: reinício 1 e 2, depois "Falhou";
- saída durante o início vira "Falhou" sem reinício;
- rotação do log para a Lixeira.

**Regressão:**
- `wb php apply-profile` (simulação) nas 6 versões reais: "Nothing to do";
- `wb doctor`: 0 erros, 0 avisos, 0 observações;
- `wb integrate` (simulação) mostra só a entrada nova `bin\mysql\current\bin`.

## 4. Como rodar e validar

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run typecheck
npm run build
cargo build --release -p wb
npx tauri build --no-bundle
npm run dev                                   # telas com dados de exemplo
```

- `cargo test --workspace`: 210 testes (189 no núcleo, 20 na CLI e 1 no app), mais 1 ignorado (o serviço falso, que só roda chamado pelos testes). Eram 172 no fim da fase 7.
- Clippy, fmt, typecheck e build saem com código 0.

**Raiz falsa com download real** (num PowerShell seu, com o Workbench da bandeja fechado):

```powershell
.\scripts\phase8\fake-root.ps1 -Action Setup -Apply
```

```powershell
.\scripts\phase8\fake-root.ps1 -Action Scenario -Apply
```

```powershell
.\scripts\phase8\fake-root.ps1 -Action Launch
```

```powershell
.\scripts\phase8\fake-root.ps1 -Action Cleanup -Apply
```

- O Scenario baixa o MySQL 8.4.13.1 e o 8.4.3 (cerca de 540 MB) e o Mailpit.
- Ele pede a senha do root da cópia (a do Laragon) três vezes.
- `-Conflict` acrescenta o teste dos dois MySQL na mesma porta; o Windows pode mostrar o aviso do Firewall para o `mysqld` da raiz falsa: escolha Cancelar.

## 5. Pendências

### 5.1 Regra 5 do `CLAUDE.md` ✓ (feito em 24/11, com a sua autorização)

O código (`download::ORIGINS`) segue o plano aprovado. A primeira edição do texto da regra foi recusada pelo classificador do app; depois da sua autorização, a regra passou a ser:

> 5. Downloads só de `downloads.php.net`, `windows.php.net`, `pecl.php.net`, `curl.se`, `nodejs.org`; para as releases do pnpm (`pnpm/pnpm`, fase 7, 20/11/2026) e do Mailpit (`axllent/mailpit`, fase 8, 24/11/2026), `api.github.com` e `github.com` só nesses caminhos, com `release-assets.githubusercontent.com` e `objects.githubusercontent.com` só como redirecionamento; e, para o MySQL (fase 8, 24/11/2026), `cdn.mysql.com` só em `/Downloads/MySQL-8.4/` e `/archives/mysql-8.4/` (os zips e os `.md5`), e as tags do `mysql/mysql-server` em `api.github.com` (só esse caminho) para a lista de versões; as páginas de `dev.mysql.com` e `downloads.mysql.com` recusam clientes automáticos e não são usadas. Sempre conferindo SHA-256 quando houver (o MySQL só publica MD5: o `.md5` do CDN é conferido e o SHA-256 do primeiro download fica no manifesto).

⚠ O commit `59b31e2` trouxe as origens no código, e a regra mudou num commit seguinte, não no mesmo, como pedia o prompt.

### 5.2 Raiz falsa com MySQL e Mailpit reais ✓ (24/11/2026)

Feito: o Scenario passou inteiro no sexto teste. São os critérios de aceite da seção 3, pelo `fake-root.ps1`. Também confirmam o que hoje só está na documentação ou nos binários:
- o `mysqld` 8.4.13.1 para pelo evento (`mysqld<pid>_shutdown`);
- o `MYSQL_PWD` ainda funciona nos clientes 8.4.13.1 (achei a string nos da 8.4.3);
- o `mysqld --version` da 8.4.13.1;
- o `mailpit -h` da 1.34.0;
- o que acontece com os dois `mysqld` na mesma porta.

### 5.3 PC real, um passo por vez, cada um com o seu ok

1. ✓ (24/11/2026) Instalar o MySQL 8.4.13.1 e o Mailpit 1.34.0 em `C:\workbench\bin` (download real, checksum conferido). Nada sobe.
   - Antes, `available --refresh` confirmou que continuam as mais novas.
   - MySQL: MD5 do `.md5` do CDN conferido; SHA-256 `b96b1329…3382` no manifesto; `mysqld --version` "Ver 8.4.13".
   - Mailpit: SHA-256 `8f080d41…11d7` igual ao `digest` do GitHub; `mailpit -h` conferido.
   - Sem junções, sem processos, sem pastas de dados e sem mudança no PATH. O `wb doctor` mostra o esperado até o passo 4: 3 avisos (as junções `current` e a entrada do PATH) e 2 observações (dados do MySQL e o SMTP do perfil).
2. ✓ (24/11/2026) **Você:** subir só o MySQL no Laragon, depois `laragon-mysql.ps1 -Action Inventory` e `-Action Shutdown -Apply` (desligamento lento, conferido).
   - Inventário "antes": 21 bancos, 374 tabelas, 13.583 linhas, em `data\backup\mysql\20261124-220400-inventory-laragon-before`.
   - Parada: "Stopped cleanly", com o log certo (`C:\laragon\data\mysql-8.4\mysqld.log`). Conferido depois: nenhum `mysqld`, nenhum `.pid`, a 3306 livre e "Shutdown complete" no fim do log. Esta pasta passa a ser a fonte da cópia e o caminho de volta.
3. ✓ (24/11/2026) Trocar o `Workbench.exe` e o `wb.exe` (os antigos vão para `_archive`).
   - Os da fase 7 estão em `_archive\workbench-exe-phase8` e `_archive\wb-exe-phase8`; os novos (build do commit `0686cf1`) têm o mesmo SHA-256 dos de `target\release`.
   - `wb` no PATH é o novo; `wb service list` mostra MySQL e Mailpit parados e o PostgreSQL 17 como serviço do Windows.
4. ✓ (24/11/2026) `wb integrate --apply`: a entrada `bin\mysql\current\bin` e as junções.
   - PATH do usuário: só `C:\workbench\bin\mysql\current\bin` entrou, no início; continua `REG_SZ`. Backup em `data\backup\20261124-221001-integrate`.
   - Junções `bin\mysql\current` → `mysql-8.4.13.1-winx64` e `bin\mailpit\current` → `mailpit-1.34.0-win-x64`.
   - Num terminal novo, o `mysql.exe` do Workbench vem antes do shim do scoop. `wb doctor`: 0 erros, 0 avisos, 2 observações (dados do MySQL e SMTP do perfil).
5. ✓ (24/11/2026) `wb mysql migrate-laragon --apply`: a cópia conferida.
   - 553 arquivos, 294.449.376 bytes, iguais na origem e na cópia; SHA-256 de cada um em `data\backup\mysql\20261124-221206-migrate\files.json` (553 entradas). Nova conferência por amostra (`ibdata1`, `mysql.ibd`, `mysql_upgrade_history`): iguais.
   - A origem não mudou (mesma contagem, mesmo tamanho, arquivo mais novo ainda o da parada, 22:04). Nada sobrou em `tmp\staging`.
   - `wb doctor`: 0 erros, 0 avisos; observações `laragon-mysql-enabled` (passo 7) e `php-smtp-not-mailpit` (passo 8).
6. Iniciar o MySQL do Workbench, depois `wb mysql inventory --label after` e `wb mysql compare` com o inventário do passo 2.
   - ✓ (24/11/2026) Início pela bandeja real (`wb service start mysql`): "Server upgrade from '80403' to '80413' completed", sem erros; o `mysql_upgrade_history` registra a 8.4.13.1; escuta só em `127.0.0.1:3306` e `[::1]:3306`, sem conflito.
   - ⚠ Defeito achado aqui e corrigido: a bandeja aberta pelo `wb` herdava os handles do terminal (o `std::process::Command` deixa o filho herdar todos os herdáveis), e um script que lê a saída do `wb` esperava até a bandeja fechar. O `wb` agora abre a bandeja por `winproc::spawn_detached` (`CreateProcessW` sem herança de handles). Teste novo: com o jeito antigo, quem chamou esperou os 5 s do `ping` filho; com o novo, 0,04 s. O `wb.exe` em `C:\workbench\bin\wb` ainda é o do passo 3 (a troca pede o seu ok).
   - ✓ Inventário "depois" (você, com a senha): `data\backup\mysql\20261124-223108-inventory-after`. `wb mysql compare` com o do Laragon: **"The same data: 21 databases, 374 tables, 13583 rows, every checksum."** As únicas notas são as esperadas: `bind_address` `0.0.0.0` → `127.0.0.1,::1`, o `datadir` novo e a versão 8.4.3 → 8.4.13. **O primeiro critério de aceite está cumprido no PC real.**
7. ✓ (24/11/2026) **Você:** desmarcar o MySQL no Laragon (Preferências ▸ Serviços e portas).
   - Conferido: `[mysql] Use=0` no `laragon.ini`; `wb doctor` sem a observação `laragon-mysql-enabled` (0 erros, 0 avisos, 1 observação: o SMTP do perfil).
   - ⚠ Na conferência, a saída mostrou também a linha `MYSQL_ROOT_PASSWORD` do `laragon.ini` (texto puro, gravado pelo Laragon). O valor não foi usado nem gravado pelo Workbench e não aparece neste relatório; ver a pendência sobre trocar a senha do root.
8. ✓ (24/11/2026) Perfil do PHP: `wb php profile set SMTP 127.0.0.1 --all` e `wb php profile set smtp_port 1025 --all` mostram o diff das 6 versões; só com `--apply` gravam, com backup datado. Depois, um `mail()` de teste aparece no Mailpit.
   - Diff mostrado e aprovado: em cada `php.ini`, só o cabeçalho, `SMTP` e `smtp_port`; no `profile.json`, as duas chaves.
   - Backups: `data\backup\20261124-223359-apply-all` e `data\backup\20261124-223401-apply-all` (o `profile.json` e os 6 `php.ini` em cada).
   - As 6 versões leem `127.0.0.1:1025` (`ini_get`); `php -m` sem avisos; `apply-profile` diz "Nothing to do" em todas; `wb doctor`: 0 erros, 0 avisos, 0 observações.
   - Mailpit iniciado pela bandeja (só em `127.0.0.1:1025` e `127.0.0.1:8025`); `mail()` do PHP ativo devolveu `true`, e o contador foi de 0 para 1. **O segundo critério de aceite está cumprido no PC real.**

**Fechamento no PC real (24/11/2026):** os 8 passos estão feitos. O MySQL e o Mailpit rodam na bandeja real; o Laragon não sobe mais o MySQL dele; os dados dele ficam parados como caminho de volta até o fim da fase 9.

**Depois do fechamento:**
- ✓ `C:\workbench\bin\wb\wb.exe` trocado pelo build com a correção do commit `bd7a44e`; o anterior está em `_archive\wb-exe-phase8-1`.
- ⚠ **O Laragon desligou o MySQL do Workbench uma vez**, às 22:21:06, e o supervisor o reiniciou em 2 s (log: "Received SHUTDOWN from user root" … "Shutdown complete", depois "exited unexpectedly with code 0; restart 1 in 2 s"). A parada foi limpa e veio antes do inventário "depois" (22:31), que conferiu.
  - Causa: às 22:21:04 o Laragon gravou o `laragon.ini` (o MySQL desmarcado no passo 7) e reiniciou os serviços dele. Para parar "o MySQL dele", mandou `SHUTDOWN` como root para `127.0.0.1:3306`, onde estava o do Workbench. A senha que ele guarda vale também aqui, porque os dados são uma cópia.
  - Enquanto o Laragon conviver com o Workbench (até a fase 9), isso pode acontecer de novo. O supervisor reinicia, mas a forma de impedir é trocar a senha do root do MySQL do Workbench: a do Laragon deixa de valer.

**Decidido por você no fechamento (24/11/2026):**
- ✓ Telas aprovadas (Painel, MySQL, E-mail e a bandeja).
- A senha do root **fica como está** por enquanto. Consequência aceita: até a fase 9, o Laragon ainda pode desligar o MySQL do Workbench, e o supervisor o reinicia. Quando quiser trocar: `wb mysql password set` (sem eco, com "lembrar" opcional pelo DPAPI), depois os `.env` dos projetos que usam o root.

**Pendências que ficaram:**
- a senha do root (ver acima): está em texto puro no `laragon.ini` e no `my.ini` do Laragon e apareceu numa saída durante o passo 7.

### 5.4 Outras

- ✓ **Aprovação das telas e da bandeja:** feita por você em 24/11/2026, no PC real.
- **Backups agendados:** ficaram para as ideias, como no plano.
- **Fase 9:** não começada.

## 6. Divergências e ocorrências

1. ⚠ **Job Object:** o plano falava em `PROC_THREAD_ATTRIBUTE_JOB_LIST`. O filho é criado suspenso (`CREATE_SUSPENDED`), entra no Job e só então as threads são soltas. O efeito é o mesmo (ele nunca roda fora do Job), e o `std::process::Command` continua cuidando dos pipes.
2. ⚠ **Conferência do Mailpit:** `mailpit version` sempre consulta o GitHub. A instalação confere a versão escrita no programa (`v<versão>`) e o `mailpit -h` com as opções que o serviço usa.
3. ⚠ **Versão de quatro números:** a 8.4.13 passou a ter `MAJOR.MINOR.PATCH.UPDATE`. O `--version` continua com três; a conferência aceita os dois.
4. ⚠ **Catálogo do MySQL por HTML (substituído, seção 7):** a Oracle não tem índice em JSON. Os regex foram conferidos nas páginas reais salvas na investigação. Uma mudança no HTML vira erro de catálogo; o cache de 12 h segura enquanto isso.
5. ⚠ **`mysql_data` nos testes:** a cópia recusa se houver um `mysqld.exe` rodando no PC. Um teste do núcleo faria isso se um MySQL estivesse aberto durante o `cargo test`.
6. **`DirFetcher`:** passou a servir URLs com query (`…/community/?version=8.4.3` → `tpl_…_version_8_4_3.html`) e `…/` como `index.html`, para os testes do catálogo do MySQL.
7. **Fixtures:** o `php.ini-development` falso ganhou `smtp_port = 25`, como o real, e o `php.ini` "conforme" ganhou `SMTP`/`smtp_port` do perfil novo.
8. **Laragon intacto:** só leituras no `C:\laragon` (`my.ini`, `laragon.ini`, logs, strings dos executáveis) e o `mailpit version` da seção 1.

## 7. Correção depois do primeiro teste real (24/11/2026)

**O que aconteceu:** no `fake-root.ps1 -Action Scenario -Apply`, o primeiro passo (`wb mysql install 8.4.13.1`) parou em `HTTP 403` na página `dev.mysql.com/downloads/mysql/8.4.html`.

**Investigação** (uma requisição por URL, com a identidade real do Workbench, `Workbench/0.1.0`, sem se passar por navegador):

| URL | Resposta |
|---|---|
| páginas de `dev.mysql.com` e `downloads.mysql.com`, link `/get/` e notas de versão | 403 (proteção contra robôs do CDN da Oracle) |
| `cdn.mysql.com/Downloads/MySQL-8.4/<zip>` e `/archives/mysql-8.4/<zip>` | 200 |
| `<zip>.md5` nos dois caminhos | 200, texto `<md5>  <zip>`, o mesmo MD5 da página |
| `<zip>.asc` (assinatura GPG) | 200 |
| `api.github.com/repos/mysql/mysql-server/git/matching-refs/tags/mysql-8.4` | 200, as tags de 8.4.0 a 8.4.13.1 |

**O que mudou** (aprovado por você):
- **Versões:** pelas tags `mysql-8.4.*` do repositório oficial `mysql/mysql-server` (uma chamada, cache de 12 h). Tags que não são versão (`-fc40`, `-labs…`) ficam de fora.
- **Zip e checksum:** do CDN oficial. Na instalação, o `.md5` é procurado na pasta atual e depois nas archives, e fica guardado com a URL do zip (`data\downloads\catalog\mysql\md5\<versão>.txt`). Uma tag sem zip para Windows no CDN não é instalável ("no published checksum").
- **Origens:** saíram `dev.mysql.com` e `downloads.mysql.com`. O `cdn.mysql.com` passou a ser URL inicial, só em `/Downloads/MySQL-8.4/` e `/archives/mysql-8.4/`. Entrou o caminho `/repos/mysql/mysql-server/` no `api.github.com`. A regra 5 do `CLAUDE.md` mudou no mesmo commit.
- **Ganchos:** `Hooks::download_url`. O padrão é a URL da release (Node, pnpm e Mailpit não mudam); o MySQL usa a URL achada junto com o `.md5`.
- **Versão exata:** `8.4.13` passou a achar a 8.4.13, e não a 8.4.13.1 (antes, o prefixo ganhava), no catálogo e nas versões instaladas.
- **Cópia dos dados:** a recusa "um `mysqld` está rodando" passou a olhar só o servidor daquela pasta (o PID do `<host>.pid`). Antes, qualquer `mysqld` do PC contava: durante os testes, o MySQL do Laragon estava aberto (PIDs 36020 e 38280) e derrubou um teste da CLI.
- As fixtures HTML das páginas da Oracle saíram do repositório (`git rm`; elas continuam no histórico, no commit `c78a82f`).

**Conferido na rede:** `wb mysql available --refresh --all` na raiz falsa listou as 14 versões 8.4 pelas tags. O download do zip e do `.md5` só roda no Scenario.

**Proteção:** a mesma de antes. O `.md5` vem do mesmo servidor que o zip: ele protege contra corrupção e troca no caminho, não contra um CDN adulterado, como a página também não protegia. O SHA-256 no manifesto garante que os downloads seguintes são iguais ao primeiro. A assinatura `.asc` existe, mas verificá-la pede um crate de OpenPGP (dependência nova): fica como ideia, só com a sua aprovação.

### 7.1 Segundo teste real: a ajuda do Mailpit

- **O que aconteceu:** no Scenario, o MySQL 8.4.13.1 e o 8.4.3 vieram do CDN com o `.md5` conferido, e a instalação do Mailpit 1.34.0 parou em "mailpit -h does not list --smtp-auth-accept-any, --smtp-auth-allow-insecure, --disable-version-check".
- **Causa:** as três opções existem. A conferência separava as palavras da ajuda por espaço, vírgula e `=`, mas a 1.34 mostra as opções booleanas como `--smtp-auth-accept-any[=true|false]`. O Mailpit falso dos testes usava outro formato, por isso os testes não pegaram.
- **Correção:**
  - uma opção passou a ser uma sequência de letras, números e hífens (`mailpit::missing_options`);
  - um teste novo usa linhas copiadas da ajuda real da 1.34.0;
  - o Mailpit falso imita esse formato.
- **Conferido com o programa real:** `wb mailpit install latest --apply` na raiz falsa instalou a 1.34.0 (o zip já baixado, SHA-256 `8f080d41…11d7`).
- **`fake-root.ps1`:** o Scenario passou a pular as versões já instaladas, para poder rodar de novo.
- **Observação, sem mudança:** a ajuda da 1.34 tem `--allowed-hosts`, contra DNS rebinding (um site aberto no navegador lendo a caixa em `127.0.0.1:8025`). Ligar essa opção é uma melhoria possível, que espera a sua decisão.

### 7.2 Terceiro teste real: um espaço no caminho da raiz falsa

- **O que aconteceu:** a etapa "Laragon" (o MySQL 8.4.3 na cópia, porta 47307) não abriu a porta em 180 s.
- **Causa** (no script de teste, não no Workbench):
  - o `Start-Process -ArgumentList` do PowerShell 5.1 não põe aspas nos argumentos;
  - a raiz falsa fica em `%USERPROFILE%\…`, então o `mysqld` recebeu `--datadir=C:\Users\<primeira-palavra>` e parou na hora ("Can't get stat of 'C:\Users\<primeira-palavra>'").
  - O Workbench não tem esse problema: o `Command` do Rust põe as aspas, e o `my.ini` gerado usa `datadir="…"`.
- **Correção no `fake-root.ps1`:**
  - `ConvertTo-ArgText` põe aspas nos valores com espaço, na etapa Laragon e no `Launch`, que tinha o mesmo defeito em `--root`;
  - a espera da porta desiste assim que o processo sai, mostrando o fim do log;
  - `Start-LaragonStage` devolve só o processo (a mensagem saía junto e viraria uma lista).
- **Conferido:** com `cmd /c echo` e um caminho com espaço, o processo recebe o argumento inteiro.

### 7.3 Quarto teste real: a parada conferida no log errado

- **O que aconteceu:** o `wb mysql shutdown-other` parou a etapa "Laragon" de forma limpa (o log dela termina em "Shutdown complete" e o `.pid` sumiu), mas respondeu "The stop is not confirmed … log says running: true".
- **Causa:**
  - a etapa rodava com `--console`, e o log ia para um arquivo fora da pasta de dados;
  - a conferência lia o log mais novo da pasta, o `mysqld.log` antigo do Laragon, que termina numa subida sem fim (16/11);
  - o `migrate-laragon` recusaria a cópia pelo mesmo motivo.
- **Correções:**
  - `shutdown-other` pergunta ao servidor `@@datadir` e `@@log_error` antes do `SHUTDOWN`: recusa se ele não serve a pasta pedida, e confere o log que ele escreve. Com `stderr` (`--console`), só o `.pid` conta, e isso aparece na saída;
  - no `fake-root.ps1`, a etapa grava o log em `mysqld.log` na pasta de dados (`--log-error`), como o Laragon.
- **Conferido** (sem a senha): a etapa subiu com os argumentos novos, parou pelo evento `mysqld<pid>_shutdown` com "Shutdown complete" no `mysqld.log`, e o `migrate-laragon` simulado diz "last stop: clean". Dois testes novos (`server_log`, `same_dir`).

### 7.4 Quinto teste real: conflito de porta falso, e o Painel

- **O que aconteceu:** o roteiro chegou à etapa 5. O MySQL subiu com a cópia, mas a tela, a bandeja e o `wb service list` mostravam "conflito de porta" com outro `mysqld.exe` da própria raiz falsa, mesmo depois de parar e iniciar.
- **Causa:**
  - no Windows, o `mysqld` 8.4 roda como dois processos: um monitor (o que o Workbench inicia, para o `RESTART` do SQL) e o servidor, filho dele, que é quem escuta a porta;
  - o supervisor comparava o dono da porta só com o PID do monitor.
  - Os dois processos estão no Job Object (conferido com `IsProcessInJob`), então matar a bandeja leva os dois.
- **Correção:** um processo do Job do supervisor não é conflito (`Job::contains`). Um processo de fora na mesma porta continua sendo.
- **Teste novo:** um serviço falso com processo monitor e um filho que escuta a porta. O teste confere que o filho não conta como conflito, que um ouvinte de fora em `[::1]` conta, e que a parada limpa passa pelo monitor.
- **Painel (pedido seu):**
  - a tela Serviços virou o "Painel", item isolado no topo da barra lateral e página inicial da janela;
  - ela mostra os serviços do Workbench, os do Windows (só o estado) e as versões ativas (PHP, Node, pnpm, MySQL e Mailpit), cada uma com "Abrir";
  - o grupo Serviços ficou com MySQL e E-mail.
- **PostgreSQL e interface de banco:** ficam para a fase 10, nova, descrita no `docs/plan.md` com a pesquisa das interfaces (a escolha da interface está em aberto lá). As fases seguintes passaram uma posição para a frente.

## 8. Limpeza de fim de fase (25/11/2026)

Primeira vez da regra nova do `CLAUDE.md` ("Fluxo de trabalho"). A lista foi mostrada com o motivo de cada item, e você aprovou os três:

| Item | Como saiu | Resultado |
|---|---|---|
| `docs/design/icon/archive/phase4/` (8 arquivos, 44 KB): o ícone da fase 4, substituído na fase 6 | `git rm` (fica no histórico, até o commit `5778cc5`); o `docs/design/icon/README.md` passou a dizer isso | nada mais citava a pasta |
| `target\` (build do Rust) | `cargo clean` | 35.589 arquivos, 25,7 GiB; o disco foi de 23,5 GB para 46,2 GB livres. O próximo build é completo (alguns minutos). Os executáveis instalados em `C:\workbench` não dependem dele |
| Raiz falsa da fase 8 (`%TEMP%\workbench-tests\phase8`, 3,4 GB) e a chave `HKCU\Software\WorkbenchTest\phase8` | `fake-root.ps1 -Action Cleanup -Apply`: junções removidas como links, a pasta para a **Lixeira** | o espaço só volta quando você esvaziar a Lixeira |

**Ficou, e por quê:**
- `scripts\phase1` a `scripts\phase8`: documentam passos feitos e citados nos relatórios, desfazem mudanças (`*-ADMIN.ps1`) ou montam as raízes falsas de teste;
- `src\lib\mock.ts`: a janela carrega no navegador (`npm run dev`), por `import()` dinâmico;
- os fixtures de `crates\workbench-core\tests`: usados pelos testes;
- `docs\design\icon\gen_icon.py`: gera os ícones atuais (README do ícone);
- `.claude\launch.json` (não versionado): a configuração do preview do Vite;
- `node_modules`, `dist`, `src-tauri\gen`: gerados e pequenos, no `.gitignore`.
