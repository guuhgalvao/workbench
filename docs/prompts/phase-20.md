# Fase 20 — Java (JDK): o Temurin, o `JAVA_HOME` e o Android SDK apontado

Leia antes:
- **`CLAUDE.md` e o seu `CLAUDE.local.md`.** A conversa comigo é sempre em português do Brasil; commits e código, em inglês. Releia:
  - o "Fluxo de trabalho": colaboração, CI, versão, releases e a limpeza de fim de fase;
  - a "Estrutura do código (fase 16)", o bloco "Fase 17 (interface nova e idiomas)" e os de Node e pnpm (fase 7), de Composer e Git (fase 18) e de Yarn, Bun e Deno (fase 19);
  - as regras 1 a 8, sobretudo a 1 (o PATH e as variáveis só do usuário), a 2 (nada é apagado), a 4 (nada elevado), a 5 (origens de download) e a 7 (dependências e software novos).
- **`CONTRIBUTING.md`:** o fluxo de branch, PR e CI.
- **Em `docs/plan.md`:** a "Fase 20" na "Ordem recomendada" e a "Próximas fases — proposta de 03/12/2026": a linha "Java (JDK)" da tabela, o item 2 da lista do que entra, a "Varredura do PC" (o Temurin 17 em `Program Files\Eclipse Adoptium`, o PATH e o `JAVA_HOME` do sistema, o Android SDK em `C:\Android\Sdk`, as sobras do Temurin 11 do Chocolatey) e a "Manutenção do PC". Não há ainda uma seção "Fase 20" com tarefas e critérios de aceite: ela sai da sua proposta, depois da minha aprovação.
- **Os relatórios:**
  - `docs/reports/phase-7.md` (o Node: o modelo que esta fase repete, e o script elevado do nvm, `scripts\phase7\nvm-system-ADMIN.ps1`) e `docs/reports/phase-14.md` (o mesmo modelo no Python e no uv);
  - `docs/reports/phase-18.md` e `docs/reports/phase-19.md` (uma ferramenta do sistema que sai da frente por um script elevado, a raiz falsa com `--home`, o selo do exe, as lições do PC real);
  - `docs/reports/phase-17.md`, seção 15 (revisão 0.17.x): as telas novas seguem o padrão dela.

Hoje o Workbench gerencia o PHP, o Node (e o pnpm, o Yarn, o Bun e o Deno), o Python (e o uv), o Composer e o Git, sempre com `bin\<ferramenta>\…`, uma junção `current`, os caches em `data` e a integração no PATH e nas variáveis do **usuário**. O Java não é gerenciado: o PC tem o Temurin 17 instalado por um MSI (`Program Files\Eclipse Adoptium`), com o PATH e o `JAVA_HOME` do **sistema** apontando para ele, usado pelo Android e pelo Gradle dos apps React Native/Expo (há `.expo` no perfil). O Android SDK fica em `C:\Android\Sdk` (`adb`, `emulator`, `cmdline-tools`), com o PATH e o `ANDROID_HOME` do sistema. Há sobras do Temurin 11 do Chocolatey. O Workbench não mexe em nada disso.

Esta fase faz quatro coisas:
- o **JDK gerenciado** (o Temurin da Adoptium, as linhas LTS): instalado, trocado, atualizado e removido pelo Workbench, no modelo do Node;
- o **`JAVA_HOME` do usuário** em `bin\java\current`, com `bin\java\current\bin` no PATH, e o JDK e o `JAVA_HOME` do sistema fora da frente, por um script elevado que eu rodo, depois de o JDK do Workbench estar instalado (o MSI sai pelo winget só com o meu ok);
- o **Android SDK apontado**, não gerenciado: o Diagnóstico confere o `ANDROID_HOME` e o JDK que o Gradle usa, e a tela mostra onde estão;
- a **versão do JDK de cada projeto**, só lida (`.java-version`, a toolchain do Gradle), na tela Projetos.

A versão sobe para `0.20.0` no fim.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa:
- **Não pode:** criar ou mudar arquivos no repositório, nem em `C:\workbench`, nem no `%USERPROFILE%`; criar branches ou tags; abrir PR; mudar nada no GitHub; instalar ou desinstalar programas.
- **Pode:** ler o código e o histórico; rodar `java -version`, `javac -version`, `where java`, `gradlew --version` e consultas de versão, sem imprimir valores pessoais (caminhos do perfil só com `%USERPROFILE%`, nunca tokens nem o `gradle.properties` do perfil); rodar os testes, os builds e o modo navegador (`npm run dev`, com o Node 24 à frente do PATH); consultar as origens de download só por leitura, para ver o formato (sem baixar binários); tirar prints.

