# Fase 12 — Relatório: Bancos (PostgreSQL gerenciado e a tela "Bancos")

Data: 30/11/2026 (investigação, plano, código e raiz falsa).

**Resultado: o código está pronto e testado na raiz falsa, com o PostgreSQL 18.7 e o PostGIS 3.7.0 reais. Os passos no PC real (seção 5) ainda não foram feitos: cada um espera o seu ok. A limpeza de fim de fase (seção 7) vem depois deles.**

- **O que a fase traz:**
  - o PostgreSQL como serviço do Workbench (binários da EDB, cluster em `data\postgresql\18`, supervisor, senha SCRAM);
  - o PostGIS dentro da versão;
  - a migração de outro servidor, com inventário antes e depois;
  - a tela "Bancos" e a tela "PostgreSQL";
  - `wb postgres …` e `wb db …`;
  - os achados `postgres-*` do Diagnóstico e as fontes novas da Limpeza;
  - o script elevado do serviço do Windows e a raiz falsa da fase.
- **Testes automáticos:** 283 no núcleo (mais 4 ignorados, que pedem programas reais), CLI e app. O clippy está sem avisos, o `cargo fmt` em dia e o `tsc` limpo.
- **Teste real** (`real_postgres`, com `WB_PG_BIN`, portas 47432/47433): passou.
- **Raiz falsa:** `scripts\phase12\fake-root.ps1 -Action Scenario` passou inteira (seção 3).
- **Não reconferido nesta fase:** a simulação de `wb php apply-profile` nas 6 versões reais. Nada do PHP mudou.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. Investigação (Etapa 1, resumo)

O plano aprovado tem os achados completos; as decisões estão em `docs/plan.md` ("Decidido na Etapa 1").

- **O serviço `postgresql-x64-17`:**
  - PostgreSQL 17.11, conta `NetworkService`, início automático;
  - escuta em `0.0.0.0:5432` e `[::]:5432`;
  - 465 MB de dados.
- **Os bancos** (o comando que você rodou):
  - um banco de desenvolvimento (208 MB), com **PostGIS 3.6.2** e `unaccent`;
  - um banco de testes (25 MB), com **PostGIS 3.6.2**;
  - todos em `UTF8` e `Portuguese_Brazil.1252`;
  - papéis: `postgres` e `db`, ambos superusuários com senha SCRAM.
- **`pg_hba.conf`:** `trust` em `127.0.0.1` e `::1`. Hoje ninguém precisa de senha pelo loopback.
- **Quem usa o PostgreSQL local:** só um projeto de `www`. Os outros `pgsql` são remotos. O Docker não usa a 5432.
- **HeidiSQL:** 8 sessões, todas remotas. Não foi tocado.
- ⚠ **Correção de um achado do plano:**
  - `C:\Program Files\PostgreSQL\17\bin` está no PATH do **usuário** (posição 14), e não no do sistema.
  - Como o `wb integrate` põe as entradas do Workbench no início, o `psql` do Workbench vence sem mexer nessa entrada.
  - Por isso o script elevado não altera PATH nenhum.

## 2. O que existe

**Núcleo (`crates/workbench-core`)**
- **`postgres`:**
  - o catálogo pela página de binários da EDB;
  - o `.sha256` conferido;
  - pgAdmin, StackBuilder, documentação e símbolos não são extraídos: ficam 158 MB, contra mais de 1 GB do zip completo;
  - versões de dois números (`18.7`), com `Version::short`;
  - a linha de comando do servidor: só loopback, log em inglês, `logging_collector=off`.
- **`service`:**
  - `Stop::PgSignal`: o mesmo sinal "fast" do `pg_ctl`, pelo pipe `pgsignal_<pid>`, sem processo extra;
  - `ServiceDef::ready_line` (⚠ veja a seção 6);
  - `Supervisor::in_job`.
- **`postgres_data`:**
  - o `initdb` roda em staging;
  - a senha do `postgres` é gravada pelo `postgres --single`, sem rede, já como verificador;
  - o `pg_hba.conf` é só `scram-sha-256`;
  - a porta fica em `data\settings.json`.
