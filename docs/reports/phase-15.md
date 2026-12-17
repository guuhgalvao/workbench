# Fase 15 — Relatório: repositório para colaboradores (privado)

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

**Data:** 03/12/2026.

A fase preparou o `guuhgalvao/workbench` para colaboradores convidados, sem abri-lo: CI no GitHub Actions, versão SemVer com uma fonte só, releases por tag, READMEs e guia de contribuição em inglês e português, modelos de issue e de PR, `CODEOWNERS`, Dependabot e um `CLAUDE.md` que vale para qualquer colaborador. **Nada no comportamento do app mudou** (a única mudança no front é o modo navegador ler a versão do `package.json`).

---

## 1. Investigação (Etapa 1, resumo)

**Tempos no PC** (i7-12700H, 14 núcleos/20 threads, `target\` vazio):

| Etapa | Tempo | Saída |
|---|---|---|
| `cargo fmt --all --check` | 1 s | 0 |
| `cargo clippy --workspace --all-targets -D warnings` | 84 s | 0 |
| `cargo test --workspace` (365 testes rodam em ~16 s; o resto é compilação) | 143 s | 0 |
| `npm run typecheck` (TypeScript 7 nativo, Node 24) | 1 s | 0 |
| `cargo build --release -p wb` | 82 s | 0 |
| `npx tauri build --no-bundle` | 132 s | 0 |

**Testes fora deste PC** (340 do núcleo, 24 do `wb`, 1 do app; 6 ignorados, os `real_*` e os filhos): nenhum depende do PC. O registro é só `HKCU\Software\WorkbenchTest\…`; a Lixeira é sempre a `FolderTrash`/`--trash-dir`; os certificados ficam num repositório em memória; o DPAPI é do usuário do runner; as portas são efêmeras; as ferramentas reais (Node, PHP, MySQL…) só aparecem nos ignorados; o único programa externo é o `git`, que o runner tem; nenhum teste usa a rede nem o idioma do Windows. O runner usa `core.autocrlf=true`, como o PC, e o `profile.json` já é normalizado no teste. Riscos apontados: o `bind("[::1]:0")` de `winproc.rs` e as esperas de `service/tests.rs` num runner de 2 núcleos. **No runner, os dois passaram; falhou outro, pelo fim de linha** (seção 4).

**Custo** (docs.github.com, 03/12/2026): o GitHub Free dá **US$ 12/mês** de Actions para repositório privado; não há mais "multiplicador": o Linux de 2 núcleos custa US$ 0,006/min e o **Windows de 2 núcleos, US$ 0,010/min** (1.200 min de Windows por mês). Os minutos arredondam para cima por job. Sem meio de pagamento (ou com o orçamento de Actions em US$ 0), os jobs param quando a cota acaba, sem cobrança. Cache: 10 GB por repositório; artefatos: 500 MB (o CI não guarda artefatos; as releases não contam). Uso real: 16 pushes na `main` no último mês (API `activity`).

**Configurações encontradas** (`gh api`): privado; merge, squash e rebase ligados; `delete_branch_on_merge` e `allow_update_branch` desligados; Actions com `allowed_actions=all` e `sha_pinning_required=false`; `GITHUB_TOKEN` só leitura por padrão; alertas do Dependabot desligados; nenhum segredo, release, tag ou outro branch. O saldo da cota não é legível pelo `gh` (falta o escopo `user`).

## 2. Decisões aprovadas

1. **CI** em PR e push na `main` (e `workflow_dispatch`), sem rodar quando só mudam `docs/`, `*.md` e os modelos; cancelamento do run anterior do mesmo PR. Job `checks` no `ubuntu-latest` (formatação, versão, typecheck e build do front) e, em série, o job `windows` (clippy e testes). Build de release só na tag.
2. **Uma Action de terceiros:** `Swatinem/rust-cache` (v2.9.3, presa por SHA), que guarda só as dependências; o cache é salvo só na `main`. As oficiais: `actions/checkout` v7.0.1 e `actions/setup-node` v7.2.0, também por SHA.
3. **Versão `0.15.0`**, com o `Cargo.toml` como fonte e o script `scripts\release\bump-version.ps1`.
4. **Notas** por um script próprio (`scripts\release\notes.ps1`), sem ferramenta nova.
5. **README e CONTRIBUTING** em inglês e português; modelos em inglês.
6. **`CLAUDE.md`** em voz neutra para todos e um `CLAUDE.local.md` (fora do git) com o que é só do mantenedor.
7. **Configurações:** só squash, apagar o branch depois do merge, "Update branch", alertas e correções do Dependabot, Actions presas por SHA.
8. **Histórico:** nada reescrito agora; a escolha fica para a fase 24.

## 3. O que foi feito

| Arquivo | O quê |
|---|---|
| `.github/workflows/ci.yml` | O CI (seção 4). |
| `.github/workflows/release.yml` | A release por tag `v*` (seção 5). |
| `.gitattributes` | `docs/spec/profile.json` sempre em LF (a falha do runner, seção 4). |
| `.nvmrc` | `24`: o Node do CI e dos projetos (o Workbench também o lê). |
| `scripts/release/bump-version.ps1` | Mostra (`sem parâmetros`), confere (`-Check [-Tag vX]`, usado pelo CI e pela release) e troca a versão (`-Version x.y.z`, simulado sem `-Apply`): `Cargo.toml`, `Cargo.lock` (`cargo update --workspace --offline`), `package.json` e `package-lock.json` (`npm version --no-git-tag-version`). Uma tag de pré-release (`v0.15.0-rc.1`) casa com a versão que ela antecede. |
| `scripts/release/notes.ps1` | As notas: os assuntos dos commits desde a tag anterior, agrupados por tipo (Features, Fixes, …, e "Breaking changes" para o `!`). |
| `Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json` | `0.1.0` → `0.15.0`. |
| `src-tauri/tauri.conf.json` | Sem `version`: o Tauri lê a do `Cargo.toml` (conferido: o `Workbench.exe` sai com FileVersion e ProductVersion `0.15.0`). |
| `src/lib/mock.ts`, `tsconfig.json` | O modo navegador lê a versão do `package.json` (`resolveJsonModule`); Ajustes > Sobre mostra `0.15.0`. |
| `README.md`, `README.pt-BR.md` | Reescritos (seção 6). |
| `CONTRIBUTING.md`, `CONTRIBUTING.pt-BR.md` | O fluxo e as regras para todos. |
| `.github/ISSUE_TEMPLATE/` (`bug_report.yml`, `idea.yml`, `config.yml`), `.github/pull_request_template.md`, `.github/CODEOWNERS`, `.github/dependabot.yml` | Modelos, revisão do mantenedor e o Dependabot mensal e agrupado. |
| `docs/images/*.png` | Seis prints do modo navegador. |
| `CLAUDE.md` | Seção 7. |

## 4. CI

**O workflow** (`.github/workflows/ci.yml`):
- Gatilhos: `pull_request` para a `main`, `push` na `main` e `workflow_dispatch`; não roda quando só mudam `docs/**`, `**/*.md`, os modelos de issue e de PR e o `CODEOWNERS`.
- `concurrency: ci-<ref>`: um push novo num PR cancela o run anterior dele (na `main`, não cancela, para o cache ser salvo).
- `permissions: contents: read`.
- Job **`checks`** (`ubuntu-latest`): `cargo fmt --all --check`, a versão (`bump-version.ps1 -Check`, no `pwsh`), `npm ci` (Node do `.nvmrc`, cache do npm), `npm run typecheck` e `npm run build`.
- Job **`windows`** (`windows-latest`, só depois do `checks`): `cargo clippy --workspace --all-targets -- -D warnings` e `cargo test --workspace --no-fail-fast`, com o `Swatinem/rust-cache` (salvo só na `main`). O `src-tauri` compila em modo dev e não precisa do `dist` (confirmado no runner).

**O PR de teste** (#1, rascunho, não mergeado):

| Run | Resultado | Linux | Windows |
|---|---|---|---|
| 1º push (só o `ci.yml`) | **vermelho**: `php_profile_show_set_and_validation` (`crates/wb/tests/cli.rs`) | 23 s | clippy 6,4 min; testes 8,3 min até a falha |
| 2º push (com a correção) | **verde**: os 365 testes (340 + 22 + 2 + 1) | 24 s | 12,2 min no total (clippy 4 m 56 s de compilação, testes 6 m 17 s + 23 s), sem cache |
| quebra proposital da formatação (`lib.rs`) | **vermelho** no `cargo fmt`; o job do Windows foi pulado | ~30 s | — |
| revert da quebra | **verde** | | |

**O primeiro push na `main`** (os 7 commits da fase) ficou **vermelho** por outro teste: `service::tests::a_crash_restarts_up_to_the_limit_then_fails` ("exited with code 3 while starting"), com 5 runs ao mesmo tempo no GitHub (a `main`, o PR de teste e os PRs do Dependabot). O mesmo commit tinha passado no PR. Era o risco de tempo da investigação: o serviço falso do modo `crash` saía 400 ms depois de abrir a porta, às vezes antes de a sonda de prontidão do supervisor conectar, e então a saída contava como "durante o início" (sem reinício). Agora o falso aceita a conexão da sonda e só então conta os 400 ms: o teste confere o mesmo (2 reinícios, a falha na 3ª queda) e não depende mais da velocidade da máquina. Passou 8 vezes seguidas no PC. O push seguinte na `main` ficou **verde**. Um rerun do PR sobre o commit antigo (sem a correção) caiu no mesmo teste, por outro caminho da mesma corrida ("did not start (Restarting …)"); com a correção levada ao branch de teste, o PR ficou **verde** com o cache.

**A falha do 1º run foi real e só do runner:** o teste salva o perfil e confere que só a linha alterada mudou. O app grava o `profile.json` com LF; neste PC o `docs/spec/profile.json` estava em LF, mas o runner (`core.autocrlf=true`) o tira em CRLF, e então todas as linhas mudavam. A correção é do checkout, não do teste nem do app: `/docs/spec/profile.json text eol=lf` no `.gitattributes`, como as fixtures. O mesmo cuidado vale para qualquer arquivo novo lido por teste com `include_str!` (registrado no `CLAUDE.md`). O `--no-fail-fast` entrou porque, nessa falha, o `cargo test` parou no binário do `wb` e não rodou os 340 testes do núcleo.

**Tempo e custo** (medidos nos runs):

| Run | Linux | Windows | Custo aproximado |
|---|---|---|---|
| CI sem cache (o primeiro de cada `Cargo.lock`/toolchain novo) | 25–30 s | 12–16 min | US$ 0,13–0,17 |
| **CI com o cache da `main`** (o caso comum) | 25 s | **3 min 45 s** (restaurar o cache 41 s, clippy 53 s, testes 1 min 41 s) | **~US$ 0,05** |
| CI vermelho na formatação | ~30 s | pulado | ~US$ 0,006 |
| Release (tag) | — | 17 min | ~US$ 0,17 |

Com o cache, a cota de US$ 12/mês dá cerca de **250 runs de CI**; o uso esperado (16 pushes na `main`, os PRs dos colaboradores, ~3 do Dependabot) fica em 10 a 15% dela. O cache do Rust na `main` tem 697 MB (o `npm` soma ~37 MB por ref), longe dos 10 GB. Os testes desta fase gastaram cerca de 145 min de Windows (~US$ 1,50), por serem quase todos sem cache e com os primeiros PRs do Dependabot.

## 5. Versão e release

- **Versão `0.15.0`** pelo `bump-version.ps1 -Version 0.15.0 -Apply`. Conferido: `wb --version` = `wb 0.15.0`; o `Workbench.exe` tem FileVersion e ProductVersion `0.15.0` (o Tauri leu do `Cargo.toml`); Ajustes > Sobre mostra "Versão 0.15.0" no modo navegador. O `-Check` aceita `v0.15.0` e `v0.15.0-rc.1` e recusa `v0.16.0` e `v0.15.1-rc.1`.
- **A release** (`.github/workflows/release.yml`, `windows-latest`, `contents: write` só nesse job): confere a tag com a versão, `npm ci`, `npx tauri build --no-bundle`, `cargo build --release -p wb`, grava o `SHA256SUMS` (formato do `sha256sum`) e chama `gh release create --verify-tag` com as notas do `notes.ps1`; tag com hífen vira pré-release. Não roda os testes de novo (o commit da tag já passou no CI) nem usa cache (o cache de uma tag só serve à própria tag).
- **A tag de teste `v0.15.0-rc.1`** (anotada, no branch de teste, no commit verde `e100d0c`): o run levou **17 min** e criou a pré-release "Workbench v0.15.0-rc.1" com `Workbench.exe` (24,9 MB), `wb.exe` (14,0 MB) e `SHA256SUMS`. Baixados pelo `gh release download`, os dois hashes conferem com o `SHA256SUMS`; o `wb.exe` baixado responde `wb 0.15.0`; os dois estão sem assinatura (`NotSigned`). As notas listam todos os commits, por ser a primeira tag.
- A tag e a pré-release de teste ficaram como a primeira pré-release (sua decisão).

## 6. Documentos

- **READMEs:** o que o Workbench faz (tabela por área), os requisitos (para usar e para compilar), compilar e testar, a estrutura do repositório, os dados, versões e releases, contribuir, e a medição de memória (a tabela completa ficou no `README.pt-BR.md`; o inglês tem o resumo). Os prints saem do `npm run dev` por um script local com o Edge headless e o protocolo DevTools (Node 24, sem dependência nova; o script ficou fora do repositório): Painel, Projetos, Sites, PHP, Bancos e Diagnóstico, 1280×820, tema claro. Serão trocados na fase 17.
- **CONTRIBUTING:** branch `tipo/assunto`, PR para a `main`, Conventional Commits, CI verde, uma revisão do mantenedor, squash merge; os comandos; as regras do `CLAUDE.md` que valem para todos; versões e releases.
- **Modelos:** bug (com a versão, a área e a saída do `wb doctor`) e ideia (rótulo `enhancement`, que já existe); sem issue em branco. O modelo de PR traz a lista de conferência (título Conventional, checagens, dependências, admin, segredos, docs).
- **Dependabot:** Cargo, npm e Actions uma vez por mês, um PR agrupado por ecossistema (minor e patch juntos; um major tem PR próprio), no máximo 3 abertos por ecossistema.
- **`docs/`** (plano, relatórios e prompts) fica em português, sem índice em inglês: o README em inglês explica o que há ali.

## 7. `CLAUDE.md` para mais gente

Nenhuma regra saiu. O que mudou:

| Antes | Depois |
|---|---|
| "com a sua aprovação", "sua decisão" (6 vezes), "aprovada por você" | "do mantenedor" (as datas ficam) |
| "script elevado que você roda" (7 lugares), "peça para eu rodar" | "quem está no PC roda" |
| "você (Claude) nunca exclui … no PC real sem o meu ok" (bancos, `wb clean run --apply`, excluir projeto) | "o agente nunca … num PC real sem o ok de quem está no PC" |
| "sem me mostrar o diff", "o seu ok por venv", "esperar o seu ok item por item" | "mostrar o diff a quem está no PC", "o ok de quem usa, venv por venv", "o ok do mantenedor item por item" |
| Regra 7: "Pergunte antes de … instalar software no PC" | Dividida: o mantenedor aprova dependências (inclusive Actions), arquitetura e versões do PHP; quem está no PC aprova instalar software |
| "A conversa com você é sempre em português do Brasil" | No `CLAUDE.local.md`; no versionado, "a conversa segue o idioma de quem está no PC" |
| (novo) | O parágrafo que define "o mantenedor" e "quem está no PC"; a exceção de idioma do README/CONTRIBUTING; Colaboração, CI, Versão e Releases no "Fluxo de trabalho"; `npm ci` e o Node 20.19+ nos comandos |

O `CLAUDE.local.md` (já previsto no `.gitignore`) guarda: quem é o mantenedor neste PC, a conversa em pt-BR, que este é o PC real (com os oks por item), o Node 16 ativo e o Node 24 para o typecheck, o caminho com espaço, as chaves de registro que o app não vê e os passos no GitHub com ok um por um.

## 8. Configurações do repositório

Aplicadas pelo `gh api`, cada uma com o seu ok, e relidas depois:

| Configuração | Antes | Depois |
|---|---|---|
| Tipos de merge | merge, squash e rebase | **só squash** (título = título do PR, mensagem = corpo do PR) |
| Apagar o branch depois do merge | não | **sim** |
| Botão "Update branch" | não | **sim** |
| Alertas do Dependabot | desligados | **ligados** |
| Correções de segurança do Dependabot | desligadas | **ligadas** (o primeiro "Dependabot Updates" rodou logo depois, sem PR) |
| Actions permitidas | todas | **só as do GitHub e `Swatinem/rust-cache@*`** |
| Actions presas por SHA | não exigido | **exigido** (`sha_pinning_required`) |
| Permissão padrão do `GITHUB_TOKEN`; Actions aprovando PR | leitura; não | sem mudança |

Os convites aos colaboradores são seus (Settings > Collaborators). Secret scanning e push protection não existem no Free para repositório privado.

## 9. O que o repositório expõe e a assinatura

Varredura no versionado e no histórico (240 commits), sem imprimir valores:

| Tipo | Onde | Agora | Na abertura (fase 24) |
|---|---|---|---|
| Caminho com o usuário do Windows do mantenedor | 12 arquivos de `docs/` (o relatório da fase 0 concentra 19 ocorrências); 14 commits | aceitável (colaboradores conhecidos) | precisa sair |
| Nome e sobrenome | os mesmos docs; o sobrenome só no prompt 15 | aceitável | baixo |
| E-mail pessoal como autor e committer | todos os commits | aceitável | fica público em cada commit |
| Nomes de projetos e sites do PC (alguns de clientes) | `docs/`, testes, `src/lib/mock.ts` e, agora, os prints do README | aceitável | trocar os dados de exemplo por nomes genéricos |
| Tokens, chaves privadas, `.env`, chaves de nuvem | nenhum, no versionado e no histórico; nenhum `.env`/`.key`/`.pem` jamais commitado | — | — |

Para a fase 24: (a) **recomendado:** um repositório público novo com um commit inicial limpo, e este fica privado como arquivo; ou (b) reescrever o histórico com o `git filter-repo` (ferramenta nova). Antes disso, já ajuda usar o e-mail `noreply` do GitHub nos commits (configuração do mantenedor).

**Assinatura do executável** (só avaliação): sem ela, o SmartScreen avisa ao abrir o `.exe` baixado (quem compila no próprio PC não vê o aviso). O Azure Artifact Signing (ex-Trusted Signing, a partir de ~US$ 10/mês) só aceita pessoa física dos EUA ou do Canadá. A SignPath Foundation assina de graça projetos open source (licença OSI, repositório público, build verificável no CI), com o certificado em nome dela: casa com a fase 24. O Certum Open Source custa €49/ano na nuvem (SimplySign) ou €69 com cartão, em nome da pessoa. Nem o EV elimina mais o aviso: a reputação se constrói com os downloads. Recomendação: decidir na fase 24, com a SignPath como primeira opção.

## 10. Como validar

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck                                         # com o Node 24 à frente do PATH
.\scripts\release\bump-version.ps1 -Check
.\scripts\release\notes.ps1 -Tag HEAD                     # prévia das notas
gh run list --limit 5                                     # os runs do CI
gh release view v0.15.0-rc.1                              # a pré-release de teste
```

Resultado no PC (03/12/2026): fmt, clippy, testes, typecheck e o build do `wb` com saída 0; `wb php apply-profile` simulado nas 6 versões reais (7.4.33, 8.0.30, 8.2.36, 8.3.37, 8.4.28, 8.5.13) = "Nothing to do"; `wb --version` = `wb 0.15.0`.

## 11. Limpeza de fim de fase

Levantamento: a fase só acrescentou arquivos, e nenhum arquivo versionado ficou sem uso (o README antigo foi reescrito no lugar; o seu conteúdo de medição de memória continua no `README.pt-BR.md`). Saiu, com o seu ok:

| Item | Como | Motivo |
|---|---|---|
| `target\` (10,3 GB, 15.620 arquivos) | `cargo clean` | gerado pelos builds e pelas medições da fase |
| `dist\` (0,6 MB) e `src-tauri\gen\` (0,3 MB) | Lixeira | ignorados pelo git e regenerados pelo build (o `gen\` volta no próximo `tauri dev`/`build`) |
| os temporários desta fase no `%TEMP%` (a pré-release baixada para conferir os hashes, as mensagens de commit e do PR, o log do build) | Lixeira | arquivos de trabalho, fora do Workbench |

No GitHub: o PR de teste #1 foi fechado sem merge e o branch `ci/phase-15` apagado (o local também); a tag `v0.15.0-rc.1` e a pré-release ficam como a primeira pré-release. Ficaram: os scripts locais das medições e dos prints (no scratchpad da sessão, fora do repositório).

## 12. Pendências

- **A primeira release:** a tag `v0.15.0` na `main`, criada com o seu ok depois do commit deste relatório (o resultado fica na conversa da fase e em `gh release view v0.15.0`).
- **Dependabot:** ligar as configurações abriu na hora os PRs #2 (correção de segurança do `cookie`, alerta médio; o CI não rodou nele, porque o branch saiu da `main` de antes do `ci.yml`: o "Update branch" o dispara), #3 (npm, 6 atualizações) e #4 (Cargo, 6 atualizações), os dois últimos com o CI verde. O segundo alerta, do `glib` (médio), não tem correção automática possível ("security_update_not_possible"): o `glib` é dependência da pilha GTK do Tauri para Linux e não entra no build do Windows, mas está no `Cargo.lock`. Revisar e mergear é seu.
- **Os convites aos colaboradores** (Settings > Collaborators).
- **Para a fase 24:** o que o histórico expõe e a assinatura (seção 9); os nomes de projetos reais nos dados de exemplo (`src/lib/mock.ts`) e nos prints.
- **O e-mail `noreply`** do GitHub nos commits novos, se quiser (configuração sua do Git).
- O saldo da cota de Actions só aparece em Settings > Billing (ou pelo `gh` com o escopo `user`).