**O mapa de hoje**
- **O modelo do Node** (`tools::node`, `tools::python`, o `ToolSpec`/`Hooks`, o `install::archive`, o `install::staging`, o `install::current`) e o que a fase 19 acrescentou (`tools::seal`, `Expect::Sha512`, o catálogo por linhas `minor_lines`, o `ToolCommand` genérico da CLI): o que se repete para uma ferramenta nova e o que é próprio do JDK. **Confira também os retornos silenciosos:** o grep de `Tool::Pnpm|Tool::Bun|"bun"` por todo o código, porque um `match` sem braço para a ferramenta nova cai num padrão (na fase 19, o `label()` de `jobs.rs` cairia em "PHP").
- **O Java do PC:**
  - onde está, quem o instalou (o MSI do Temurin 17, visto pelo winget, e as sobras do Chocolatey), as versões que existem, e a ordem do PATH;
  - quais entradas do **PATH do sistema** são do Java (`Program Files\Eclipse Adoptium\…\bin`, e um possível `Common Files\Oracle\Java\javapath`) e o valor do `JAVA_HOME` do sistema (REG_SZ ou REG_EXPAND_SZ);
  - **a precedência real:** uma variável do usuário vence a do sistema de mesmo nome, mas o PATH junta os dois com o do sistema primeiro. Confirme no PC (um `JAVA_HOME` do usuário já existe?) o que o `java` de um terminal novo roda hoje e o que rodaria depois da integração, antes de dizer que o script elevado é necessário e para quê (só o PATH? o `JAVA_HOME` também?).
- **O Android e o Gradle:**
  - o `ANDROID_HOME` e o `ANDROID_SDK_ROOT` (este é o antigo), as entradas de PATH do SDK (`platform-tools`, `emulator`, `cmdline-tools\latest\bin`), o `sdkmanager --list_installed` e o que o SDK exige de JDK;
  - onde o Gradle guarda as coisas (`%USERPROFILE%\.gradle`: `caches`, `wrapper\dists`, `jdks` do auto-provisionamento da toolchain), o tamanho, e o que `GRADLE_USER_HOME` mudaria; o `ANDROID_USER_HOME` (`.android`: AVDs, `debug.keystore`);
  - o que os projetos de `www` e `apps` pedem de Java: `build.gradle(.kts)` (`toolchain`, `sourceCompatibility`, `compileOptions`), `gradle.properties` (`org.gradle.java.home`, que **nunca** é escrito), `local.properties`, `.java-version`, `.sdkmanrc`, `.tool-versions`; quantos usam cada um, e com qual JDK o Gradle de cada um roda hoje.
- **O que já conhece o Java:** a tela Projetos (`projects::list`, o tipo "Android"/Expo, o "Rodar"), o Novo projeto (o Expo), a Limpeza (as pastas `build`/`.gradle` dos projetos, os caches), o Diagnóstico, o `run_project_dev` e o terminal de um projeto.
- **A interface de hoje:** onde a tela nova entra (`src/lib/pages.ts`; o Java é uma linguagem: o grupo Linguagens, ao lado de PHP, Node e Python), a bandeja (um submenu novo, como o Python), o Painel (o `VersionsCard`) e a busca.

**A proposta** (um item de cada vez, com a sua recomendação e o motivo):
1. **O JDK, o catálogo e o pacote:**
   - a API da Adoptium (`api.adoptium.net/v3/info/available_releases`, `/v3/assets/latest/<n>/hotspot` com `architecture=x64`, `image_type=jdk`, `os=windows`, `jvm_impl=hotspot`): o formato da resposta, o zip, o `checksum` SHA-256 publicado, o `link` do binário e o `.sha256.txt`; como se confere (o checksum da API; a assinatura Authenticode vale para o MSI, e o zip?);
   - as linhas oferecidas: LTS 17, 21 e 25 e as outras (8 e 11, para projetos antigos de Gradle/Android; as não LTS e as `ea`, só com `--all` ou nunca): recomende;
   - o nome e o formato em `bin\java\jdk-<v>-win-x64` (o zip traz uma raiz `jdk-17.0.x+y`), o `+build` no nome da pasta (o `+` e o parser de versões do `util::semver`), a junção `current`, uma junção por linha ou não (como o Python);
   - o `check_build` (`java -version`, `javac -version`) e o que mais valida (`release`, o `jlink`/`jmods` presentes);
   - **só o JDK ou também o JRE:** recomende (o Gradle e o Android pedem o JDK).