- **`postgres_client`:**
  - consultas pelo `psql --csv`, com o SQL pela entrada em UTF-8;
  - inventário: papéis com o tipo de senha (nunca o hash); por banco, dono, codificação, locale, extensões, tabelas com linhas e um hash do conteúdo que não depende da ordem, sequências, views, funções e triggers;
  - comparação, backup;
  - a migração: `migrate_dump` só lê o outro servidor; `migrate_restore` não substitui nada e devolve ao `postgres` a senha do Workbench.
- **`scram`:** HMAC e PBKDF2 sobre o `sha2`, conferidos com os vetores das RFC 4231, 7914 e 7677. As senhas são geradas pelo `BCryptGenRandom`.
- **`postgis`:**
  - os pacotes de `download.osgeo.org/postgis/windows/pg18/`, com o `.md5` conferido e o SHA-256 no manifesto;
  - a cópia por cima da versão, com backup do que substitui e `postgis.json`;
  - `GDAL_DATA` e `PROJ_DATA` para o servidor;
  - uma atualização do PostgreSQL leva o mesmo pacote.
- **`dbtools`:**
  - lista dos bancos;
  - criar banco e usuário para um projeto: nomes a partir da pasta, senha de 24 letras e números, no PostgreSQL só como verificador;
  - `.env` com diff mascarado e backup;
  - importação com progresso, exportação que nunca sobrescreve;
  - conferência das conexões dos projetos, sem mostrar valores.
- **Outros:** `doctor\postgres`, `secret::Secret::Postgres` e as fontes da Limpeza.

**CLI:** `wb postgres …` (incluindo `migrate dump|restore` e `postgis`) e `wb db list|create|import|export|check`.

**App:**
- `postgres.rs`, `databases.rs` e `picker.rs` (seletores nativos de pasta, abrir e salvar);
- a fila roda importação, exportação e backup na segunda thread, a da Limpeza;
- a bandeja mostra o PostgreSQL no submenu Serviços.
- As telas:
  - "Bancos": os servidores com seus bancos, novo banco para um projeto, conferir conexões, backups;
  - "PostgreSQL": serviço, cluster, PostGIS, porta, senha, migração, backups, versões;
  - as duas ficam no grupo "Bancos" da barra lateral, junto com o MySQL;
  - o Painel mostra o serviço do Windows só enquanto ele estiver automático ou rodando.

**Scripts:**
- `scripts\phase12\pg-service-ADMIN.ps1`: elevado, você roda. Simulação por padrão, `-Apply` e `-Undo`; recusa sem uma migração conferida. Testado só em simulação.
- `scripts\phase12\fake-root.ps1`.

**Origens novas** (regra 5, no `CLAUDE.md`):
- `www.enterprisedb.com/download-postgresql-binaries`;
- `get.enterprisedb.com/postgresql/`;
- `download.osgeo.org/postgis/windows/pg18/`.

## 3. Critérios de aceite

| Critério | Raiz falsa | PC real |
|---|---|---|
| O PostgreSQL do Workbench sobe com os dados restaurados, e o inventário confere | Passou: "The same data: 2 databases, 1 tables, 2000 rows", com PostGIS e unaccent; e 500 linhas e 3 pontos no teste real, com `ST_Transform` e `unaccent` funcionando | Passou (01/12): "The same data: 3 databases, 248 tables, 677751 rows, every table hash and sequence" |
| O serviço do Windows fica em início manual e parado | Script testado em simulação | Passou: `Stopped`, `Manual` (backup em `data\backup\20261201-113314-pg-service`) |
| Matar o Workbench não deixa `postgres.exe` | Passou: a bandeja morta não deixou nenhum `postgres.exe`; os filhos do postmaster estão no Job (teste real) | Não repetido no PC real: a bandeja só foi fechada com os serviços já parados. O código é o mesmo da raiz falsa. |
| A tela "Bancos" cria banco e usuário no PostgreSQL | Passou: CLI, teste real e a tela com os dados de exemplo | Passou: criado por você na tela (antes dos ajustes da seção 8) |
| A tela "Bancos" cria banco e usuário no MySQL | Passou no teste real novo `real_mysql` (um servidor novo na 47306, com os binários do PC só executados) | Passou: criado por você na tela, com o usuário `workbench` (01/12) |

## 4. Como rodar e validar

