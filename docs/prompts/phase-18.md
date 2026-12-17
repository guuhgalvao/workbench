# Fase 18 — Composer, WP-CLI e Git

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase;
  - a "Estrutura do código (fase 16)" e o bloco "Fase 17 (interface nova e idiomas)", com a revisão 0.17.x;
  - as regras 1 a 7, sobretudo a 2 (nada é apagado), a 3 (backup e diff antes de editar um arquivo de configuração), a 4 (nada elevado) e a 5 (origens de download).
- **`CONTRIBUTING.md`:** o fluxo de branch, PR e CI.
- **Em `docs/plan.md`:** a "Fase 18" na "Ordem recomendada" e a "Próximas fases — proposta de 03/12/2026", com as linhas "Composer gerenciado" e "Git" da tabela e o item 4 (WP-CLI) da lista do que entra. Não há ainda uma seção "Fase 18" com tarefas e critérios de aceite: ela sai da sua proposta, depois da minha aprovação.
- **Os relatórios:**
  - `docs/reports/phase-14.md` (o modelo do Node e do pnpm repetido no Python e no uv) e `docs/reports/phase-13.md` (o `cloudflared`, o modelo do arquivo solto, com o `.exe` conferido);
  - `docs/reports/phase-17.md`, sobretudo a seção 15 (revisão 0.17.x): as telas novas seguem o padrão dela.

Hoje o Composer é um arquivo (`bin\composer\composer.phar`, com os lançadores `composer` e `composer.bat` ao lado, e o `COMPOSER_HOME` em `data\composer`) que a integração põe no PATH, sem versões, sem tela e sem catálogo. O WP-CLI não existe, mas o Novo projeto cria sites WordPress. O Git está no PC fora do Workbench (o Git for Windows do sistema), e o Workbench só lê o estado dele nos projetos (`cleanup::git`, as pendências da tela Projetos).

Esta fase faz três coisas, uma ferramenta de cada vez:
- o **Composer gerenciado**, no modelo do `cloudflared` (arquivo solto, com versões e junção `current`);
- o **WP-CLI**, no mesmo modelo, junto dele;
- a **tela Git**: gerenciar a configuração, não a versão (recomendação do plano, a confirmar).

A versão sobe para `0.18.0` no fim.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório, nem em `C:\workbench`, nem no `%USERPROFILE%` (o `.gitconfig`, o `.ssh`); criar branches ou tags; abrir PR; mudar nada no GitHub.
- **Pode:** ler o código e o histórico; ler o que o Git e o Composer dizem (`git config --list --show-origin`, `composer --version`, sem imprimir valores pessoais); rodar os testes, os builds e o modo navegador (`npm run dev`, com o Node 24 à frente do PATH); consultar as origens de download só por leitura, para ver o formato (sem baixar binários); tirar prints.

**O mapa de hoje**
- **Composer:**
  - onde está, como a integração o põe no PATH (`integration`, `bin\composer`, `data\composer\vendor\bin`, `COMPOSER_HOME`, a opção `--replace-composer-home`) e o que o Diagnóstico confere;
  - com qual PHP ele roda (o `composer.bat`, a junção `php\current`) e o que acontece quando o PHP ativo troca;
  - o `self-update` de hoje e quem o roda;
  - o que o Novo projeto, a Limpeza (o cache) e a tela Projetos já sabem dele.
- **WP-CLI:** o que o Novo projeto faz hoje no WordPress sem ele (`projects::wordpress`, o `wp-config.php`, o mu-plugin do Mailpit) e o que o WP-CLI trocaria ou acrescentaria.
- **Git:**
  - o que o Workbench já lê (`cleanup::git`) e de onde vem o `git.exe` (o PATH do sistema, o Git for Windows);
  - a configuração de hoje (sem imprimir valores): o `.gitconfig` global, o `core.autocrlf`, o editor, o credential helper (GCM), a assinatura de commits, o `.gitignore` global;
  - as chaves em `%USERPROFILE%\.ssh` (só os nomes e os tipos, nunca o conteúdo) e o estado do serviço `ssh-agent`.
- **A interface de hoje:** onde cada uma das três ferramentas entraria na barra lateral (`src/lib/pages.ts`, os grupos Linguagens, Serviços, Web e Sistema), na bandeja e na busca; que peças comuns serve cada tela (`ToolParts.tsx`, `CommandBar`, `MoreMenu`).

**A proposta** (um item de cada vez, com a sua recomendação e o motivo):
1. **O Composer gerenciado:**
   - o catálogo (`getcomposer.org/versions` e `/download/<v>/composer.phar` com o `.sha256sum`), os canais (estável, LTS, preview) e a versão mínima de PHP de cada um, contra os PHPs instalados;
   - o formato em `bin\composer\composer-<v>\composer.phar`, a junção `current` e o `composer.bat` fixo;
   - o `self-update` desligado (a troca é do Workbench), com a versão anterior para a Lixeira;
   - a migração do `bin\composer\composer.phar` de hoje, sem perder o que o `integrate` e o `disconnect` já fazem;
   - a tela (as versões, os globais em `data\composer\vendor\bin`, o cache, o `auth.json` sem mostrar tokens) e onde ela mora na barra.
