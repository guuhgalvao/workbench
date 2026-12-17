# Fase 12 — Bancos: PostgreSQL gerenciado e interface de banco

Leia antes:
- `CLAUDE.md` (a conversa comigo é sempre em português do Brasil; commits e código em inglês), sobretudo as regras 2 (com as exceções da fase 11), 4 (administrador) e 5 (origens de download);
- em `docs/plan.md`, a seção "Fase 12" (com a pesquisa dos clientes de banco e o caminho misto decidido em 24/11/2026) e a "Fases seguintes" (as regras que valem para todas as fases, inclusive a limpeza de fim de fase);
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-8.md`: o supervisor, o Job Object, a parada limpa do `mysqld`, a migração dos dados do Laragon com inventário antes e depois, a senha do root (DPAPI, `MYSQL_PWD`) e o que deu errado nos testes reais;
  - `phase-9.md` e `phase-10.md`: os serviços na bandeja, o Painel, o Diagnóstico e as lições (sockets herdáveis, nomes 8.3, `ConvertTo-ArgText`);
  - `phase-11.md`: a Limpeza, que ganha as fontes desta fase, e a seção 6 (a Lixeira com itens grandes, programas carregados).

Hoje o PostgreSQL 17 roda como serviço do Windows (`postgresql-x64-17`, início automático), fora do Workbench. Ele escuta em `0.0.0.0:5432` e `[::]:5432`, e os dados ficam em `C:\Program Files\PostgreSQL\17\data`. O Painel só mostra o estado dele. Os bancos do MySQL e do PostgreSQL são abertos pelo HeidiSQL, à parte.

Esta fase traz o PostgreSQL para o Workbench, como o MySQL da fase 8, e cria uma tela "Bancos" para o dia a dia, com o Beekeeper Studio como cliente externo, aberto já conectado.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não pare, não reconfigure nem desinstale o serviço do Windows. Não baixe nada nem rode `initdb`, `pg_dumpall` ou `psql` contra o serviço atual. Pode ler a configuração, os registros de eventos, o estado do serviço e as pastas, e abrir sockets em portas de teste. O que exigir a senha do `postgres` ou administrador, gere como comando ou script para eu rodar.

**Estado atual neste PC**
- O serviço `postgresql-x64-17`:
  - a versão exata, a conta (`NETWORK SERVICE`?), o caminho do executável e da pasta de dados;
  - as permissões da pasta de dados, e o que o meu usuário consegue ler sem administrador;
  - o `postgresql.conf` e o `pg_hba.conf` (endereços, porta, método de autenticação), sem imprimir segredos;
  - o tamanho dos dados, as extensões instaladas, os bancos e os papéis (pelo que der para ver sem senha; o resto, um comando para eu rodar).
- Quem usa o PostgreSQL hoje: os `.env` dos projetos em `www` e `apps` (só os nomes das chaves `DB_CONNECTION`/`DB_HOST`/`DB_PORT` e se apontam para `pgsql`, nunca os valores de senha), e se algum container do Docker também usa a porta 5432.
- O HeidiSQL (`heidiSQL.config.txt` na raiz): quais conexões existem, sem senhas, para saber o que o Beekeeper Studio precisa substituir.

**PostgreSQL no Workbench**
- **Binários:** o zip "binaries" da EnterpriseDB, sem instalador e sem serviço.
  - O host e o caminho exatos (para a regra 5), como listar as versões e o que ela publica para conferir o download (checksum, assinatura). Sem nada publicado, o modelo do MySQL e do Nginx: o SHA-256 do primeiro download no manifesto.
  - O que vem no zip (pgAdmin, StackBuilder, documentação) e o que pode ficar de fora para economizar espaço.
  - A versão: 17 (a mesma dos dados) ou 18. Diga o que muda para os projetos.
- **Pastas:** `bin\postgresql\postgresql-<versão>-windows-x64` com a junção `current`; os dados em `data\postgresql\<major>`; o log em `data\logs\postgresql.log` (com a rotação do supervisor).
- **Serviço do supervisor:** `postgres.exe -D …` filho da bandeja, no Job Object, só em `127.0.0.1` e `::1`, na porta 5432 (configurável em `data\settings.json`; testes numa porta alta).
  - A parada limpa: o `pg_ctl stop -m fast` (ou o sinal que ele usa no Windows), conferida no log ("database system is shut down"). O que o supervisor faz se ela não vier.
  - Os processos filhos do `postmaster` ficam no Job? Matar a bandeja não deixa `postgres.exe` rodando?
  - Os handles herdáveis (a lição dos sockets da fase 10).
- **Senha do `postgres`:** o modelo do MySQL (pedida a cada uso, "Lembrar neste PC" pelo DPAPI), entregue só pelo ambiente (`PGPASSWORD`) ou pela entrada, nunca na linha de comando ou em arquivo. Diga se o `pg_hba.conf` do Workbench usa `scram-sha-256` ou `trust` no loopback, e por quê.
- **PATH:** `bin\postgresql\current\bin` (`psql`, `pg_dump`) na integração, e o que isso muda para quem tem o PG 17 do Windows no PATH hoje.

**A migração do PG 17**
- (a) recomendado no plano: `pg_dumpall` do serviço atual (com a minha senha, no meu console), `initdb` novo e restauração. Não exige administrador para ler os dados e permite ir para o 18.
- (b) cópia da pasta de dados com o serviço parado: exige administrador e prende no 17.
- Em ambos: inventário antes e depois (bancos, tabelas, linhas, extensões, papéis), como `wb mysql inventory`/`compare`.
- O serviço do Windows: só depois da conferência, um script elevado (eu rodo) o muda para início manual e o para, com simulação por padrão, `-Apply` e `-Undo`. Nada é desinstalado, e a pasta dele fica como caminho de volta.
- O que acontece no meio (as duas instâncias na porta 5432), e a ordem segura.

**A tela "Bancos" (o que só o Workbench sabe fazer)**
- Os bancos do MySQL e do PostgreSQL: tamanho e quantidade de tabelas.
- Criar banco e usuário para um projeto, com uma senha gerada, e mostrar (ou gravar, com a minha confirmação e um backup) as chaves do `.env` do projeto.
- Importar e exportar `.sql` (`mysql`/`mysqldump`, `psql`/`pg_dump`), com progresso na fila.
- Os backups: onde ficam (`data\backup\postgresql\…`), e como a retenção da fase 11 os trata.
- "Abrir no cliente" (o Beekeeper Studio).
- Usa os clientes já instalados, sem dependência nova. Traga o esboço, no modelo de "Domínios e HTTPS" e "Limpeza": cada parte num expander, sem listas longas abertas.

**O cliente externo: Beekeeper Studio Community**
- Instalado como ferramenta (`bin\beekeeper\…`, `digest` do GitHub, `wb beekeeper install|update|remove`), pelo modelo do Mailpit.
- Confira no próprio programa, e não pela documentação:
  - onde a versão portátil grava (o objetivo é `data\beekeeper`, nunca o `%APPDATA%`); se não der, eu decido;
  - como abrir já conectado sem gravar a senha em texto puro (linha de comando, URL, arquivo temporário apagado logo depois?);
  - se ele se atualiza sozinho, e como desligar isso.
- **Reavaliar o PlatypusDB** (Tauri 2 + React, modo portátil): versões, zip portátil, estabilidade. Se tiver amadurecido, traga a comparação.

**Integração com o que existe**
- O Painel: o PostgreSQL deixa de ser "só estado" e vira um serviço como o MySQL.
- O Diagnóstico: achados novos (porta 5432 ocupada pelo serviço do Windows, dados sem inventário, senha não lembrada…).
- A Limpeza (fase 11): os backups e os logs rotacionados do PostgreSQL entram nas fontes, e os dados (`data\postgresql`) ficam intocáveis, como `data\mysql`.
- A CLI: `wb postgres list|current|use|available|install|update|remove|status|shell|init|migrate|inventory|compare|backup|password …`, tudo simulado sem `--apply` quando altera.

**Origens novas de download** (regra 5), só com a minha aprovação:
- a EnterpriseDB, no host e no caminho exatos dos binários;
- o GitHub, só no caminho `beekeeper-studio/beekeeper-studio` (releases), com os hosts de redirecionamento já aceitos.

**Decidir** — traga a sua recomendação para cada um:
1. A versão do PostgreSQL do Workbench: 17 ou 18.
2. A migração: `pg_dumpall` + restauração (a) ou cópia da pasta (b).
3. A conferência do download da EnterpriseDB: o que ela publica, ou o SHA-256 no manifesto.
4. A autenticação no loopback (`scram-sha-256` ou `trust`).
5. A tela "Bancos": o que entra agora e o que fica para depois (por exemplo, gravar o `.env` direto ou só mostrar).
6. O Beekeeper Studio: portátil fora do `%APPDATA%`, como abrir conectado, e se o PlatypusDB o substitui.
7. O destino do HeidiSQL e do `heidiSQL.config.txt` (ficam, ou vão para `_archive` quando o Beekeeper estiver em uso).

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o catálogo e a instalação do PostgreSQL (`ToolSpec`/`Hooks`, como o MySQL), com testes no servidor falso;
  2. o serviço no supervisor (início, parada limpa, Job Object, porta ocupada), com teste numa porta alta;
  3. `initdb`, a senha e o inventário;
  4. a migração (o meu console para a senha), com inventário antes e depois;
  5. o script elevado do serviço do Windows, testado só em simulação, nunca aplicado por você;
  6. a tela "Bancos" e as operações (criar banco e usuário, importar, exportar, backup);
  7. o Beekeeper Studio (instalação, pasta portátil, abrir conectado);
  8. o Painel, o Diagnóstico, a Limpeza, a CLI e a bandeja.
- Os testes das fases anteriores têm de continuar passando, e a simulação de `wb php apply-profile` nas 6 versões reais tem de continuar "Nothing to do".
- Testes automáticos usam raiz falsa, chaves falsas e **portas altas** (nunca 5432, 3306, 80, 443, 53, 1025 e 8025), nunca o serviço do Windows nem os dados reais.
- **Raiz falsa** (`scripts\phase12\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, no modelo das fases anteriores): o PostgreSQL baixado de verdade (com o meu ok para o download), um banco de exemplo restaurado de um `.sql`, inventário antes e depois, a bandeja morta sem deixar `postgres.exe` e o Beekeeper aberto conectado.
- **Cada passo no PC real é confirmado por mim, um por um:**
  1. trocar os executáveis;
  2. o download e a instalação do PostgreSQL;
  3. o `initdb` e a senha;
  4. o `pg_dumpall` do serviço atual (eu rodo, com a minha senha);
  5. a restauração e a comparação dos inventários;
  6. o script elevado do serviço do Windows (eu rodo);
  7. a troca de porta ou de endereço, se houver;
  8. o Beekeeper Studio;
  9. a tela "Bancos" com um projeto de verdade.
