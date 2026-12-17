# Fase 9 — Relatório: Web (Nginx, PHP-CGI, sites e HTTPS)

Data: 25/11/2026 (código) e 26/11/2026 (PC real, critérios de aceite e limpeza).

**Resultado: fase concluída.** O Workbench serve os 24 sites em `C:\workbench\www`, cada um com o PHP escolhido e HTTPS sem aviso no Chrome e no Edge. O Laragon está desligado, em `C:\workbench\_archive\laragon`.

- **O que a fase trouxe:**
  - o Nginx como ferramenta;
  - os sites, com o favicon de cada um na tela;
  - a configuração gerada e testada com `nginx -t`;
  - os grupos de PHP-CGI no supervisor;
  - o HTTPS local com a CA própria;
  - o Diagnóstico, a CLI, a janela, a bandeja e os três scripts.
- **Testes automáticos:** passam, todos em raiz falsa, com chaves falsas, zips locais, portas altas, um `hosts` falso e um repositório de certificados em memória. O teste com download real (`fake-root.ps1 -Action Scenario -Apply`) passou com você.
- **No PC real:** os 11 passos da seção 5 foram feitos um por um, com o seu ok, e os critérios de aceite passaram (seção 3 e passo 9).
- **Ajustes depois dos critérios** (seção 6, itens 11 a 13): desempenho do Nginx e do PHP, o `.git` bloqueado, e a fase 10 nova, "Domínios e confiança".
- **Limpeza de fim de fase:** seção 7.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. Investigação (Etapa 1, resumo)

O plano aprovado tem os achados completos. O que guia o resto:

- **Laragon:** estava parado. Nginx 1.27.4 com 24 sites `auto.<nome>.test.conf` (todos iguais ao modelo, com SSL) e um manual (`127.0.0.1:8000`, para o emulador Android). Um PHP só, a 8.4.27, para todos os sites. Um certificado autoassinado para todos os nomes, no Root da **máquina**.
- **`hosts`:** 24 linhas `#laragon magic!`, sem bloco. ⚠ O Laragon deu `BUILTIN\Usuários:(F)` explícito ao arquivo.
- **O que o Laragon faz sozinho** (pelas strings do `laragon.exe`):
  - ao abrir, sobe o Nginx dele e regrava o `hosts`;
  - ao parar, manda `mysqladmin shutdown` para a 3306 e roda `taskkill /f /im mysqld.exe`.
  - Por isso ele fica fechado a partir da troca das portas.
- ⚠ **PHP-CGI:** o `PHP_FCGI_CHILDREN` **funciona no Windows** desde o PHP 7.1 (o prompt supunha que não). Um pai cuida dos filhos e da reciclagem, então o supervisor não conta reciclagem como queda.
- **`*.localhost`:** resolve no Chrome, no Edge e no curl, mas não no PHP, no Node nem no Windows deste PC. Por isso o `.test` pelo `hosts`.
- **Decisões** (seção "Decidido em 25/11/2026" da fase 9 no `docs/plan.md`):
  - Nginx estável;
  - SHA-256 do primeiro download + tamanho da listagem;
  - `.test` pelo `hosts` com script elevado e a permissão restaurada no fim;
  - `rcgen`;
  - as duas raízes, depois mover os projetos;
  - sem Apache;
  - `C:\laragon` para o `_archive`;
  - Chrome e Edge no critério, no lugar do Firefox.

## 2. O que existe

### 2.1 Núcleo (`workbench-core`)