2. **O WP-CLI:** o `.phar` das releases do GitHub (`wp-cli/wp-cli`) com o SHA-512, o lançador `wp.bat`, que PHP ele usa e como acha o `mysql.exe` (`wp db`); se o Novo projeto passa a usá-lo ou só o oferece.
3. **O Git (decisão minha, no plano):** compare as duas opções, **só a configuração** (o plano recomenda) e **também uma versão portátil** (MinGit em `bin\git`, o que exigiria tirar o Git do PATH do sistema por um script elevado). Para a primeira, diga:
   - como se lê e se grava a configuração (`git config --global`, ou o arquivo): a regra 3 vale, com backup datado e o diff antes de gravar;
   - a identidade, a branch padrão, o `autocrlf`, o editor, as credenciais, a assinatura de commits e o `.gitignore` global;
   - **as chaves SSH, com cuidado de segurança:** gerar `ed25519` pelo `ssh-keygen`; nunca ler, mostrar, copiar nem registrar uma chave privada, nem a frase-senha em linha de comando, arquivo ou log; copiar só a chave pública; o `ssh-agent` desligado pede administrador, então vira um script elevado que eu rodo (regra 4);
   - a versão do Git instalada e a atualização disponível (`git update-git-for-windows`), só informadas.
4. **As origens novas de download** (regra 5), uma por uma, com host, caminho e como se confere: o `getcomposer.org` e os arquivos do WP-CLI no GitHub. Diga se o Workbench baixa ou só consulta, e o que vai para `install::download::ORIGINS` e para a regra 5 do `CLAUDE.md`.
5. **A CLI:** `wb composer …` e `wb wpcli …` no modelo do Node (`list|current|use|available|install|update|remove`, tudo simulado sem `--apply`) e `wb git config|ssh …`; o que a bandeja mostra (um submenu, ou nada).
6. **O Diagnóstico:** as checagens novas (a junção e o PATH do Composer, o `COMPOSER_HOME`, um PHP ativo abaixo da versão mínima do Composer, o `self-update` ligado; o WP-CLI sem PHP ou sem `mysql`; o Git ausente, sem identidade, com o `ssh-agent` parado) e quais têm correção.
7. **A Limpeza e os testes:**
   - o que entra na Limpeza (os downloads, as versões antigas, o cache do Composer, que já existe);
   - os testes com raiz e registro falsos (`%TEMP%\workbench-tests`) e um catálogo local; **nenhum teste toca o `%USERPROFILE%`**: o `.gitconfig` e o `.ssh` falsos ficam numa pasta temporária (a variável `HOME`/`GIT_CONFIG_GLOBAL` apontada para ela);
   - o `scripts\phase18\fake-root.ps1`, no modelo dos anteriores.
8. **O corte:**
   - uma fase só ou duas partes (por exemplo, Composer e WP-CLI primeiro, o Git depois); o corte em PRs, o custo de CI com a cota;
   - se o SQLite (fase 21 do plano, "pequeno, pode ir junto da 18") entra agora ou continua à parte; recomende, sem incluir sem a minha decisão.
9. **A interface e os idiomas:** as telas seguem o padrão 0.17.x (`PageHeader.commands` com a `CommandBar`; uma ação principal por linha e o resto no `MoreMenu`; os expanders só para configuração); os textos nos dois idiomas, com `texts.mjs check` e `parity` saindo com 0; os ids de página novos como contrato com a bandeja.

**As garantias** (diga como cada uma é conferida, de preferência por script, reaproveitando o `scripts/phase16` e o `scripts/phase17`):
- os comandos e os eventos do Tauri e as saídas da CLI que já existem iguais aos de antes (o `check-unchanged.ps1`); só entram os novos, ditos no plano;
- os testes das fases anteriores passando sem mudar as asserções;
- o `integrate` e o `disconnect` com o Composer de hoje e com o novo, e a troca do PHP sem quebrar o `composer`;
- nada do `%USERPROFILE%` é gravado sem o diff e o backup, e nenhuma chave privada aparece em tela, log ou teste;
- os prints de todas as telas novas e mexidas, nos dois idiomas e nos dois temas, olhados um a um, sem texto cortado (o `overflow.txt` e o `contrast.txt` limpos).

**Decidir:** traga a sua recomendação para cada item (1 a 9), com as dependências novas que pedir, uma por uma, e o motivo. Escreva também a seção "Fase 18" do `docs/plan.md` (tarefas e critérios de aceite) como parte do plano, para eu aprovar junto.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. a seção "Fase 18" no `docs/plan.md` e as origens novas na regra 5 do `CLAUDE.md`;
  2. o núcleo do Composer (`tools::composer`, no modelo do `cloudflared`), a CLI, o Diagnóstico e a migração do que existe;
  3. o WP-CLI, no mesmo modelo;
  4. as telas e a bandeja (o Composer e o WP-CLI);
  5. o Git: a leitura, depois a configuração com o diff e o backup, depois as chaves SSH e o script do `ssh-agent`;
  6. o `scripts\phase18\fake-root.ps1`, os testes, os prints;
  7. o `CLAUDE.md` (a "Estrutura do código", o "Mapa de C:\workbench", os comandos novos e a regra 5), os READMEs se mudarem prints;
  8. a versão `0.18.0` e a release `v0.18.0`.
