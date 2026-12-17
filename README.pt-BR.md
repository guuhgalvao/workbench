# Workbench

*[Read in English](README.md)*

Gerenciador de ambiente de desenvolvimento local para Windows: PHP, Composer, Node, Python, Git, MySQL, PostgreSQL, SQLite, Nginx com sites em HTTPS, um DNS local para `.test` e `.localhost` e ferramentas de projeto, tudo numa pasta só (`C:\workbench` por padrão), sem serviços do Windows. Pede administrador só para poucos passos, um de cada vez e só quando você clica.

O Workbench fica residente na bandeja, com menu nativo. A janela (React, no visual do app Configurações do Windows 11) só existe enquanto está aberta. Tudo o que a janela faz também existe na linha de comando `wb`.

> Código aberto, sob a [licença MIT](LICENSE). A interface é em português do Brasil e em inglês: segue o idioma do Windows, e Ajustes > Aparência troca o idioma e o tema (o do Windows, claro ou escuro). Os prints abaixo saem do modo navegador, com dados de exemplo, no tema que o GitHub mostra para você.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/pt-BR/dashboard-dark.png"><img alt="Painel" src="docs/images/pt-BR/dashboard-light.png"></picture>

## O que faz

| Área | O que o Workbench gerencia |
|---|---|
| **PHP** | Versões NTS x64 do `windows.php.net`, trocadas por uma junção (`bin\php\current`) no PATH do usuário. Um perfil (`etc\php\profile.json`) gera todos os `php.ini`, com ajustes por versão; extensões, PECL, o `COMPOSER_HOME`. |
| **Composer** | Versões do `getcomposer.org` (a estável e a LTS 2.2), trocadas por `bin\composer\current`; lançadores fixos que recusam o `self-update`; o SHA-256 publicado pelo getcomposer.org é conferido. |
| **Node, pnpm, Yarn, Bun, Deno** | Versões do `nodejs.org`, das releases do pnpm, do registry do npm (o Yarn 1 e o 2+ lado a lado, e cada projeto roda a versão que pede) e das releases do Bun e do Deno, trocadas como as do PHP; os caches dentro de `data\`; um gerenciador de pacotes padrão para os projetos novos. |
| **Python, uv** | Builds do `python-build-standalone`, uma junção por linha, o registro PEP 514, as releases do uv, conferência e correção dos venvs. |
| **Java (JDK)** | O Eclipse Temurin da Adoptium (as linhas LTS), trocado como o PHP, com o `JAVA_HOME`; o Android SDK e o Gradle só mostrados; o JDK que cada projeto pede, só lido. |
| **Git** | O PortableGit do Git for Windows (Bash, git-lfs, Gerenciador de Credenciais, OpenSSH), uma versão só, atualizada pelo Workbench. Uma página Git para a identidade, os padrões, a assinatura, o arquivo de exclusões global e as chaves SSH: toda gravação mostra o diff e guarda uma cópia datada, e uma chave privada nunca é lida. |
| **Serviços** | MySQL 8.4, PostgreSQL 18 (com PostGIS), Mailpit e Nginx rodam como filhos da bandeja num Job Object, presos ao loopback. |
| **Sites** | Cada pasta de `www` vira `<pasta>.test` e `<pasta>.localhost`, com HTTPS por uma CA local confiada só pelo usuário e grupos de `php-cgi` por linha do PHP. |
| **Bancos** | Criar, importar, exportar, fazer backup, esvaziar e excluir bancos, com um usuário local comum ou um usuário por banco. Os arquivos SQLite dos projetos também (backup, exportar, importar, esvaziar, excluir), com o `sqlite3` de 64 bits do `sqlite.org`. |
| **Projetos** | Novos projetos Laravel, WordPress, Next.js, Expo e Vite; a lista de projetos com as pendências; rodar, abrir, compartilhar por um Cloudflare Quick Tunnel, excluir. |
| **Painel** | Os serviços, as versões ativas, os sites, os projetos com pendências, a fila, o Diagnóstico e o espaço num relance, com ações rápidas; os cartões podem ser movidos e ocultados. |
| **Versões por projeto e terminal** | As versões que cada projeto pede (nos arquivos dele, ou num `.workbench.json` opcional), na lista de projetos, no terminal do projeto e, com um gancho opcional do PowerShell (`wb shell hook`), no seu próprio terminal, só naquela sessão. |
| **Conflitos** | O que passa na frente do Workbench ou ocupa as portas dele (outros serviços, Laragon, Chocolatey, Scoop, Docker, portas reservadas), com o que fazer; nada é encerrado nem mudado. |
| **Limpeza e Diagnóstico** | Limpeza de dependências, builds e caches (só o que você marca) e um diagnóstico de todo o ambiente, com correções. |

Todo download vem de uma lista fixa de origens oficiais e é conferido pelo SHA-256 (ou pelo checksum que o projeto publica). Tudo o que altera o sistema mostra o plano antes e guarda backup.

| Projetos | Sites |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/pt-BR/projects-dark.png"><img alt="Projetos" src="docs/images/pt-BR/projects-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/pt-BR/sites-dark.png"><img alt="Sites" src="docs/images/pt-BR/sites-light.png"></picture> |
| **PHP** | **Bancos** |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/pt-BR/php-dark.png"><img alt="PHP" src="docs/images/pt-BR/php-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/pt-BR/databases-dark.png"><img alt="Bancos" src="docs/images/pt-BR/databases-light.png"></picture> |

## Instalar

1. Nas [releases](../../releases), baixe o `workbench-<versão>.zip`. Para conferir, compare o `Get-FileHash .\workbench-<versão>.zip` com a linha dele no `SHA256SUMS`.
2. Os executáveis ainda não são assinados. Antes de extrair, abra as **Propriedades** do zip e marque **Desbloquear**, ou escolha **Mais informações > Executar assim mesmo** quando o SmartScreen avisar.
3. Extraia numa pasta vazia, de preferência `C:\workbench`. Ele traz o `Workbench.exe` e o `bin\wb\wb.exe`. Não o rode de dentro do zip.
4. Abra o `Workbench.exe`. Ele pergunta onde o Workbench fica; depois a janela oferece **começar do zero** (escolher a stack; o que já existe no PC é detectado e vem marcado) ou **importar** as configurações exportadas em outro PC.

A pasta precisa ficar num disco local NTFS, com um caminho de até 80 caracteres e sem acentos; a raiz de um disco, `Windows`, `Program Files`, o OneDrive e o `%TEMP%` são recusados. Os passos que pedem administrador (a regra do DNS, o `hosts`, o runtime do VC++, tirar da frente uma ferramenta instalada no sistema) mostram o plano antes e então pedem pelo Windows (UAC); nos passos feitos por script, `wb admin script <id> --out <pasta>` o grava para ler ou rodar à mão (`wb admin list`).

**Atualizar:** em Ajustes > Sobre, **Procurar agora** consulta as releases deste repositório; com **Procurar automaticamente** (desligado por padrão), ele consulta ao abrir e uma vez por dia, e só avisa. Uma atualização que você confirma é conferida antes de ser usada (o `SHA256SUMS`, o produto e a versão do executável e, quando as releases forem assinadas, o editor). Os serviços param, os executáveis de agora são copiados para `data\backup`, e o Workbench abre de novo; se o novo não responder, o antigo volta sozinho. **Voltar** (ou `wb self rollback`) retorna à versão anterior. No terminal: `wb self status --refresh` e `wb self update`, simulado sem `--apply`. As versões antes da 0.24 são atualizadas à mão, uma vez: saia do Workbench e troque os dois executáveis pelos do zip.

**Outro PC ou outra pasta:** exporte as configurações (Ajustes, ou `wb export <arquivo>`) e importe lá. O arquivo não leva senhas, chaves, bancos nem projetos. Depois de mover ou copiar a própria pasta, o Diagnóstico oferece refazer a integração (`wb root status`, `wb root repair`). Para copiar, ou mover para outro disco, use `robocopy <de> <para> /E /SJ`: o Explorer e o `Copy-Item` transformam as junções `current` em pastas, que o reparo só lista.

## Requisitos

- **Para usar:** Windows 10 ou 11, x64, com o runtime do WebView2 (já vem no Windows 11).
- **Para compilar:** Rust estável com a toolchain MSVC (o `rust-toolchain.toml` escolhe), as ferramentas de build C++ do Visual Studio, Node.js 20.19+ ou 22.12+ (o `.nvmrc` diz 24) e Git.

## Compilar e testar

Na raiz do repositório, em PowerShell:

```powershell
npm ci                                                 # dependências do front e a CLI do Tauri
cargo fmt --all --check                                # formatação
cargo clippy --workspace --all-targets -- -D warnings  # lint, sem avisos
cargo test --workspace                                 # testes (chaves de registro e pastas falsas no %TEMP%)
npm run typecheck                                      # TypeScript
npm run dev                                            # a janela num navegador, com dados de exemplo
npx tauri dev                                          # o app em desenvolvimento
npx tauri build --no-bundle                            # target\release\Workbench.exe
cargo build --release -p wb                            # target\release\wb.exe
```

- No PowerShell, use `npx tauri …` e não `npm run tauri -- …` (o `npm.ps1` engole o `--`).
- Os testes nunca mexem no PATH real, em `C:\workbench` nem na Lixeira: usam chaves em `HKCU\Software\WorkbenchTest` e raízes em `%TEMP%\workbench-tests`.
- Depois de trocar os ícones em `src-tauri\icons`, rode `cargo clean --release -p workbench-app` antes do build: o Cargo não percebe a troca.

O app fica em `<raiz>\Workbench.exe`, e a CLI em `<raiz>\bin\wb\wb.exe` (no PATH do usuário depois de integrado).

## Estrutura do repositório

| Pasta | O que é |
|---|---|
| `crates/workbench-core` | Toda a lógica, sem UI e com os testes, numa pasta por domínio: `platform` (Windows), `install` (downloads), `php`, `git` (a configuração do Git do usuário e as chaves SSH), `tools` (Node, pnpm, Yarn, Bun, Deno, Java, Python, uv, Composer, Git, MySQL, PostgreSQL, SQLite, Nginx, Mailpit, cloudflared), `services`, `web`, `db`, `projects`, `doctor`, `integration`, `cleanup`. |
| `crates/wb` | A linha de comando `wb`: o `main.rs` despacha para um módulo por grupo de comandos em `cmd/`. |
| `src-tauri` | O app `Workbench.exe` (Tauri 2): bandeja, janela, diálogos nativos, a fila de trabalhos; um arquivo por área. |
| `src` | O front da janela (React 19, Vite, Tailwind v4, shadcn/ui, TanStack Query). Cada tela fica em `src/features/<área>`, com o seu `api.ts` e o `mock.ts` dos dados de exemplo do modo navegador; as peças comuns ficam em `src/components` e `src/lib`. Os textos da interface são catálogos em `src/locales/<idioma>/<área>.json` (no formato i18next JSON v4); o `app.json` guarda os textos da bandeja e dos diálogos nativos, lidos pelo app. |
| `scripts` | Scripts PowerShell: `release` (versão e notas da release), `phaseN` (raízes falsas para testar cada fase, scripts elevados `*-ADMIN.ps1`), `maintenance`. |
| `docs` | O plano por fases (`plan.md`), os relatórios e os prompts das fases, o perfil padrão do PHP (`spec/profile.json`), as fontes do ícone. |

## Dados

O Workbench guarda tudo na pasta dele (`bin`, `etc`, `data`, `tmp`, `www`, `apps`) e não grava nada em `%APPDATA%` nem em `%LOCALAPPDATA%`. No registro, grava só no ambiente do usuário (`HKCU\Environment`, sempre com backup antes), no seu valor do `Run` (desligado por padrão) e nas chaves PEP 514 dos seus Pythons. Fora da pasta dele, grava só o `.gitconfig` global, o arquivo de exclusões global do Git, chaves SSH novas em `.ssh` (feitas pelo `ssh-keygen`, sem sobrescrever nada) e um bloco marcado no perfil do PowerShell (o gancho do terminal, só quando você o instala), cada um depois de um diff e de uma cópia. O `PATH` e as variáveis do sistema só mudam pelos passos de administrador, que só tiram o que passa na frente do Workbench, com cópia e desfazer.

## Versões e releases

A versão segue o SemVer e fica no `Cargo.toml` (`[workspace.package]`); o `package.json` acompanha. O `scripts/release/bump-version.ps1` a troca em todos os lugares. Uma tag `v*` compila o `Workbench.exe` e o `wb.exe` no GitHub Actions e publica uma release com eles, o zip, os avisos de terceiros (`THIRD-PARTY-NOTICES.txt`, feito pelo `scripts/release/notices.mjs`; também no zip, ao lado do `wb.exe`) e o `SHA256SUMS`. Os executáveis ainda não são assinados: o SmartScreen avisa ao abrir uma cópia baixada.

## Política de assinatura de código

Os executáveis das releases vão ser assinados pelo programa da [SignPath Foundation](https://signpath.org) (pedido; até a aprovação, as releases saem sem assinatura). Depois de assinados: free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Quem escreve e revisa:** os [colaboradores](../../graphs/contributors) deste repositório. Toda mudança chega à `main` por um pull request com o CI verde. A contribuição de outra pessoa precisa da revisão do mantenedor ([CODEOWNERS](.github/CODEOWNERS)); o mantenedor mescla as próprias mudanças, e as que um agente de IA prepara a pedido do mantenedor, com o CI verde.
- **Quem aprova:** o mantenedor ([@guuhgalvao](https://github.com/guuhgalvao)) aprova cada pedido de assinatura, uma release por vez.
- Só é assinado o que o GitHub Actions compila a partir de uma tag deste repositório; nunca um build local.

## Privacidade

Este programa não transfere nenhuma informação para outros sistemas na rede, a não ser quando pedido por quem o usa, instala ou opera (no original da SignPath: "This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it."). O Workbench vai à rede só pelo que você usa: a tela de uma ferramenta lê a lista de versões da origem oficial (com cache de 12 horas), a primeira abertura numa pasta vazia baixa o `cacert.pem` do curl.se, e instalações, atualizações e downloads acontecem quando você pede. Para conferir o DNS local, o Painel pergunta ao Windows por dois nomes fixos de teste (`wb-check.test` e `wb-check.localhost`); até a regra do DNS existir, o Windows pode passá-los ao DNS da sua rede. A procura de uma versão nova do Workbench fica desligada até você ligar, e um site só fica acessível de fora enquanto você o compartilha. Nada sobre você ou os seus projetos é enviado, e não há telemetria.

## Contribuir

Veja o [CONTRIBUTING.pt-BR.md](CONTRIBUTING.pt-BR.md). As regras para quem mexe no código, inclusive agentes de IA, estão no [CLAUDE.md](CLAUDE.md). Para relatar uma vulnerabilidade, veja o [SECURITY.md](SECURITY.md).

## Licença

[MIT](LICENSE), © 2026 os colaboradores do Workbench. As licenças dos crates e dos pacotes npm dos executáveis estão no `THIRD-PARTY-NOTICES.txt` de cada release.

## Memória e abertura da janela

Medido em 13/11/2026 (fase 3) e 16/11/2026 (fase 4) com `scripts\phase3\measure-idle.ps1`, que soma o `Workbench.exe`, os processos filhos dele e todo `msedgewebview2.exe` que usa `C:\workbench\data\webview2`.

- **Build medido:** release de `C:\workbench\Workbench.exe`.
- **Ambiente:** Windows 11 e WebView2 157.
- **Valores:** mediana de 3 amostras com 5 s de intervalo. "Privado" são os private bytes.

| Cenário | Processos | `msedgewebview2` | Working set | Privado |
|---|---|---|---|---|
| A: 60 s após iniciar, janela nunca aberta | 1 | 0 | 15,6 MB | 2,8 MB |
| B: janela aberta (fase 3, janela provisória) | 7 | 6 | 339,5 MB | 149,4 MB |
| C: 30 s após fechar a janela (fase 3) | 1 | 0 | 28,2 MB | 5,9 MB |
| B: janela aberta (fase 4) | 7 | 6 | 395,4 MB | 180,9 MB |
| C: após fechar a janela (fase 4) | 1 | 0 | 33,4 MB | 7,7 MB |

- **Abertura da janela (fase 4):** mediana de 373 ms, do clique em "Abrir" até a primeira tela com dados, em 3 ciclos (385, 359 e 373 ms). A primeira abertura depois de iniciar, com o WebView2 ainda frio, levou 451 ms.
- **Janela aberta na fase 4:** cerca de 56 MB a mais de working set que a janela provisória, todos nos processos do WebView2 (Mica e interface maior). Esses processos somem ao fechar a janela.
- **Janela fechada:** nenhum processo do WebView2 continua rodando.
- **Depois da primeira janela:** o processo fica em cerca de 28 MB, e não volta aos 15,6 MB do início, porque as DLLs do WebView2 continuam carregadas. Em três ciclos seguidos de abrir e fechar, a memória ficou estável: 28,1 MB, 30,4 MB e 30,5 MB de working set; 5,8 MB a 6,2 MB privados.
- **CPU em repouso:** 0,08 s de CPU nos primeiros 75 s. Isso inclui a thread que confere o ambiente a cada 2 s.

Para medir de novo, com o Workbench rodando:

```powershell
.\scripts\phase3\measure-idle.ps1 -Label "repouso"
.\scripts\phase4\measure-window.ps1 -Cycles 3   # com a janela fechada
```