| Módulo | O que faz |
|---|---|
| `nginx` (novo) | Catálogo pelo autoindex de `nginx.org/download/` (estável = minor par, mainline = ímpar; `latest` é a estável mais nova). `Expect::Tofu`, tamanho conferido com o da listagem, `nginx -v` (no stderr). Pastas `bin\nginx\nginx-<v>`. |
| `tool` | `Tool::Nginx`. Linhas por `major.minor` (`ToolSpec::minor_lines`): o `update` fica na 1.30. `Channel::Stable` e `Channel::Mainline`. |
| `download` | `ORIGINS`: `nginx.org` só em `/download/`. |
| `sites` (novo) | `etc\sites.json`: raízes, ajustes, sites manuais, `hidden`. Automáticos com `public\` detectado. PHP `active` ou `x.y`. Só domínios `.test`/`.localhost`. Problemas por site. `import_laragon`. |
| `nginxconf` (novo) | Os textos gerados (`nginx.conf`, `php.conf`, `sites\<site>.conf`, a página 404), sempre em loopback e com TLS 1.2/1.3. `check_extra` das regras suas. Plano com diff. `nginx -t` em `tmp\nginx\next`. Aplicação por rename, com o `etc\nginx` anterior em `data\backup`. `etc\hosts.workbench`. |
| `web` (novo) | `change_sites` (planejar, `nginx -t`, só então gravar), `start`/`stop`/`reconcile` do conjunto, `apply_and_reload`, ganchos do PHP (`group_of_build`, `php_remove_blocker`, `restart_groups_of`) e `check_site` (GET só em `127.0.0.1`, HTTPS contra a CA do Workbench, PHP do `X-Powered-By`). |
| `ssl` (novo) | CA com *name constraints* (`.test`, `.localhost`, `localhost`) e chave no DPAPI. Certificados por site e `_default` (localhost). Renovação: falta, vencendo em menos de 30 dias, nomes faltando ou outra CA. A CA de outro PC é reconhecida. `Trust` (Root do usuário ou memória). |
| `service` | Chaves dinâmicas (um serviço rodando continua na lista até parar). A árvore de processos é encerrada (`end_tree`: os workers do Nginx, os filhos do `php-cgi`). `signal` (eventos com nome). |
| `services` | `nginx` (`-p tmp\nginx\ -c etc\nginx\nginx.conf -e …`; para por `Global\ngx_quit_<pid>`) e os grupos `php-<x.y>`. O `prepare` do Nginx faz os certificados, aplica a configuração (com `nginx -t`) e põe de lado os logs grandes. |
| `appsettings` | `web` (portas, base dos grupos, processos, reciclagem) e `services.nginx.autostart`. |
| `doctor` (grupo Web) | Seção 2.4. |
| `integration` | A junção `bin\nginx\current`. O PATH não muda. |
| `winapi` | `CertStore` (Root do usuário; memória nos testes), `verify_tls` (a política TLS do Windows com uma raiz exclusiva, usada nos testes) e `utc_date`. |
| `winproc` | `descendants` e `terminate_pid`. |
| `ipc` | `Request::WebApply`. |

**Dependência nova:** `rcgen` 0.14.10, que traz só `pem` e `yasna` como crates novos (`ring` e `time` já estavam). Listada no `CLAUDE.md`.

### 2.2 CLI

```
wb nginx list|current|use|available|install|update|remove      (use/update/remove só com o Nginx parado)
wb nginx test | config [--apply] | reload
wb site list [--json] | open <site> | check [<site>] [--json]
wb site add <nome> --folder <pasta> [opções] | set <nome> [opções] | remove | hide | show
wb site roots [--add|--remove <pasta>] | import-laragon [--from <pasta>]
   opções: --php x.y|active  --https on|off  --domain/--add-domain/--remove-domain
           --max-body 50M  --localhost on|off  --listen 127.0.0.1:<porta> [--listen-https]  --no-listen
wb ssl status | init [--replace] | trust | untrust | renew [<site>|--all]
wb hosts show
wb integrate … [--nginx-version <v>]
```

- Tudo o que altera é simulado sem `--apply`.
- Com a bandeja aberta, `config --apply`, `site … --apply` e `ssl …` pedem a ela o acerto dos grupos e o reload (`WebApply`).
- ⚠ A opção da pasta é `--folder`, não `--root`: o `--root` já é a opção (escondida) da raiz falsa.
- **Ganchos do PHP:**
  - `wb php update|remove --apply` recusam com grupos rodando (a janela para e sobe o grupo sozinha);
  - `wb php use` e `install` pedem o acerto à bandeja;
  - `apply-profile`, `ext`, `profile` e `override` reiniciam os grupos rodando, só quando um `php.ini` mudou de fato.

### 2.3 App e janela

- **Bandeja:**
  - submenu **Sites** ("Abrir https://<site>.test" por site, "Sites…");
  - o Nginx e os grupos em Serviços;
  - "Iniciar/Parar" do Nginx é o conjunto;
  - a dica mostra "· Nginx ●" (os grupos não entram).
- **Painel:** o Nginx com os grupos do PHP logo abaixo, a nota "Os sites", e o Nginx nas versões ativas.
- **Sites:**
  - a lista, com o PHP, o HTTPS, a pasta e o resultado da conferência;
  - em cada site: PHP, HTTPS, domínios, limite de upload, escuta extra, regras extras (abre o arquivo; "Testar e aplicar"), tirar ou remover;
  - site manual, raízes, "Importar do Laragon…" e "Conferir os sites".
  - Cada mudança abre um diálogo com o diff do `sites.json`, os arquivos de `etc\nginx` e o resultado do `nginx -t`; "Aplicar" só com o teste aceito.
- **Nginx:**
  - o serviço e os grupos;
  - testar e "Aplicar e recarregar";
  - configuração, logs e a regra dos grupos;
  - HTTPS (criar a CA, confiar ou deixar de confiar, refazer certificados);
  - o `hosts` (o que falta e o comando para copiar);
  - versões, fila e disponíveis.
- **Ganchos da fase 5 e 6 no app:**
  - atualizar um PHP para o grupo antes e acerta depois;
  - remover recusa um PHP com o grupo rodando ou necessário a um site;
  - gravar um `php.ini` reinicia o grupo dele;
  - trocar o PHP ativo e instalar acertam os grupos.
- **Conferido no navegador** com os dados de exemplo (`npm run dev`): Painel, Sites (o diálogo de plano e a aplicação), Nginx, tema escuro e claro, sem erros no console. A aprovação final é sua, no app.

### 2.4 Diagnóstico (grupo "Web")

Só aparece com o Nginx instalado ou com o `etc\sites.json`; por isso o `wb doctor` deste PC continua 0/0/0. Os códigos:

- **Nginx:** `nginx-not-installed`, `nginx-junction-missing|broken`, `nginx-config-outdated`;
- **portas:** `web-port-conflict` (destaca o Nginx do Laragon), `php-cgi-port-conflict`;
- **`hosts`:** `hosts-names-missing`, `hosts-block-missing`, `hosts-writable` (só para o `hosts` real; abrir para escrita não muda o arquivo);
- **HTTPS:** `ssl-ca-missing|foreign|not-trusted|expiring` e `ssl-cert-missing|expiring|expired|names|other-ca`. A confiança só é lida para a raiz real;
- **sites:** `site-root-missing`, `site-php-missing`, `site-php-mismatch` (o `require.php` do `composer.json`), `site-domain-duplicate`, `site-bad-name`;
- **Laragon:** `web-laragon-nginx`.
- ⚠ As correções ficaram como dica (o comando) e como botões nas telas Sites e Nginx, e não como `doctor::Fix` novos: o diálogo de correções é específico de cada correção.

### 2.5 Scripts (`scripts\phase9\`, PowerShell 5.1, só ASCII, simulação por padrão)

- **`hosts-ADMIN.ps1`** (você roda, elevado):
  - bloco `# BEGIN/END Workbench` a partir de `etc\hosts.workbench`;
  - `-RemoveLaragon`, `-RestoreAcl` (tira o `Usuários:(F)` explícito, pelo SID), `-Undo`;
  - backup do arquivo e da ACL.
  - Testado com `-HostsPath` (sem bloco, nomes mudados, linhas do Laragon, ACL, idempotência e undo).
