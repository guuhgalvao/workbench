# Fase 21 — Relatório: SQLite nos Bancos

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

O Workbench passa a gerenciar o CLI oficial do SQLite (64 bits) como ferramenta opcional, mostra e cuida dos arquivos SQLite dos projetos na tela Bancos, ganha o `--db sqlite` no Novo projeto (Laravel) e confere o `pdo_sqlite` no Diagnóstico. A versão sobe para `0.21.0`. O plano aprovado está na seção "Fase 21" do `docs/plan.md`.

## 1. O que foi feito, por PR

| PR | O que entrou |
|---|---|
| #53 | O plano da fase, a origem nova (`www.sqlite.org`), a quinta exceção da regra 2 e a `sha3`. |
| #54 | `Expect::Sha3_256`, `tools::sqlite`, `Tool::Sqlite`, `wb sqlite`, a entrada `bin\sqlite\current` no `integrate`/`disconnect`, os achados `sqlite-*` e `php-sqlite-*`. |
| #55 | `db::sqlite` (lista, backup, exportar, importar, esvaziar, excluir), `wb db … sqlite`, `wb sqlite backup`, os backups na retenção da Limpeza, `--db sqlite` no Novo projeto e o Excluir projeto que diz que o arquivo sai com a pasta. |
| #56 | O grupo "SQLite" na tela Bancos, a subpágina SQLite, a fila, a linha do Painel, a opção no Novo projeto, o ícone, os textos nos dois idiomas, `scripts\phase21\fake-root.ps1`, o `CLAUDE.md`, os READMEs, a `0.21.0` e este relatório. |

A única dependência nova é a `sha3` 0.11, que traz o `keccak`.

## 2. Como validar

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (471 testes do núcleo, 26 da CLI, 4 do app), e, com o Node 24 à frente do PATH, `npm run typecheck`, `npm run build`, `node scripts/phase17/texts.mjs check` e `parity` (2555 chaves).
- **O `sqlite3` real** (o CI não roda os `--ignored`): `$env:WB_SQLITE_BIN = <pasta da versão>; cargo test -p workbench-core real_sqlite -- --ignored`. Os 5 passam com o 3.55.0.
- **A raiz falsa** (rodada nesta sessão): `scripts\phase21\fake-root.ps1 -Action Setup -Apply`, `-Action Scenario -Apply`, `-Action Cleanup -Apply`. O `Launch` o mantenedor rodou, com tudo certo (10/12/2026).
  - `available`, `install` do 3.55.0 (SHA3-256 e tamanho), `use`, `update` a partir de uma pasta "velha", `remove` até nenhuma versão (a junção sai junto) e a reinstalação. O pacote sai depois da instalação conferida; o `delete-package` apagou um pacote deixado de propósito em `data\downloads`.
  - `integrate` pôs `bin\sqlite\current` no PATH do usuário falso e o `disconnect` o tirou; o PATH de sistema falso não mudou. O `sqlite-system-shadowed` apareceu com um `sqlite3` de 32 bits falso (só um cabeçalho PE) nesse PATH.
  - A lista mostrou os 5 bancos (`.env` relativo, sem `DB_DATABASE`, absoluto fora das raízes, Prisma e Django), sem o da pasta oculta e sem o `.db` de texto. Nenhum arquivo mudou (hash antes e depois, com um `-wal` presente).
  - Backup; exportar e importar com o mesmo `.sha3sum`; um segundo exportar para o mesmo arquivo recusado.
  - Onze imports recusados (`.shell`, `.system`, `.load`, `.output`, `.once`, `ATTACH`, `writefile()`, `load_extension()`, `VACUUM INTO`, um erro no meio e um byte Ctrl-Z): nenhum arquivo mudou nem apareceu.
  - Um arquivo preso por outro programa não é excluído; um fora do projeto só tem backup e exportar.
  - Esvaziar manteve o modo WAL e levou o `-wal`, o `-shm` e o `-journal` juntos; excluir fez o backup antes.
  - `wb new laravel --db sqlite` simulado com o `pdo_sqlite`, recusado sem ele (com o comando que o liga) e recusado num projeto em branco; o `php-sqlite-off` apareceu e sumiu depois da correção. A análise da Limpeza não listou nenhum banco de projeto.
