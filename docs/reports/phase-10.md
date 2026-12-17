# Fase 10 — Relatório: Domínios e confiança (DNS próprio, `.localhost` e a CA fora do navegador)

Data: 27/11/2026 (investigação e código) e 28/11/2026 (PC real, revisão das telas e encerramento).

**Resultado: fase concluída. Os critérios de aceite passaram no PC real (seção 5), as telas foram aprovadas e a limpeza de fim de fase foi feita (seção 7).**

- **O que a fase traz:**
  - o DNS dos domínios locais, dentro da bandeja;
  - a regra do Windows (NRPT), feita por um script elevado que você roda;
  - o `.localhost` em todos os sites;
  - a CA do Workbench no PHP (um bundle próprio) e no Node (`NODE_EXTRA_CA_CERTS`);
  - o Diagnóstico, a CLI, a janela, o Painel e a bandeja.
- **Testes automáticos:** todos passam.
  - Os de DNS usam portas altas (`127.0.0.1:0`).
  - Os de NRPT usam chaves falsas em `HKCU\Software\WorkbenchTest`.
  - Os de bundle e de integração usam raiz falsa e chaves falsas.
  - Nenhum teste toca a regra NRPT real, o `hosts`, o `cacert.pem` real ou o repositório de certificados.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. Investigação (Etapa 1, resumo)

O plano aprovado tem os achados completos; as decisões estão em `docs/plan.md` ("Decidido em 27/11/2026").

- **DNS deste PC:**
  - o Wi-Fi usa o NextDNS e a Ethernet o `8.8.8.8`;
  - o DNS sobre HTTPS do Windows está desligado;
  - não havia regra NRPT (a chave local existe e está vazia; a de GPO não existe), nem VPN.
- **Porta 53:**
  - o `0.0.0.0:53` UDP é do ICS (`SharedAccess`, por causa do Default Switch do Hyper-V);
  - `127.0.0.53:53`, `127.0.0.1:53` e `[::1]:53` abrem sem administrador, em UDP e TCP;
  - o endereço específico vence o curinga do ICS.
- **`.localhost`:** o Windows **envia** `*.localhost` ao DNS, e não responde sozinho.
  - O tempo da resposta é igual ao dos outros sufixos e ao de uma consulta direta ao NextDNS.
  - Um ouvinte em `127.0.0.53` recebeu a consulta.
  - A prova com a regra aplicada é o passo 3 da seção 5.
- **Chrome 158 e Edge 157** (código do Chromium):
  - qualquer regra NRPT liga `unhandled_options`;
  - isso desliga o upgrade automático para DoH e o cliente DNS próprio do navegador, que passa a usar o resolvedor do Windows (e, portanto, a regra);
  - no "DNS seguro" com provedor escolhido, o `.test` iria para o provedor;
  - o `*.localhost` o navegador sempre resolve sozinho.
- **A CA fora do navegador:**
  - PHP: o cURL dava "unable to get local issuer certificate";
  - Node: `UNABLE_TO_VERIFY_LEAF_SIGNATURE` sem `NODE_EXTRA_CA_CERTS`, e 200 com ele, nas três versões (16, 24 e 26);
  - `curl.exe` do Windows: `CRYPT_E_NO_REVOCATION_CHECK`, e funciona com `--ssl-revoke-best-effort` ou `--ssl-no-revoke`.

## 2. O que existe

### 2.1 Núcleo (`workbench-core`)