- **`move-projects.ps1`:**
  - `C:\laragon\www\<p>` → `C:\workbench\www\<p>` por rename;
  - recusa por projeto (arquivo aberto, destino existente);
  - `-FixLinks` reaponta as junções internas;
  - aviso do Docker, log e `-Undo`.
  - Testado em pastas falsas: junção reapontada, arquivo travado recusado, destino existente pulado, undo com a junção de volta.
- **`fake-root.ps1`:** a seção 4.

## 3. Critérios de aceite

| Critério | Automático (raiz falsa, processos falsos) | Com Nginx e PHP reais |
|---|---|---|
| Com o Laragon fechado e renomeado, os 24 sites abrem em HTTPS sem aviso no Chrome e no Edge, cada um com o PHP escolhido | Certificados validados pela política TLS do Windows (nome, `*.`, `serverAuth`, *name constraints*, o domínio com `_`); `check_site` com o PHP do `X-Powered-By`; a importação do Laragon conferida na simulação real (24 sites, a escuta 8000, um site na 8.5) | Pendente: fake root (passo 6) e PC real (seção 5) |
| Os dados do MySQL estão lá, e os e-mails chegam ao Mailpit | Os da fase 8 continuam passando | Pendente: PC real, passo 9 |
| Trocar o PHP de um site e recarregar não derruba os outros | ✓ `changing_the_php_of_a_site_leaves_the_other_groups_running`: o grupo novo sobe, o Nginx falso recarrega pelo evento, o grupo antigo continua (mesmo PID) até ninguém usá-lo | Pendente: fake root, passo 7 (uma requisição de 8 s em outro site enquanto o PHP muda) |
| `nginx -t` falhando impede a aplicação e mostra o erro | ✓ `applying_tests_first_and_a_refusal_changes_nothing` (o `etc\nginx` não muda, a saída do Nginx vem no erro); a checagem própria recusa `include`/`listen`/chaves; `wb` com o mesmo comportamento | Pendente: fake root, passo 8, e o teste `#[ignore]` `real_nginx_accepts_the_generated_config` com `WB_NGINX_EXE` |

Outros pontos cobertos (`service::tests`):
- a parada por `Terminate` encerra a árvore;
- o Nginx falso (mestre + worker) recarrega e para pelos eventos `Global\ngx_*` **sem administrador**;
- um serviço que sai da lista continua listado até parar.

**Regressão no PC real (só leitura):**
- `wb php apply-profile` (simulação) nas 6 versões: "Nothing to do";
- `wb doctor`: 0 erros, 0 avisos, 0 observações;
- `wb integrate` (simulação): "Nothing to do" (sem `bin\nginx` ainda);
- `wb site import-laragon` (simulação): os 24 sites, nada gravado;
- `move-projects.ps1` (simulação) sobre o `C:\laragon\www` real (seção 6).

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

- `cargo test --workspace`: 241 testes (218 no núcleo, 20 na CLI, 2 e 1 no app), mais 3 ignorados (o serviço falso, o `detacher` do `spawn_detached` da fase 8 e o `nginx -t` real), que só rodam chamados pelos testes ou com `WB_NGINX_EXE`. Eram 210 no fim da fase 8.
- Clippy, fmt, typecheck e build saem com código 0.

**Raiz falsa com download real** (num PowerShell seu, com o Workbench da bandeja fechado):

```powershell
.\scripts\phase9\fake-root.ps1 -Action Setup -Apply
```

```powershell
.\scripts\phase9\fake-root.ps1 -Action Scenario -Apply
```

```powershell
.\scripts\phase9\fake-root.ps1 -Action Cleanup -Apply
```

O Scenario para no primeiro passo que falhar, com o código de saída do `wb` conferido.

