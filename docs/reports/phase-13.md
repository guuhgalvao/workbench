# Fase 13 — Relatório: Compartilhar e criar (túnel público e Novo projeto)

**Data:** 01/12/2026.

A fase trouxe duas coisas:
- **"Compartilhar":** um site local num link público, por um Cloudflare Quick Tunnel que o Workbench inicia e encerra.
- **"Novo projeto":** Laravel, WordPress ou em branco, com a pasta, o site, o banco e o `.env` feitos de uma vez.

Os dois critérios de aceite foram cumpridos no PC real.

---

## 1. Investigação (Etapa 1, resumo)

**O que havia no PC**
- O ngrok do Laragon está em `_archive\laragon\bin\ngrok`, na versão 3.39.11, assinado pela "ngrok, Inc.".
- Há um segundo ngrok, do Chocolatey (3.35.0), cujo atalho fica no PATH do sistema.
- O token do ngrok existe em `laragon.ini` e em `%LOCALAPPDATA%\ngrok\ngrok.yml`, e é o mesmo nos dois. O valor nunca foi lido para a saída.
- Não havia `cloudflared` instalado.

**Um túnel para o `https://127.0.0.1:443` não serviria.**
- O Nginx escolhe o `server` pelo `Host`.
- Mantendo o `Host` público, a requisição cai no bloco padrão e recebe 404.
- Trocando o `Host` para `<site>.test`, o Laravel monta os links com `.test`, que não abrem fora do PC.

**Decisões aprovadas**
1. **Um só túnel, o Quick Tunnel; o ngrok saiu.** Foi reavaliado a seu pedido. O Quick Tunnel não pede conta, não mostra página de aviso a quem abre o link e não tem cota de tráfego. O ngrok gratuito mostra um aviso a quem abre no navegador e limita o tráfego a 1 GB por mês. Pinggy, localhost.run e Dev Tunnels são piores para esse uso.
2. **Sem CA e sem trocar o `Host`.** Cada site compartilhado ganha uma escuta própria no Nginx: `127.0.0.1:<porta>`, em HTTP. Ela diz ao PHP `HTTPS=on`, a porta 443 e `REQUEST_SCHEME=https`.
3. **O projeto não muda.** O Compartilhar só avisa: `APP_DEBUG` ligado, `forceRootUrl`, `public\hot` e WordPress com endereço fixo.
4. **Tipos do Novo projeto:** Laravel (o esqueleto ou os kits React, Vue, Svelte e Livewire, sem as variantes WorkOS), WordPress (pt_BR por padrão) e em branco.
5. **Uma falha no meio não deixa nada pela metade em `www`.** O projeto é montado em `tmp\staging` com um diário e pode ser retomado ou descartado. O banco criado nunca é excluído sozinho.
6. **O Laragon e o token ficam onde estão.** O Laragon continua em `_archive` e o ngrok do Chocolatey fica como está.

**Origens novas (regra 5)**
- `cloudflare/cloudflared` no GitHub (API e downloads).
- `api.wordpress.org/core/version-check/1.7/`.
- Os zips do WordPress em `wordpress.org` e `br.wordpress.org`.

## 2. O que existe

**`cloudflared`** (`cloudflared.rs`, `tool::Tool::Cloudflared`)
- As versões vêm das releases do GitHub.
- O asset é o `.exe` solto. Para isso, o instalador ganhou o `Hooks::single_file`.
- O download é conferido pelo `digest` SHA-256 e pela assinatura Authenticode da Cloudflare (`winapi::authenticode_signer`, com `WinVerifyTrust` e sem rede). O `Runner::signer` permite os fakes dos testes.
- Fica fora do PATH. O `github::assets` passou a aceitar tags sem `v`, como as do cloudflared, que são datas (`2026.11.2`). Por isso as datas formam uma linha só nas atualizações.