| Módulo | O que faz |
|---|---|
| `dns` (novo) | O respondedor (`handle`):<br>• A → `127.0.0.1`, AAAA → `::1`, ANY → os dois, TTL de 60 s;<br>• outros tipos de um nome local: NODATA;<br>• AXFR/IXFR, outra classe e outros nomes: REFUSED;<br>• opcode diferente de 0: NOTIMP;<br>• contagens erradas, nome cortado, compressão ou rótulo inválido na pergunta: FORMERR;<br>• menos de 12 bytes, mais de 4096, ou uma resposta: silêncio.<br>Também tem o cliente mínimo (`query`, `query_tcp`), o `resolve_windows`/`probe` (`getaddrinfo`), o `Server` (UDP e TCP com `SO_EXCLUSIVEADDRUSE`, TCP com até 16 conexões e 5 s), os donos da porta com o serviço do `svchost` (`owners`, `blocking_owners`), a leitura da NRPT (`nrpt_rules`, `check_nrpt`, GPO à parte) e o `status`. |
| `winproc` | `udp_endpoints` (`GetExtendedUdpTable`). A tabela TCP passou para um `grow` comum. |
| `service` | `udp_port_owners`. |
| `appsettings` | A seção `dns`: `enabled` (padrão: ligado), `address` (`127.0.0.53`) e `port` (53), validados só como loopback. |
| `sites` | O apelido `<site>.localhost` em todo site, salvo `"localhost": false`. O `server_name` e a SAN já punham `*.d`. |
| `ssl` | `ca_pem`, `bundle_text`, `bundle_state` e `write_bundle`: o `etc\ssl\cacert-workbench.pem`, o `cacert.pem` intacto seguido de um comentário e da CA. É gravado no `ssl init`, no `prepare` do Nginx, na instalação de um PHP e por `wb ssl bundle --apply`. |
| `integration` | `env_vars`: as do pnpm mais `NODE_EXTRA_CA_CERTS` (o certificado da CA) quando a CA existe. O `disconnect` tira o nosso mesmo depois que a CA sai. |
| `doctor` (grupo Web) | Seção 2.4. |
| `ipc` | `Request::DnsReload`. |

O perfil do repositório (`docs/spec/profile.json`) aponta `curl.cainfo` e `openssl.cafile` para o bundle.

### 2.2 CLI

```
wb dns status [--json]
wb dns test <nome> [--type a|aaaa|any] [--server <ip:porta>]
wb dns config [--enabled on|off] [--address <ip>] [--port <n>] [--apply]
wb dns serve                       (escondido: o respondedor em primeiro plano)
wb ssl bundle [--apply]
wb php profile ca-bundle on|off [--all] [--apply]
wb integrate --replace NODE_EXTRA_CA_CERTS
```

- O `wb dns config --apply` grava o `data\settings.json` e pede à bandeja (`dns-reload`) para aplicar. Se a bandeja não consegue (a porta ocupada), ele sai com erro e diz por quê.
- ⚠ **`wb php profile ca-bundle`:** `curl.cainfo` e `openssl.cafile` ficam em `paths` do perfil, que o `profile set` recusa (são caminhos geridos pelo Workbench). Por isso há um comando próprio. Com `--all`, ele mostra o diff de cada `php.ini` e só grava com `--apply`, com backup datado.

### 2.3 App e janela

- **Bandeja:**
  - o DNS nasce no `setup` (`dns.rs`, `DnsHost` no `AppState`);
  - o submenu Serviços ganha "DNS (127.0.0.53) — respondendo", com Ligar/Desligar e "DNS…";
  - a dica mostra "· DNS ●" (ou "⚠" quando falhou).
- **Tela Nginx:**
  - **grupo "DNS dos domínios locais":**
    - o estado, com Ligar/Desligar;
    - o endereço e quem mais está na porta (o ICS em `0.0.0.0:53` "não atrapalha");
    - a regra do Windows e o comando do script para copiar;
    - o que o Windows resolve;
    - "Testar um nome" (o DNS do Workbench ao lado do Windows).
  - **HTTPS:**
    - o PHP (o bundle, com Regravar, e o comando do perfil para copiar);
    - o Node (`NODE_EXTRA_CA_CERTS`, com "Integrar…" pelo diálogo de integração);
    - a nota do `curl.exe`.
  - **O `hosts`** passa a "reserva (opcional)".
- **Painel:** o card do DNS abaixo do Nginx e dos grupos.
- **Conferido no navegador** com os dados de exemplo (`npm run dev`):
  - o grupo, o teste de nome, Ligar/Desligar e os cards de HTTPS;
  - sem erros no console.
  - A aprovação final é sua, no app.

### 2.4 Diagnóstico (grupo Web)

- **DNS:** só para a raiz real, ou para uma raiz falsa com a seção `dns` própria.
  - `dns-disabled` (nota);
  - `dns-address-invalid` (erro);
  - `dns-not-responding` (aviso);
  - `dns-port-conflict` (erro: o processo, o PID, o caminho e o serviço);
  - `dns-nrpt-missing`, `dns-nrpt-other-server`, `dns-nrpt-gpo` e `dns-nrpt-port` (avisos; só a raiz real);
  - `dns-windows-resolve-failed` (aviso: `wb-check.test` e `wb-check.localhost` pelo `getaddrinfo`).