### 4.1 Raiz falsa com Nginx real ✓ (25/11/2026, rodado por você)

O Scenario chegou ao fim ("The acceptance steps passed"), com o código de saída de cada `wb` conferido:
- **passos 1 a 8:** Nginx 1.30.8 baixado e conferido; `nginx -t` real; CA e certificados; alpha no PHP 8.4 e beta no 8.5; uma requisição de 8 s em alpha terminou bem enquanto beta trocava de PHP; regra quebrada recusada com o `etc\nginx` intacto; `wb nginx reload` ("Nginx reloaded its configuration");
- **passo 9:** com a bandeja morta (`taskkill /F`), nenhum `nginx.exe` (mestre e worker) nem `php-cgi.exe` (o pai e os 4 filhos) ficou rodando;
- **passo 10:** a porta 47080 ocupada recusou o início, dizendo o processo (`powershell.exe`, PID e endereço);
- **passo 11:** a parada pelo evento `Global\ngx_quit_<pid>` levou 1 s ("exited with code 0"), sem forçar, e não sobrou processo;
- **doctor:** só o aviso esperado, `hosts-names-missing` (a raiz falsa não mexe no `hosts`).

**Depois, comigo:** o teste `#[ignore]` com o `nginx.exe` real (`WB_NGINX_EXE`) falhou primeiro.
- ⚠ **Causa:** o Nginx para Windows recusa caminhos com nomes curtos 8.3 (`%USERPROFILE%\…`, o `%TEMP%` deste PC), por uma proteção própria (`ngx_win32_check_filename`), com "CreateFile() failed (2)". O Scenario passou porque o script usa a forma longa.
- **Correção** (commit `d875a0d`): todo caminho que vai para o Nginx (a configuração gerada e a linha de comando) passa por `winapi::long_path` (`GetLongPathNameW`). Teste novo: `paths_for_nginx_have_long_names`.
- Agora o teste real passa: o Nginx aceita a configuração gerada e recusa a regra quebrada com "unknown directive".

## 5. Pendências: PC real, um passo por vez, cada um com o seu ok

0. O Laragon fica fechado daqui em diante (seção 1).
1. ✓ (25/11/2026) `wb nginx available --refresh`, depois `wb nginx install latest --apply`: Nginx 1.30.8 em `C:\workbench\bin\nginx\nginx-1.30.8`.
   - SHA-256 `ccd0c03f…1151` no manifesto, igual ao do download da raiz falsa uma hora antes; tamanho 2.775.867, igual ao da listagem; `nginx -v` "nginx/1.30.8".
   - Nada subiu: sem junção, sem processo, sem mudança no PATH.
2. ✓ (25/11/2026) Trocar o `Workbench.exe` e o `wb.exe`, com você fora da bandeja.
   - Antes: nenhum processo do Workbench, as portas 3306, 1025 e 8025 livres, e o MySQL parado de forma limpa ("Shutdown complete", sem `.pid`).
   - Os da fase 8 estão em `_archive\workbench-exe-phase9` e `_archive\wb-exe-phase9`. Os novos (build do commit `0d63399`, com a correção dos nomes longos) têm o mesmo SHA-256 dos de `target\release` (`0b649f75…` e `2485c105…`).
   - A bandeja nova abriu, e o `wb` do PATH é o novo. `wb service list`: MySQL, Mailpit e Nginx parados ("Iniciar com o Workbench" desligado), o PostgreSQL 17 como serviço do Windows.
   - `wb doctor`: 0 erros, 1 aviso (`nginx-junction-missing`, passo 3) e 2 observações (`nginx-config-outdated`, passo 5; `web-laragon-nginx`).
3. ✓ (25/11/2026) `wb integrate --apply`: só a junção `bin\nginx\current` → `nginx-1.30.8`.
   - O PATH do usuário ficou igual (comparado antes e depois); o registro não foi gravado, então não houve backup. Nada subiu.
   - `wb doctor`: o `nginx-junction-missing` saiu.
   - ⚠ **Ocorrência:** o Diagnóstico apontou `mysql-port-conflict`. O **MySQL do Laragon** estava rodando em `0.0.0.0:3306`, iniciado com o `my.ini` do Laragon.
     - Quem o iniciou já tinha saído. Nada do Workbench executa programas do `C:\laragon` (a causa está no item 11 abaixo).
     - **Risco:** esse servidor grava em `C:\laragon\data\mysql-8.4`, o caminho de volta da fase 8. O que for gravado ali não está nos dados do Workbench.
     - Com o MySQL do Workbench rodando ao mesmo tempo, os dois escutam na 3306 (`0.0.0.0` e `127.0.0.1`), e uma conexão pode cair no errado (fase 8, seção 1).
     - Não mexi nele: espera a sua decisão.
   - **Você parou** o MySQL do Laragon (25/11, cerca de 21:11). Conferido: nenhum `mysqld`, a 3306 livre.
     - ⚠ A parada **não foi limpa**: o `<nome-do-PC>.err` (o log padrão: o `my.ini` do Laragon não define `log-error`) termina em "ready for connections", e o `<nome-do-PC>.pid` ficou na pasta. É o perfil do `taskkill /f` que o Laragon usa. O InnoDB se recupera na próxima subida.
     - ⚠ **Os dados divergiram.** O servidor do Laragon rodou das 16:30 às 21:11 com gravações (`binlog.000066` com 15 MB; `ibdata1`, `mysql.ibd` e `undo_*` gravados até 21:11). Os dados do Laragon partiram do estado de 24/11, 22:04 (antes da cópia), e não têm o que foi feito no MySQL do Workbench entre 24/11, 22:30 e 25/11, 16:13. O Workbench não tem o que foi feito no Laragon hoje.
     - **Decidido por você (25/11):** o que foi gravado no Laragon hoje pode ser descartado. O Workbench segue com os dados dele, e os do Laragon ficam parados como estão (nada apagado; vão com o `C:\laragon` para o `_archive` no passo 11).
