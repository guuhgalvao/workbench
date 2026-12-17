# Fase 20 — Relatório: Java (JDK)

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

O Workbench passa a gerenciar o JDK Temurin no modelo do Node, com o `JAVA_HOME` do usuário em `bin\java\current`, ganha o script que tira o JDK do sistema da frente, aponta o Android SDK (só leitura) e lê o JDK que cada projeto pede. A versão sobe para `0.20.0`. O plano aprovado está na seção "Fase 20" do `docs/plan.md`.

## 1. O que foi feito, por PR

| PR | O que entrou |
|---|---|
| #43 | O plano da fase e as origens novas (regra 5). |
| #44 | `tools::java` (catálogo da Adoptium, SHA-256 da API, assinatura Authenticode, `check_build`), `Tool::Java`, a recusa de remover um JDK em uso, `JAVA_HOME` e `bin\java\current\bin` no `integrate`/`disconnect`, `wb java`, os achados `java-*` e `system-path-java`, `scripts\phase20\java-system-ADMIN.ps1` e o teste dele. |
| #45 | `projects::java_project` (os marcadores e a tabela do Gradle), as pendências `java-*`, `wb java which` e `wb java env`, os achados `android-*`. |
| `feat/jdk-screens` | A tela Java, o selo "JDK 17+" e as pendências nos Projetos, a linha do Painel, o submenu da bandeja, `get_java_env`, o ícone, a ilustração, os textos nos dois idiomas, `scripts\phase20\fake-root.ps1`, o `CLAUDE.md`, os READMEs, a `0.20.0` e este relatório. |

