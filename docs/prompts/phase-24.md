# Fase 24 — Abertura do repositório e atualização do próprio Workbench

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase (com os branches);
  - a "Estrutura do código (fase 16)", o "Mapa de C:\workbench" e os itens de arquitetura "Raiz portátil e primeira execução" e "Pacotes baixados";
  - as regras 1 a 8, sobretudo a 2 (nada é apagado), a 4 (nada que exija administrador), a 5 (origens) e a 6 (testes com pastas e chaves falsas).
- **`CONTRIBUTING.md`, `README.md` e as versões em português:** o que eles prometem hoje a quem chega.
- **Em `docs/plan.md`:**
  - a "Ordem recomendada" (item 10) e as linhas "Atualização do próprio Workbench" e "Repositório para colaboradores" da tabela de avaliação;
  - as "Decisões que dependem de você" das "Notas para a fase 23": a do repositório público e da licença **já está tomada** (03/12/2026): público, com a licença MIT. Não a pergunte de novo. Se um fato contradisser uma decisão, mostre o fato e proponha a mudança.
- **Os relatórios:**
  - `phase-15.md`: a seção 9 (o que o repositório expõe e a assinatura) e as pendências;
  - `phase-23.md`: a release com o zip, os riscos que sobraram e o teste num Windows limpo;
  - `phase-16.md`: o `_archive\builds` e as cópias que as releases substituíram.

Hoje:
- o repositório é privado, numa conta pessoal no plano gratuito;
- o GitHub não aplica a proteção da `main` num repositório privado: vale o combinado no `CONTRIBUTING`;
- o CI gasta a cota mensal do plano (US$ 12, que acabou em 16/12/2026: a `v0.23.0` saiu à mão, com os executáveis da `rc.5`);
- as releases só podem ser baixadas por quem tem acesso;
- os executáveis não são assinados: o SmartScreen e o UAC mostram "editor desconhecido";
- quem usa só descobre uma versão nova abrindo o GitHub, e a troca do `Workbench.exe` e do `wb.exe` é à mão, com a bandeja fechada.

Esta fase faz três coisas:
- a **abertura**: o repositório público com a licença MIT, sem nada pessoal no que fica público, e as regras da `main` ligadas;
- a **assinatura** dos executáveis, se houver um caminho que caiba (a decisão adiada desde a fase 15);
- a **atualização pelo app**: o Workbench vê que há uma versão nova, mostra as notas e troca os próprios executáveis com o ok de quem usa.

A versão sobe para `0.24.0` no fim.

## O que ficou para esta fase

- **O que o histórico expõe** (fase 15, seção 9): caminhos com o usuário do Windows, nome e e-mail nos commits, nomes de projetos e de sites reais (alguns de clientes) nos `docs/`, nos testes, nos dados de exemplo (`mock.ts`) e nos prints. A recomendação era um repositório público novo com um commit inicial limpo, e este ficaria privado como arquivo; a outra opção era reescrever o histórico (o `git filter-repo`, ferramenta nova).
- **A assinatura** (fase 15): a SignPath Foundation (de graça para open source, em nome dela) como primeira opção; o Certum Open Source (pago, em nome da pessoa) como segunda; o Azure Artifact Signing não aceita pessoa física do Brasil.
- **O e-mail `noreply`** do GitHub nos commits.
- **O executável elevado** numa pasta que o usuário escreve (risco da fase 23), que a assinatura e a atualização tocam.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório, em `C:\workbench` ou no `%USERPROFILE%`; criar repositórios, branches ou tags; abrir PR; mudar nada no GitHub (a visibilidade, as configurações, os rulesets, os segredos); pedir uma conta ou um certificado em nome de ninguém; trocar os executáveis do PC.
- **Pode:** ler o código, o histórico e os metadados do GitHub (`gh api`, sem imprimir valores pessoais); rodar os testes, os builds e o modo navegador; consultar a documentação do GitHub, da SignPath e das outras opções; rodar o `wb` numa raiz falsa (`--root` e as três chaves falsas).