4. `wb ssl init --apply`, depois `wb ssl trust --apply`. **Você** responde à confirmação do Windows.
   - ✓ (25/11/2026, 21:13) `wb ssl init --apply`: CA "Workbench Local CA (2026-11-26)" (a data é a UTC), até 25/11/2036.
     - O `certutil` confere as restrições de nome (`test`, `localhost`), o comprimento de caminho 0 e o certificado autoassinado.
     - A chave está em `data\secrets\ssl-ca.key.dpapi` (470 bytes, sem PEM em texto).
     - Sem `etc\sites.json` ainda, o comando também gravou o arquivo base (a raiz `C:/workbench/www`), o `etc\nginx` só com o servidor padrão (`nginx -t` aceitou) e o certificado de `localhost` (`_default`).
     - `wb doctor`: 0 erros, 0 avisos, 1 observação (`web-laragon-nginx`).
     - ⚠ Defeito cosmético: a simulação mostrava "etc" e "ginx" em duas linhas (um `\n` no lugar de `\nginx`). Corrigido no código; entra no próximo build.
   - ✓ (25/11/2026) `wb ssl trust --apply`: você respondeu Sim ao aviso do Windows.
     - O `certutil -user -store Root` mostra a CA (`O=Workbench, CN=Workbench Local CA (2026-11-26)`, SHA-1 `74b1eb8a…ab3d`, até 25/11/2036).
     - `wb ssl status`: "Trusted by this Windows user"; o certificado `_default` vale até 28/02/2029.
5. ✓ (25/11/2026, 21:16) `wb site import-laragon --apply`: os 24 sites.
   - **Em `etc\sites.json`:** a raiz `C:/laragon/www`, a escuta `127.0.0.1:8000` de um site e outro site no PHP 8.5 (os outros 23 no PHP ativo, 8.4.28).
   - **Certificados e configuração:** 25 certificados (24 sites e `_default`); 24 `sites\<site>.conf` (o do PHP 8.5 em `fastcgi_pass 127.0.0.1:9085`); `nginx -t` aceitou; o `etc\nginx` anterior está em `data\backup\20261125-211629-nginx`.
   - **`hosts`:** `etc\hosts.workbench` com os 24 nomes.
   - Nada subiu.
   - **`wb doctor`:** 0 erros, 0 avisos, 3 observações (`hosts-block-missing`, `hosts-writable`, `web-laragon-nginx`). Nenhum `site-php-mismatch`: o `require.php` de cada site aceita o PHP que ele usa.
6. ✓ (25/11/2026, 21:18) **Você:** `hosts-ADMIN.ps1 -Apply` (elevado).
   - O bloco `# BEGIN Workbench … # END Workbench` com os 24 nomes está no fim do `hosts`; as 24 linhas do Laragon ficaram.
   - Backup do arquivo e da ACL em `data\backup\20261125-211840-hosts`.
   - `wb hosts show`: "Every name is there (24)". `wb doctor`: 0 erros, 0 avisos; saiu o `hosts-block-missing`, e ficaram `hosts-writable` (passo 10) e `web-laragon-nginx`.
7. Iniciar o Nginx pela bandeja, `wb site check`, e os sites no Chrome e no Edge.
   - ✓ (25/11/2026) As portas 80, 443, 3306, 1025 e 8025 estavam livres, e nada do Laragon rodava.
     - `wb service start mysql|mailpit|nginx`: MySQL 8.4.13.1, Mailpit 1.34.0 e Nginx 1.30.8 rodando, com os grupos `php-8.4` (9084) e `php-8.5` (9085), sem conflito.
     - Escuta só em `127.0.0.1` e `[::1]` (80, 443) e `127.0.0.1:8000`.
   - ✓ `wb site check`: **24 sites, 0 com problema.** Todos responderam 200 em HTTPS, conferido contra a CA do Workbench: o site do PHP 8.5 no 8.5.13, os outros com PHP no 8.4.28, e dois sem PHP (pastas sem PHP, com o `autoindex`).
     - A escuta 8000 respondeu 200, e um nome sem site deu o 404 do servidor padrão. O `error.log` do Nginx está vazio.
   - ✓ No Chrome e no Edge (conferido por você em 26/11/2026): os sites abrem com o cadeado, sem aviso de certificado, inclusive os de `_` no nome.
   - **Volta:** parar o Nginx do Workbench.
