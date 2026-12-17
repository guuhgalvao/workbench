# Fase 16 — Estrutura do projeto (reorganização sem mudar comportamento)

Leia antes:
- `CLAUDE.md` e o seu `CLAUDE.local.md` (a conversa comigo é sempre em português do Brasil; commits e código em inglês). Releia sobretudo o "Fluxo de trabalho" (colaboração, CI, versão, releases e a limpeza de fim de fase) e a regra 7 (dependências);
- `CONTRIBUTING.md` (o fluxo de branch, PR e CI que esta fase passa a usar);
- em `docs/plan.md`, a seção "Fase 16" e a "Próximas fases — proposta de 03/12/2026" (a ordem das fases 16 a 24: esta reorganização prepara a interface nova da 17);
- o relatório `docs/reports/phase-15.md` (o CI, os tempos e o custo, as duas falhas que só apareceram no runner).

O núcleo (`crates/workbench-core`) tem cerca de 51,5 mil linhas em 73 arquivos soltos na raiz de `src`. A CLI tem o `main.rs` com 2.914 linhas, e o front tem o `api.ts` (1.556) e o `mock.ts` (2.194). O app (`src-tauri`) já está separado por área. A fase reorganiza tudo isso **sem mudar nenhum comportamento**. O CI da fase 15 é a rede de segurança, e a versão sobe para `0.16.0` no fim.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não mova nem crie arquivos no repositório, não crie branches nem tags, não abra PR e não mude nada no GitHub. Pode ler o código e o histórico, rodar os testes e os builds no PC e medir.

**O mapa de hoje**
- Os módulos do núcleo: o que cada um faz, quem o usa (o próprio núcleo, a CLI, o app) e as dependências entre eles (quem importa quem). Aponte os ciclos e os módulos "pendurados" num lugar errado.
- Os arquivos grandes (mais de ~800 linhas) de cada crate e do front, e por onde cada um se divide com naturalidade.
- O que é `pub` no núcleo e é usado de fora (a CLI e o app), para saber o tamanho da "API" que a mudança de caminhos afeta.
- Os testes: onde ficam (`#[cfg(test)]` no arquivo, pastas `tests` dos módulos, `crates/wb/tests`), os `include_str!`/`include_bytes!` com caminho relativo e os testes `real_*` ignorados, que também precisam continuar compilando.

**A proposta**
- **Núcleo agrupado por domínio:** parta da proposta do plano (`platform/`, `install/`, `tools/`, `php/`, `services/`, `web/`, `db/`, `projects/`, `doctor/`, `cleanup/`) e ajuste ao que o mapa mostrar. Para cada pasta, a lista de arquivos que vão para ela e o que é dividido.
- **Um crate só ou vários?** Avalie dividir o núcleo em crates (por exemplo, `platform` à parte) contra manter módulos num crate só: o tempo de compilação no PC e no CI, o cache, a complexidade. Traga a recomendação.
- **Caminhos antigos:** atualizar todos os `use` de uma vez, ou deixar `pub use` temporários na raiz do núcleo durante a transição (e quando tirá-los).
- **CLI:** o `main.rs` só com o `clap` de cima e o despacho; um módulo por grupo de comandos. Diga como garantir que o `clap` gera exatamente o mesmo `--help`.
- **App:** o que muda para acompanhar o núcleo; se o `tray.rs` (913 linhas) e outros merecem divisão.
- **Front:** `src/features/<área>/` (página, componentes, chamadas ao Tauri e dados de exemplo de cada área), `src/components` para o que é comum, e o `api.ts` e o `mock.ts` divididos por área. Considere o que a fase 17 (navegação nova, i18n) vai precisar, sem fazê-la agora.
- **`docs/` e `scripts/`:** ficam como estão, ou alguma arrumação vale a pena (por exemplo, os scripts das fases antigas)? Os relatórios antigos não são reescritos.

**As garantias de "nada mudou"** (diga como cada uma é conferida, de preferência por script):
- os testes só mudam de lugar, com as mesmas asserções (o número de testes por crate antes e depois);
- a saída do `wb --help` e do `--help` de cada subcomando, capturada antes e comparada depois;
- os nomes dos comandos do Tauri (`invoke_handler`) e dos eventos, comparados antes e depois;
- os prints do modo navegador iguais aos da fase 15;
- a simulação de `wb php apply-profile` nas 6 versões reais continua "Nothing to do";
- `git mv` (e um commit de "só mover" separado do commit de "dividir"), para o `git log --follow` achar o histórico.