**O túnel** (`share.rs` e o supervisor)
- É o serviço `share-<site>`, com o comando `cloudflared tunnel --no-autoupdate --loglevel info --url http://127.0.0.1:<porta>` e, opcionalmente, o `--allowed-mail`.
- O ambiente leva `USERPROFILE` e `HOME` apontados para `data\cloudflared`.
- No supervisor, o `ServiceDef::watch` lê a URL pública do log (`ServiceStatus::found`). O `ServiceDef::restart = false` evita o reinício, que daria outra URL. "Pronto" é a linha "Registered tunnel connection".
- As portas são a primeira livre a partir de `web.sharePortBase` (8900).
- Os compartilhamentos ficam em `tmp\nginx\shares.json`, apagado quando a bandeja ou o Nginx iniciam.
- Parar o Nginx encerra os túneis antes. Um site que deixa de ser servido para de ser compartilhado (`drop_unserved`, no `reconcile`).
- Uma falha do `cloudflared` vira mensagem clara, por exemplo o 429 do `trycloudflare.com`.

**Compartilhar na interface**
- Na CLI: `wb share <site> [--allowed-mail …] [--stop]` e `wb share list`, pela bandeja (IPC `share`, `unshare` e `shares`).
- Na bandeja: um submenu por site, com Abrir, Compartilhar, Copiar a URL pública e Parar de compartilhar. Os compartilhados aparecem no topo, e a URL vai para a área de transferência (`clipboard.rs`).
- Na tela Sites:
  - o botão "Compartilhar" no card de cada site;
  - a linha "Compartilhar" com o PIN por e-mail opcional;
  - "Compartilhados agora" (Copiar, Abrir e Parar, com os avisos);
  - o expander "Túnel (cloudflared)" com as versões e os limites. No primeiro uso, a tela oferece instalar o `cloudflared`.
- No Painel: o cartão "Compartilhados".

**Novo projeto** (`newproject.rs`, `wordpress.rs`)
- O fluxo é: plano, diário, depois os passos (create ou download, discover, database, env, key, migrate, front, move, site, verify).
- O Composer roda com `--no-scripts` e com o PHP do site, e em seguida o `package:discover`.
- O `ext-pcntl` e o `ext-posix` são reconhecidos, e só esses dois podem ser ignorados (`--ignore-pcntl`).
- Nos kits, o front é compilado pelo `npm ci`/`npm run build` (ou pelo pnpm) com o Node 20 ou mais novo, e o `.nvmrc` é gravado.
- O WordPress vem do zip conferido pelo `.md5`, com o SHA-256 gravado no manifesto. O `wp-config.php` tem as chaves geradas aqui e o endereço tirado do `Host`, e um mu-plugin manda o e-mail para o Mailpit.
- O banco usa a mesma regra da tela Bancos: o usuário `workbench`, com a senha só no `.env` ou no `wp-config.php`.
- O `exec::Runner::run_lines` roda o comando na pasta certa e mostra a saída linha a linha. O `Stage::Step` leva o andamento à fila.
- Na CLI: `wb new laravel|wordpress|blank <nome> …` e `wb new resume|discard`.
- No app: a tela "Novo projeto" (grupo Web, abaixo de Sites), o trabalho `Work::NewProject` na segunda thread da fila (o "Tentar de novo" retoma pelo diário) e "Novo projeto…" na bandeja.

**Diagnóstico e Limpeza**
- No Diagnóstico: `share-cloudflared-unsigned`, `share-down` (o log do túnel termina na saída do processo) e `new-project-stopped`.
- Na Limpeza:
  - um projeto parado vira o item `new-project` (Lixeira, desmarcado, ignorado enquanto o trabalho roda);
  - os logs `new-*` e `share-*` com mais de 7 dias entram nos logs antigos;
  - os downloads (`cloudflared`, `wordpress`) já estavam cobertos.

## 3. Critérios de aceite

| Critério | Resultado |
|---|---|
| Um site abre pela URL do Quick Tunnel no celular, fora da rede, e para de responder ao encerrar | **Cumprido.** Um site abriu no seu celular. Depois de `wb share <site> --stop`, a URL passou a responder 502, nenhum `cloudflared` ficou rodando e a escuta 8900 saiu do Nginx. |
| "Novo projeto Laravel" termina abrindo em HTTPS e conectado ao MySQL | **Cumprido.** Um projeto foi criado pela tela. `https://<projeto>.test/` responde 200 com o PHP 8.4.28, e o `wb db check` diz "connects". O `.env` tem o MySQL, o usuário `workbench`, o `APP_KEY`, o `APP_URL` em HTTPS e o SMTP do Mailpit. |