```powershell
cargo test --workspace
$env:WB_PG_BIN = "$env:TEMP\workbench-tests\pg12-real\bin\postgresql\postgresql-18.7-windows-x64"; cargo test -p workbench-core real_postgres -- --ignored
.\scripts\phase12\fake-root.ps1 -Action Setup -Apply
.\scripts\phase12\fake-root.ps1 -Action Scenario -Apply
.\scripts\phase12\fake-root.ps1 -Action Cleanup -Apply
```

- O teste real e a raiz falsa usam as portas 47432 e 47433, nunca a 5432.
- Feche a bandeja real antes do cenário.
- `-Exe` e `-WbExe` apontam para os builds; o padrão é `target\release`.

## 5. PC real, um passo por vez, cada um com o seu ok

Ordem segura: a porta 5433 é temporária, porque o PostgreSQL usa `SO_EXCLUSIVEADDRUSE` e não divide a 5432 com o serviço do Windows.

1. Trocar os executáveis (`Workbench.exe` e `wb.exe`, build release). **Feito (30/11).**
2. `wb postgres install 18.7 --apply`, `wb postgres use 18.7`, `wb postgres postgis install --apply` e `wb integrate --apply`. **Feito:** SHA-256 conferido; PostGIS 3.7.0 com 7 DLLs substituídas (backup em `data\backup\20261130-190115-postgis`); `bin\postgresql\current\bin` na posição 0 do PATH do usuário, à frente do `PostgreSQL\17\bin`.
3. `wb postgres config --port 5433 --apply`, criar o cluster (tela PostgreSQL ou `wb postgres init --remember --apply`) e iniciar pela bandeja. **Feito:** só `127.0.0.1` e `::1`, `pg_hba.conf` só com `scram-sha-256`.
4. **Você roda** `wb postgres migrate dump --from-port 5432 --apply`. Com o `trust` de hoje, não pede senha. Entre este passo e o 7, não use o projeto que usa o PostgreSQL. **Feito por você:** 3 bancos, 248 tabelas, 677.751 linhas, 19,7 MB em `data\backup\postgresql\20261130-194237-migrate`.
5. `wb postgres migrate restore <pasta> --apply`: tem de dar "The same data". **Feito, na segunda tentativa** (seção 6): "The same data"; o PostGIS foi de 3.6.2 para 3.7.0.
6. "Conferir conexões dos projetos" contra a 5433; depois, **você roda** `pg-service-ADMIN.ps1 -Apply` num PowerShell elevado. **Feito:** o `.env` do projeto usava o `postgres` com uma senha diferente da do Workbench; você deu ao `postgres` do Workbench a senha do `.env` (`wb postgres password set`), e as duas conexões dele entraram. Depois, o script.
7. `wb postgres config --port 5432 --apply` e reiniciar pela bandeja. **Feito:** `wb db check` mostra o projeto conectando.
8. O Diagnóstico sem `postgres-*`. **Feito:** 0 erros, 0 avisos, 0 notas.
9. A tela "Bancos" com um projeto de verdade, no MySQL e no PostgreSQL. **Feito por você no PostgreSQL**; os ajustes que você pediu estão na seção 8. Falta repetir com eles, no MySQL e no PostgreSQL.

⚠ **Os papéis vêm com a senha que têm no PG 17.** Lá o `trust` aceitava qualquer senha; aqui, com SCRAM, um `.env` com a senha errada passa a ser recusado. O passo 6 confere isso antes da troca de porta.

## 6. Divergências e ocorrências