**A varredura do que ficaria público** (sem imprimir os valores: só o tipo, o arquivo, a quantidade e o commit):
- os arquivos versionados e **todo o histórico**: caminhos com o meu usuário, nome, e-mail, nomes de projetos, sites, domínios e bancos do meu PC (o `CLAUDE.md` inclusive), nomes de clientes, prints, fixtures e os dados de exemplo;
- os metadados: os autores dos commits, as mensagens, os PRs, as issues, os comentários, as notas das releases e os nomes dos branches e das tags;
- o que o GitHub mostra de um repositório público além do código (os runs do Actions e os seus logs, os artefatos, o Dependabot, os alertas);
- o que nunca pode ter entrado: tokens, chaves, `.env`, senhas. Na fase 15, nada; confira de novo desde então.

**A proposta** (um item de cada vez: o fato, a opção recomendada e as outras, o que eu faço e o que você faz):
1. **Como abrir:** um repositório novo com um commit inicial limpo, ou o atual com o histórico reescrito, ou o atual como está (se a varredura disser que dá). Para cada um: o que se perde (os PRs, as issues, as releases, as tags, os links dos relatórios, as estrelas), o que fica privado, o que muda para os colaboradores e para o `git remote` deste PC, e quem faz cada passo no GitHub.
2. **O que sai ou muda antes:** a lista do que a varredura achou e a troca de cada item (nomes genéricos nos dados de exemplo e nos testes, os prints refeitos, os `docs/` com `%USERPROFILE%`). O `CLAUDE.local.md` continua fora do git.
3. **A licença e os arquivos de um projeto aberto:** o `LICENSE` (MIT, com o nome que eu disser), o aviso das licenças das dependências (o que o Cargo e o npm trazem, e o que o zip da release precisa levar), o `SECURITY.md` (como relatar uma falha), o `CODE_OF_CONDUCT.md` (se fizer sentido) e os READMEs com o guia de instalação.
4. **As regras da `main`:** o ruleset (PR obrigatório, o CI verde, o squash, sem force push, as tags `v*` só para o mantenedor), o `CODEOWNERS` e o que muda no `CONTRIBUTING` e no `CLAUDE.local.md` (o squash merge que o agente faz hoje sem pedir).
5. **O CI num repositório público:** o custo (os runners padrão são gratuitos num público: confira), os `paths` e o cancelamento que hoje poupam a cota, os segredos, os PRs de forks (o que eles podem rodar e ver), as permissões do `GITHUB_TOKEN` e as Actions presas por SHA.
6. **A assinatura:** as opções que cabem a uma pessoa física no Brasil, o custo, o que cada uma exige do build (o CI que assina, um build verificável), em nome de quem sai o certificado, o que muda no SmartScreen e no UAC, e o que fazer se nenhuma couber agora. Pedir a conta ou o certificado é comigo.
7. **A atualização pelo app**, do começo ao fim:
   - onde se procura uma versão nova (as releases do repositório público: a origem nova, com os caminhos exatos para a regra 5), quando (ao abrir, a cada tantas horas, com um botão "Procurar agora") e com que limite de pedidos à API;
   - os canais: só as finais por padrão, as pré-releases por opção; e nunca uma versão mais velha;
   - a conferência: o `SHA256SUMS` da release e, com a assinatura, o Authenticode do editor esperado; um arquivo que não confere nunca é executado;
   - a troca do `Workbench.exe` em uso e do `bin\wb\wb.exe` numa raiz portátil: o download em `tmp\staging`, os serviços parados de forma limpa, a bandeja que sai e volta, o antigo guardado para voltar (onde: o `_archive\builds` não recebe mais cópias desde a fase 16), e o que acontece se a troca falhar no meio;
   - os dados de uma versão nova que a velha não lê (os formatos que só ganham chaves) e as tarefas de uma versão (o `wb layout migrate`, o `wb root repair`): quem as roda depois da troca;
   - a CLI (`wb self status|update [--apply]`, ou o nome que couber), a tela (Ajustes > Sobre, o aviso no Painel e na bandeja) e o que a bandeja mostra com a janela fechada;
   - o que fica de fora: atualização silenciosa, sem o ok de quem usa, nunca.