2. **O `JAVA_HOME` e o PATH:**
   - `JAVA_HOME = bin\java\current` e `bin\java\current\bin` no PATH, pelo `integrate` (o `disconnect` remove), seguindo as regras do PATH do usuário (preservar o tipo do valor, as `%VARS%`, backup antes);
   - a posição da entrada na ordem do `integration_entries` e os efeitos nos terminais já abertos, no Gradle daemon e no Android Studio (o JDK embutido dele, o JBR, não é do Workbench);
   - o que acontece com um `JAVA_HOME` do usuário que já existe e não é do Workbench (o `--replace JAVA_HOME`, como o `COMPOSER_HOME`);
   - o `JAVA_TOOL_OPTIONS`, o `_JAVA_OPTIONS` e o `JDK_JAVA_OPTIONS`: se o Diagnóstico os aponta (eles imprimem "Picked up…" em todo comando).
3. **O Gradle e o Maven:** se o Workbench mexe no `GRADLE_USER_HOME` (levar o `.gradle` para `data\gradle`, com o `%USERPROFILE%` fora das três exceções da regra 8: **recomende com cuidado**, e o que a Limpeza faria com ele) ou só mostra o tamanho e a pasta; o Maven e o Gradle como ferramentas gerenciadas ficam **fora** desta fase, a não ser que você proponha a parte e eu aprove.
4. **O JDK do sistema fora da frente:** um script elevado (`scripts\phase20\java-system-ADMIN.ps1`, simulação por padrão, `-Apply` e `-Undo <pasta>`), como o `nvm-system-ADMIN.ps1` da fase 7 e o `git-system-ADMIN.ps1` da 18: tira do PATH do sistema as entradas do Java e, se o item 2 pedir, o `JAVA_HOME` do sistema; preserva o tipo e as `%VARS%`; backup em `data\backup\<ts>-java-system`; recusa sem um JDK do Workbench instalado e integrado. O `winget uninstall EclipseAdoptium.Temurin.17.JDK` (confira o id) e as sobras do Chocolatey só com o meu ok, depois de o JDK do Workbench estar conferido com um build real de Android/Gradle.
5. **O Android SDK apontado:**
   - as checagens do Diagnóstico: `ANDROID_HOME` ausente, apontando para uma pasta sem SDK, ou diferente do `ANDROID_SDK_ROOT`; `platform-tools` e `cmdline-tools\latest` fora do PATH; o JDK ativo incompatível com o Android Gradle Plugin dos projetos (a tabela de versões: o que é suficiente e o que seria só um palpite);
   - o que é correção do `integrate` e o que é só nota (o SDK **não** é gerenciado, nem movido, nem instalado, e o PATH do sistema do SDK não é tocado);
   - o `local.properties` dos projetos (`sdk.dir`) só é lido.
