# Fase 22 — Conflitos e versões por projeto

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase (com os branches);
  - a "Estrutura do código (fase 16)", o bloco "Fase 17 (interface nova e idiomas)" e os de Node e pnpm, Serviços, Web, PostgreSQL, Compartilhar e Novo projeto, Python, Composer e Git, Yarn, Bun e Deno, Java e SQLite;
  - as regras 1 a 8, sobretudo a 1 (PATH e registro), a 4 (nada que exija administrador), a 6 (testes com pastas falsas), a 7 (dependências, arquitetura e software novos) e a 8 (`%USERPROFILE%`).
- **`CONTRIBUTING.md`:** o fluxo de branch, PR e CI.
- **Em `docs/plan.md`:** na "Próximas fases — proposta de 03/12/2026", o "Versões por projeto (já existe em parte)", as linhas "Detecção de conflitos" e "Versões por projeto" da tabela, a "Varredura do PC" e o item 8 da "Ordem recomendada"; e, nas "Ideias para as próximas fases", as versões por projeto, os perfis do Windows Terminal e a detecção de conflitos. Não há ainda uma seção "Fase 22" com tarefas e critérios de aceite: ela sai da sua proposta, depois da minha aprovação.
- **Os relatórios:** `docs/reports/phase-14.md` (Python e os venvs), `phase-18.md` (o Git do sistema), `phase-19.md` (os gerenciadores), `phase-20.md` (o Java e o JDK por projeto) e `phase-21.md` (a ferramenta nova mais recente e o `sqlite3` do Android).

Hoje as versões são globais (as junções `current`), e o que existe por projeto é parcial:
- cada site tem o seu PHP (`etc\sites.json`), e o Diagnóstico avisa quando ele não atende o `require.php`;
- a tela Projetos lê a versão do Node, do Python e do Java que o projeto pede, e o "Rodar" e o "Terminal" abrem com a do projeto;
- o lançador do Yarn já resolve a versão pela pasta;
- um terminal aberto fora do Workbench usa sempre a versão global, e não há um arquivo do Workbench por projeto.

Os conflitos aparecem espalhados: cada área do Diagnóstico confere o seu, e o supervisor diz quem está numa porta ocupada.

Esta fase faz três coisas:
- a **detecção de conflitos**: um grupo no Diagnóstico e um cartão no Painel, com o que passa na frente do Workbench ou disputa as portas dele;
- as **versões por projeto**: completar o que existe, com um `.workbench.json` opcional (PHP, Node, Python) e a leitura do `require.php`;
- o **gancho do terminal** (`wb shell hook`, PowerShell): ao entrar na pasta de um projeto, as versões dele vão para a frente do PATH **só daquele terminal**, sem trocar as junções globais.

A versão sobe para `0.22.0` no fim.

## O que ficou para esta fase

- **O `sqlite3` do Android** vem antes do do Workbench num terminal novo (PATH do sistema). O gancho do terminal é o jeito previsto de resolver (plano da fase 21, relatório 21).
- **A troca de JDK por projeto** (relatório 20).
- **A troca de versão por projeto do Bun e do Deno**, que hoje só é lida (relatório 19).

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório, nem em `C:\workbench`, nem no `%USERPROFILE%` (o `$PROFILE` inclusive); criar branches ou tags; abrir PR; mudar nada no GitHub; instalar ou desinstalar programas; mudar a política de execução do PowerShell; parar, iniciar ou configurar um serviço, processo ou contêiner.
- **Pode:** ler o código e o histórico; `Get-ExecutionPolicy -List`, ler se o `$PROFILE` existe (sem imprimir o conteúdo), `where`, os donos das portas, o estado dos serviços do Windows e do Docker (só consultas); rodar os testes, os builds e o modo navegador; consultar a documentação; tirar prints.

**O mapa de hoje** (levante antes de propor, para não duplicar nada nem mudar um código ou uma saída que já existe):
- **Os conflitos:** `integration/system_path.rs` (o `ConflictKind` e os scripts ADMIN), os achados `system-path-*`, `sqlite-system-shadowed`, `dns-*` e os de porta do `doctor`, o dono da porta do supervisor, o cartão "Do Windows (só o estado)" do Painel e o aviso do Laragon na tela MySQL.
- **As versões por projeto:** `projects` e os `*_project` (Node, Python, Java), `tools::yarn::resolve`, `projects::manager`, o PHP dos sites, `run_project_dev`, o terminal de projeto, os `wb … which` e as pendências da tela Projetos.
- **O PC:** a política de execução, o PowerShell 5.1 e o 7, o `$PROFILE` (e se `Documents` está no OneDrive), os terminais usados (Windows Terminal, VS Code, Git Bash, cmd) e o que hoje passa na frente do Workbench.