**O fluxo no GitHub e o custo**
- Esta é a primeira fase pelo fluxo do `CONTRIBUTING`: um branch e um PR. Proponha o corte em PRs (um por área? um só?), o tipo de merge (hoje só squash está ligado: um squash junta os commits de "mover" e "dividir", o que pode atrapalhar o `--follow`; avalie e traga a recomendação), e quantos runs de CI isso custa com a cota medida na fase 15.
- O tempo de compilação antes e depois (no PC: `cargo build`, `cargo test` sem cache), para ver se a reorganização piora algo.

**Decidir** — traga a sua recomendação para cada um:
1. A árvore de pastas do núcleo (e o que se divide).
2. Um crate ou vários.
3. Os `pub use` temporários ou não.
4. A estrutura da CLI.
5. A estrutura do front (`src/features`) e a divisão do `api.ts` e do `mock.ts`.
6. O corte em PRs e o tipo de merge.
7. Os scripts que conferem "nada mudou".

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho (ajuste à proposta aprovada):
  1. os scripts de conferência (capturar o "antes": `--help`, comandos e eventos do Tauri, contagem de testes, prints);
  2. o núcleo, uma área por vez, primeiro "mover" e depois "dividir";
  3. a CLI;
  4. o app;
  5. o front;
  6. o `CLAUDE.md` com os caminhos novos (a seção "Comandos" e os módulos de cada fase), e o README (a estrutura do repositório);
  7. a versão `0.16.0` e a release `v0.16.0`.
- **Cada passo no GitHub é confirmado por mim, um por um:**
  - o primeiro push de um branch;
  - abrir cada PR;
  - o merge de cada PR (o merge é meu, ou seu só com o meu ok para aquele PR);
  - criar a tag da release.
  - Não apague branch, tag ou release sem o meu ok.
- Os testes das fases anteriores têm de continuar passando no PC e no CI, sem mudar as asserções. Se um teste precisar mudar além do caminho, pare e me explique.
- **Lições das fases anteriores:**
  - os scripts são só ASCII e rodam no Windows PowerShell 5.1; numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`); com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
  - no PowerShell, não dê a funções nomes de aliases;
  - o caminho do usuário tem espaço (`%USERPROFILE%`); nos documentos, use `%USERPROFILE%`, não o caminho;
  - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa);
  - o Node ativo no PC é o 16: o `npm run typecheck` e o `npm run dev` rodam com o Node 24 à frente do PATH do comando (ou a configuração `vite-node24` do `.claude\launch.json`), sem trocar o `current`;
  - `git status` regrava o índice: use `--no-optional-locks`;
  - o runner do CI tira os arquivos com `core.autocrlf=true`: um arquivo lido por teste que precise de LF entra no `.gitattributes`; e o runner é lento e compartilhado, então teste que depende de tempo precisa de um critério de "pronto", não de uma espera fixa;
  - um run de CI sem cache custa ~16 min de Windows; com o cache da `main`, ~4 min: junte os commits antes do push e evite reruns à toa;
  - confira no próprio programa e no próprio GitHub, e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
  - não imprima conteúdo pessoal na saída: senhas, tokens, valores de `.env`;
  - depois de trocar os ícones, o `cargo clean --release -p workbench-app` (o Cargo não percebe a troca);
  - o build no PC deixa o `target\` grande: diga o tamanho na limpeza de fim de fase.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, e só o que eu aprovar sai;
  - o `CLAUDE.md` e o README com a estrutura nova.

## Critérios de aceite

Os da Fase 16 em `docs/plan.md`.

## Limites

- Nada no comportamento do app ou da CLI muda: nem saídas, nem formatos de arquivo, nem nomes de comandos, eventos ou chaves.
- Nenhuma funcionalidade nova, nenhuma tela nova e nenhuma mudança visual (a interface nova é da fase 17).
- Nenhuma dependência nova (crates, pacotes npm, Actions) e nenhuma origem de download nova sem me perguntar.
- Nada que exija administrador.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-16.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