- ⚠ **Beekeeper Studio fora da fase** (sua decisão de 30/11/2026). A origem do GitHub dele não foi aberta, e o critério de aceite dele saiu.
- ⚠ **PostGIS incluído:** os bancos de um projeto com dados geográficos usam. Origem aprovada por você em 30/11/2026.
- ⚠ **Porta e endereço:** o plano previa um `workbench.conf` incluído no `postgresql.conf`. A porta, o endereço e o log foram para a linha de comando do `postgres.exe`, porque assim nenhum `postgresql.conf` nem `ALTER SYSTEM` os muda.
- ⚠ **O pacote do PostGIS substitui 7 DLLs da EDB** (OpenSSL, curl, zlib, iconv, lz4, zstd), como o StackBuilder faz. As originais ficam em `data\backup\<ts>-postgis`, e a lista em `postgis.json`. O servidor e os clientes funcionaram com elas nos testes.
- ⚠ **Prontidão:** o PostgreSQL abre a porta antes de aceitar sessões ("the database system is starting up"). O supervisor agora também espera a linha "ready to accept connections" (`ServiceDef::ready_line`).
- ⚠ **Acentos no `psql -c`:** a linha de comando do Windows chega ao `psql` na página ANSI (1252), e um `ã` quebrava. As consultas vão pela entrada padrão, em UTF-8.
- ⚠ **Importar com PostGIS:**
  - Importar como o dono do banco falha no `CREATE EXTENSION postgis`, que exige superusuário.
  - Agora a importação roda como `postgres`, e depois os objetos criados passam para o dono do banco (`pg_adopt`: esquemas, tabelas com as suas sequências, views, funções e tipos; os das extensões, não).
- ⚠ **Senha pelo pipe:** o `read_hidden_line` aceita a senha por pipe, para os cenários, nunca pela linha de comando. O Windows PowerShell deste PC começa o pipe com um BOM, que é retirado.
- ⚠ **Handles herdáveis:** não houve um teste específico (DNS e Nginx parados com o PostgreSQL rodando). A raiz falsa rodou com o DNS desligado.
- A comparação trata como notas, e não como diferenças, duas mudanças esperadas: a senha do `postgres` do Workbench e o locale do banco `postgres`, que já existia.
- O `CURL_CA_BUNDLE` do `HKLM` aponta para o bundle do PG 17. Ficou como está: o arquivo continua no lugar.
- ⚠ **A primeira restauração no PC parou depois dos papéis** (30/11): o `globals.sql` do `pg_dumpall` traz a senha do `postgres` do outro servidor, e a senha que o Workbench conhecia deixou de valer. O teste real não pegou porque o `postgres` da origem não tinha senha. Correção (`2fe202b`): o `ALTER ROLE` do superusuário vai sem a senha (`globals_for`), os papéis que já existem são esperados, e a origem do teste real ganhou senha. A recuperação foi o comando novo `wb postgres password reset` (modo monousuário, com o servidor parado), que você rodou. A segunda restauração deu "The same data".
- ⚠ **O servidor de teste do MySQL:** no Windows, o `mysqld` é um monitor que inicia o servidor como filho; matar o monitor deixou o filho na 47306 na primeira execução do teste novo. Ele foi encerrado, e o teste agora para o servidor com `mysqladmin shutdown`.

## 7. Limpeza de fim de fase

Feita em 01/12/2026, com o seu ok item por item.

- **Sobras não versionadas fora do `.gitignore`:** nenhuma.
- **Saíram** (código que nada fora dos testes usava, achado por uma varredura das funções `pub` do núcleo e dos `export` do front):
  - `scram::is_verifier` (fase 12): o teste confere o prefixo `SCRAM-SHA-256$4096:` direto;
  - `semver::Range::best` (fase 7), com o seu teste;
  - `mysql_data::verify_copy` (fase 8): virou uma função do módulo de testes, e a conferência do SHA-256 de cada arquivo copiado continua no teste da cópia;
  - `profile::expected_modules` (fases 4 e 5): nada o usava;
  - `countSeverities` em `src/lib/utils.ts`: nenhuma tela usava.
