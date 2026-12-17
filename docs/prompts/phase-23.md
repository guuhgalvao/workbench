# Fase 23 — Raiz portátil, primeira execução, importar e exportar

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase (com os branches);
  - a "Estrutura do código (fase 16)", o "Mapa de C:\workbench", o bloco "Fase 17 (interface nova e idiomas)" e os itens de arquitetura "Ferramentas opcionais", "Pacotes baixados", "Pastas de `data` e `tmp`" e "Versões por projeto, conflitos e o terminal";
  - as regras 1 a 8, sobretudo a 1 (PATH e registro), a 2 (nada é apagado), a 4 (nada que exija administrador), a 5 (origens), a 6 (testes com pastas e chaves falsas) e a 8 (`%USERPROFILE%`).
- **`CONTRIBUTING.md`:** o fluxo de branch, PR e CI.
- **Em `docs/plan.md`:**
  - a seção **"Fase 23"**. As "Decisões do mantenedor (11/12/2026)" são minhas e **já estão tomadas**: não as pergunte de novo. Se um fato contradisser uma delas, mostre o fato e proponha a mudança. Os achados foram conferidos naquele dia: confira de novo o que usar;
  - a decisão "Local", no começo do plano, que esta fase muda;
  - as "Notas para a fase 23 (09/12/2026)", a linha "Inicializador, importar e exportar" da tabela e o "Ajuste 0.20.1".
- **Os relatórios:** `docs/reports/0.20.1.md` (as opcionais), `phase-9.md` (a CA e os certificados), `phase-15.md` (a release e a assinatura), `phase-16.md` (o `wb layout migrate`, com o diário e o desfazer) e `phase-22.md` (o gancho do terminal e o perfil do PowerShell).

Hoje o Workbench só funciona neste PC, ou num igual a ele:
- a raiz é `C:\workbench`, fixa no código, e qualquer outra é tratada como raiz de teste;
- uma raiz vazia não se monta: faltam o `profile.json`, o `cacert.pem` e os scripts elevados, que só existem no repositório;
- mover a pasta quebra as junções, os arquivos gerados, os lançadores do pip e o registro;
- não há como levar a configuração para outro PC.

Esta fase faz quatro coisas:
- a **raiz portátil**: a raiz é a pasta do `Workbench.exe`, e uma raiz movida ou copiada é reconhecida e tem a integração refeita;
- a **primeira execução**: numa raiz vazia, um assistente com "Começar do zero" (a stack escolhida, com o que já há no PC marcado) ou "Importar configurações";
- **exportar e importar**: um arquivo com a stack, as versões, o perfil, os sites e os ajustes, sem senhas nem dados;
- o **pedido de administrador pelo app**: os scripts elevados vão dentro do executável, e o app pede a permissão do Windows na hora, só para uma lista fechada de ações.

A versão sobe para `0.23.0` no fim.

## O que ficou para esta fase

- **PHP, Nginx, MySQL e PostgreSQL opcionais** (0.20.1): decidido, seguem o modelo das outras ferramentas.
- **Detectar o que já está no PC** e trazer marcado na escolha (notas de 09/12/2026).
- **Importar baixa tudo de novo**, porque os pacotes não ficam guardados (0.20.1).

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório, em `C:\workbench` ou no `%USERPROFILE%`; mover, copiar ou renomear a raiz real; criar branches ou tags; abrir PR; mudar nada no GitHub; instalar ou desinstalar programas; ligar recursos do Windows (o Sandbox inclusive); parar, iniciar ou configurar serviços.
- **Pode:** ler o código e o histórico; consultar o registro, as junções e os arquivos gerados (só nomes, contagens e caminhos); rodar os testes, os builds e o modo navegador; rodar o `wb` numa raiz vazia em `%TEMP%`, **sempre com `--root` e as três chaves falsas** (`--user-env-key`, `--system-env-key`, `--run-key`): o `--root` sozinho usa o PATH real; consultar a documentação; tirar prints.

**O mapa de hoje** (confira os achados da seção antes de propor):
- **A raiz:** todo uso de `DEFAULT_ROOT` e de `default_root()`, e todo `C:\workbench` escrito no front, nos catálogos, no núcleo, na CLI e nos scripts. Para cada um: é o padrão, é "raiz real ou teste?" ou é só texto?
- **As proteções dos testes:** o que hoje impede uma raiz falsa de chegar ao `.gitconfig`, ao `.ssh`, ao perfil do PowerShell, à PEP 514, ao `hosts` e ao `HKCU\Environment` reais, e o que passa a impedir. **É o ponto mais perigoso da fase:** um erro aqui faz um teste escrever no meu ambiente.
- **Os caminhos absolutos:** quem guarda o da raiz, quem reescreve cada um hoje (e com qual comando) e o que não tem quem reescreva.
- **A raiz vazia:** cada tela, menu da bandeja e comando sem nenhuma versão, sem perfil, sem sites e sem CA.
- **O que é de um PC ou de um usuário:** o DPAPI, a CA, a NRPT, o `hosts`, o Gerenciador de Credenciais, o VC++ e o WebView2.
- **A detecção que já existe:** `integration/system_path.rs`, `doctor/conflicts.rs`, `tools/nvm.rs`, `integration/java_env.rs`, `wb composer migrate` e o `import_laragon`.
- **A release:** o que o `release.yml` publica e o que falta a quem baixa só isso.