- **PHP:** `php-ca-bundle-missing` (erro, se o perfil aponta para ele), `php-ca-bundle-outdated` (aviso) e `php-ca-profile-old` (nota).
- **Node:** `node-ca-env-missing` (aviso, com a correção Integrar) e `node-ca-env-other` (nota).
- `hosts-names-missing` vira nota quando o DNS responde, a regra está certa e o Windows resolve.
- ⚠ **Sem `doctor::Fix::CaBundle`:** como na fase 9, a correção do bundle é uma dica (`wb ssl bundle --apply`) e o botão Regravar. O bundle já se refaz sozinho no início do Nginx.

### 2.5 Scripts (`scripts\phase10\`, PowerShell 5.1, só ASCII, simulação por padrão)

- **`dns-ADMIN.ps1`** (você roda, elevado):
  - uma regra local "Workbench" com `.test` e `.localhost` → `-Address` (`127.0.0.53`);
  - recusa se outra regra já cobre esses sufixos, e avisa de regras de GPO;
  - backup em `data\backup\<ts>-dns` (`reg export` da chave, as regras em JSON e `source.txt`);
  - `-Remove` tira só a do Workbench;
  - `-Undo <pasta>` volta as regras locais às do backup;
  - `Clear-DnsClientCache` no fim.
  - Testado por mim só em simulação: sem regra, `-Remove`, `-Undo` (vazio e com uma regra), endereço fora do loopback e `-Apply` sem elevação (recusado).
- **`fake-root.ps1`:**
  - Setup, Scenario, Launch, Wb e Cleanup;
  - o DNS em `127.0.0.1:47053` e o Nginx em 47080/47443;
  - o cenário está no cabeçalho do script.
  - Precisa dos executáveis de release e da bandeja real fechada.

## 3. Critérios de aceite

Os critérios são no PC real (seção 5). Na raiz falsa, o `fake-root.ps1 -Action Scenario -Apply` cobre:
- o DNS: subdomínio e `.localhost`, a recusa de nomes de fora, Ligar/Desligar e a porta ocupada;
- o HTTPS do PHP e do Node contra a CA.