- **Lições das fases anteriores:**
  - no PowerShell 5.1, o `Start-Process` não põe aspas nos argumentos, e o caminho do usuário tem espaço (`%USERPROFILE%\…`): use o `ConvertTo-ArgText`;
  - no PowerShell, não dê a funções nomes de aliases (`R` é `Invoke-History`, e a função nunca roda);
  - os scripts são só ASCII e rodam no Windows PowerShell 5.1; numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
  - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa), e variáveis novas do ambiente do usuário não chegam ao seu shell;
  - processos filhos herdam handles herdáveis (os sockets do DNS ficaram presos ao nginx na fase 10);
  - a Lixeira: o crate `trash` abre um diálogo e espera quando o item não cabe; a `RecycleBin` do Workbench recusa antes, e nada de dados de banco vai para a Lixeira;
  - comandos de ferramentas recebem a pasta exata na linha de comando, e não só pelo ambiente (fase 11: `--store-dir`, `--cache`);
  - `git status` regrava o índice: use `--no-optional-locks`;
  - confira no próprio programa e no próprio Windows, e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
  - não imprima conteúdo pessoal na saída: senhas, valores de `.env`, conteúdo dos bancos, backups;
  - feche a bandeja real antes de abrir a da raiz falsa.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- O visual segue o das telas "Domínios e HTTPS" e "Limpeza". A aprovação final é minha, no app rodando.
- **No fim:** a limpeza de fim de fase (lista com o motivo de cada item, e só o que eu aprovar sai), e o `CLAUDE.md` passa a citar o PostgreSQL, a tela "Bancos" e o Beekeeper Studio.

## Critérios de aceite

Os da Fase 12 em `docs/plan.md`.

## Limites

- Nada que exija administrador: parar ou reconfigurar o serviço do Windows, ler a pasta de dados dele, e qualquer outra coisa assim, vira um script elevado que eu rodo, com simulação por padrão, `-Apply` e `-Undo`.
- O serviço `postgresql-x64-17` nunca é desinstalado, e a pasta dele em `C:\Program Files\PostgreSQL\17` não é tocada.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2. `data\mysql`, `data\postgresql`, `data\mailpit` e `data\secrets` são intocáveis, também pela Limpeza.
- Não inicie, pare nem configure o MySQL, o PostgreSQL (do Workbench ou do Windows) ou o Docker sem me perguntar.
- Nenhuma senha na linha de comando, em arquivo, em log ou na saída.
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.

## Entrega

`docs/reports/phase-12.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase 13.
