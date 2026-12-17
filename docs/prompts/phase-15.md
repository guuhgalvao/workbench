# Fase 15 — Repositório para colaboradores (privado)

Leia antes:
- `CLAUDE.md` (a conversa comigo é sempre em português do Brasil; commits e código em inglês), sobretudo as regras 2 (o que não se apaga), 4 (administrador) e 7 (dependências e software novo), e o "Fluxo de trabalho" (a limpeza de fim de fase);
- em `docs/plan.md`, a seção "Fase 15" e a "Próximas fases — proposta de 03/12/2026" (o estado do repositório, a ordem das fases 15 a 24 e as decisões já tomadas);
- os relatórios em `docs/reports/`, sobretudo os das fases 4 (as chaves falsas e o que o shell do Claude não enxerga), 11 (a Lixeira e o `--trash-dir`) e 14 (o mais recente, com a limpeza do `target\`).

O repositório `guuhgalvao/workbench` é privado, numa conta pessoal no plano gratuito do GitHub. Não tem CI, releases, arquivo de licença nem guias para colaboradores, e o `README.md` está em português e desatualizado (fala só do PHP). A versão é `0.1.0` no `Cargo.toml` do workspace, no `package.json` e no `tauri.conf.json`. Todos os 239 commits são meus, direto na `main`.

**Decidido (03/12/2026):** o repositório continua privado, e eu convido os colaboradores pelas configurações do GitHub. A abertura (público, licença MIT, regras da `main` ativadas, releases públicas e a atualização pelo app) é a fase 24. Sem plano pago, o GitHub não impõe a proteção da `main` num repositório privado: o fluxo de PR fica como combinado no `CONTRIBUTING`.

Esta fase prepara o repositório para colaboradores e cria o CI, que é a rede de segurança da reorganização da fase 16. **Nada no comportamento do app muda.**

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não crie arquivos no repositório, não crie branches nem tags, não abra PR e não mude nada no GitHub. Pode ler o código, o histórico e as configurações do repositório pelo `gh` (só leitura), e rodar os testes no PC.

**Os testes fora deste PC**
- Rode `cargo test --workspace` e liste o que depende deste PC ou da minha sessão e pode falhar num runner `windows-latest` limpo:
  - registro (`HKCU\Software\WorkbenchTest`);
  - a Lixeira;
  - o repositório de certificados do usuário e o DPAPI;
  - junções e caminhos com espaço;
  - portas;
  - o `%TEMP%`;
  - ferramentas que o teste espera achar instaladas (Node, PHP, Git);
  - o idioma e o fuso do Windows;
  - a rede.
- Diga como cada um fica no CI (já funciona, precisa de ajuste no teste, ou fica de fora com motivo), sem enfraquecer o que o teste confere. Os testes `real_*` (`--ignored`) continuam fora.
- O tempo de cada etapa no PC (fmt, clippy, testes, typecheck, `cargo build --release -p wb`, `npx tauri build --no-bundle`), para estimar o tempo no runner.

**O CI**
- Os jobs e a ordem, os gatilhos (PR, push na `main`, tag), o cache (Cargo e npm), o cancelamento do run anterior do mesmo branch e o que roda só na tag.
- O Node do CI (o do PC é o 16, e o typecheck precisa de um mais novo) e o Rust (o `rust-toolchain.toml`).
- **Custo:** a cota de minutos do GitHub Actions para repositório privado no plano gratuito e o multiplicador do Windows, **conferidos na documentação atual do GitHub**, e quantos runs por mês cabem com o tempo estimado. Sugira o que economiza minutos sem perder a proteção (filtros de caminho, build só na tag, jobs em paralelo ou em série).
- **As Actions:** prefira as oficiais (`actions/*`) e o `gh` que já vem no runner. Para cada Action de terceiros que valer a pena (cache do Rust, release), diga o que ela poupa; nenhuma entra sem a minha aprovação, e as que entrarem ficam presas por SHA.

**Versão e releases**
- SemVer: a versão de partida (por exemplo, `0.15.0`, para casar com as fases, ou continuar em `0.1.x`) e um jeito de subir a versão no `Cargo.toml`, no `package.json` e no `tauri.conf.json` de uma vez (script PowerShell 5.1 ou comando do `wb`?), e onde o app já a mostra (`get_app_info`).
- A release por tag `v*`: `Workbench.exe`, `wb.exe` e `SHA256SUMS`, e as notas tiradas dos Conventional Commits (pelo `gh release create --generate-notes`, por um script próprio ou por uma ferramenta, que seria dependência nova).
- **A assinatura do executável:** só a avaliação (sem ela, o SmartScreen avisa ao abrir; o custo e as opções), para decidir até a fase 24.

**Documentos e colaboração**
- O `README.md` em inglês e o `README.pt-BR.md`, com a lista do que escrever e os prints a tirar do modo navegador (`npm run dev`, dados de exemplo). Eles serão trocados depois da interface nova (fase 17).
- O `CONTRIBUTING` (em inglês, com versão em português?): o fluxo de branch e PR, os Conventional Commits, o CI verde, a revisão, os comandos e as regras do `CLAUDE.md` que valem para todos.
- Os modelos de issue e de PR, o `CODEOWNERS` e o Dependabot (Cargo, npm e Actions): a frequência e o agrupamento, para não virar uma enxurrada de PRs.
- **O `CLAUDE.md`:** hoje ele mistura as regras do projeto com as minhas preferências e decisões ("sua decisão", "você roda", o meu PC). Proponha como separar o que vale para qualquer colaborador e o agente dele do que é só meu (por exemplo, um `CLAUDE.local.md` fora do git, ou uma seção própria), sem perder nenhuma regra.
- Os `docs/` (plano, relatórios e prompts, em português): ficam como estão, ou ganham um índice em inglês?

**O que o repositório expõe**
- Procure, no que é versionado e no histórico, dados pessoais e segredos: caminhos com o meu nome de usuário, e-mails, tokens, senhas, valores de `.env`, chaves.
- **Não imprima os valores encontrados:** diga só o arquivo, o commit e o tipo.
- Diga o que importa agora (colaboradores conhecidos) e o que importa na abertura (fase 24). Nada é reescrito no histórico nesta fase sem o meu ok.

**Configurações do repositório** (só leitura agora)
- O que o plano gratuito permite num repositório privado e vale ligar: o tipo de merge (squash?), apagar o branch depois do merge, o Dependabot, os alertas.
- Confira pelo `gh api` o que está ligado hoje.

**Decidir** — traga a sua recomendação para cada um:
1. Os jobs do CI, os gatilhos e o que roda só na tag (com a conta de minutos).
2. As Actions de terceiros, se alguma.
3. A versão de partida e o jeito de subir a versão.
4. As notas da release: o `--generate-notes` do GitHub, um script próprio ou uma ferramenta.
5. O `CONTRIBUTING` em um ou dois idiomas, e o idioma dos modelos de issue e de PR.
6. A separação do `CLAUDE.md`.
7. As configurações do repositório a mudar.
8. O que fazer com o que o histórico expõe, agora e na fase 24.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. os ajustes dos testes para o runner, sem mudar o comportamento do app;
  2. o workflow do CI, testado num branch de teste com um PR de teste;
  3. a versão e o script ou comando de subir a versão;
  4. o workflow da release, testado com uma tag de teste (rascunho ou pré-release);
  5. os READMEs (com os prints do modo navegador), o `CONTRIBUTING`, os modelos, o `CODEOWNERS` e o Dependabot;
  6. a separação do `CLAUDE.md`;
  7. as configurações do repositório aprovadas.
- **Cada passo no GitHub é confirmado por mim, um por um:**
  - o primeiro push de um branch;
  - abrir o PR de teste;
  - criar a tag e a release de teste;
  - cada configuração do repositório.
  - Não faça merge de PR nem apague branch, tag ou release sem o meu ok.
  - Os convites aos colaboradores são meus.
- Os testes das fases anteriores têm de continuar passando no PC, e a simulação de `wb php apply-profile` nas 6 versões reais tem de continuar "Nothing to do".
- **Lições das fases anteriores:**
  - os scripts são só ASCII e rodam no Windows PowerShell 5.1; numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
  - no PowerShell, não dê a funções nomes de aliases;
  - o caminho do usuário tem espaço (`%USERPROFILE%\…`);
  - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa);
  - o Node ativo no PC é o 16: o `npm run typecheck` roda com um Node mais novo à frente no PATH do comando, sem trocar o `current`;
  - `git status` regrava o índice: use `--no-optional-locks`;
  - confira no próprio programa e no próprio GitHub, e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
  - não imprima conteúdo pessoal na saída: senhas, tokens, valores de `.env`;
  - depois de trocar os ícones, o `cargo clean --release -p workbench-app` (o Cargo não percebe a troca);
  - o build no PC deixa o `target\` grande: diga o tamanho na limpeza de fim de fase.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, e só o que eu aprovar sai;
  - o `CLAUDE.md` passa a citar o CI, as releases, a versão e o fluxo de contribuição.

## Critérios de aceite

Os da Fase 15 em `docs/plan.md`.

## Limites

- Nada que exija administrador; se surgir, vira um script elevado que eu rodo, com simulação por padrão, `-Apply` e `-Undo`.
- O repositório continua privado, sem licença nesta fase.
- Nada no comportamento do app muda; a reorganização de pastas é da fase 16.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- Nenhuma dependência nova (inclusive Actions de terceiros) e nenhuma origem de download nova sem me perguntar.
- Nenhum segredo vai para o repositório nem para os logs do CI.
- O histórico não é reescrito sem o meu ok.

## Entrega

`docs/reports/phase-15.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
