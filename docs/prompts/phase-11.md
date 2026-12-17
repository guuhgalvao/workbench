# Fase 11 — Limpeza: projetos, caches e temporários

Leia antes:
- `CLAUDE.md` (a conversa comigo é sempre em português do Brasil; commits e código em inglês), sobretudo a regra 2 ("nunca apagar nada em `C:\workbench`"), que esta fase precisa rever comigo;
- em `docs/plan.md`, a seção "Fase 11" e a "Fases seguintes" (as regras que valem para todas as fases, inclusive a limpeza de fim de fase);
- `scripts\maintenance\clear-dependencies.ps1`: as medições e as regras de segurança que passam para o núcleo;
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-9.md`: os sites e as raízes (`etc\sites.json`, `www\`), que são a lista de projetos;
  - `phase-5.md`: os downloads (`data\downloads`, `manifest.json`, `.part`, `.bad-*`), a instalação atômica (`tmp\staging`) e a Lixeira (`Trash`);
  - `phase-7.md`: o npm (`data\npm-cache`) e o pnpm (`data\pnpm` com o store, `data\pnpm-cache`, `data\pnpm-state`);
  - `phase-8.md`: os logs com rotação (`data\logs`), os backups e inventários do MySQL (`data\backup\mysql`) e o `tmp\mysql`;
  - `phase-10.md`: os backups novos (`<ts>-dns`, `<ts>-nginx`, `<ts>-apply-all`) e a seção 7 (o que ficou fora do repositório: os executáveis em `_archive`, os `etc\ssl\sites\wbcheck.*` do teste de um site já removido).

Em 25/11/2026, uma limpeza manual liberou cerca de 16 GB de dependências dos projetos e 15 GB de pastas antigas do Node no `AppData`. O script `clear-dependencies.ps1` nasceu dela, e um erro numa junção quebrada (`.next\node_modules`) mostrou que remover pastas de projeto pede cuidado. Esta fase transforma isso numa tela "Limpeza": ela mostra o que dá para recriar, quanto ocupa e quanto sai de fato, e remove só o que eu marcar.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não remova, não mova e não esvazie nada, nem rode `pnpm store prune`, `npm cache clean` ou `composer clear-cache`. Pode medir, listar e rodar comandos que só leem (`pnpm store status`, `git check-ignore`, `git ls-files`), sem seguir junções nem symlinks.

**Estado atual neste PC** (tamanho e quantidade de arquivos de cada item)
- **Projetos:** os sites (`wb site list`), `C:\workbench\www`, `C:\workbench\apps` e outras raízes que existam. Para cada projeto:
  - se tem git;
  - o gerenciador e o lockfile (pnpm, npm, yarn, Composer);
  - o `node_modules` e o `vendor`;
  - as saídas de build da lista do plano, dizendo quais o git ignora e quais são versionadas;
  - os caches do Laravel (`storage\framework\cache\data`, `views`, `sessions`, `storage\logs`);
  - a última mudança, para o filtro "parados há N dias".
- **Quanto sai de fato:** num `node_modules` do pnpm, quantos arquivos têm outros hard links (o store) e quanto a remoção liberaria (o `nNumberOfLinks`). Compare com o tamanho aparente.
- **Caches do Workbench:**
  - `data\npm-cache`, `data\pnpm` (store; o que o `pnpm store status`/`prune` diria), `data\pnpm-cache` e `data\composer\cache`;
  - `data\downloads`: zips de versões instaladas e não instaladas, `.part`, `.bad-*`, catálogo;
  - `data\webview2`: `Cache`, `Code Cache`, `GPUCache` e o resto, dizendo o que não pode sair.
- **Temporários e logs:**
  - `tmp\`: as sessões do PHP e a idade delas, `tmp\staging`, `tmp\mysql`, `tmp\nginx`;
  - o log de erros do PHP;
  - `data\logs`: os rotacionados e os atuais;
  - `data\logs\nginx`: se o `access.log` e o `error.log` crescem sem rotação.
- **Backups:** `data\backup` agrupado por tipo (PATH, `php.ini`, `apply-all`, `integrate`, `nginx`, `dns`, MySQL…), com a quantidade, o tamanho, o mais antigo e o mais recente de cada tipo. Os `php.ini.bak-*` dentro de cada versão em `bin\php`.
- **Versões sem uso:** PHP, Node, pnpm, MySQL, Mailpit e Nginx que não estão ativos nem são usados por algum site (o PHP por site da fase 9).
- **Sobras:** `etc\ssl\sites\<nome>.*` de sites que não existem mais. Pelo plano, o `etc\` está fora do escopo: diga se essas sobras devem entrar.
- **`_archive`:** só o tamanho por pasta.
- **A Lixeira:** a capacidade configurada no disco C:, e o que o crate `trash` faz quando um item não cabe (falha, apaga direto ou pergunta?). Confira no código do crate e num teste com uma pasta de `%TEMP%`, e não pela documentação.
- **Arquivos em uso:** como a remoção se comporta com um servidor de desenvolvimento rodando num projeto (`ERROR_SHARING_VIOLATION`, um arquivo `.node` carregado), e como detectar isso antes, se possível.
- **Desempenho:** quanto tempo leva medir tudo isso (centenas de milhares de arquivos), e o que ajuda: varredura em paralelo, cache da última análise, cancelamento.

**A regra 2** ("nunca apagar nada em `C:\workbench`")
- Esta fase remove coisas dentro de `C:\workbench` (dependências e saídas de build em `www` e `apps`, caches em `data`, temporários em `tmp`).
- Proponha o novo texto da regra 2 para eu aprovar, deixando claro:
  - o que o app pode remover, e só depois de eu marcar e confirmar na tela;
  - o que você, Claude, pode remover;
  - o que continua intocável (`_archive`, `bin\` fora das remoções de versão, `etc\`, `data\mysql`, `data\mailpit`, `data\secrets`, `C:\laragon`, `C:\composer`).
- No PC real, você nunca roda `wb clean run --apply` sem o meu ok para aquela execução.

**Núcleo, CLI e telas**
- O módulo `cleanup`:
  - uma fonte por categoria;
  - a análise devolve itens com caminho, tamanho aparente, estimativa a liberar, motivo, como remover (definitivo ou Lixeira) e o comando de reinstalação;
  - a aplicação remove só os itens marcados e devolve, item por item, o que saiu, o que ficou e por quê.
- As regras de segurança do plano, cada uma com o seu teste:
  - nunca seguir junções nem symlinks;
  - uma junção quebrada perde só o link;
  - nada versionado no git sai;
  - dependências só com lockfile;
  - um arquivo em uso não para o resto;
  - caminhos longos com `\\?\`.
- O `pnpm store prune`, o `npm cache clean --force` e o `composer clear-cache`: rodam pelo `exec`, com o ambiente do Workbench. Diga o que cada um faz de fato e se a medição antes e depois é confiável.
- A CLI do plano (`wb clean scan|run`), tudo simulado sem `--apply`.
- A tela "Limpeza" e o cartão "Espaço" no Painel: traga o esboço.
  - A tela "Domínios e HTTPS" da fase 10 é o modelo: cada parte num expander, o cabeçalho diz o estado, e só o que precisa de ação ganha um botão.
  - Você aprovou isso porque a tela Nginx tinha ficado poluída. Evite listas longas abertas: centenas de `node_modules` precisam de agrupamento, filtro e totais.
- Os ajustes em `data\settings.json`: as raízes, as exclusões, os dias de retenção e o lembrete, se decidido.

**Origens novas de download** (regra 5): nenhuma prevista. Se aparecer alguma, só com a minha aprovação.

**Decidir** — traga a sua recomendação para cada um:
1. Como remover: tudo para a Lixeira, ou definitivo para o que o gerenciador ou o build recria e Lixeira para logs, sessões, backups e versões (a recomendação do plano). Considere o que o `trash` faz quando o item não cabe.
2. A retenção de `data\backup`: o N de dias, e se o "mais recente de cada tipo" vale também para os `php.ini.bak-*` em `bin\php`.
3. O lembrete no Painel (a partir de X GB) agora ou nas ideias.
4. O agrupamento padrão da tela: por categoria ou por projeto.
5. O novo texto da regra 2.
6. As sobras de `etc\ssl\sites` de sites removidos: entram como item (Lixeira) ou ficam fora.
7. Os logs do Nginx: rotação pelo Workbench (como os dos serviços) ou só a limpeza dos antigos.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o `cleanup` no núcleo: a varredura sem seguir links, a medição com hard links e a remoção com caminhos longos, com os testes de segurança numa raiz falsa (`%TEMP%`);
  2. as fontes, uma por categoria, cada uma com testes;
  3. os comandos dos gerenciadores (`pnpm`, `npm`, `composer`) pelo `exec`;
  4. a CLI;
  5. a fila do app (`jobs.rs`), com progresso e cancelamento;
  6. a tela "Limpeza", o cartão do Painel e os ajustes.
- Os testes das fases anteriores têm de continuar passando, e a simulação de `wb php apply-profile` nas 6 versões reais tem de continuar "Nothing to do".
- Testes automáticos usam raiz falsa e chaves falsas, nunca as pastas reais de `www`, `apps`, `data` ou `tmp`. O arquivo travado do teste é aberto pelo próprio teste e fechado no fim.
- **Raiz falsa** (`scripts\phase11\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, no modelo das fases anteriores), com o cenário do critério de aceite:
  - projetos pnpm, npm, yarn e Composer;
  - um `vendor` versionado e um sem `composer.json`;
  - um projeto sem lockfile;
  - um `.next` ignorado e um `dist` versionado;
  - uma junção para fora e uma quebrada;
  - um arquivo travado.
  - Para os gerenciadores, os pacotes vêm de um registro local ou do cache (sem origem nova); se precisar de rede, me pergunte antes.