8. **Você:** `move-projects.ps1 -FixLinks -Apply`, depois `wb site roots --remove C:/laragon/www --apply`.
   - **Volta:** `-Undo`.
   - ✓ Feito em 26/11/2026, com você rodando o script em duas rodadas.
     - **Primeira rodada:** 23 projetos movidos. Um projeto foi recusado porque estava aberto num editor, e a recusa não mexeu em nada nele. Registro: `data\backup\20261126-110306-move-projects\moves.json`.
     - **Segunda rodada:** ele foi movido. Registro: `data\backup\20261126-110909-move-projects\moves.json`. Para desfazer tudo, são os dois arquivos.
     - **Links `public\storage`:** três foram reapontados para `C:\workbench\www`. Os de outros dois já apontavam para o antigo `Documents\www`, que não existe mais, e ficaram como estavam. A correção é `php artisan storage:link` nesses dois.
     - **Arquivos soltos:** `database-dump.sql`, `index.php` e `test.php` ficaram em `C:\laragon\www` e vão junto com o `C:\laragon`.
   - ✓ `wb site roots --remove C:/laragon/www --apply`: `nginx -t` passou, o `etc\nginx` anterior foi para `data\backup\20261126-111944-nginx`, e o Nginx recarregou.
   - ✓ `wb site check`: **24 sites, 0 com problema**, já em `C:\workbench\www`, cada um com o PHP certo. O `error.log` continua vazio.
   - **Docker:** você roda `docker compose up -d` nas pastas novas dos quatro projetos com Docker.
9. `C:\laragon` → `C:\laragon.off`, e os critérios de aceite.
   - ✓ (26/11/2026) Antes do rename: nenhum processo, serviço, tarefa agendada, entrada `Run` ou variável de ambiente (do usuário ou do sistema) usa `C:\laragon`. O rename foi direto.
   - ✓ **Os 24 sites em HTTPS:** `wb site check`: 24 sites, 0 com problema, sem o `C:\laragon`. Abertos no Chrome e no Edge sem aviso no passo 7. `wb doctor`: 0 erros, 0 avisos, e só a nota `hosts-writable`, que sai no passo 10.
   - ✓ **MySQL:** você rodou `wb mysql inventory --label phase9` (`data\backup\mysql\20261126-113125-inventory-phase9`). O `wb mysql compare` com o de 24/11 (`20261124-223108-inventory-after`) mostra os 21 bancos e as 374 tabelas presentes, sem nada faltando, e 14 diferenças de linhas em tabelas que os projetos gravam:
     - `cache` e `sessions` de dois projetos cresceram com o uso dos sites;
     - num site WordPress, `wp_options` foi de 200 para 180, `wp_postmeta` de 144 para 128 e `wp_posts` de 60 para 51. A causa provável é o cron do WordPress, que roda quando o site é visitado e apaga transientes vencidos e rascunhos automáticos com mais de 7 dias. Isso combina com as visitas do `wb site check` e dos navegadores. Fica para você conferir no painel do site.
     - Ao comparar, o `compare` recusou a pasta do inventário com "Acesso negado". Ele só aceitava o `inventory.json`. Agora aceita os dois (commit `da28781`); o `wb.exe` instalado ainda não tem essa correção.
   - ✓ **`mail()` no Mailpit:** pelo CLI (PHP 8.4.28) e por um site, pelo Nginx e pelo `php-cgi`. O contador foi de 2 para 4. O `SMTP` do perfil é `127.0.0.1:1025`.
   - ✓ **Trocar o PHP de um site sem derrubar os outros:** dois sites temporários, `wb-accept-a` e `wb-accept-b` (pastas em `tmp\phase9-accept`, só HTTP).
     - Uma requisição de 12 s no `wb-accept-a` (PHP 8.4) estava em andamento quando o `wb-accept-b` foi do 8.4 para o 8.3 e depois para o 8.2.
     - Nas duas vezes a requisição longa terminou com 200 e a resposta inteira (12,1 s). Um outro site respondeu **200 nas 35** requisições feitas durante a troca.
     - O grupo novo subiu (`started: php-8.3`, depois `php-8.2`), e o que ficou sem uso parou sozinho (`stopped (no site uses them): php-8.3`).
   - ✓ **Regra extra quebrada:**
     - Com `etc\nginx\extra\wb-accept-a.conf` contendo uma diretiva inexistente, o `wb nginx test` e o `wb site set … --apply` foram recusados pelo `nginx -t`, com a linha do erro (`unknown directive … wb-accept-a.conf:2`).
     - Com `root` e a chave aberta, a checagem própria recusou antes do `nginx -t`.
     - Nos dois casos o `etc\nginx` ficou igual (hash), o Nginx seguiu com o mesmo PID e o site continuou respondendo.
   - **O que o teste deixou:**
     - Os dois sites temporários saíram com `wb site remove --apply`; o grupo `php-8.2` parou.
     - A regra extra foi movida para `data\backup\20261126-112624-phase9-acceptance`.
     - As páginas de teste ficaram em `tmp\phase9-accept`.
     - Os 2 e-mails de teste ficaram no Mailpit.