- **`target\`:** 13,9 GB (debug 11,8 GB, release 2,1 GB), apagado com `cargo clean` depois do último commit. Os executáveis em uso já estavam em `C:\workbench`.
- **Ficaram:**
  - os tipos de `src/lib/api.ts` exportados e usados só no próprio arquivo, porque são o contrato com os comandos do app;
  - `scripts\phase12\pg-service-ADMIN.ps1`, que desfaz a parada do PG 17 (`-Undo`), e `scripts\phase12\fake-root.ps1`, o cenário da fase;
  - `%TEMP%\workbench-tests\pg12-real` (PostgreSQL 18.7 e PostGIS baixados), fora do repositório, reaproveitado pela raiz falsa e pelo teste real.

## 8. Ajustes pedidos por você depois do passo 9 (01/12/2026)

- **Projeto opcional:** um banco pode ser criado só com o nome, sem projeto; com projeto, o nome vem da pasta e as chaves podem ir para o `.env`.
- **Um usuário do Workbench para todos os bancos** (o padrão, em cada servidor): `workbench`, criado no primeiro banco novo, com uma senha gerada e lembrada no DPAPI (`data\secrets\mysql-workbench.dpapi`, `postgres-workbench.dpapi`). Na primeira versão ele só alcançava os bancos que criava; depois do seu teste (01/12) ele passou a ter acesso a todos os bancos, os que existem e os futuros: `ALL PRIVILEGES ON *.*` sem `GRANT OPTION` no MySQL (em `localhost`, `127.0.0.1` e `::1`) e `SUPERUSER` no PostgreSQL (o que também cobre o `CREATE EXTENSION postgis`). No PostgreSQL ele continua dono de cada banco novo.
- **Os outros usuários** aparecem em "Usuário do Workbench", com "Excluir…" (`wb db drop-user`). No MySQL o usuário sai de todos os hosts; no PostgreSQL, o que ele tem em cada banco (e os bancos de que é dono) passa antes para o `workbench` (`REASSIGN OWNED`, depois `DROP OWNED`).
- **No PC real (01/12, com o seu ok):**
  - Backup de todos os bancos do PostgreSQL antes: `data\backup\postgresql\20261201-135852`.
  - O `workbench` ganhou acesso a todos os bancos nos dois servidores; conferido em dois projetos do MySQL e nos dois bancos do PostgreSQL.
  - O `phpunit.xml` do projeto (versionado no git dele) passou do `db` para o `workbench`, nas duas conexões, com backup em `data\backup\20261201-135947-env\<projeto>.phpunit.xml` e marcado com `git update-index --skip-worktree` (desfaz com `--no-skip-worktree`), para a senha não ir num commit por engano. As duas conexões entram.
  - Excluídos: o papel `db` do PostgreSQL (o banco de testes passou para o `workbench`) e, no MySQL, dois usuários: um que sobrou de um teste seu e um `…@%` que veio do Laragon (nenhum projeto local usava).
  - O projeto continua conectando (`wb db check`).
- **"O usuário novo não tem acesso ao `teste_pgsql_001`":** o `workbench` entrava nele e podia criar tabelas no `public` (conferido). O provável é o cliente ter tentado o banco padrão, que no PostgreSQL tem o nome do usuário (`workbench`) e não existe; é preciso informar o banco na conexão.
- **Um usuário por banco** ficou como opção: o interruptor "Um usuário para cada banco novo" em "Usuário do Workbench" (`data\settings.json`, `databases.userPerDatabase`; na CLI, `wb db config --user-per-database on` ou `wb db create … --own-user`). Os bancos que já existem não mudam.
- "Usuário do Workbench" mostra e copia a senha, e gera uma nova (os `.env` com a antiga deixam de conectar).
- **Excluir e esvaziar bancos**, pela fila, com backup do banco antes (por padrão) e o nome digitado para confirmar. Os bancos do próprio servidor (`postgres`, `template*`, `mysql`, `sys`…) são recusados.
  - Excluir: `DROP DATABASE` (no PostgreSQL, `WITH (FORCE)`, que fecha as conexões). Os usuários continuam.
  - Esvaziar no MySQL: o banco é apagado e criado de novo com o mesmo charset e collation; as permissões continuam (o MySQL as guarda à parte).
  - Esvaziar no PostgreSQL: numa transação, cada esquema do banco é apagado (`CASCADE`), o `public` é criado como o `initdb` cria, e as extensões (como o PostGIS) voltam nos seus esquemas. O dono e as permissões do banco continuam.
- **O rótulo "Node" na tela PostgreSQL** (versões disponíveis) virou "PostgreSQL <major>".
- **Barra lateral:** "Bancos" voltou para o grupo Serviços, com MySQL e PostgreSQL embaixo dele, e o E-mail.
- A fila mostrava "Instalada: pronta para uso" nos trabalhos de banco; agora mostra "Importado", "Exportado", "Backup feito", "Excluído" ou "Esvaziado", com o arquivo ou o backup.
- Testes: unitários do SQL gerado e testes reais nos dois servidores (`real_postgres` e o novo `real_mysql`), cobrindo o usuário comum, o usuário próprio, a senha nova, esvaziar (com PostGIS) e excluir.