- **Cada passo no PC real é confirmado por mim, um por um:**
  1. trocar os executáveis;
  2. a primeira análise (só leitura), com o resultado comparado com a Etapa 1;
  3. os caches do Workbench;
  4. o `pnpm store prune`;
  5. as dependências e as saídas de build dos projetos parados;
  6. os temporários e os logs;
  7. a retenção dos backups;
  8. as versões sem uso.
  - Depois de cada passo: o espaço liberado contra o estimado, e a reinstalação de um projeto pelo comando mostrado.
- **Lições das fases anteriores:**
  - no PowerShell 5.1, o `Start-Process` não põe aspas nos argumentos, e o caminho do usuário tem espaço (`%USERPROFILE%\…`): use o `ConvertTo-ArgText`;
  - os scripts são só ASCII e rodam no Windows PowerShell 5.1;
  - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa), e variáveis novas do ambiente do usuário não chegam ao seu shell: testes que dependem disso, eu rodo, ou você lê o valor do registro;
  - processos filhos herdam handles herdáveis: na fase 10, os sockets do DNS ficaram presos ao nginx e ao php-cgi. Confira o que os comandos que a limpeza dispara herdam;
  - confira no próprio programa e no próprio Windows, e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
  - não imprima conteúdo pessoal na saída: valores do PATH, `.env` dos projetos, backups;
  - feche a bandeja real antes de abrir a da raiz falsa. O `Workbench.exe` aberto à mão abre a janela, e com `--tray` fica só na bandeja.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- O visual segue o da tela "Domínios e HTTPS". A aprovação final é minha, no app rodando.