10. **Você:** `hosts-ADMIN.ps1 -RemoveLaragon -RestoreAcl -Apply`.
   - ✓ (26/11/2026) Backup em `data\backup\20261126-115511-hosts`.
     - **Linhas:** nenhuma linha do Laragon ficou, e o bloco do Workbench continua com os 24 nomes (`wb hosts show`: "Every name is there (24)").
     - **Permissão:** o `Usuários:(F)` explícito saiu, e ficou o herdado `Usuários:(RX)`.
     - **Diagnóstico:** 0 erros, 0 avisos e 0 notas.
   - **Ficou** a linha `127.0.0.1 127.0.0.1`, que não é marcada como do Laragon. Ela é inofensiva e pode sair à mão.
11. `C:\laragon.off` → `C:\workbench\_archive\laragon`. O `clear-dependencies.ps1` passa a olhar `C:\workbench\www`.
   - ✓ (26/11/2026) O `clear-dependencies.ps1` (e o `CLAUDE.md`) agora olha `C:\workbench\www` no lugar de `C:\laragon\www`.
   - ✓ (26/11/2026, com o seu ok) `C:\laragon.off` → `C:\workbench\_archive\laragon` (rename no mesmo disco).
     - O `ngrok`, o HeidiSQL, os dados antigos do MySQL e os arquivos soltos de `www` estão lá dentro.
     - Depois do rename, o `wb doctor` deu 0 erros, 0 avisos e 0 notas, e o `wb site check` deu 24 sites, 0 com problema.

**Depois:**
- **Telas:** aprovadas por você no app em 26/11/2026, com o pedido dos favicons, que foi feito.
- **Binários:** trocados de novo em 26/11/2026, com os favicons, os ajustes do Nginx e as correções do `wb`. Os anteriores estão em `_archive\workbench-exe-phase9-20261126` e `_archive\wb-exe-phase9-20261126`.
- **Limpeza de fim de fase:** seção 7.

## 6. Divergências e ocorrências

1. ⚠ **`PHP_FCGI_CHILDREN`:** funciona no Windows (seção 1). O desenho usa um processo pai por versão, e não um processo por porta.
2. ⚠ **Domínios com `_`**: a política TLS do Windows aceita o certificado (teste). O Chrome fica para o passo 7; se ele recusar, a saída é um apelido com hífen por site.
3. ⚠ **Links `public\storage` quebrados já hoje:** em dois projetos, a junção aponta para `%USERPROFILE%\Documents\www\…` (uma pasta antiga). O `move-projects.ps1` não mexe neles (alvo fora do projeto). Para consertar: `php artisan storage:link` no projeto, depois de tirar a junção velha.
4. ⚠ **`nginx-config-invalid`** do plano não virou código: o Diagnóstico só lê, e o `nginx -t` fica nas telas e no `wb nginx test`.
5. ⚠ **Correções do Diagnóstico** como dicas e botões (seção 2.4).
6. ⚠ **Rotação dos logs do Nginx:** no início do serviço, acima de 5 MB, o log vai para `<nome>-<data>.log` (nada é apagado; a Limpeza da fase 11 cuida dos antigos), e não para a Lixeira.
7. **Docker:** Quatro projetos precisam de `docker compose up -d` depois de mudar de pasta.
8. **Laragon intacto:** só leituras (`.conf`, `laragon.ini`, `hosts`, `icacls`, strings do `laragon.exe`, `nginx -V`), e as simulações de import e de movimento.
9. **Sessões paralelas:** os dois scripts tinham sido propostos como sessões à parte. Como não foram iniciadas, foram feitos aqui.
10. ⚠ **Clientes HTTPS fora do navegador e a CA do Workbench** (achado no passo 9, 26/11/2026):
    - **`curl.exe` do Windows (Schannel):** recusa com "the revocation status is unknown", porque a CA local não publica lista de revogação. Funciona com `--ssl-no-revoke`. O Chrome e o Edge não fazem essa checagem para uma CA local.
    - **PHP cURL/OpenSSL:** usa `etc\ssl\cacert.pem` (`curl.cainfo` e `openssl.cafile`), que não tem a CA do Workbench. Uma chamada de um projeto para outro site `https://….test` falha com "unable to get local issuer certificate".
    - Com o certificado do Laragon era igual, porque ele também não estava no `cacert.pem`.
    - **Saída possível (decisão sua):** acrescentar a CA ao `cacert.pem`, com backup, e regravar quando a CA mudar. Para o Node, o equivalente seria `NODE_EXTRA_CA_CERTS`.
11. **MySQL do Laragon aberto por um agente de IA** (investigado em 26/11/2026):
    - Um agente de IA de outro editor, pedido num projeto para iniciar o ambiente local, não achou MySQL na 3306 (o do Workbench estava parado) e rodou `Start-Process …\laragon\bin\mysql\mysql-8.4.3-winx64\bin\mysqld.exe --defaults-file=…\my.ini`. Depois rodou `php artisan migrate --force` e `storage:link` nele. O log do MySQL do Laragon confirma o início.
    - Nada mais aponta para esse MySQL: nenhum serviço, tarefa agendada, entrada no PATH ou configuração do editor, e o `C:\laragon` está em `_archive`.
    - **Sobrou:** um MySQL 8.3.0 do Scoop (atalhos em `scoop\shims`, depois do Workbench no PATH).
    - **Caminhos antigos nos projetos:** `DB_SSLROOTCERT` no `.env` de um projeto e o `bootstrap\cache\blade-icons.php` de outros dois (a correção, sua, é `php artisan icons:cache` em cada um).
