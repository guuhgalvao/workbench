# Fase 21 — SQLite nos Bancos: o CLI de 64 bits e os `.sqlite` dos projetos

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase;
  - a "Estrutura do código (fase 16)", o bloco "Fase 17 (interface nova e idiomas)", o do PostgreSQL e dos Bancos (fase 12), o de Compartilhar e Novo projeto (fase 13) e os de **Ferramentas opcionais** e **Pacotes baixados** (0.20.1);
  - as regras 1 a 8, sobretudo a 2 (nada é apagado), a 5 (origens de download), a 6 (testes com pastas falsas) e a 7 (dependências e software novos).
- **`CONTRIBUTING.md`:** o fluxo de branch, PR e CI.
- **Em `docs/plan.md`:** a "Fase 21" na "Ordem recomendada" e a "Próximas fases — proposta de 03/12/2026" (a linha "SQLite nos Bancos" da tabela, o item 3 da lista do que entra, o `sqlite3` na "Varredura do PC" e as "Decisões que dependem de você"), o "Ajuste 0.20.1" e as "Notas para a fase 23". Não há ainda uma seção "Fase 21" com tarefas e critérios de aceite: ela sai da sua proposta, depois da minha aprovação.
- **Os relatórios:** `docs/reports/phase-12.md` (os Bancos), `docs/reports/phase-13.md` (o Novo projeto e o Excluir projeto), `docs/reports/0.20.1.md` (as ferramentas opcionais e os pacotes) e `docs/reports/phase-20.md` (a ferramenta nova mais recente).

Hoje a tela Bancos gerencia o MySQL e o PostgreSQL. Do SQLite, o Workbench só tem o entorno:
- o perfil do PHP liga o `pdo_sqlite` e o `sqlite3`;
- o Laravel do "Novo projeto" sem banco de servidor (`--db none`) fica com o SQLite em `database\database.sqlite`;
- a tela Projetos mostra "SQLite" a partir do `.env`, e o Excluir projeto leva o arquivo junto com a pasta.

Não há um CLI gerenciado. O `sqlite3` que o PC acha é o de 32 bits do Android SDK (`C:\Android\Sdk\platform-tools`, que está no PATH do **sistema**). Numa olhada rápida em 10/12/2026, há arquivos `.sqlite`/`.db` em alguns projetos de `www` e `apps`, e nenhum `.env` da raiz deles com `DB_CONNECTION=sqlite`: confirme.

Esta fase faz quatro coisas:
- o **CLI do SQLite gerenciado** (o zip oficial de 64 bits do `sqlite.org`), em `bin\sqlite`, com a junção `current`, opcional como as outras ferramentas (0.20.1);
- um grupo **"SQLite" na tela Bancos** com os arquivos dos projetos: tamanho, abrir a pasta, backup (`VACUUM INTO`), exportar e importar SQL, esvaziar e excluir (para a Lixeira, com o nome digitado);
- o **Novo projeto** (Laravel) com `--db sqlite`;
- o **Diagnóstico** conferindo o `pdo_sqlite` do perfil.

A versão sobe para `0.21.0` no fim.

## Já decidido (10/12/2026)