- **Só nos testes unitários:** o SHA3 e o tamanho errados, o `sqlite3.exe` de 32 bits, uma versão antiga sem SHA-256 no manifesto, o `.part` que recomeça quando o `Range` é ignorado, o `php-sqlite-dll-missing`, as junções do Diagnóstico e a retenção dos backups.
- **Prints:** `screens.mjs` em todas as páginas, nos dois idiomas e nos dois temas, com `overflow` 0 e `contrast` 0, comparados pixel a pixel com os do commit de antes da fase (`10c0334`). Mudaram: Bancos (o grupo SQLite e o texto do cabeçalho), a barra lateral nas páginas de Bancos (o subitem SQLite), o Painel (a linha SQLite), o Diagnóstico (o cartão SQLite) e os Ajustes (a versão); a página SQLite é nova. O resto difere em até 7 pixels (serrilhado do logo e de um canto). O grupo SQLite aberto, o menu e o diálogo de excluir foram vistos no navegador. O "Nenhum" que saiu das opções de banco do Laravel não aparece nos prints (a lista fica fechada).
- **Nada do que existe muda:** `check-unchanged.ps1 -Action Compare -Skip screens` dá saídas, perfil e `doc` iguais. As diferenças são as esperadas: os testes novos, `wb sqlite`, `--sqlite-version`, `--engine sqlite`, a ajuda do `--db`, a versão `0.21.0`, os 7 comandos novos do Tauri e os textos novos.

## 3. Diferenças em relação ao plano

- **`--db sqlite` sem mudar o `Request`:** a recusa é uma função à parte (`projects::newproject::require_sqlite`) e o app manda `sqlite` ao lado do pedido (`ScreenRequest`). Assim nenhum teste das fases anteriores muda e o diário de um Novo projeto fica como era.
- **Um byte Ctrl-Z recusa o import:** no Windows, o `sqlite3` para de ler a entrada nele e daria "importado" pela metade.
- **Um fixture do Diagnóstico mudou** (as DLLs do SQLite na versão falsa do PHP), além da asserção `layout::paths_derive_from_root`. O mantenedor aceitou (10/12/2026).
- **A linha do catálogo é a "3"**, e não a `major.minor` (`3.55`) do plano: assim o `update` leva uma 3.54 para a 3.55, que é o que o sqlite.org publica.
- **`screens.mjs`** ganhou a página `sqlite` na lista.
- **Sem ilustração própria:** as subpáginas (MySQL, PostgreSQL) não têm; a SQLite segue o mesmo.

## 4. O que se achou pelo caminho

- **Os executáveis do sqlite.org não são assinados** (sem Authenticode): vale o SHA3-256 e o tamanho da página, e o SHA-256 do primeiro download.
- **O `sqlite3` 3.55 exporta com `unistr()`** nos textos com quebra de linha: o `.sql` só entra num SQLite 3.50 ou mais novo. A opção `-escape off` seria portável, mas no Windows perde o `\r` de um texto com CRLF; ficou o padrão.
- **Um `.sql` escrito à mão** com uma quebra CRLF dentro de um texto entra como LF, porque o `sqlite3` lê a entrada em modo texto.
- **O `-safe` recusou sozinho** todos os comandos perigosos tentados, `VACUUM INTO` inclusive. A pré-leitura os recusa antes, de qualquer modo.
- **Um `-wal`/`-shm` pode aparecer depois de um backup** de um banco em WAL (a leitura do `sqlite3` os cria): esvaziar e excluir os levam junto.

## 5. No PC real

A tag `v0.21.0` foi criada no `b1d30c7`, e o workflow publicou a release com o `Workbench.exe`, o `wb.exe` e o `SHA256SUMS`. Os passos, simulados antes:

1. `Workbench.exe` e `wb.exe` 0.21.0, compilados do `b1d30c7`, copiados para `C:\workbench`, com a bandeja fechada.
2. `wb sqlite install 3.55.0 --apply`: o SHA3-256 e o tamanho conferidos, `sqlite3` de 64 bits.
3. `wb integrate --apply`: só a entrada `bin\sqlite\current` no PATH do usuário (`REG_SZ` mantido) e a junção; backup em `data\backup\20261210-174536-integrate`. O PATH do sistema não mudou.
4. `wb db list --engine sqlite`: 7 `database\*.sqlite` em `www` e o `dev.db` do Prisma; as cópias da pasta oculta ficaram de fora.
5. No banco de um projeto, escolhido pelo mantenedor: o backup (388 KB, `integrity_check` ok) e o exportar (132 KB, ao lado do backup, em `data\backup\sqlite`). O arquivo original não mudou (hash antes e depois).

O `wb doctor` dá 0 erros, 1 aviso (o DNS, com a bandeja fechada) e a nota `sqlite-system-shadowed`.

## 6. Limpeza de fim de fase

Aprovada pelo mantenedor em 10/12/2026. No repositório, nada sem uso: os 15 arquivos novos são importados, compilados ou citados.

| Item | O que se fez |
|---|---|
| `target\` (26,6 GB) | `cargo clean`, depois da cópia dos executáveis |
| `%TEMP%\workbench-tests` (o `sqlite21-real`) | Lixeira. Antes, a junção saiu como link |
| `%TEMP%\workbench-phase21`, `workbench-phase16` e `workbench-phase19` (bases das comparações) | Lixeira |
| `%TEMP%\workbench-0201` (comparação da 0.20.1) | Lixeira |
| Os branches `docs/plan-phase21`, `docs/phase-21-report` e `feat/sqlite-*` (#53 a #57) | Apagados os locais, depois de conferir os PRs mesclados; no remoto só havia a `main` |