12. **Desempenho e segurança** (pedido seu, 26/11/2026; medido no PC):
    - **Nginx** (commit `d2d655f`):
      - arquivos e pastas com ponto não são servidos, menos `.well-known`. Antes, o `.git/config` de dois projetos respondia 200;
      - buffers do FastCGI de 32 KB;
      - um `ssl_session_cache` para todos os sites;
      - log de acesso com buffer.
    - **PHP** (perfil, aplicado a todas as versões com backup em `data\backup\20261126-131058-apply-all`):
      - `opcache.revalidate_freq` de 0 para 2: medido direto no `php-cgi`, 25 a 35% mais rápido (três sites: de 104 para 76 ms, de 120 para 78 ms e de 141 para 109 ms);
      - `opcache.interned_strings_buffer` de 8 para 32 MB: estava cheio só com as páginas iniciais dos 24 sites; agora usa 19,7 MB;
      - `opcache.memory_consumption` de 256 para 512 MB: 110 MB usados com as páginas iniciais, e o cache é um só para os 21 sites do PHP 8.4.
    - **Ficou como está:** `realpath_cache_ttl` (sem diferença medida), `PHP_FCGI_CHILDREN=4`, `gzip`. O antivírus do Windows já exclui `C:\workbench`.
    - **O reinício dos grupos ao salvar o perfil sem mudar o `php.ini`** zera o opcache sem necessidade. É um ajuste pequeno, para depois.
13. **Domínios** (investigado em 26/11/2026):
    - Neste PC, `*.localhost` resolve no Chrome, no Edge e no `curl.exe`, mas não no Windows, no PHP nem no Node. Por isso o `.test` pelo `hosts` continua sendo a base.
    - Subdomínios (`tenant.<site>.test`) não resolvem fora do navegador, porque o `hosts` não tem curinga.
    - **Decidido (26/11/2026):** vira a fase 10, "Domínios e confiança", no `docs/plan.md`, antes da Limpeza (agora fase 11). A proposta: um DNS próprio da bandeja em `127.0.0.53:53` (a porta abre sem administrador), respondendo só a `*.test`, com uma regra NRPT do Windows criada uma vez por um script elevado. Isso dá o curinga em todo lugar e dispensa o script do `hosts` a cada site novo. Junto, cada site responderia também a `<site>.localhost`.

## 7. Limpeza de fim de fase (26/11/2026)

Cada item foi aprovado por você, um por um, no levantamento.

**Saiu** (commit `6bed594`, mais o `cargo clean`):
- **`target\`:** 18,6 GB e 26.154 arquivos. Removido com `cargo clean`; é recriado pelo próximo build, e os binários instalados não dependem dele.
- **`set_web_settings` e `setWebSettings`:** um comando do app e a função da janela que nenhuma tela usava. As portas e os grupos do PHP continuam em `data\settings.json` (`web`). O `CLAUDE.md` foi atualizado.
- **`docs/reports/.gitkeep`:** o marcador de pasta vazia; a pasta já tem os relatórios.
- **`.claude/`:**
  - Agora o `.gitignore` ignora essa pasta, que guarda as configurações locais do Claude Code e aparecia como sobra.
  - No `launch.json` saiu a entrada `logo-preview`, que apontava para o `tmp\icon-new` da fase 6. A `vite` ficou.

**Ficou, e por quê:**
- **Os scripts da fase 9:**
  - o `hosts-ADMIN.ps1` e o `move-projects.ps1` têm `-Undo` e documentam os passos 6, 8 e 10;
  - o `fake-root.ps1` é citado no `CLAUDE.md`.
- **O `scripts\phase8\laragon-mysql.ps1`:** aponta para `C:\laragon`, que não existe mais, mas documenta um passo feito, citado no relatório da fase 8.
- **O `scripts\maintenance\clear-dependencies.ps1`:** fica até a tela de Limpeza, agora a fase 11.
- **O `winapi::verify_tls`:** só os testes usam, de propósito (a política TLS do Windows nos testes do HTTPS), como o `CLAUDE.md` descreve.
- **Os ícones em `docs/design/icon`:** citados no README do ícone e no plano.
- **Fora do repositório** (regra 2; nada apagado por mim):
  - a raiz falsa `%TEMP%\workbench-tests\phase9` (231 MB) e as chaves `HKCU\Software\WorkbenchTest\phase9`. Saem quando você roda `.\scripts\phase9\fake-root.ps1 -Action Cleanup -Apply` no seu PowerShell: as chaves só aparecem na sua sessão, e a pasta vai para a Lixeira;
  - as páginas de teste em `C:\workbench\tmp\phase9-accept`;
  - a regra quebrada do teste em `data\backup\20261126-112624-phase9-acceptance`;
  - os e-mails de teste no Mailpit.