- **No fim:**
  - o `scripts\maintenance\clear-dependencies.ps1` sai na limpeza de fim de fase (com o meu ok);
  - o `CLAUDE.md` passa a citar o `wb clean` e a nova regra 2;
  - a limpeza de fim de fase do `CLAUDE.md`: a lista com o motivo de cada item, e só o que eu aprovar sai.

## Critérios de aceite

Os da Fase 11 em `docs/plan.md`.

## Limites

- Nada que exija administrador.
- Nada é removido no PC real sem o meu ok para aquela execução. Até eu aprovar o novo texto, vale a regra 2 como está.
- Fora do escopo, nunca tocados:
  - o `AppData` de outros programas, o `%TEMP%` do Windows, a Lixeira e o Docker;
  - `C:\laragon` e `C:\composer`;
  - `data\mysql`, `data\mailpit` e `data\secrets`;
  - `etc\`, salvo o que eu aprovar na decisão 6;
  - `bin\`, salvo pelas remoções de versão que já existem.
- O `_archive` só é medido e aberto, nunca alterado.
- Nunca seguir junções nem symlinks. Nada versionado no git sai.
- Não inicie, pare nem configure o MySQL, o PostgreSQL, o Docker ou o Nginx sem me perguntar. Não encerre servidores de desenvolvimento nem editores para destravar arquivos: o item fica, com o motivo.
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.

## Entrega

`docs/reports/phase-11.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase 12.