**A proposta** (um item de cada vez, com a sua recomendação e o motivo):
1. **Os conflitos:** a lista do que se detecta (o PATH do sistema na frente; serviços do Windows, como o IIS/`W3SVC`, o `postgresql-x64-17` e outros MySQL; processos e contêineres do Docker nas portas 80, 443, 3306 e 5432; o Laragon aberto; Chocolatey, Scoop ou nvm de volta; outro Nginx ou Apache), a gravidade de cada um, o que é nota e o que é aviso, e a correção, quando couber (um script elevado que eu rodo). O Workbench nunca mata um processo nem muda um serviço sozinho.
2. **O cartão do Painel:** o que ele mostra, quando some, e como fica ao lado do "Do Windows (só o estado)".
3. **O arquivo do projeto:** o formato do `.workbench.json` (e se ele é preciso, ou se bastam os arquivos que cada ferramenta já lê), a precedência entre ele e `.nvmrc`, `.node-version`, `engines`, `.python-version`, `composer.json`, `.java-version`, `packageManager` e o `etc\sites.json`; se o Workbench o escreve (hoje os projetos são quase só lidos) e quando; e o que acontece quando a versão pedida não está instalada (nada é baixado sozinho).
4. **O gancho do terminal:**
   - como entra e sai (`wb shell hook`, simulado sem `--apply`, com o diff, o backup e o desfazer);
   - o custo a cada prompt (chamar o `wb.exe` toda vez pode ser lento: meça) e o cache;
   - o que ele muda na sessão (PATH, `JAVA_HOME` e outras variáveis) e como volta ao sair da pasta;
   - a **segurança:** um repositório clonado não pode fazer o gancho rodar nada dele; só versões instaladas pelo Workbench, com os caminhos validados;
   - a política de execução (com `Restricted`, o perfil não carrega: mudar isso é decisão minha), o PowerShell 5.1 e o 7, e o que se diz sobre cmd e Git Bash.
5. **Os perfis do Windows Terminal:** se entram nesta fase ou ficam para depois.
6. **As aprovações que a fase pede**, cada uma com o texto proposto, para eu aprovar junto:
   - **a regra 8:** o `$PROFILE` é um lugar novo de escrita no `%USERPROFILE%`;
   - os perfis do Windows Terminal ficam no `%LOCALAPPDATA%`, onde o Workbench não escreve;
   - escrever um `.workbench.json` dentro de um projeto;
   - o PATH por terminal como mudança de arquitetura ("Bandeja primeiro" e a troca global por junção continuam).
7. **A CLI:** os comandos novos e o que eles imprimem, tudo simulado sem `--apply`.
8. **Os testes e a raiz falsa:** o gancho testado num PowerShell filho com `-NoProfile`, carregando um perfil falso (nunca o meu), os conflitos com PATH, serviços e portas falsos, e o `scripts\phase22\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`.
9. **O corte:** são três assuntos. Diga se é uma fase só ou partes, os PRs e o custo de CI.
10. **A interface e os idiomas:** o grupo no Diagnóstico, o cartão no Painel, o que a tela Projetos mostra (a versão e de qual arquivo ela veio), onde se liga o gancho, os textos nos dois idiomas e a bandeja, se mudar.

Fora desta fase, a não ser que eu decida: a portabilidade e a primeira execução (fase 23), o Xdebug, o cliente de banco próprio, o visualizador de logs e o Redis. Se achar que alguma cabe aqui, proponha à parte.

**As garantias** (diga como cada uma é conferida, de preferência por script, reaproveitando o `scripts/phase16` e o `scripts/phase17`):
- os comandos e os eventos do Tauri, os códigos do Diagnóstico e as saídas da CLI que já existem iguais aos de antes (`check-unchanged.ps1 -Action Capture` na `main` limpa, antes de qualquer edição, e `Compare` em cada PR);
- os testes das fases anteriores passando sem mudar as asserções;
- sem o gancho instalado, nenhum terminal muda;
- nenhum teste e nenhum cenário tocando o meu `$PROFILE`, o meu PATH real ou os meus projetos;
- os prints de todas as telas novas e mexidas, nos dois idiomas e nos dois temas, olhados um a um, com o `overflow.txt` e o `contrast.txt` limpos.

**Decidir:** traga a sua recomendação para cada item, com as dependências novas uma por uma (a expectativa é nenhuma). Escreva também a seção "Fase 22" do `docs/plan.md` (tarefas e critérios de aceite) como parte do plano, para eu aprovar junto.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. a seção "Fase 22" no `docs/plan.md` e, no `CLAUDE.md`, as regras que mudarem;
  2. o núcleo (os conflitos, a resolução das versões do projeto, o gancho), a CLI e o Diagnóstico;
  3. a tela Projetos, o Painel e o resto da janela;
  4. o `scripts\phase22\fake-root.ps1`, os testes, os prints;
  5. o `CLAUDE.md` (a "Estrutura do código", o "Mapa de C:\workbench", os comandos novos) e os READMEs;
  6. a versão `0.22.0`.