## 4. Como rodar e validar

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run typecheck
```

- `WB_NGINX_EXE=C:\workbench\bin\nginx\current\nginx.exe cargo test -p workbench-core real_nginx -- --ignored` passou com o `.localhost`.
- `wb php apply-profile` nas 6 versões reais dá "Nothing to do", antes e depois da troca do perfil pelo bundle (passo 5).

## 5. PC real, um passo por vez, cada um com o seu ok

1. **Raiz falsa** (você, com a bandeja real fechada): `fake-root.ps1 -Action Setup -Apply`, depois `-Action Scenario -Apply`, e `-Action Cleanup -Apply`.
   - ✓ (27/11/2026) Na segunda rodada, com a correção dos sockets (seção 6, item 8), as 10 etapas passaram.
2. **Trocar o `Workbench.exe` e o `wb.exe`**, com os anteriores em `_archive\workbench-exe-phase10` e `_archive\wb-exe-phase10`.
   - Com a bandeja nova, o DNS sobe em `127.0.0.53:53`, e `wb dns status` deve mostrar "Answering: yes".
   - ⚠ O `prepare` do Nginx e a bandeja gravam o `etc\ssl\cacert-workbench.pem`. É um arquivo novo; o `cacert.pem` não muda.
   - ✓ (27/11/2026) Com a bandeja fechada:
     - os anteriores estão em `_archive\workbench-exe-phase10` (`c2d04482…`) e `_archive\wb-exe-phase10` (`81b57bab…`);
     - os novos têm o mesmo SHA-256 dos de `target\release` (`cf347464…` e `6f235285…`, build do commit `21fb285`);
     - o `wb` do PATH é o novo.
   - **`wb doctor`:** 0 erros, 3 avisos e 26 notas, todos esperados neste ponto:
     - `dns-not-responding`: a bandeja estava fechada;
     - `dns-nrpt-missing`: é o passo 3;
     - `node-ca-env-missing`: é o passo 6;
     - 24 `ssl-cert-names`: é o passo 4;
     - `php-ca-profile-old`: é o passo 5.
   - ⚠ **A dica do `php-ca-profile-old`** citava o `profile set`, que recusa essas chaves. Corrigida no commit `ccc5fb8`; entra no próximo build.
3. **A regra NRPT** (você, elevado): `scripts\phase10\dns-ADMIN.ps1`, depois `-Apply`.
   - Depois, eu confiro `Resolve-DnsName`, o PHP (`gethostbyname`) e o Node (`dns.lookup`) para `tenant.<site>.test` e `foo.localhost`.
   - ✓ (28/11/2026, 15:10) Você aplicou a regra. O backup está em `data\backup\20261128-151032-dns`.
     - A regra "Workbench" (`{32DC41D4-…}`) manda `.test` e `.localhost` para `127.0.0.53`.
     - `wb dns status`: o DNS responde, e o Windows resolve `wb-check.test` e `wb-check.localhost`.
   - ✓ **Resolução** de `tenant.<site>.test`, `<site>.localhost`, `foo.localhost` e `nosite.test`:
     - `Resolve-DnsName` devolve `::1` e `127.0.0.1`;
     - o .NET, o PHP (`gethostbyname`) e o Node (`dns.lookup`) devolvem `127.0.0.1`;
     - `example.com` continua indo para fora (pelo NextDNS).
     - **O Windows envia `*.localhost` à regra NRPT:** confirmado.
4. **O `.localhost` nos sites:** os 24 certificados são refeitos e o `etc\nginx` é regravado (`nginx -t`), com reload pelo fluxo normal. Aviso antes.
   - ✓ (28/11/2026, 15:09) Aconteceu quando você iniciou o Nginx pela bandeja nova (o `prepare` do serviço). O backup do `etc\nginx` está em `data\backup\20261128-150929-nginx`.
     - `server_name <site>.test *.<site>.test <site>.localhost *.<site>.localhost`;
     - os `ssl-cert-names` saíram do Diagnóstico;
     - o `etc\ssl\cacert-workbench.pem` foi gravado.
     - `wb site check`: 24 sites, 0 com problema.
5. **PHP:**
   - `wb ssl bundle --apply`;
   - `wb php profile ca-bundle on --all` (você vê o diff dos 6 `php.ini`), depois `--apply` (backups datados);
   - os grupos do PHP reiniciam pelo fluxo normal.
   - ✓ (28/11/2026, 16:22) O bundle já estava em dia (passo 4). Você aprovou o diff, e `wb php profile ca-bundle on --all --apply` aplicou:
     - o perfil e os 6 `php.ini` mudaram só em `curl.cainfo` e `openssl.cafile`, mais a data do cabeçalho;
     - os backups estão em `data\backup\20261128-162230-apply-all` e em `php.ini.bak-20261128-162230` em cada versão;
     - `php -m` não dá aviso em nenhuma versão;
     - `php-8.4` e `php-8.5` reiniciaram sozinhos.
   - `wb php apply-profile` nas 6 versões dá "Nothing to do". `wb doctor` dá 0 erros, 0 avisos e 0 notas.
6. **Node:** `wb integrate --apply` (`NODE_EXTRA_CA_CERTS`, com backup do `HKCU\Environment`).
   - ✓ (28/11/2026, 15:11) `NODE_EXTRA_CA_CERTS = C:\workbench\etc\ssl\ca\workbench-ca.crt` no ambiente do usuário. O backup está em `data\backup\20261128-151121-integrate`, que registra a variável como ausente antes.
7. **Navegadores:** `chrome://net-internals/#dns` e `edge://net-internals/#dns`, mais `tenant.<site>.test` e `<site>.localhost` no Chrome e no Edge.
   - ✓ (28/11/2026) Você conferiu: `https://tenant.<site>.test/` e `https://<site>.localhost/` abrem no Chrome e no Edge, com o cadeado.