8. **O administrador e a atualização:** a ação elevada roda o próprio `Workbench.exe`, e a atualização o troca. O que impede um `Workbench.exe` trocado por outro programa de ser elevado, com e sem a assinatura.
9. **As aprovações que a fase pede**, cada uma com o texto proposto: a origem nova (regra 5), os itens de arquitetura, as regras do `CLAUDE.md` que mudam e os passos no GitHub que só eu faço.
10. **Os testes:** a atualização contra um servidor falso local (as releases, um `SHA256SUMS` errado, um arquivo trocado, uma versão mais velha, a rede caindo no meio), numa raiz falsa, e uma pré-release de verdade para ver a troca de ponta a ponta (combine comigo).
11. **O corte:** os PRs, a ordem (o que precisa estar pronto antes de abrir o repositório) e o custo de CI enquanto ele for privado.
12. **A interface e os idiomas:** os textos novos nos dois idiomas e os prints.

Fora desta fase, a não ser que eu decida: um instalador (MSI ou MSIX), a loja da Microsoft, o winget, a telemetria e as ideias da lista do fim do plano. Se achar que alguma cabe aqui, proponha à parte.

**As garantias** (diga como cada uma é conferida, de preferência por script):
- nada pessoal no que fica público, conferido por uma varredura no conteúdo e no histórico que vão ser publicados, com iscas;
- quem já usa `C:\workbench` não percebe diferença até pedir uma atualização;
- uma atualização nunca roda um arquivo que não confere, nunca volta para uma versão mais velha e nunca deixa a raiz sem um `Workbench.exe` que abre;
- os comandos e os eventos do Tauri, os códigos do Diagnóstico e as saídas da CLI que já existem iguais aos de antes (`scripts\phase16\check-unchanged.ps1`);
- os prints das telas novas e mexidas, nos dois idiomas e nos dois temas, com o `overflow.txt` e o `contrast.txt` limpos.

**O plano:** escreva a seção "Fase 24" do `docs/plan.md` (as tarefas e os critérios de aceite) para eu aprovar. Dependências e origens novas, uma por uma.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. a seção "Fase 24" no `docs/plan.md` e, no `CLAUDE.md`, as regras que mudam;
  2. o que sai ou muda antes da abertura (dados de exemplo, testes, prints, `docs/`), com a varredura limpa;
  3. a licença, os arquivos do projeto aberto e os READMEs;
  4. a atualização pelo app, com os testes contra o servidor falso;
  5. a assinatura, se aprovada;
  6. **a parada para o meu ok** antes de qualquer passo de abertura no GitHub;
  7. a abertura, as regras da `main` e o CI, cada passo no GitHub feito por mim ou com o meu ok para aquele passo;
  8. a versão `0.24.0`.
- **No GitHub** (o `CLAUDE.local.md` vale): o agente faz sem pedir o push de um branch novo, abre o PR com o Auto-fix ligado e faz o squash merge com o CI verde. **Continuam com o meu ok:** criar tag e release, apagar tag ou release e um branch sem merge, **mudar a visibilidade ou qualquer configuração do repositório**, criar um repositório, os rulesets e os segredos. Um branch já mesclado sai sem pedir, conferido como na limpeza de fim de fase.
- **A cota do Actions:** enquanto o repositório for privado, a cota pode acabar no meio do mês (acabou em 16/12/2026 e volta no dia 1º, às 00:00 UTC). Poupe runs; se ela acabar, me diga e combine comigo como seguir.
- Se um teste das fases anteriores precisar mudar, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real, e este é o PC real. Nunca eleve nada nele, nem pelo app. Nunca rode nele uma atualização, uma troca de executável, um `install`, `use` ou `integrate` sem o meu ok para aquele passo;
  - para ver o app compilado, use uma raiz falsa (`--root`, `--home` e as chaves falsas, a janela "Workbench (teste)"), ou me peça para fechar a bandeja: a instância é uma só por usuário.
