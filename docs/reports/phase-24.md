# Fase 24 — Relatório: abertura do repositório, assinatura e atualização pelo app (0.24.0)

18/12/2026. Plano aprovado: `docs/plan.md`, "Fase 24". **A 0.24.0 saiu sem assinatura** (decisão do mantenedor, 18/12/2026), e a SignPath não será pedida por enquanto (seção 7).

## 1. O que foi feito

No repositório anterior (privado, hoje `workbench-archive`): o plano e as regras, a varredura e as trocas do conteúdo pessoal, a licença, os avisos de terceiros, o `SECURITY.md`, os READMEs, o `CONTRIBUTING` e o CI sem `paths-ignore`.

No repositório público, que começa no commit limpo `9588740`:

| PR | O quê |
|---|---|
| #5 | O registro da abertura no plano, usado também para testar as regras da `main`. |
| #6 | A varredura aceita o nome do perfil do GitHub só como autor de um commit de merge feito pelo GitHub. |
| #7 | A página Git mostrava também as configurações do repositório da pasta em que o processo roda. |
| #8 | **O núcleo da atualização:** `selfupdate` (a lista, o download e as conferências, o diário, a troca e o guardião) e o `settings.json` que guarda as chaves que não conhece. |
| #9 | **A atualização no app:** `wb self`, Ajustes > Sobre, o aviso do Painel, o item da bandeja e o diálogo com as notas. |
| #10 | **O pino:** o `Workbench.exe` não pode ser trocado enquanto o administrador é pedido. |
| #11 | O `WB_RELEASE` no `release.yml`, a raiz falsa, os READMEs e o `CLAUDE.md`. |
| #12 | A versão `0.24.0` e o rascunho deste relatório. |
| #14 | O resultado da `rc.1` neste relatório. |
| #15 | A atualização para a `rc.2` neste relatório. |
| #16 | O relatório final e a limpeza de fim de fase. |
| este | A `0.24.0` pela atualização, o Dependabot e o `target\`. |

Nenhuma dependência nova. Uma origem nova, aprovada no plano: as releases deste repositório (regra 5).

## 2. Os critérios de aceite

| # | Critério | Estado |
|---|---|---|
| 1 | A varredura | As 18 iscas do `--self-test` são achadas e o tree está limpo. O histórico passa com a exceção do #6. |
| 2 | O repositório público | Feito: um push direto na `main`, um merge antes do CI (mesmo com `--admin`) e um merge sem a revisão foram recusados. |
| 3 | As licenças | Feito: o zip da `rc.1` leva o `LICENSE.txt` e o `THIRD-PARTY-NOTICES.txt` (343 pacotes). |
| 4 | A atualização | Os testes do núcleo passam, com processos reais. A raiz falsa passou com a bandeja de verdade (seção 4). A `rc.2` e a `0.24.0` chegaram pela própria atualização, pela janela (seções 4.2 e 4.3). |
| 5 | Nada muda para quem não pede | O `check-unchanged` só mostra nomes novos (seção 3). |
| 6 | O administrador | Feito nos testes. Um pedido real do UAC com o arquivo preso ainda não foi visto. |
| 7 | A assinatura | Fica de fora por enquanto, por decisão do mantenedor (seção 7). As releases dizem que saem sem assinatura, e a conferência do editor já está no código (critério 6). |
| 8 | Telas e textos | Os nove estados de Ajustes > Sobre e do Painel, olhados um a um (o "novo", o diálogo e o "baixando" nos dois idiomas e nos dois temas), com `overflow.txt` vazio e nenhum contraste abaixo do mínimo; `texts.mjs check` e `parity` em 0. Os prints do README não mudam: o estado padrão do modo navegador não mostra o aviso. |
| 9 | Fim de fase | Feito: este relatório, a limpeza (seção 8) e os executáveis de `C:\workbench` na `0.24.0` pela própria atualização (seção 4.3). |

## 3. O `check-unchanged` (17/12/2026)

Contra a captura feita antes da atualização, sem os prints: nenhum teste, comando, opção, comando do Tauri ou evento sumiu. Entraram o `wb self`, sete comandos do Tauri, um evento e 28 testes. O perfil é igual. Duas diferenças não vêm da fase: um texto de um comentário antigo, que o comparador pareia de outro jeito, e o `listen` de um site, que mudou no `etc\sites.json` do PC entre as duas leituras.

## 4. A raiz falsa (17/12/2026)

`scripts\phase24\fake-root.ps1 -Action Scenario -Apply`, com dois builds reais, a bandeja, o guardião e o Mailpit em portas altas. Passou inteiro:

- um zip alterado é recusado, e o Workbench continua o mesmo;
- da `rc.1` para a `rc.2` com a bandeja aberta: o Mailpit volta sozinho, e os executáveis da `rc.1` ficam em `data\backup`;
- uma versão que não responde como a pedida é desfeita sozinha, e o Mailpit volta;
- o `wb self rollback`;
- a mesma atualização com a bandeja fechada;
- os executáveis das quatro trocas continuam em `data\backup`.

O que ela não cobre: os botões da janela e o item da bandeja (a troca foi pedida pelo `wb`) e o download do GitHub.

### 4.1 A `v0.24.0-rc.1` (17/12/2026)

A primeira release pública, no commit `92fc416`, compilada pelo `release.yml` e sem assinatura. Nos arquivos baixados do GitHub:

- os hashes batem com o `SHA256SUMS`;
- o zip tem só os quatro arquivos, com os executáveis iguais aos soltos;
- o produto e a versão do `Workbench.exe` estão certos, e o `wb self status` diz `0.24.0-rc.1`;
- nenhum executável traz o nome da pasta do usuário do PC do mantenedor.

No PC do mantenedor, a troca foi à mão, porque a 0.23.0 não se atualiza, com os executáveis de antes em `data\backup`. O mantenedor conferiu que os serviços e um site abrem, que Ajustes > Sobre mostra a versão, com a procura automática desligada, e que "Procurar agora" responde sem oferecer nada.

### 4.2 A `v0.24.0-rc.2` pela atualização (18/12/2026)

O mesmo código da `rc.1`, com as mesmas conferências dos arquivos publicados. O mantenedor fez a atualização pela janela: o canal "pré-releases" em Ajustes > Sobre, "Procurar agora" e "Atualizar e reiniciar". Nenhuma falha. Depois dela:

- o `Workbench.exe` é igual ao da release, e o `wb self status` diz `0.24.0-rc.2`, com a volta para a `rc.1`;
- o MySQL, o Nginx e os grupos do PHP, que estavam rodando, voltaram sozinhos;
- os executáveis da `rc.1`, o `settings.json` e o `sites.json` estão em `data\backup\<ts>-update`, e o diário foi guardado.

A raiz falsa foi removida depois disso.

### 4.3 A `v0.24.0` pela atualização (18/12/2026)

A release final, do commit `14f269c`, sem assinatura, passou pelas mesmas conferências dos arquivos publicados. As notas dizem "First release", porque é a primeira versão final do repositório público. O mantenedor atualizou pela janela, da `rc.2`. Depois:

- o `Workbench.exe` e o `wb.exe` são iguais aos da release, e o `wb self status` diz `0.24.0`, com a volta para a `rc.2`;
- o MySQL, o Nginx e os grupos do PHP voltaram sozinhos;
- os executáveis da `rc.2` estão em `data\backup\<ts>-update`, e o `tmp\staging` ficou vazio.

## 5. O que a fase achou

- **A página Git** (#7): o `git config --list` inclui o `local` e o `worktree` do repositório da pasta atual. Nenhuma asserção mudou; a amostra do teste ganhou linhas.
- **O autor dos merges:** o GitHub assina o squash com o nome do perfil, e não com o login. O #5 publicou esse nome. O mantenedor decidiu deixar assim (17/12/2026); em qualquer outro lugar a varredura o recusa.
- **Um teste instável, de antes da fase:** `doctor::tests::dns_and_the_ca_outside_the_browsers` disputa uma porta UDP e falha de vez em quando.

## 6. Limites conhecidos

- Sem assinatura, o `SHA256SUMS` prova que o arquivo chegou inteiro, e não quem o publicou (`SECURITY.md`).
- O pino fecha a janela entre conferir e pedir o administrador. Um programa do mesmo usuário ainda pode pedir o administrador por conta própria.
- A 0.23.0 não guarda as chaves que não conhece: voltar para ela perde os ajustes da atualização.
- A varredura só acha os termos da lista local. Um nome de cliente que nunca foi pasta, repositório ou banco tem de ser posto nela à mão.
- O `CODE_OF_CONDUCT.md` ficou de fora, sem um endereço de contato (decisão do mantenedor, 18/12/2026).

## 7. O que fica para depois da 0.24.0

1. **A assinatura:** o mantenedor decidiu não pedir a SignPath Foundation por enquanto (18/12/2026). Se mudar, o caminho continua o do plano: o pedido e a conta dele, o environment `release` com o segredo, os dois passos no `release.yml` (`actions/upload-artifact` e a Action da SignPath, aprovadas no plano, presas por SHA) e o build com `WB_SIGNED`. Os READMEs dizem que as releases não são assinadas.
2. **O Dependabot** (decisão do mantenedor, 18/12/2026: depois da 0.24.0, para ela sair com as dependências da `rc.2` testada): o #1 (6 crates), o #3 (`sha3` 0.12) e o #13 (11 pacotes npm, que substituiu o #4) entraram um por vez no mesmo dia, cada um rebaseado na `main` e com o CI verde de novo. O #2 (`windows` 0.62 → 0.101) falha nos testes e pede uma fase própria.
3. **O que o mantenedor decidiu** (18/12/2026): o `CODE_OF_CONDUCT.md` segue sem contato, e o `workbench-archive` fica privado, sem o "Archive".

## 8. Limpeza de fim de fase (18/12/2026)

- **Arquivos sem uso:** nenhum. Os arquivos novos da fase são todos usados (a lista de exceções da varredura é lida pelo `public-scan.mjs`), e não há sobras fora do `.gitignore`.
- **Branches:** só o do #2 do Dependabot, com o PR aberto. Os da fase saíram depois de cada merge, e os do #1, #3 e #13, depois dos deles.
- **O `target\`:** `cargo clean`, com o ok do mantenedor (12,8 GB).
- **Fora do repositório:** a raiz falsa da fase saiu pelo `-Action Cleanup -Apply`.