6. **A versão do JDK por projeto, só lida:** `.java-version`, `.sdkmanrc`, `.tool-versions`, a `toolchain` do Gradle (`languageVersion`), o `sourceCompatibility`, o `engines` do Expo/React Native quando houver; como aparece na tela Projetos e no `wb java which [<pasta>]`; as pendências novas (`java-missing`: o projeto pede um JDK que não está instalado, `java-not-understood`); **sem lançador e sem troca por projeto** (o gancho do terminal é a fase 22).
7. **As origens novas de download** (regra 5), uma por uma, com host, caminho e como se confere: `api.adoptium.net` (só as consultas, por caminho exato) e `github.com` em `/adoptium/temurin<N>-binaries/releases/download/` (o zip), ou o redirecionamento do `/v3/binary/…`; o que vai para `install::download::ORIGINS` e para a regra 5 do `CLAUDE.md`. Diga se o Workbench baixa ou só consulta.
8. **A CLI e a bandeja:** `wb java list|current|use|available [--all] [--refresh]|install|update|remove` (o `ToolCommand` genérico, tudo simulado sem `--apply`; `use`, `update` e `remove` com os cuidados do Node: o que roda com o JDK ativo, um daemon do Gradle aberto), `wb java which [<pasta>] [--json]`, `wb java env` (o `JAVA_HOME` e o Android, sem valores pessoais); o `wb integrate` ganha `--java-version` e o `--replace` aceita `JAVA_HOME`; o que a bandeja mostra (um submenu "Java" com as versões e "Versões do Java…").
9. **O Diagnóstico e a Limpeza:** as checagens novas (a junção, o PATH, o `JAVA_HOME` ausente ou de outro, o JDK do sistema à frente, o `JAVA_TOOL_OPTIONS`, o Android do item 5, o daemon do Gradle com um JDK removido) e quais têm correção; o que entra na Limpeza (os downloads, as versões antigas; o `.gradle` só se o item 3 o trouxer para `data`; os `build`/`.gradle` dos projetos, que já existem, conferidos).
10. **Os testes e a raiz falsa:**
    - os testes com raiz e registro falsos (`%TEMP%\workbench-tests`) e um catálogo local da Adoptium (`fake_adoptium`: a API e o zip com um `java.exe` falso); nada toca o JDK do sistema, o `%USERPROFILE%`, o `.gradle` nem o `C:\Android`;
    - o `scripts\phase20\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, no modelo do da fase 19 (download real de um LTS, o `java -version` pela junção, o `JAVA_HOME`, um projeto com cada marcador de versão, um `ANDROID_HOME` falso, um `--home` falso, e o `Cleanup` que também limpa as chaves falsas); o `Launch` quem está no PC roda.
11. **O corte:** uma fase só ou partes (por exemplo, o núcleo e a CLI primeiro, o Diagnóstico e o Android depois, as telas por último); o corte em PRs e o custo de CI com a cota.
12. **A interface e os idiomas:** a página `java` (grupo Linguagens) segue o padrão 0.17.x (`PageHeader.commands` com a `CommandBar`; uma ação principal por linha e o resto no `MoreMenu`; os expanders só para configuração e detalhes, como "Android SDK" e "Gradle"); o ícone próprio no `AppIcon` (sem o logotipo da marca, pelas regras do arquivo); os textos nos dois idiomas, com `texts.mjs check` e `parity` saindo com 0; os ids de página novos como contrato com a bandeja; o Painel e o Projetos mexidos.

Fora desta fase, a não ser que eu decida: o SQLite (fase 21), os conflitos e o gancho do terminal (fase 22), o .NET e o Go (só avaliação), as pendências do Composer da fase 18 e o que ficou aberto na 19 (o `yarn-system-ADMIN.ps1` que eu ainda rodo). Se achar que alguma cabe aqui, proponha à parte.

**As garantias** (diga como cada uma é conferida, de preferência por script, reaproveitando o `scripts/phase16` e o `scripts/phase17`):
- os comandos e os eventos do Tauri e as saídas da CLI que já existem iguais aos de antes (o `check-unchanged.ps1 -Action Capture` na `main` limpa, antes de qualquer edição, e `Compare` em cada PR); só entram os novos, ditos no plano;
- os testes das fases anteriores passando sem mudar as asserções (a esperada: a lista do `layout::paths_derive_from_root`);
- o `integrate` e o `disconnect` com e sem a ferramenta nova; o Node, o Python e as outras se comportando como antes;
- o JDK e o `JAVA_HOME` do sistema como estão, até o script elevado que eu rodo;
- os prints de todas as telas novas e mexidas, nos dois idiomas e nos dois temas, olhados um a um, sem texto cortado (o `overflow.txt` e o `contrast.txt` limpos).

**Decidir:** traga a sua recomendação para cada item (1 a 12), com as dependências novas que pedir, uma por uma, e o motivo (a expectativa é nenhuma). Escreva também a seção "Fase 20" do `docs/plan.md` (tarefas e critérios de aceite) como parte do plano, para eu aprovar junto.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- **Ordem de trabalho** (ajuste à proposta aprovada):
  1. a seção "Fase 20" no `docs/plan.md` e as origens novas na regra 5 do `CLAUDE.md`;
  2. o núcleo do JDK (`tools::java`, o catálogo da Adoptium, a instalação, o `JAVA_HOME`, o `which`), a CLI, o `integrate`/`disconnect`, o Diagnóstico, a Limpeza e o script do JDK do sistema;
  3. os projetos (a versão lida, as pendências, o Android no Diagnóstico);
  4. as telas, a bandeja e o Painel;
  5. o `scripts\phase20\fake-root.ps1`, os testes, os prints;
  6. o `CLAUDE.md` (a "Estrutura do código", o "Mapa de C:\workbench", os comandos novos e a regra 5), os READMEs;
  7. a versão `0.20.0`.
- **No GitHub** (o `CLAUDE.local.md` vale): o agente faz sem pedir o push de um branch novo, abre o PR com o Auto-fix ligado e faz o squash merge com o CI verde. **Continuam com o meu ok:** criar tag e release, apagar branch, tag ou release, mudar as configurações do repositório. Na fase 19, com o meu ok, o agente criou a tag e acompanhou a release; se o classificador barrar, me passe o comando.
- Os testes das fases anteriores têm de continuar passando no PC e no CI, sem mudar as asserções. Se um teste precisar mudar além de um texto da interface ou da lista do `paths_derive_from_root`, pare e me explique.
- **O app de verdade:**
  - o `Workbench.exe` aberto na minha sessão é o meu ambiente real, e este é o PC real: nunca rode um `install`/`use`/`integrate` com `--apply` nele, `gradlew` que baixe coisas, `sdkmanager` que instale pacotes, `winget uninstall` nem `wb clean run --apply` sem o meu ok para aquele passo;
  - um `npx tauri dev` com a raiz real dividiria o pipe e os serviços com o app aberto;
  - para ver o app compilado, use uma raiz falsa (`--root` e `--home`, a janela "Workbench (teste)"), ou me peça para fechar a bandeja: o `Access denied` ao compilar é o `.exe` aberto, e eu o fecho pela bandeja;
  - a maior parte da conferência é no modo navegador.
- **Lições das fases anteriores:**
  - **Scripts:**
    - só ASCII, rodando no Windows PowerShell 5.1;
    - numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
    - com `$ErrorActionPreference = 'Stop'`, o stderr de um programa nativo vira erro no 5.1;
    - não dê a funções nomes de aliases;
    - no 5.1, um array JSON de um elemento vem como objeto: desenrole com `ForEach-Object`;
    - um `| Select-Object -First N` mata o processo filho;
    - uma raiz falsa que roda de novo depois de uma falha não refaz o que já está lá (confira antes de instalar), e o `integrate --apply` tem de vir **antes** dos `--version` (um `install` não ativa a versão);
    - o `%TEMP%` do shell do agente é o caminho curto (`USERNA~1`): resolva com `(Get-Item -LiteralPath $env:TEMP).FullName` antes de criar junções ou de usar `Substring` em caminhos, senão a junção sai com o caminho 8.3 e o Diagnóstico acusa `*-junction-broken`;
    - uma ferramenta que lê configuração do usuário sobe as pastas pais procurando (o Yarn 1 achou o `.npmrc` do perfil real a partir do `%TEMP%`): o cenário isola o `HOME`, o `USERPROFILE` e as variáveis da ferramenta (`GRADLE_USER_HOME`, `ANDROID_USER_HOME`, `JAVA_TOOL_OPTIONS`), e confira pelo `files changed: 0`.
  - **Ferramentas do shell:**
    - heredocs do Bash e scripts Node com strings literais estragam barras invertidas: para strings com `\`, use o Edit ou o Write, ou um marcador trocado por `String.fromCharCode(92)`; um script que "não achou o texto" costuma ser isso;
    - o `python` do PC é um alias da Loja que trava: use o Node para os scripts de apoio;
    - desde a fase 18, o Git do sistema saiu do PATH: o Git é o do Workbench (`C:\workbench\bin\git\current\cmd`). Se o Bash do Claude Code não abrir, use o PowerShell e, para o `gh`, ponha o Git do Workbench à frente do PATH do comando; o classificador às vezes barra um comando do Bash que o PowerShell aceita;
    - `git status` regrava o índice: use `git --no-optional-locks status`;
    - um squash merge deixa a branch local "não mergeada" para o `git branch -d`: confira o `headRefOid` do PR antes de um `-D`, e só com o meu ok;
    - o `curl.exe` do Windows precisa de `--ssl-no-revoke` para os sites com a CA local;
    - no PowerShell 5.1, o stderr de um comando nativo (como o `git push` e o `cargo clean`) aparece como erro mesmo com sucesso: confira o código de saída e o resultado, não a cor.
  - **O PC:**
    - o caminho do usuário tem espaço: nos documentos, use `%USERPROFILE%`, não o caminho;
    - chaves de `HKCU\Software` gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (o `HKCU\Environment` aparece);
    - o `current` do Node no PC é o 26 e o app roda com o Node 24 à frente do PATH do comando (`npm run typecheck`, `dev` e `build`);
    - um texto de ajuda da CLI genérico pode não servir a uma ferramenta diferente (a fase 18 sugeria um `wb git use` que não existe; o `wb yarn install` foi lido em cada saída): leia a saída de cada comando novo no PC real;
    - o `Workbench.exe` e o `wb.exe` de `C:\workbench` se trocam depois da release: baixe, confira o `SHA256SUMS`, mova os antigos para `data\backup\<data>-exe-<versão>` (a regra 2: nada é apagado) e copie os novos, com a bandeja fechada.
  - **A interface:**
    - um menu do Radix que abre um diálogo não pode ser modal (`modal={false}` no `MoreMenu`), senão o `body` fica com `pointer-events: none` e a janela trava;
    - as ações de uma tela vão na `CommandBar`, à direita do cabeçalho; uma linha mostra uma ação principal e o resto no `MoreMenu`;
    - os prints "antes" saem da `main` limpa, antes de qualquer edição do front, e se comparam pixel a pixel com os "depois": só as telas que a fase mexe podem mudar;
    - o que acontece só no app compilado (a bandeja, o travamento de um diálogo) o modo navegador não mostra: peça o teste a mim.
  - **O CI:**
    - o runner tira os arquivos com `core.autocrlf=true`; um arquivo lido por teste com `include_str!` que precise de LF entra no `.gitattributes`;
    - um run sem cache custa ~16 min de Windows; com o cache da `main`, ~4 min (o job do Windows leva uns 5 min);
    - os testes do DNS (`web::dns`, `doctor::tests::dns_*`) às vezes falham por porta ocupada no runner: rode de novo só o job que falhou (`gh run rerun <id> --failed`), e só esses;
    - um PR só de `docs/` e `*.md` não roda o CI (e `gh pr checks` diz "no checks reported");
    - `gh pr checks --watch` e `gh run watch` podem sair antes do fim: confira o resultado com `gh pr checks` e `gh run view` antes do merge;
    - junte os commits antes do push e evite reruns à toa.
  - **Conferência:**
    - confira no próprio programa e no próprio GitHub, não pela documentação;
    - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
    - não imprima conteúdo pessoal na saída: senhas, tokens, chaves, valores de `.env`, `.npmrc`, `.gitconfig`, `gradle.properties` e `local.properties`.
  - **Build:**
    - depois de trocar os ícones, rode `cargo clean --release -p workbench-app`;
    - o build no PC deixa o `target\` grande (18,4 GB na fase 19): diga o tamanho na limpeza de fim de fase.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- **No fim:**
  - a limpeza de fim de fase: a lista com o motivo de cada item, e só o que eu aprovar sai;
  - o `CLAUDE.md` e os READMEs atualizados;
  - os executáveis de `C:\workbench` atualizados, com o meu ok e com a bandeja fechada;
  - os passos no PC real (instalar o JDK, integrar, o script do JDK do sistema, o `winget uninstall`) só com o meu ok, passo a passo, cada um simulado antes; os elevados, eu rodo.

## Critérios de aceite

Os da Fase 20 em `docs/plan.md`, escritos na etapa 1 e aprovados por mim.

## Limites

- **Comportamento:** nada muda fora do que a fase descreve.
  - Os comandos e eventos do Tauri e da CLI que já existem mantêm os nomes e as saídas.
  - Os formatos de arquivo só ganham chaves novas, lidas também de um arquivo antigo.
- Nenhuma dependência nova (crates, pacotes npm, Actions) e nenhuma origem de download nova sem me perguntar, uma por uma.
- O JDK e o `JAVA_HOME` do sistema ficam como estão até o script elevado que eu rodo; o PATH e as variáveis do sistema nunca são escritos pelo Workbench.
- O Android SDK (`C:\Android\Sdk`), o `.android`, o Android Studio e o JDK embutido dele não são movidos, instalados nem alterados: o Workbench só lê e aponta. O `%USERPROFILE%\.gradle` só muda se o plano aprovado disser, com a regra 8 atualizada.
- Os projetos não mudam: o Workbench lê os arquivos de versão e de build e não os reescreve (nem o `gradle.properties`, nem o `local.properties`, nem a toolchain).
- Nada que exija administrador: o que precisar vira um script com simulação por padrão, `-Apply` e `-Undo`, que eu rodo.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2.
- O histórico não é reescrito.

## Entrega

`docs/reports/phase-20.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