## 4. Como rodar e validar

- `cargo test --workspace`: 310 testes no núcleo, com código de saída 0.
  - `cloudflared` e `share`: catálogo, assinatura, URL, portas, avisos e mensagens.
  - Supervisor: um túnel falso que imprime a URL, a queda sem reinício e o bloco do Nginx.
  - `newproject` (8 testes): Composer, artisan e npm falsos, a retomada, o descarte, o pcntl, o kit e o WordPress com zip e `.md5`.
  - Diagnóstico e Limpeza.
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` e `npm run typecheck`: sem avisos.
- Assinatura real (ignorado por padrão): `WB_SIGNED_EXE=<exe> WB_SIGNED_BY=<nome> cargo test -p workbench-core signed_program -- --ignored`. Passou com o ngrok arquivado ("ngrok").
- Raiz falsa: `scripts\phase13\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`.
  - Copia a versão ativa do PHP, do Nginx e do MySQL e usa portas altas.
  - O `Scenario` usa rede real e passou inteiro:
    - o `cloudflared` foi baixado e conferido;
    - o link público mostrou `host=*.trycloudflare.com`, `https=on` e `port=443`;
    - depois do stop, o link respondeu 502;
    - os projetos em branco e Laravel com MySQL responderam 200;
    - com a bandeja morta, nenhum processo ficou.
  - À parte, matei a bandeja com um túnel aberto, e o `cloudflared` saiu junto, pelo Job Object.
- A simulação do `wb php apply-profile` nas 6 versões reais continua "Nothing to do".

## 5. PC real, um passo por vez, cada um com o seu ok

1. **Executáveis trocados.** Os antigos estão em `_archive\workbench-exe-phase12-6d53586` e `_archive\wb-exe-phase12-6d53586`.
2. **`cloudflared` 2026.11.2 instalado** em `bin\cloudflared`, com o SHA-256 `555b46c8…`, igual ao publicado, e a assinatura conferida.
3. **Compartilhar.** Você compartilhou um site pela tela e abriu no celular. Eu parei o compartilhamento com o seu ok e conferi a URL morta.
4. **Novo projeto Laravel.** Você criou um projeto pela tela, e eu conferi o site, o banco e o `.env` sem imprimir valores.

## 6. Divergências e ocorrências

- **WordPress:** o plano dizia `.sha1`. O código confere o `.md5`, também publicado ao lado do zip e já suportado (como no MySQL), e grava o SHA-256 no manifesto. A regra 5 diz exatamente isso.
- **O `laravel new` ficou fora.** O instalador passou a ser standalone, instalado em `%USERPROFILE%\.laravel`, e seria uma origem nova. Os kits vêm pelo `composer create-project laravel/<kit>-starter-kit`.
- **Um bug da fase 8:** o `wb mysql init` não criava `tmp\mysql`, o `tmpdir` do `my.ini`. No PC real a pasta já existia. Foi corrigido, e a mensagem agora mostra o primeiro `[ERROR]` em vez do "Aborting".
- **Raiz falsa:** o Workbench não aceita junção como versão. A raiz falsa passou a copiar as versões, cerca de 600 MB sem os `.pdb`. O `Cleanup` remove como link qualquer pasta de `bin` que seja junção, sem entrar nela. Isso corrigiu um risco que apareceu na primeira montagem.
- **Testes do DNS (fase 10):** cinco falharam juntos uma vez e passaram nas três rodadas seguintes. O próprio teste ocupa e libera portas aleatórias. Fica a observar.
- **A conferência visual pelo navegador não rodou:** a navegação local foi recusada. As telas foram conferidas por você no app real.
- **Sem a CA, o `APP_URL` sai em `http://`:** foi o que aconteceu na raiz falsa. No PC real ele sai em `https://`.

## 7. Limpeza de fim de fase