- **No GitHub** (o `CLAUDE.local.md` vale): o agente faz sem pedir o push de um branch novo, abre o PR com o Auto-fix ligado e faz o squash merge com o CI verde. **Continuam com o meu ok:** criar tag e release, apagar branch, tag ou release, mudar as configurações do repositório. Um comando bloqueado pelo classificador de permissões não se contorna: pare e me diga o que ia fazer.
- Os testes das fases anteriores têm de continuar passando no PC e no CI, sem mudar as asserções. Se um teste precisar mudar além de um texto da interface, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real, e este é o PC real: nunca rode `composer self-update`, `git config --global`, `ssh-keygen` ou `wb clean run --apply` nele sem o meu ok para aquele passo;
  - um `npx tauri dev` com a raiz real dividiria o pipe e os serviços com o app aberto;
  - para ver o app compilado, use uma raiz falsa (`--root`, a janela "Workbench (teste)"), ou me peça para fechar a bandeja: o `Access denied` ao compilar é o `.exe` aberto, e eu o fecho pela bandeja;
  - a maior parte da conferência é no modo navegador.
- **Lições das fases anteriores:**
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - não dê a funções nomes de aliases;
    - no 5.1, um array JSON de um elemento vem como objeto: desenrole com `ForEach-Object`;
    - um `| Select-Object -First N` mata o processo filho.
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Python estragam barras invertidas: para strings com `\`, use o Edit ou o Write;
    - `git status` regrava o índice: use `git --no-optional-locks status`;
    - o `curl.exe` do Windows precisa de `--ssl-no-revoke` para os sites com a CA local;
    - no PowerShell 5.1, o stderr de um comando nativo (como o `git push`) aparece como erro mesmo com sucesso: confira o código de saída e o resultado, não a cor.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`, não o caminho;
    - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa);
    - o Node ativo no PC é o 16: o `npm run typecheck`, o `npm run dev` e o `npm run build` rodam com o Node 24 à frente do PATH do comando.
  - **A interface:**
    - um menu do Radix que abre um diálogo não pode ser modal (`modal={false}` no `MoreMenu`), senão o `body` fica com `pointer-events: none` e a janela trava;
    - as ações de uma tela vão na `CommandBar`, à direita do cabeçalho; uma linha mostra uma ação principal e o resto no `MoreMenu`;
    - o que acontece só no app compilado (a bandeja, o travamento de um diálogo) o modo navegador não mostra: peça o teste a mim.
  - **O CI:**
    - o runner tira os arquivos com `core.autocrlf=true`; um arquivo lido por teste com `include_str!` que precise de LF entra no `.gitattributes`;
    - um run sem cache custa ~16 min de Windows; com o cache da `main`, ~4 min;
    - um PR só de `docs/` e `*.md` não roda o CI;
    - `gh pr checks --watch` pode sair antes do fim: confira o resultado com `gh pr checks` antes do merge;
    - junte os commits antes do push e evite reruns à toa.
  - **Conferência:**
    - confira no próprio programa e no próprio GitHub, não pela documentação;
    - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
    - não imprima conteúdo pessoal na saída: senhas, tokens, chaves, valores de `.env` e do `.gitconfig`.
  - **Build:**
    - depois de trocar os ícones, rode `cargo clean --release -p workbench-app`;
    - o build no PC deixa o `target\` grande (5,7 GB na 0.17.x): diga o tamanho na limpeza de fim de fase.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, e só o que eu aprovar sai;
  - o `CLAUDE.md` e os READMEs atualizados;
  - os executáveis de `C:\workbench` atualizados, com o meu ok e com a bandeja fechada.

## Critérios de aceite

Os da Fase 18 em `docs/plan.md`, escritos na etapa 1 e aprovados por mim.

## Limites

- **Comportamento:** nada muda fora do que a fase descreve.
  - Os comandos e eventos do Tauri e da CLI que já existem mantêm os nomes e as saídas.
  - Os formatos de arquivo só ganham chaves novas no `data\settings.json`, lidas também de um arquivo antigo.
- Nenhuma dependência nova (crates, pacotes npm, Actions) e nenhuma origem de download nova sem me perguntar, uma por uma.
- O Workbench só escreve no `%USERPROFILE%` (o `.gitconfig`, o `.ssh`) pelas telas e comandos do Git, com o diff e o backup datado antes, e só com o meu ok para aquela mudança. Chave privada nunca é lida, mostrada, copiada nem registrada.
- O Git do sistema e o `C:\composer` ficam como estão; o `PATH` do sistema nunca é escrito.
- Nada que exija administrador: o que precisar (o `ssh-agent`, o Git do PATH do sistema) vira um script com simulação por padrão, `-Apply` e `-Undo`, que eu rodo.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-18.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