8. **Critérios:**
   - um site novo sem o script elevado;
     - ✓ (28/11/2026, 16:30) Com o seu ok, criei um site manual temporário, `wbcheck`, com a pasta no scratchpad do Claude, fora do `C:\workbench`.
       - `wb site add … --apply`: o `nginx -t` passou, e o reload foi pelo fluxo normal. O backup do `etc\nginx` está em `data\backup\20261128-163041-nginx`.
       - Sem tocar no `hosts`, onde o `wbcheck` não aparece:
         - `Resolve-DnsName` dá `::1` e `127.0.0.1` para `wbcheck.test`, `sub.wbcheck.test` e `wbcheck.localhost`;
         - o cURL do PHP 8.4, o `file_get_contents` e o `fetch` do Node 24 dão 200 nos três;
         - o `curl.exe --ssl-revoke-best-effort` devolve a página do site.
       - `wb site remove wbcheck --apply`: o site saiu do `sites.json`, do `etc\nginx` e do `etc\hosts.workbench`. O backup está em `data\backup\20261128-163100-nginx`.
       - Ficaram `etc\ssl\sites\wbcheck.*` (regra 2).
       - `wb site check`: 24 sites, 0 com problema. `wb doctor`: 0 erros, 0 avisos e 0 notas.
       - ⚠ O `wb site add` e o `wb site remove` ainda diziam para rodar o `hosts-ADMIN.ps1`, mesmo com o DNS respondendo. Corrigido (seção 6, item 10).
   - `curl_exec` e `fetch` em `https://<site>.test`;
     - ✓ (28/11/2026) Testados em `https://<site>.test/`, `https://tenant.<site>.test/` e `https://<site>.localhost/`, com a verificação ligada:
       - PHP 8.5, 8.4 e 7.4: o cURL (`VERIFYPEER` e `VERIFYHOST=2`) dá 200, e o `file_get_contents` dá `200 OK`;
       - Node v24.22.3: o `fetch` dá 200, com o `NODE_EXTRA_CA_CERTS` do registro (o shell do Claude não recebe as variáveis novas; o valor foi lido do `HKCU\Environment`).
   - `dns-ADMIN.ps1 -Undo` e a comparação da chave.
     - ✓ (28/11/2026, 16:35) Você rodou `-Undo C:\workbench\data\backup\20261128-151032-dns -Apply`, que é o backup de antes da regra. O backup desse momento, ainda com a regra `{32DC41D4-…}`, está em `20261128-163506-dns`.
       - Depois do `-Undo`, a chave `DnsPolicyConfig` ficou igual à de antes da regra:
         - o `reg export` do backup `20261128-163547-dns`, gravado pelo `-Apply` seguinte, é idêntico ao de `20261128-151032-dns` (mesmo SHA-256, `B9532CA9…`);
         - o `rules.json` dos dois é `[]`.
       - Depois do `-Apply`, a regra voltou com um GUID novo (`{2870FDA5-…}`), com `.test` e `.localhost` apontando para `127.0.0.53` e o `DisplayName` "Workbench".
       - `tenant.<site>.test` e `<site>.localhost` voltam a dar `::1` e `127.0.0.1`. `example.com` continua indo para fora. `wb doctor`: 0 erros, 0 avisos e 0 notas.
9. **Telas no app** (aprovação sua) e a limpeza de fim de fase.
   - ✓ (28/11/2026, 16:40) **Build novo**, do commit `eaf03dc`, com as correções `ccc5fb8` e `0ee94dc`. A bandeja estava fechada.
     - Os anteriores (`cf347464…` e `6f235285…`) estão em `_archive\workbench-exe-phase10-21fb285` e `_archive\wb-exe-phase10-21fb285`.
     - Os novos: `Workbench.exe` `95c4a8ef…` e `wb.exe` `153bbfa3…`, iguais aos de `target\release`.
   - **Revisão das telas** (28/11/2026). Você achou a tela Nginx poluída e pediu dois ajustes:
     - **Tela nova "Domínios e HTTPS"** (`DomainsPage.tsx`, grupo Web):
       - o DNS, a CA e os certificados, a CA no PHP e no Node, e o `hosts` de reserva, cada um num expander;
       - o cabeçalho de cada expander diz se está tudo certo, e só o que falta fazer ganha um botão;
       - a tela Nginx voltou a ter o serviço, a configuração e as versões;
       - o aviso de nomes fora do `hosts`, na tela Sites, só aparece quando o DNS não atende.
     - **A janela ao iniciar:** aberto à mão, o `Workbench.exe` abre a janela.
       - Com `--tray`, abre só a bandeja. O `--tray` é usado pelo valor do Run ("Iniciar com o Windows") e pelo `wb` quando abre a bandeja.
       - O valor antigo do Run, sem o argumento, ganha o `--tray` na primeira vez que a bandeja nova abre (`autostart::upgrade`; só o valor do Workbench que aponta para este exe).
     - **Sem a borda transparente:** a janela nasce oculta e aparece quando a página pinta com os dados (`show_window`), ou em 3 s.
     - Os commits são `008dc31` e `143a90d`.
     - O build foi trocado com a bandeja fechada. Os anteriores (`95c4a8ef…` e `153bbfa3…`) estão em `_archive\workbench-exe-phase10-eaf03dc` e `_archive\wb-exe-phase10-eaf03dc`. Os novos são `48bf4ebb…` e `fa1cdc5d…`.
     - ✓ Você aprovou as telas e a janela. O valor do Run passou a ser `"C:\workbench\Workbench.exe" --tray`.
     - **Dicas antigas:** as do Diagnóstico, da tela Sites e do aviso do `hosts` ainda citavam "tela Nginx ▸ DNS/HTTPS/hosts". Agora apontam para "Domínios e HTTPS" (`5a7f881`).
     - **Build final, do commit `5a7f881`:**
       - `Workbench.exe` `f35edc20…`; o anterior, `48bf4ebb…`, está em `_archive\workbench-exe-phase10-ab222e9`;
       - o `wb.exe` não mudou (`fa1cdc5d…`).