- **Saiu**, com o seu ok:
  - `share::stop_all`, código morto: o `web::stop` encerra os túneis, e a bandeja e o Nginx limpam o `shares.json`;
  - `target\`, com `cargo clean` (15,1 GiB);
  - a raiz falsa `%TEMP%\workbench-tests\phase13` (para a Lixeira) e as chaves `HKCU\Software\WorkbenchTest\phase13`.
- **Ficou:**
  - `.claude/launch.json`, ignorado pelo git, com a configuração `vite-node24`, porque o Node ativo no PC é o 16;
  - `docs/prompts/phase-13.md`.
- O placeholder "Compartilhar (em breve)" da barra lateral saiu durante a fase. No lugar, entrou "Novo projeto".

## 8. Pendências

- Um WordPress de verdade não foi criado no PC real; ele só foi testado com zip falso e pela simulação.
- Os kits do Laravel não foram compilados com o Node e o npm de verdade; isso ficou nos testes com fakes.
- O cliente da Cloudflare fala com o `api.trycloudflare.com` e a borda dela enquanto um site está compartilhado. Não é download, mas é tráfego para fora.

## 9. Ajustes pedidos por você (02/12/2026)

**Navegação**
- "Projetos" e, recuado, "Novo projeto" ficam logo abaixo do Painel.
- A tela Sites ganhou o botão "Novo projeto".
- A bandeja ganhou "Projetos…" no submenu Sites.

**Apps no Novo projeto**
- Next.js, Expo e Vite (React, Vue ou Svelte) são criados em `C:\workbench\apps\<nome>`, sem site nem banco, pelo criador oficial:
  - pnpm (padrão): `pnpm create next-app|expo-app|vite <nome> …`;
  - npm (opção): `npm exec --yes --package=create-…@latest -- create-… <nome> …`.
- O criador roda em `tmp\staging\new-<nome>` com o alvo `<nome>`, então o `name` do `package.json` sai certo. Depois um rename leva a pasta para `apps`.
- O Vite ganha a instalação em seguida. O Node usado (20 ou mais novo) vai para o `.nvmrc`.
- Na CLI: `wb new next|expo|vite <nome> [--template] [--npm] [--node]`.
- Conferido de verdade na raiz falsa:
  - Next 16.4.6 com pnpm: o `--yes` não perguntou nada;
  - Vite + Vue com npm e `--no-interactive`: o pacote tem o nome do projeto, com `node_modules`, `.nvmrc` e o lockfile certo.

**Tela Projetos e `wb project list`**
- Lista as pastas das raízes dos sites e de `apps`.
- Para cada uma, mostra:
  - o tipo e a versão (Laravel pelo `composer.lock`, WordPress, Next, Expo, Vite, Nuxt, Astro, Node, PHP);
  - o site, o Node pedido e o instalado que atende;
  - o gerenciador de pacotes, pelo lockfile, e o comando de dev, copiável;
  - o banco do `.env`, sem senha;
  - o Git (branch e arquivos alterados, com `--no-optional-locks`).
- Ações: abrir a pasta, o VS Code e o terminal (com o PHP do site ou o Node do projeto); gravar o `.nvmrc`, com confirmação.
- No PC real (só leitura) leva cerca de 2,7 s: 25 sites e os apps.

**Barras de progresso**
- **A causa:** a barra da fila só tinha valor no download. Os outros estágios mostravam uma faixa fixa de 1/3, só piscando, que saltava para o fim. Além disso, a fila podia segurar a mudança de passo, sem emitir a última atualização depois de uma pausa.
- **Agora:**
  - um percentual único por estágio (`stagePercent`): instalação por faixas (download até 70 %, extração até 90 % pelos arquivos, conferências), Novo projeto por passos, Limpeza e bancos por itens ou bytes;
  - sem total conhecido, uma faixa desliza;
  - a extração relata os arquivos (`Stage::Extracting { done, total }`);
  - a fila emite a troca de passo na hora, e o que ficou retido no fim dos 200 ms;
  - a cópia do MySQL recomeça do zero.

**PC real:** os executáveis foram trocados. Os antigos estão em `_archive\workbench-exe-phase13-0dfd514` e `_archive\wb-exe-phase13-0dfd514`.

## 10. Segundos ajustes (02/12/2026)

**Barra do Novo projeto**
- **A causa:** os passos não tinham peso. Um app tem dois (`create` e `move`), e a barra ficava em 25 % durante todo o `pnpm create`, saltando para o fim.
- **Agora:** cada passo tem uma faixa pelo seu peso (o `create` de um app vai de 0 a 85 %), enviada no `Stage::Step` (`from`, `to`) com as linhas que o comando já escreveu (`lines`). O front (`useSmoothPercent`, `src/lib/progress.ts`) avança dentro da faixa pelo tempo e pelas linhas, sem passar de 92 % dela, nunca volta e, no fim, corre até 100 % e fica cheia.

**Depois de criar:** o cartão do projeto criado aparece na tela Novo projeto, já aberto, com as ações da lista de Projetos (Rodar, Abrir, VS Code, Pasta, Terminal) e o atalho para a tela Projetos.

**Navegação e busca**
- O "Novo projeto" saiu da barra lateral; abre pelos botões das telas Projetos e Sites e pelo "Novo projeto…" da bandeja.
- Em Projetos, os apps vêm antes dos sites.
- A tela Sites ganhou a busca pelo nome e pelos domínios.

**Pendências:** o ícone ao lado do nome diz qual é (aviso para problema, informação para Git com alterações), e a primeira linha do projeto aberto é "Pendências", com o que fazer: arquivos não commitados (com a branch), Node pedido e não instalado ou não entendido, e os problemas do site (pasta pública, PHP, domínio repetido, nome).

**Rodar:** abre o Windows Terminal na pasta com o Node do projeto (e o PHP do site) e roda o comando de dev. Só roda o comando que o núcleo calculou dos arquivos do projeto (`pnpm dev`, `composer run dev`…), nunca um texto da tela.

**Excluir projeto** (telas Projetos e Sites, `wb project delete`)
- A pasta vai para a Lixeira. Antes, o `node_modules` e o `vendor` saem de vez, porque são recriados e não caberiam na Lixeira.
- Num site, cada item com a sua caixa, marcada por padrão:
  - o banco, com backup antes, **só** quando é local e do Workbench: `DB_CONNECTION` MySQL ou PostgreSQL, `DB_HOST` no loopback, `DB_PORT` na porta do servidor do Workbench, e nenhum outro projeto usa o mesmo banco (sua regra);
  - o usuário próprio do banco, quando nenhum outro projeto o usa;
  - a configuração do site (entrada do `sites.json`, certificados e regras);
  - os logs.
- Fora da regra, o diálogo diz que o banco não é do Workbench e fica, e por quê: um app, outro host, outra porta, SQLite, ou outro projeto que usa o mesmo banco.
- **Recusas, antes de qualquer coisa:** a pasta em uso (um rename de teste: terminal, editor ou servidor de dev abertos nela), a pasta do próprio Workbench, uma pasta fora da lista e uma pasta que, sem as dependências, não cabe na Lixeira.
- A ordem: compartilhamento, banco, dependências, pasta, Nginx, certificados, regras e logs. Uma falha para o trabalho e diz o que já foi feito, e o backup fica.
- O diálogo pede o nome digitado. O progresso aparece na fila "Exclusões" da tela.

**Testes:** `projects::tests` cobre as pendências, o banco só quando é local e do Workbench (outro host, outra porta, SQLite, um banco usado por dois projetos e um app ficam de fora), o usuário compartilhado, as recusas e a exclusão de um site numa raiz falsa (o que vai para a Lixeira, o que sai de vez, o `sites.json`), além das opções desmarcadas.

**PC real:** os executáveis foram trocados. Os anteriores estão em `_archive\workbench-exe-phase13-before-cba2ea2` e `_archive\wb-exe-phase13-before-cba2ea2`.
- Você conferiu todos os ajustes na tela e criou um app React de teste, o `testereact001`, vendo a barra avançar até o fim e o cartão com as ações.
- Com o seu ok para esse projeto, ele foi excluído pelo `wb project delete testereact001 --apply`: a pasta e o log `new-testereact001.log` foram para a Lixeira, e o `node_modules` (97,6 MB) saiu de vez. Era um app, então nenhum banco ou site foi tocado.