## 2. Como validar

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (435 testes do núcleo, 26 da CLI, 4 do app), e, com o Node 24 à frente do PATH, `npm run typecheck`, `npm run build`, `node scripts/phase17/texts.mjs check` e `parity`. `scripts\phase20\java-system-test.ps1`.
- **A raiz falsa** (rodada nesta sessão, com o JDK 25 baixado da Adoptium e o 17 reaproveitado de um download anterior da mesma fase): `scripts\phase20\fake-root.ps1 -Action Setup -Apply`, `-Action Scenario -Apply`, `-Action Cleanup -Apply`. O `Launch` quem está no PC roda.
  - Instalação do 17.0.21.1 e do 25.0.5.1 com o SHA-256 e a assinatura conferidos; atualização a partir de uma pasta "velha", com a anterior para a Lixeira da raiz.
  - `integrate`: `JAVA_HOME` e a entrada no PATH; um `JAVA_HOME` de outro dono fica (`java-home-other`) e só sai com `--replace JAVA_HOME`; `java -version`, `javac` e um `Hello.java` pela junção; `remove` recusado com um `java.exe` rodando; `java-gradle-daemon-stale`, `java-options-set` e `android-sdk-root-differs` no Diagnóstico.
  - Oito projetos (um por marcador, um app Expo e um com o Gradle 7.2): `wb java which` e `wb project list` leram todos, com `java-missing`, `java-not-active` e `java-gradle-incompatible` nos esperados; nenhum arquivo mudou (hash antes e depois).
  - `java-system-ADMIN.ps1` contra a chave falsa, com a entrada `…\\bin` e o `JAVA_HOME` terminado em `\`: só o Java saiu, o `system-path-java` sumiu e o `-Undo` devolveu os valores.
  - `disconnect` tirou o `JAVA_HOME` e a entrada; o PATH e o `JAVA_HOME` reais do sistema não mudaram.
- **Só nos testes unitários:** o checksum errado (`tools::java::tests::a_wrong_checksum_or_a_bad_jdk_is_refused`) e os outros achados `android-*` (`projects::java_project::tests`).
- **Prints:** `screens.mjs` nos dois idiomas e nos dois temas, contra o baseline tirado antes de qualquer edição. Só mudaram a barra lateral (o item Java), o Painel (a linha Java), os Projetos (o selo "JDK 17+") e os Ajustes (a versão); a tela Java é nova. `overflow.txt` vazio, e no `contrast.txt` só as linhas novas da cor do Java. Os textos dos achados de Java no Diagnóstico foram vistos nos dois idiomas com dados temporários no mock.
- **No PC real, só leitura:** `wb java env`, `wb java which` e `wb project list` (os 4 apps Expo pedem o 17 ou mais novo).
- **Nada do que existe muda:** `check-unchanged.ps1 -Action Compare -Skip screens` só mostra acréscimos (testes, `wb java` no `--help`, `get_java_env`, textos novos); saídas, perfil e `doc` iguais. A única asserção mudada nos testes antigos é a do `layout::paths_derive_from_root`.

## 3. Diferenças em relação ao plano

- **`android-jdk-too-old` saiu.** O `sdkmanager` das cmdline-tools 23 só repassa para a Android CLI do Google, que traz o próprio JRE.
- **A ordem dos marcadores:** o arquivo de versão da própria pasta, depois o Gradle, depois o arquivo de versão de uma pasta acima e, por último, o inferido (AGP e `react-native`). Um "N ou mais" do `sourceCompatibility` cede a um inferido mais alto.
- **Atualizar com um daemon rodando:** a versão nova entra e vira a ativa; a anterior fica, com o motivo na saída.
- **Uma versão completa num arquivo** (`17.0.9`) casa pela linha: só a mais nova de cada linha é instalável.
- **`java-not-active`** compara com o JDK ativo do Workbench; o `wb java which` mostra o `JAVA_HOME` efetivo.
- **O `+build`** aparece pelo `JAVA_RUNTIME_VERSION` do arquivo `release` (o Java 8 não tem).
- **A tela Java** lista as linhas do catálogo inteiro (a 8, a 11 e a não LTS junto), como o `--all` da CLI. O mantenedor decidiu manter assim (09/12/2026).

## 4. O que se achou pelo caminho

- **Leituras simultâneas de uma junção falham:** o crate `junction` a abre sem compartilhamento (erro 32). A lista de projetos lia o `current` do Java numa thread por projeto; agora lê uma vez. Entre processos diferentes (a bandeja e o `wb` no mesmo instante) o `junction::read` ainda pode dizer "não é junção" por um momento; é anterior à fase e fica registrado.
- **Testes de DNS instáveis em paralelo:** quatro de `web::dns` e um do Diagnóstico falharam uma vez e passaram sozinhos e na repetição.
- **O `sdkmanager` durante a investigação:** um `sdkmanager --version`, numa raiz falsa com o perfil isolado, baixou cerca de 264 MB do Google para a pasta temporária (a Android CLI com o próprio JRE) e provavelmente enviou telemetria. A pasta foi apagada; nada apareceu fora dela nem em `C:\Android`. A primeira vez que alguém rodar o `sdkmanager`, esse pacote vai para o `ANDROID_USER_HOME`.
- **O diálogo "Integrar este PC" do app** mandava um Java do PATH do sistema (e um Yarn, desde a fase 19) para o script do PHP e do Composer, com o nome "Composer antigo". Corrigido, com um script por tipo de conflito, como no diálogo da bandeja. O mesmo diálogo continua sem listar as junções novas do Yarn, do Bun e do Deno (a do Java entrou).

## 5. No PC real (09/12/2026, com o ok do mantenedor)

1. `Workbench.exe` e `wb.exe` 0.20.0 copiados para `C:\workbench`, com a bandeja fechada.
2. `wb java install 17 --apply`: o 17.0.21.1, com o SHA-256 e a assinatura conferidos.
3. `wb integrate --apply`: só o `JAVA_HOME`, a entrada `bin\java\current\bin` e a junção; backup em `data\backup\20261209-174904-integrate`. O Diagnóstico mostra o `system-path-java` e o `java-system-home`, como esperado.
4. **O build de Android não chegou ao APK**, por causas alheias ao JDK. Com o JDK 17 do Workbench, o Gradle 9.4.1 e o 9.3.1 configuraram o projeto, e um dos apps compilou as tarefas Java e Kotlin. As falhas:
   - Um app (nunca tinha gerado APK): no CMake, o caminho dos objetos passa do limite do `ninja`, pelas pastas longas do pnpm. A letra de unidade com `subst` quebrou o autolinking do Expo, e um *init script* com a pasta curta não bastou, porque o nome do objeto repete o caminho do fonte.
   - O outro app: o `android\` do prebuild está atrás das dependências (o wrapper é o Gradle 9.3.1 e o plugin pede o 9.4.1; com o 9.4.1, o `app\build.gradle` aplica um plugin do Kotlin que o AGP 9 já traz). Pede um `expo prebuild --clean`, que não foi rodado.
   - Ficaram: o `node_modules` de um dos apps (`yarn install --frozen-lockfile`, sem mudança no git), as saídas de build ignoradas nos dois apps, o Gradle 9.3.1 no `GRADLE_USER_HOME` e 65 MB em `tmp\cx` (a Limpeza remove).

**Feitos pelo mantenedor**, e conferidos depois só por leitura:

5. `scripts\phase20\java-system-ADMIN.ps1 -Apply`, elevado: o PATH do sistema ficou sem o Java (`REG_EXPAND_SZ` mantido) e sem `JAVA_HOME` do sistema; backup em `data\backup\20261209-181723-java-system`.
6. `winget uninstall EclipseAdoptium.Temurin.17.JDK`: a pasta do MSI saiu.

Depois deles, o `where java` só mostra o `bin\java\current\bin\java.exe`, e o `wb doctor` dá 0 erros, 0 avisos e 0 notas.

**Critério de aceite 6:** o `gradlew assembleDebug` local não chegou ao APK. Os APKs desses projetos são gerados pelo EAS, na nuvem, com o JDK de lá (informado pelo mantenedor, 09/12/2026), e o build local não faz parte do fluxo.

A tag `v0.20.0` foi criada no `187e6b1`, para o workflow publicar a release. Para depois: troca de JDK por projeto (fase 22); Maven e Gradle gerenciados.

## 6. Limpeza de fim de fase

Aprovada pelo mantenedor em 09/12/2026. No repositório, nada sem uso: os três scripts novos são citados no `CLAUDE.md`, e não há arquivo fora do `.gitignore`.

| Item | O que se fez |
|---|---|
| `target\` (17,9 GB) | `cargo clean`, depois da cópia dos executáveis |
| `%TEMP%\workbench-tests` (72 pastas, 7,15 GB, com o `java-real`) | Lixeira. Antes, as 41 junções saíram como links, sem seguir; todas apontavam para o próprio `%TEMP%` |
| `%TEMP%\workbench-phase20` (o baseline das comparações) | Lixeira, depois do merge |