## 6. Divergências e ocorrências

1. ⚠ **`wb php profile ca-bundle`** no lugar do `profile set` (seção 2.2). A janela mostra o comando para copiar, e não um diálogo próprio.
2. ⚠ **Sem `Fix::CaBundle`** (seção 2.4).
3. ⚠ **`NODE_USE_SYSTEM_CA=1`** estava no ambiente do processo do app do Claude, e não no registro. Ele mascarou o primeiro teste do Node 24, que foi refeito sem a variável.
4. ⚠ **`CURL_CA_BUNDLE`** do sistema (`HKLM`) aponta para o bundle do PostgreSQL 17, colocado pelo instalador dele. O `curl.exe` com Schannel e o PHP o ignoram. Fica para a fase 12.
5. ⚠ **WSL e Docker:** com a regra, o `*.test` também resolve para `127.0.0.1` dentro deles (o DNS do WSL passa pelo Windows). Lá dentro, esse endereço é o loopback deles.
6. ⚠ **Chrome e Edge:** com a regra, o upgrade automático para DoH fica desligado para todos os nomes (seção 1). Os nomes de fora seguem em DNS comum ao NextDNS, como o resto do Windows.
7. **O `*.localhost` no `hosts`** não foi testado (pede administrador). Com a decisão 4, ele não é usado.
8. ⚠ **Raiz falsa, primeira rodada (27/11/2026, rodada por você):** as etapas 1 a 8 passaram. Ficaram confirmados:
   - o `.localhost` no `server_name`;
   - o bundle no `curl.cainfo`;
   - o PHP e o Node com 200 em `tenant.alpha.test` e `alpha.localhost`;
   - a recusa de `example.com`;
   - o Ligar/Desligar.
   A etapa 9 falhou: ao religar o DNS, a porta 47053 estava "em uso por outro programa".
   - **Causa:** os sockets criados pelo WinSock eram herdáveis. O Nginx e os `php-cgi`, iniciados pela bandeja depois do DNS, ficaram com eles e prenderam a porta depois que o DNS parou.
   - **Correção** (commit `21fb285`): os sockets são criados não herdáveis. Um teste novo reproduz o caso com um processo filho, e a mensagem passa a nomear este processo quando o dono é o próprio Workbench.
9. **Sessão paralela:** o `.localhost` em todos os sites tinha sido proposto como sessão à parte. A seu pedido, foi feito aqui.
10. **O aviso do `hosts` depois de mudar os sites** (`wb site …`, `wb nginx config`, a janela e o IPC `WebApply`) mandava rodar o `hosts-ADMIN.ps1` mesmo com o DNS do Workbench respondendo. Agora, quando o DNS está ligado, responde e a regra NRPT aponta para ele (`dns::serves_windows`), o aviso diz que o script é opcional e só atualiza o bloco de reserva. Entra nos executáveis no próximo build.

## 7. Limpeza de fim de fase (28/11/2026)

- **Saiu:** o `target\` (12,5 GB, 18.770 arquivos), com `cargo clean`. O build o regenera.
- **Arquivos versionados:** nenhum ficou sem uso.
  - Todo `.ts`/`.tsx` de `src\` é importado; o `mock.ts` pelo import dinâmico do `api.ts`.
  - Nenhuma fixture ficou sem teste.
  - Nenhuma função pública nova do núcleo (`dns`, o bundle do `ssl`, `integration::env_vars`, `udp_endpoints`, `udp_port_owners`, `hosts_hint`, `serves_windows`) ficou sem uso.
- **Sobras não versionadas fora do `.gitignore`:** nenhuma.
- **Ficaram:**
  - `scripts\phase10\dns-ADMIN.ps1`: desfaz a regra (`-Undo`/`-Remove`) e é citado neste relatório;
  - `scripts\phase10\fake-root.ps1`: o teste da raiz falsa;
  - `dist\` e `src-tauri\gen\`: estão no `.gitignore` e o build os regenera.
- **Fora do repositório (regra 2):** ficaram os executáveis anteriores em `_archive\*-phase10*`, os `etc\ssl\sites\wbcheck.*` do teste do site novo e os backups em `data\backup\`.