- **No GitHub** (o `CLAUDE.local.md` vale): o agente faz sem pedir o push de um branch novo, abre o PR com o Auto-fix ligado e faz o squash merge com o CI verde. **Continuam com o meu ok:** criar tag e release, apagar tag ou release e um branch sem merge, mudar as configurações do repositório. Um branch já mesclado sai sem pedir, conferido como na limpeza de fim de fase.
- Se um teste das fases anteriores precisar mudar além de um texto da interface ou de uma lista de caminhos, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real, e este é o PC real: nunca rode um `install`/`use`/`integrate`, o gancho do terminal ou um script ADMIN com `--apply`/`-Apply` nele, nem `wb clean run --apply`, sem o meu ok para aquele passo;
  - um `npx tauri dev` com a raiz real dividiria o pipe e os serviços com o app aberto;
  - para ver o app compilado, use uma raiz falsa (`--root` e `--home`, a janela "Workbench (teste)"), ou me peça para fechar a bandeja;
  - a maior parte da conferência é no modo navegador.
- **Lições das fases anteriores:**
  - **Tempo e memória:**
    - rode comandos longos com limite de tempo e me diga o que está rodando quando demorar;
    - feche o que você abriu (Vite, Edge headless) assim que terminar, e não reinicie nada pesado sem me avisar;
    - o `target\` foi limpo no fim da fase 21: o primeiro build é lento.
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - não dê a funções nomes de aliases;
    - no 5.1, um array JSON de um elemento vem como objeto: desenrole com `ForEach-Object`;
    - o `%TEMP%` do shell do agente é o caminho curto: resolva com `(Get-Item -LiteralPath $env:TEMP).FullName` antes de criar junções;
    - uma ferramenta que lê configuração do usuário a procura no perfil real: o cenário isola o `HOME` e o `USERPROFILE`.
  - **Raiz falsa e prints:**
    - compile o `Workbench.exe` (`npx tauri build --no-bundle`) antes de me pedir um `Setup`: o padrão do `-Exe` pode estar velho;
    - os prints "antes" podem sair de uma worktree do commit de antes da fase, em `%TEMP%`, com uma junção para o `node_modules` e o Vite na porta 1421; tire a junção, como link, antes do `git worktree remove`;
    - os pacotes ficam em `data\downloads\<ferramenta>\<versão>\`.
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Node com strings literais estragam barras invertidas: para strings com `\`, use o Edit ou o Write;
    - o `python` do PC é um alias da Loja que trava: use o Node para os scripts de apoio;
    - o Git é o do Workbench (`C:\workbench\bin\git\current\cmd`);
    - o GitHub apaga o branch remoto quando o PR é mesclado: o que sobra é local. Rode `git fetch --prune` antes de contar branches, e confira o `headRefOid` do PR antes de um `git branch -D`;
    - no PowerShell 5.1, o stderr de um comando nativo (o `cargo clean` inclusive) e um `Get-Process -ErrorAction SilentlyContinue` sem resultado dão saída 1 mesmo com sucesso.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`;
    - chaves de `HKCU\Software` gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão;
    - o `current` do Node era o 26 em 10/12/2026 (confira com `wb node current`): o `npm run typecheck`, `dev` e `build` rodam com o Node 24 à frente do PATH do comando;
    - leia a saída de cada comando novo no PC real;
    - os executáveis de `C:\workbench` se trocam depois da release, com a bandeja fechada (não se guardam cópias; as releases do GitHub as substituem).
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
    - não imprima conteúdo pessoal na saída: senhas, tokens, chaves, valores de `.env`, `.npmrc`, `.gitconfig`, `gradle.properties` e `local.properties`, o conteúdo do meu `$PROFILE`, nem o das tabelas de um banco.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, com o tamanho do `target\` e os branches locais e remotos da fase; só o que eu aprovar sai, menos os branches já mesclados, que saem sem pedir;
  - o `CLAUDE.md` e os READMEs atualizados;
  - os executáveis de `C:\workbench` atualizados, com o meu ok e com a bandeja fechada;
  - os passos no PC real (o gancho do terminal, um script ADMIN) só com o meu ok, passo a passo, cada um simulado antes.

## Critérios de aceite

Os da Fase 22 em `docs/plan.md`, escritos na etapa 1 e aprovados por mim.

## Limites

- **Comportamento:** nada muda fora do que a fase descreve.
  - Os comandos e eventos do Tauri e da CLI que já existem mantêm os nomes e as saídas, e os códigos do Diagnóstico não mudam de nome.
  - Os formatos de arquivo só ganham chaves novas, lidas também de um arquivo antigo.
- Nenhuma dependência nova e nenhuma origem nova sem me perguntar, uma por uma.
- O PATH e as variáveis do sistema nunca são escritos pelo Workbench; a política de execução e os serviços do Windows não são mudados por ele.
- As junções `current` e a versão global não são trocadas por um projeto nem pelo gancho.
- Nada é baixado nem instalado sozinho porque um projeto pede.
- Nada que exija administrador: o que precisar vira um script com simulação por padrão, `-Apply` e `-Undo`, que eu rodo.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-22.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