**A proposta** (um item de cada vez: como cada decisão da seção vira código, o que ficou aberto e os fatos que a contradigam). **O que ficou aberto e precisa da sua resposta medida:** o tamanho máximo do caminho da raiz, a tabela de dependências conferida no código e como o lado elevado confere o que vai rodar. Os itens:
1. **A raiz:** como o app e o `wb` a acham, o que conta como raiz, o que acontece com um executável solto, numa pasta de build ou fora de uma raiz, e quem decide entre "real" e "teste".
2. **Onde ela pode ficar:** como se confere cada recusa (o ASCII, o disco, o OneDrive, a pasta com outras coisas) e o que o assistente diz. O espaço e o acento já foram testados; meça o caminho longo, inclusive com um `node_modules` fundo.
3. **Duas raízes no mesmo PC:** qual é a integrada, o que a outra pode fazer e a instância única.
4. **O assistente:** os passos, o que cada um mostra e escreve, a stack (o detectado tem prioridade; a sugestão só sem nada detectado), marcar e desmarcar com as dependências, pular, cancelar, fechar no meio e retomar, e onde ele fica na janela. Mostre um esboço de cada passo.
5. **O que já está no PC:** o que se detecta, o que vem marcado e o que se diz de cada achado. Nada de fora é mudado.
6. **PHP, Nginx, MySQL e PostgreSQL opcionais:** o que sai junto, o que fica (os dados sempre), o que se recusa e o que muda no Diagnóstico, no Painel, nos Sites e na bandeja.
7. **O arquivo exportado:** o formato completo, com um exemplo feito de dados falsos; o que entra, o que fica de fora e como isso é dito; a versão do formato e o que acontece com um arquivo mais novo ou mais velho.
8. **Importar:** o plano, as caixas, os conflitos com o que já existe, uma versão que não é mais instalável, e a **segurança**: o arquivo pode vir de outra pessoa. Diga o que um arquivo hostil poderia tentar (o perfil do PHP, os caminhos, os nomes, os domínios, as portas) e como cada coisa é barrada.
9. **A raiz movida ou copiada:** como se percebe, o que se refaz e em que ordem, o diário e o desfazer, o que muda em outro PC e o que se faz com os venvs e as ferramentas do uv.
10. **O que a release entrega:** o zip, o `wb.exe`, o `profile.json`, o `cacert.pem` e os scripts elevados (o da fase 1 só serve para este PC).
11. **O administrador:** a lista fechada de ações; como o app pede a elevação e mostra o plano; **como o lado elevado confere o que vai rodar** (um script gravado numa pasta que o usuário escreve pode ser trocado antes), provado com um teste; o que é do usuário fora do lado elevado (com a senha de outro administrador, o `HKCU` é o dele); recusar o pedido; a instalação do VC++ e o aviso do WebView2.
12. **As aprovações que a fase pede**, cada uma com o texto proposto, para eu aprovar junto: os itens de arquitetura, as regras 1, 4, 5 e 6 e o `release.yml`. As decisões já estão tomadas; falta aprovar a redação.
13. **A CLI:** os comandos novos e o que eles imprimem, tudo simulado sem `--apply`.
14. **Os testes e a raiz falsa:** o `scripts\phase23\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, com uma raiz vazia, uma completa que é movida e uma importação; e o roteiro do **Windows Sandbox** (o arquivo `.wsb` com uma pasta só para leitura, o que conferir em cada abertura e o que eu preciso fazer). Uma VM só se algo importante não puder ser testado nele.
15. **O corte:** são duas partes, com uma parada para o meu ok no meio. Diga os PRs de cada uma e o custo de CI.
16. **A interface e os idiomas:** o assistente, os Ajustes, o achado da raiz movida, as telas vazias, a bandeja e os textos nos dois idiomas.

Fora desta fase, a não ser que eu decida: a atualização pelo app, o repositório público e a assinatura dos executáveis (fase 24), um instalador, levar bancos ou projetos no arquivo, rodar do pen drive e as ideias da lista do fim do plano. Se achar que alguma cabe aqui, proponha à parte.

**As garantias** (diga como cada uma é conferida, de preferência por script, reaproveitando o `scripts/phase16` e o `scripts/phase17`):
- em `C:\workbench`, tudo continua como antes: nenhum assistente, nenhuma mudança no PATH, nas variáveis ou nos arquivos gerados;
- no modo de teste, com qualquer raiz, nada chega ao meu ambiente real, com um teste para cada lugar;
- os comandos e os eventos do Tauri, os códigos do Diagnóstico e as saídas da CLI que já existem iguais aos de antes (`check-unchanged.ps1 -Action Capture` na `main` limpa, antes de qualquer edição, e `Compare` em cada PR);
- os testes das fases anteriores passando sem mudar as asserções, fora o que depender do modo de teste explícito (liste cada um antes);
- um arquivo exportado sem senha, chave, token, e-mail, nome de usuário nem caminho absoluto, conferido com iscas;
- os prints de todas as telas novas e mexidas, nos dois idiomas e nos dois temas, olhados um a um, com o `overflow.txt` e o `contrast.txt` limpos.

**O plano:** nenhuma dependência nova é esperada, e a única origem nova é a do VC++, já aprovada com os caminhos exatos. O que passar disso, traga um por um. Traga também as tarefas e os critérios de aceite da seção "Fase 23" revisados, para eu aprovar junto.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. as tarefas e os critérios revisados da seção "Fase 23" no `docs/plan.md` e, no `CLAUDE.md`, as regras que mudam;
  2. a raiz e o modo de teste explícito, sozinhos num PR, antes de tudo o que depende deles;
  3. a raiz vazia, o pedido de administrador, as opcionais e o "Começar do zero"; **a parada para o meu ok**;
  4. exportar e importar, e depois refazer a integração;
  5. o `scripts\phase23\fake-root.ps1`, os testes e os prints;
  6. o `release.yml`, o `CLAUDE.md` (a "Estrutura do código", o "Mapa", os comandos novos) e os READMEs, com o guia de instalação;
  7. a versão `0.23.0`.
- **No GitHub** (o `CLAUDE.local.md` vale): o agente faz sem pedir o push de um branch novo, abre o PR com o Auto-fix ligado e faz o squash merge com o CI verde. Se a ferramenta do Auto-fix não existir na sessão, diga, e eu ligo pelo app. **Continuam com o meu ok:** criar tag e release, apagar tag ou release e um branch sem merge, mudar as configurações do repositório. Um branch já mesclado sai sem pedir, conferido como na limpeza de fim de fase.
- Se um teste das fases anteriores precisar mudar além do que foi aprovado na etapa 1, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real, e este é o PC real. Nunca eleve nada nele, nem pelo app. Nunca rode nele, sem o meu ok para aquele passo: um `install`, `use` ou `integrate`, o assistente, um importar, um refazer a integração ou um script ADMIN com `--apply`/`-Apply`, nem `wb clean run --apply`;
  - a raiz real nunca é movida, copiada nem renomeada para testar;
  - um `npx tauri dev` com a raiz real dividiria o pipe e os serviços com o app aberto;
  - para ver o app compilado, use uma raiz falsa (`--root`, `--home` e as chaves falsas, a janela "Workbench (teste)"), ou me peça para fechar a bandeja: a instância é uma só por usuário;
  - a maior parte da conferência é no modo navegador.
- **Lições das fases anteriores:**
  - **Tempo e memória:**
    - rode comandos longos com limite de tempo e me diga o que está rodando quando demorar;
    - feche o que você abriu (Vite, Edge headless) assim que terminar, e não reinicie nada pesado sem me avisar. Antes de encerrar um Vite na 1420, confira de qual pasta ele é;
    - o `target\` foi limpo no fim da fase 22: o primeiro build é lento.
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - não dê a funções nomes de aliases;
    - no 5.1, um array JSON de um elemento vem como objeto: desenrole com `ForEach-Object`;
    - o `%TEMP%` do shell do agente é o caminho curto: resolva com `(Get-Item -LiteralPath $env:TEMP).FullName` antes de criar junções e de comparar caminhos;
    - uma ferramenta que lê configuração do usuário a procura no perfil real: o cenário isola o `HOME` e o `USERPROFILE`.
  - **Raiz falsa e prints:**
    - compile o `Workbench.exe` (`npx tauri build --no-bundle`) antes de me pedir um `Setup`: o padrão do `-Exe` pode estar velho;
    - os prints "antes" podem sair de uma worktree do commit de antes da fase, em `%TEMP%`, com uma junção para o `node_modules` e o Vite na porta 1421; tire a junção, como link, antes do `git worktree remove`;
    - o Workbench não aceita uma junção como versão: o `fake-root.ps1` copia as instaladas.
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Node com strings literais estragam barras invertidas, também nos documentos: use o Edit ou o Write, e depois procure caracteres de controle e caminhos sem barra nos `.md` mexidos;
    - o `python` do PC é um alias da Loja que trava: use o Node para os scripts de apoio;
    - o Git é o do Workbench (`C:\workbench\bin\git\current\cmd`);
    - rode `git fetch --prune` antes de contar branches, e confira o `headRefOid` do PR antes de um `git branch -D`;
    - no PowerShell 5.1, o stderr de um comando nativo e um `Get-Process -ErrorAction SilentlyContinue` sem resultado dão saída 1 mesmo com sucesso.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`;
    - chaves de `HKCU\Software` gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão, e a bandeja real não é aberta por ele;
    - confira o Node ativo com `wb node current`: o `npm run typecheck`, `dev` e `build` rodam com o Node 24 à frente do PATH do comando;
    - leia a saída de cada comando novo no PC real;
    - os executáveis de `C:\workbench` se trocam depois da release, com a bandeja fechada, e antes de regravar o `etc\shell\hook.ps1`.
  - **A interface:**
    - um menu do Radix que abre um diálogo não pode ser modal (`modal={false}` no `MoreMenu`);
    - as ações de uma tela vão na `CommandBar`; uma linha mostra uma ação principal e o resto no `MoreMenu`;
    - o texto de um item de menu começa com o glifo do ícone: um script que o procura usa `includes`, não `startsWith`;
    - uma simulação nunca diz que fez: "a gravar", e não "gravado";
    - o que acontece só no app compilado (a bandeja, um diálogo travado, o seletor de pasta) o modo navegador não mostra: peça o teste a mim.
  - **O CI:**
    - o runner tira os arquivos com `core.autocrlf=true`: um arquivo embutido ou lido com `include_str!` que precise de LF entra no `.gitattributes`. Os scripts elevados embutidos têm de funcionar com qualquer um dos dois;
    - um run sem cache custa ~16 min de Windows; com o cache da `main`, ~5 min;
    - os testes do DNS às vezes falham por porta ocupada no runner: rode de novo só o job que falhou;
    - um PR só de `docs/` e `*.md` não roda o CI;
    - uma mudança no `release.yml` só é testada por uma tag: combine comigo uma pré-release (tag com hífen);
    - `gh pr checks --watch` e `gh run watch` podem sair antes do fim: confira o resultado antes do merge.
  - **Conferência:**
    - confira no próprio programa e no próprio site, não pela documentação;
    - confira o código de saída dos comandos e testes;
    - meta de tempo se mede, e o que não foi atingido vai para o relatório como não atingido;
    - não imprima conteúdo pessoal na saída: senhas, tokens, chaves, valores de `.env`, `.npmrc`, `.gitconfig`, o conteúdo do meu `$PROFILE`, nem o das tabelas de um banco. Uma exportação do meu ambiente tem nomes de projetos e domínios: só a contagem aparece na conversa, e ela nunca vai para o repositório.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, com o tamanho do `target\` e os branches locais e remotos da fase; só o que eu aprovar sai, menos os branches já mesclados, que saem sem pedir;
  - o `CLAUDE.md` e os READMEs atualizados;
  - os executáveis de `C:\workbench` atualizados, com o meu ok e com a bandeja fechada;
  - os passos no PC real e no Windows limpo só com o meu ok, passo a passo, cada um simulado antes.

## Critérios de aceite

Os da Fase 23 em `docs/plan.md`, revisados na etapa 1 e aprovados por mim.

## Limites

- **Comportamento:** nada muda fora do que a fase descreve, e quem já usa `C:\workbench` não percebe diferença ao atualizar.
  - Os comandos e eventos do Tauri e da CLI que já existem mantêm os nomes e as saídas, e os códigos do Diagnóstico não mudam de nome.
  - Os formatos de arquivo só ganham chaves novas, lidas também de um arquivo antigo.
- Nenhuma dependência nova e nenhuma origem nova além da do VC++ sem me perguntar, uma por uma.
- O PATH e as variáveis do sistema só mudam pela ação elevada que quem usa pede, e só tirando o que passa na frente, com o plano antes, o backup e o desfazer.
- O Workbench não move nem copia a raiz: refaz a integração de uma que já foi movida.
- Senhas, chaves e bancos nunca entram no arquivo exportado, nem por opção.
- Importar e refazer a integração não removem versões, sites, bancos nem arquivos; o que muda ganha backup antes.
- Nada de fora do Workbench é desinstalado, parado ou mudado só porque foi detectado.
- O app só eleva as ações da lista fechada, cada uma a pedido de quem usa. Os scripts continuam com simulação por padrão, `-Apply` e `-Undo`, e rodam também à mão.
- O agente não executa nada que exija administrador.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-23.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