- **Lições das fases anteriores:**
  - **Tempo e memória:**
    - rode comandos longos com limite de tempo e me diga o que está rodando quando demorar;
    - a suíte completa com 4 jobs e 4 threads (`CARGO_BUILD_JOBS=4 cargo test --workspace --no-fail-fast -- --test-threads=4`): sem limite, o sistema já a interrompeu por falta de memória;
    - feche o que você abriu (Vite, Edge headless, um servidor falso) assim que terminar. Antes de encerrar um Vite na 1420, confira de qual pasta ele é.
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - no 5.1, o `Compress-Archive` grava as pastas do zip com barra invertida; o do CI grava com `/`. Um zip montado à mão usa o `System.IO.Compression` com os nomes explícitos;
    - o `%TEMP%` do shell do agente é o caminho curto: resolva com `(Get-Item -LiteralPath $env:TEMP).FullName` antes de comparar caminhos.
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Node com strings literais estragam barras invertidas, também nos documentos: use o Edit ou o Write;
    - no Git Bash, `gh api /caminho` vira um caminho de arquivo: tire a barra inicial;
    - o `python` do PC é um alias da Loja que trava: use o Node para os scripts de apoio;
    - rode `git fetch --prune` antes de contar branches, e confira o `headRefOid` do PR antes de um `git branch -D`;
    - mensagens de commit num arquivo UTF-8 sem BOM, com `git commit -F`.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`;
    - o Windows Sandbox deste PC não abre (o `udwm.dll` 10248 trava dentro dele; `phase-23.md`, seção 5.2): um teste num Windows limpo é no segundo PC, à mão, por mim, com um roteiro;
    - um Windows novo vem com a política de execução `Restricted`: os terminais do app rodam com `-ExecutionPolicy RemoteSigned`;
    - confira o Node ativo com `wb node current`: o `npm run typecheck`, `dev` e `build` rodam com o Node 24 à frente do PATH do comando;
    - os executáveis de `C:\workbench` se trocam depois da release, com a bandeja fechada e com o meu ok.
  - **A interface:**
    - as ações de uma tela vão na `CommandBar`; uma linha mostra uma ação principal e o resto no `MoreMenu`;
    - uma simulação nunca diz que fez: "a gravar", e não "gravado";
    - o que acontece só no app compilado (a bandeja, a troca do executável, um diálogo nativo) o modo navegador não mostra: peça o teste a mim.
  - **O CI:**
    - o runner tira os arquivos com `core.autocrlf=true`: um arquivo lido com `include_str!` que precise de LF entra no `.gitattributes`;
    - os testes do DNS e de socket às vezes falham por porta ocupada: rode de novo só o que falhou;
    - um PR só de `docs/` e `*.md` não roda o CI;
    - uma mudança no `release.yml` só é testada por uma tag: combine comigo uma pré-release;
    - `gh pr checks --watch` e `gh run watch` podem sair antes do fim: confira o resultado antes do merge.
  - **Conferência:**
    - confira no próprio programa e no próprio site, não pela documentação;
    - confira o código de saída dos comandos e testes;
    - não imprima conteúdo pessoal na saída: senhas, tokens, chaves, e-mails, valores de `.env`, `.gitconfig`, o conteúdo do meu `$PROFILE` nem nomes de projetos e clientes. Da varredura, só o tipo, o arquivo e a contagem aparecem na conversa.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, com o tamanho do `target\` e os branches locais e remotos da fase; só o que eu aprovar sai, menos os branches já mesclados, que saem sem pedir;
  - o `CLAUDE.md`, o `CONTRIBUTING` e os READMEs atualizados;
  - os executáveis de `C:\workbench` atualizados pela própria atualização do app, com o meu ok e com a bandeja fechada se for à mão.

## Critérios de aceite

Os da Fase 24 em `docs/plan.md`, escritos na etapa 1 e aprovados por mim.

## Limites

- **Comportamento:** nada muda fora do que a fase descreve, e quem já usa `C:\workbench` não percebe diferença até pedir uma atualização.
  - Os comandos e eventos do Tauri e da CLI que já existem mantêm os nomes e as saídas, e os códigos do Diagnóstico não mudam de nome.
  - Os formatos de arquivo só ganham chaves novas, lidas também de um arquivo antigo.
- Nenhuma dependência nova e nenhuma origem nova sem me perguntar, uma por uma.
- Nada pessoal, de cliente ou do meu PC vai para o que fica público.
- A atualização nunca é silenciosa e nunca roda um arquivo que não confere.
- O agente não executa nada que exija administrador e não muda a visibilidade nem as configurações do repositório.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico do repositório atual não é reescrito sem a minha decisão no item 1.

## Entrega

`docs/reports/phase-24.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