- **A crate `sha3`** está aprovada para conferir o download, **se** a Etapa 1 confirmar que o `sqlite.org` só publica SHA3-256. Se houver SHA-256, ela não entra.
- **O `sqlite.org`** está aprovado como origem nova (regra 5). Os caminhos exatos saem no seu plano, e depois vão para o `ORIGINS` e para o `CLAUDE.md`.
- **O `target\`** (14 GB) fica como está até o fim desta fase: ele entra na limpeza de fim de fase.
- **O teste do supervisor** (`services::supervisor::tests::changing_the_php_of_a_site_leaves_the_other_groups_running`) falhou uma vez na 0.20.1 e passou em três repetições. Fica como está; só investigue se voltar a falhar, e me avise.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório, nem em `C:\workbench`, nem no `%USERPROFILE%`; criar branches ou tags; abrir PR; mudar nada no GitHub; instalar ou desinstalar programas.
- **Pode:** ler o código e o histórico; rodar `where sqlite3`, `sqlite3 -version` e consultas de versão, sem imprimir valores pessoais; abrir um `.sqlite` de projeto **só para ler o cabeçalho** (nunca o conteúdo das tabelas, e do `.env` só `DB_CONNECTION` e `DB_DATABASE`); rodar os testes, os builds e o modo navegador; consultar o `sqlite.org` só por leitura, para ver o formato (sem baixar binários); tirar prints.

**Antes de tudo: o `sqlite.org` responde?** Em 10/12/2026, a conexão na porta 443 estourou o tempo neste PC (o nome resolve, e o `nodejs.org` respondia). Confira primeiro. Se continuar, pare e me diga antes de planejar o resto: sem o download não há CLI, e a origem tem de ser revista.

**O mapa de hoje**
- **Os Bancos:** `db` (o `Engine` com `Mysql` e `Postgres`, `create`, `users`, `wipe`, `transfer`, `dotenv`, `check`), `cmd` da CLI, `databases.rs` no app e `features/databases`. O SQLite não tem servidor, usuário, senha nem serviço: diga o que se repete e o que é próprio, e procure os `match` e os padrões que o deixariam cair no caminho do MySQL sem erro de compilação.
- **Os projetos:** o rótulo do banco (`projects`), o `projects::delete`, o `projects::newproject` (o `Request` sem banco, que no Laravel já é o SQLite) e o `wb new`.
- **A Limpeza:** o que ela apaga dentro de um projeto, e a confirmação de que um `.sqlite` ignorado pelo git nunca entra.
- **A ferramenta nova:** o `ToolSpec`/`Hooks`, o `Tool::optional`, o `tools::packages`, a integração, a bandeja e o Painel. Faça o grep de uma ferramenta pequena (`Tool::Mailpit`, `Tool::Cloudflared`) para não deixar retorno silencioso.
- **O PC:** o `sqlite3` do Android no PATH do sistema, e quantos projetos têm arquivo SQLite e de que tipo.

**A proposta** (um item de cada vez, com a sua recomendação e o motivo):
1. **O download:** o formato da página de download (os dados dos produtos para scripts: versão, caminho, tamanho e hash — confirme o algoritmo), qual zip (`sqlite-tools-win-x64-<v>.zip`) e o que há nele; só a versão atual ou também as anteriores (e como conferir uma que a página não lista mais); o `Expect` novo; a assinatura Authenticode, se houver; o nome da pasta, o `check_build` e a garantia de que é o de 64 bits.
2. **O PATH e o `sqlite3` do Android:** o PATH do sistema vem antes do usuário, então um `bin\sqlite\current` no PATH do usuário **perde** para o `platform-tools` num terminal novo. Tirar o `platform-tools` do PATH quebraria o `adb`, e o Android SDK não é alterado. Proponha: se o app e o `wb` chamam sempre o do Workbench pelo caminho completo, se a entrada no PATH ainda vale, e o que o Diagnóstico diz.
3. **A ferramenta opcional (0.20.1):** remover a única versão, o pacote apagado depois de instalar, o `integrate`/`disconnect`, e o que a tela Bancos mostra sem o SQLite instalado.
4. **Quais arquivos aparecem:** o `.env` (`DB_CONNECTION=sqlite` e `DB_DATABASE`, relativo ou absoluto), `database\*.sqlite`, e os de outros projetos (Django `db.sqlite3`, Prisma `*.db`)? Conferir pelo cabeçalho do arquivo, não só pela extensão; pastas que ficam de fora (`node_modules`, `vendor`); o que fazer com um caminho fora do projeto ou fora das raízes.
5. **As ações e a segurança:**
   - backup (`VACUUM INTO`) em `data\backup`, exportar (`.dump`) e importar sem deixar o banco pela metade;
   - **importar um `.sql` não pode rodar comandos:** o `sqlite3` aceita `.shell`, `.system` e afins num script (avalie o `-safe`);
   - o `.sqliterc` do perfil não pode mudar o resultado das chamadas do Workbench;
   - esvaziar e excluir, com os arquivos `-wal`, `-shm` e `-journal`, e um arquivo em uso;
   - **a regra 2:** um `.sqlite` em `www` está dentro de `C:\workbench`. Proponha o texto da exceção, para eu aprovar junto.
6. **O Novo projeto:** `--db sqlite` explícito, **sem mudar** o que o `--db none` faz e imprime hoje; a escolha na tela; o que acontece sem o `pdo_sqlite`.
7. **A CLI:** `wb sqlite list|current|use|available|install|update|remove|delete-package` (o modelo das outras) e os comandos dos arquivos (`wb db … sqlite …`): como se aponta um arquivo (o projeto ou o caminho), tudo simulado sem `--apply`.
8. **O Diagnóstico e a Limpeza:** o `pdo_sqlite` por versão do PHP, a junção, o PATH e o `sqlite3` do Android; os backups do SQLite na retenção e os downloads.
9. **Os testes e a raiz falsa:** o que se testa com um zip falso, o que precisa do `sqlite3` real (um `real_sqlite` com `--ignored`, como os do MySQL e do PostgreSQL), e o `scripts\phase21\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`.
10. **O corte:** uma fase só ou partes, os PRs e o custo de CI.
11. **A interface e os idiomas:** onde o grupo entra na tela Bancos (o `DatabasesPage.tsx` já passa de 900 linhas: o grupo novo vai num arquivo próprio), uma ação principal por linha e o resto no `MoreMenu`, os textos nos dois idiomas, e o Painel e a bandeja, se mudarem.

Fora desta fase, a não ser que eu decida: os conflitos e o gancho do terminal (fase 22), um cliente de banco próprio (editor SQL e grade de dados), o WP-CLI e o Redis. Se achar que alguma cabe aqui, proponha à parte.

**As garantias** (diga como cada uma é conferida, de preferência por script, reaproveitando o `scripts/phase16` e o `scripts/phase17`):
- os comandos e os eventos do Tauri e as saídas da CLI que já existem iguais aos de antes (`check-unchanged.ps1 -Action Capture` na `main` limpa, antes de qualquer edição, e `Compare` em cada PR);
- os testes das fases anteriores passando sem mudar as asserções;
- o MySQL e o PostgreSQL se comportando como antes;
- nenhum teste e nenhum cenário abrindo um `.sqlite` real dos meus projetos;
- os prints de todas as telas novas e mexidas, nos dois idiomas e nos dois temas, olhados um a um, com o `overflow.txt` e o `contrast.txt` limpos.

**Decidir:** traga a sua recomendação para cada item, com as dependências novas além da `sha3`, uma por uma (a expectativa é nenhuma). Escreva também a seção "Fase 21" do `docs/plan.md` (tarefas e critérios de aceite) como parte do plano, para eu aprovar junto.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. a seção "Fase 21" no `docs/plan.md`; no `CLAUDE.md`, a crate `sha3` (se entrar), a origem nova na regra 5 e a exceção da regra 2;
  2. o núcleo (a ferramenta, o download conferido, os arquivos dos projetos e as ações), a CLI, o Diagnóstico e a Limpeza;
  3. o Novo projeto;
  4. a tela Bancos, a bandeja e o Painel;
  5. o `scripts\phase21\fake-root.ps1`, os testes, os prints;
  6. o `CLAUDE.md` (a "Estrutura do código", o "Mapa de C:\workbench", os comandos novos) e os READMEs;
  7. a versão `0.21.0`.
- **No GitHub** (o `CLAUDE.local.md` vale): o agente faz sem pedir o push de um branch novo, abre o PR com o Auto-fix ligado e faz o squash merge com o CI verde. **Continuam com o meu ok:** criar tag e release, apagar branch, tag ou release, mudar as configurações do repositório.
- Se um teste das fases anteriores precisar mudar além de um texto da interface ou de uma lista de caminhos, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real, e este é o PC real: nunca rode um `install`/`use`/`integrate` com `--apply` nele, um backup, importar, esvaziar ou excluir de um `.sqlite` meu, nem `wb clean run --apply`, sem o meu ok para aquele passo;
  - um `npx tauri dev` com a raiz real dividiria o pipe e os serviços com o app aberto;
  - para ver o app compilado, use uma raiz falsa (`--root` e `--home`, a janela "Workbench (teste)"), ou me peça para fechar a bandeja;
  - a maior parte da conferência é no modo navegador.
- **Lições das fases anteriores:**
  - **Tempo e memória:**
    - rode comandos longos com limite de tempo e me diga o que está rodando quando demorar;
    - na 0.20.1, a falta de memória derrubou o Vite e o `check-unchanged -Compare`: feche o que você abriu (Vite, Edge headless) assim que terminar, e não reinicie nada pesado sem me avisar.
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - não dê a funções nomes de aliases;
    - no 5.1, um array JSON de um elemento vem como objeto: desenrole com `ForEach-Object`;
    - o `%TEMP%` do shell do agente é o caminho curto: resolva com `(Get-Item -LiteralPath $env:TEMP).FullName` antes de criar junções;
    - uma ferramenta que lê configuração do usuário a procura no perfil real: o cenário isola o `HOME` e o `USERPROFILE`.
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Node com strings literais estragam barras invertidas: para strings com `\`, use o Edit ou o Write;
    - o `python` do PC é um alias da Loja que trava: use o Node para os scripts de apoio;
    - o Git é o do Workbench (`C:\workbench\bin\git\current\cmd`);
    - o GitHub apaga o branch remoto quando o PR é mesclado: o que sobra é local. Rode `git fetch --prune` antes de contar branches, e confira o `headRefOid` do PR antes de um `git branch -D`;
    - no PowerShell 5.1, o stderr de um comando nativo aparece como erro mesmo com sucesso: confira o código de saída.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`;
    - chaves de `HKCU\Software` gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão;
    - o `current` do Node era o 26 em 10/12/2026 (confira com `wb node current`): o `npm run typecheck`, `dev` e `build` rodam com o Node 24 à frente do PATH do comando;
    - leia a saída de cada comando novo no PC real;
    - os executáveis de `C:\workbench` se trocam depois da release, com a bandeja fechada: baixe, confira o `SHA256SUMS` e copie por cima (não se guardam cópias; as releases do GitHub as substituem).
  - **A interface:**
    - um menu do Radix que abre um diálogo não pode ser modal (`modal={false}` no `MoreMenu`);
    - as ações de uma tela vão na `CommandBar`; uma linha mostra uma ação principal e o resto no `MoreMenu`;
    - o texto de um item de menu começa com o glifo do ícone: um script que o procura usa `includes`, não `startsWith`;
    - os prints "antes" saem da `main` limpa, antes de qualquer edição do front;
    - o que acontece só no app compilado (a bandeja, um diálogo travado) o modo navegador não mostra: peça o teste a mim.
  - **O CI:**
    - o runner tira os arquivos com `core.autocrlf=true`; um arquivo lido por teste com `include_str!` que precise de LF entra no `.gitattributes`;
    - um run sem cache custa ~16 min de Windows; com o cache da `main`, ~5 min;
    - os testes do DNS às vezes falham por porta ocupada no runner: rode de novo só o job que falhou;
    - um PR só de `docs/` e `*.md` não roda o CI;
    - `gh pr checks --watch` e `gh run watch` podem sair antes do fim: confira o resultado antes do merge.
  - **Conferência:**
    - confira no próprio programa e no próprio site, não pela documentação;
    - confira o código de saída dos comandos e testes;
    - não imprima conteúdo pessoal na saída: senhas, tokens, chaves, valores de `.env`, `.npmrc`, `.gitconfig`, `gradle.properties` e `local.properties`, nem o conteúdo das tabelas de um banco.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, com o tamanho do `target\`, e só o que eu aprovar sai;
  - o `CLAUDE.md` e os READMEs atualizados;
  - os executáveis de `C:\workbench` atualizados, com o meu ok e com a bandeja fechada;
  - os passos no PC real (instalar o SQLite, integrar, testar num banco meu) só com o meu ok, passo a passo, cada um simulado antes.

## Critérios de aceite

Os da Fase 21 em `docs/plan.md`, escritos na etapa 1 e aprovados por mim.

## Limites

- **Comportamento:** nada muda fora do que a fase descreve.
  - Os comandos e eventos do Tauri e da CLI que já existem mantêm os nomes e as saídas, inclusive o `wb new … --db none`.
  - Os formatos de arquivo só ganham chaves novas, lidas também de um arquivo antigo.
- Nenhuma dependência nova (além da `sha3`, na condição acima) e nenhuma origem nova (além do `sqlite.org`) sem me perguntar, uma por uma.
- O PATH e as variáveis do sistema nunca são escritos pelo Workbench; o Android SDK não é alterado.
- Um banco SQLite de um projeto só é mudado, esvaziado ou excluído quando quem usa pede, naquele arquivo, com backup antes por padrão. O `.env` só é lido (o "Novo projeto" escreve o do projeto que ele cria, como hoje).
- Nada que exija administrador: o que precisar vira um script com simulação por padrão, `-Apply` e `-Undo`, que eu rodo.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-21.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
