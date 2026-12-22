# Workbench — Plano de execução

Decisões fechadas em 28/10/2026 (o estudo completo está no documento "Workbench — Estudo do gerenciador portátil de ambiente").

## Decisões

- **Nome:** Workbench. Repositório em `C:\workbench\apps\workbench`; executável final em `C:\workbench\Workbench.exe`.
- **Local:** a pasta roda sempre em `C:\workbench` (NTFS). Pen drive só transporta a pasta entre PCs. (A fase 23 muda isso: qualquer pasta de um disco local NTFS, com `C:\workbench` como padrão; decisão de 11/12/2026.)
- **Stack:** Tauri 2 + React 19 + TypeScript + Vite; núcleo em Rust (`workbench-core` + CLI `wb`).
- **Arquitetura:** bandeja primeiro (menu nativo, sem WebView em repouso); janela criada ao abrir e destruída ao fechar.
- **Troca de PHP:** junção `bin\php\current` + entrada fixa no PATH do usuário. Começa apontando para a 8.3.36 NTS (a versão em uso em 29/10/2026).
- **PHP:** todas as versões em NTS x64. Extensões e configurações padronizadas por `docs/spec/profile.json`.
- **Composer:** sai de `C:\composer` para `C:\workbench\bin\composer`; `COMPOSER_HOME = C:\workbench\data\composer`; o cache fica em `data\composer\cache` (padrão do Composer com `COMPOSER_HOME` definido).
- **E-mail:** nada por enquanto; `sendmail_path` comentado.
- **Visual:** inspirado no Windows 11 (Mica, Segoe UI Variable, cor de destaque do sistema, tema claro/escuro automático), recriado em CSS.

## Estado atual (levantado em 28/10/2026)

- PHP instalado (todas TS x64): 7.4.9 (vc15), 8.0.9, 8.2.35, 8.3.36 (vs16), 8.4.27, 8.5.12 (vs17).
- PATH: o PHP está **só no PATH do sistema**, como `C:\workbench\bin\php\php-8.3.36-Win32-vs16-x64` (era a 8.2.35 até 28/10/2026; trocada por você para a 8.3 em 29/10). O PATH do sistema tem prioridade sobre o do usuário, por isso essa entrada precisa sair de lá.
- Os dois PATHs (usuário e sistema) são `REG_SZ`, sem `%VARS%` (fase 0). Os scripts preservam o tipo encontrado.
- Todos os `php.ini` apontam para `C:\laragon` (`error_log` e `session.save_path` de 7.4 a 8.4; `curl.cainfo` em todos; `openssl.cafile` na 8.5; `sendmail_path` na 8.3 e 8.4). A 8.5 não define `error_log` nem `session.save_path`. `C:\laragon` e `C:\composer` ainda existem neste PC.
- `include_path = ".;C:/laragon/etc/php/pear"` na 8.2–8.4: fica de fora do perfil.
- `extension_dir` relativo (`"ext"`) na 7.4 e 8.0; absoluto nas demais. A 7.4 e a 8.0 só têm `php.ini-production`.
- Extensões: só a 8.4 tem o conjunto completo de 18. O msgpack só existe na 8.4 (versão 3.0.0, TS).
- O Laragon continua em uso para servir projetos até o Workbench amadurecer.
- Há um Node 16.20.2 MSI em `C:\Program Files\nodejs` além do nvm: sai (você desinstala).
- Relatório completo: `docs/reports/phase-0.md`.

## Versões-alvo (NTS x64)

| Hoje (TS) | Alvo NTS | Origem |
| --- | --- | --- |
| 8.5.12 | `php-8.5.12-1-nts-Win32-vs17-x64` | releases.json (atual) |
| 8.4.27 | `php-8.4.27-1-nts-Win32-vs17-x64` | releases.json (atual) |
| 8.3.36 | `php-8.3.36-1-nts-Win32-vs16-x64` | releases.json (atual) — alvo inicial da junção |
| 8.2.35 | `php-8.2.35-1-nts-Win32-vs16-x64` | releases.json (atual) |
| 8.0.9 | `php-8.0.30-nts-Win32-vs16-x64` | releases.json (último patch da 8.0) |
| 7.4.9 | `php-7.4.33-nts-Win32-vc15-x64` | releases.json (último patch da 7.4) |

- Índice oficial: `https://downloads.php.net/~windows/releases/releases.json` (traz `zip.path` e `sha256`); checksums também em `sha256sum.txt`. Arquivos antigos em `.../releases/archives/`.
- Se o releases.json tiver um patch mais novo que o da tabela para 8.2–8.5, **pergunte** antes de usar.
- msgpack 3.0.1 NTS: `https://downloads.php.net/~windows/pecl/releases/msgpack/3.0.1/php_msgpack-3.0.1-<8.x>-nts-<compilador>-x64.zip`. Não há SHA-256 publicado: o hash calculado no primeiro download fica em `data\downloads\manifest.json` e é conferido nos seguintes.
- `cacert.pem`: `https://curl.se/ca/cacert.pem` (+ `cacert.pem.sha256`).

## Regras do perfil (`docs/spec/profile.json`)

- php.ini de cada versão = `php.ini-development` da própria versão + caminhos + extensões + configurações do perfil.
- 18 extensões: as 16 da lista `extensions`, mais opcache (Zend) e msgpack (PECL).
- Na 7.4, `gd` se chama `gd2`. `exif` vem depois de `mbstring`.
- Na 8.5, OPcache é embutido: não adicionar `zend_extension=opcache`, só as configurações `opcache.*`.
- `sendmail_path` fica comentado.
- Antes de aplicar: relatório de cada php.ini antigo contra o `php.ini-development` da mesma versão, para não perder personalizações. Personalização fora do perfil → me pergunte se entra no perfil.

---

## Fase 0 — Preparação e diagnóstico (somente leitura)

**Objetivo:** fotografar o estado atual e confirmar pré-requisitos, sem alterar nada fora do repositório.

**Tarefas**
1. Ler o PATH do usuário e do sistema direto do registro (valor bruto e tipo), mais `where php`, `where composer`, `COMPOSER_HOME` e o conteúdo de `%APPDATA%\Composer`.
2. Inventariar `bin\php`: versão, TS/NTS, compilador, extensões ativas e DLLs em `ext` de cada versão (confirmar os dados acima).
3. Comparar cada `php.ini` com o `php.ini-development` (ou `-production`, se for o único) da mesma versão e listar as personalizações.
4. Verificar: VC++ Redistributable 2015–2022 x64 (versão), WebView2 Runtime, `rustup`/`cargo`, Visual Studio Build Tools com C++ (via `vswhere`), Node/npm, git.
5. Confirmar a disponibilidade e os checksums de todos os downloads da tabela de versões-alvo, do msgpack 3.0.1 NTS e do `cacert.pem` (só consultar; não baixar zips grandes).
6. Levantar onde `C:\composer` aparece no PATH e se o `composer.bat` tem caminho fixo para o PHP.

**Entregável:** `docs/reports/phase-0.md` com tudo acima, a lista do que eu preciso instalar e as divergências com este plano.

**Critérios de aceite**
- O relatório cobre os 6 itens.
- Nada foi alterado fora de `apps\workbench`; nada foi instalado.

---

## Fase 1 — Saneamento (scripts revisados por mim)

**Objetivo:** deixar `C:\workbench` independente de `C:\laragon` e `C:\composer`, com as 6 versões NTS padronizadas e a junção funcionando.

**Entregáveis** (em `scripts\phase1\`, todos com simulação por padrão e `-Apply` para aplicar):
- `01-backup.ps1`: exporta PATH do usuário e do sistema (valor bruto + tipo), `COMPOSER_HOME` e todos os `php.ini` para `C:\workbench\data\backup\<data-hora>\`.
- `02-download-php-nts.ps1`: baixa as 6 versões-alvo e o msgpack para `data\downloads`, confere SHA-256 (PHP pelo `releases.json`; msgpack pelo `manifest.json`, gravando o hash no primeiro download), extrai em pasta temporária e só então move para `bin\php\<nome>`.
- `03-apply-profile.ps1`: copia o perfil para `etc\php\profile.json`, cria `tmp` e `etc\ssl`, baixa o `cacert.pem`, gera cada `php.ini` (mostrando o diff) e instala o msgpack.
- `04-validate-php.ps1`: para cada versão NTS, chamando o `php.exe` pelo caminho completo: `php -v`, `php -m` contra o perfil, `php --ini`, teste HTTPS. Sai com código ≠ 0 se algo falhar.
- `05-system-path-ADMIN.ps1`: **eu rodo, elevado.** Remove do PATH do sistema só estas entradas, preservando o resto, a ordem e o tipo do valor (hoje `REG_SZ`): `C:\workbench\bin\php\php-8.3.36-Win32-vs16-x64` (e a antiga `php-8.2.35-Win32-vs16-x64`, se voltar), `C:\composer`, a entrada morta `%USERPROFILE%\AppData\Local\Temp\PhpWebStudy-Data\env\nginx` e `C:\Program Files\nodejs\` (se ainda existir depois da desinstalação do Node 16 MSI). Remove também entradas vazias.
- `06-junction-user-path.ps1`: cria `bin\php\current` → 8.3.36 NTS e adiciona `C:\workbench\bin\php\current` e `C:\workbench\bin\composer` ao PATH do usuário; troca `%USERPROFILE%\AppData\Roaming\Composer\vendor\bin` por `C:\workbench\data\composer\vendor\bin`; remove `C:\workbench\nvm` e `C:\workbench\nodejs` (duplicadas, ficam só no PATH do sistema). Preserva o tipo do valor (hoje `REG_SZ`) e avisa o Windows da mudança.
- `07-composer.ps1`: move `C:\composer` para `bin\composer`, define `COMPOSER_HOME` e move todo o conteúdo de `%APPDATA%\Composer` (inclusive `auth.json`).
- `08-archive-ts.ps1`: move as 6 pastas TS para `C:\workbench\_archive\php-ts\`.
- `README.md` da pasta: ordem de execução e como desfazer cada passo.

**Antes de começar (você):** desinstalar o Node 16 MSI (`winget uninstall --id OpenJS.NodeJS.16 -e`, elevado).

**Ordem:** 01 → 02 → 03 → 04 → 05 (eu, elevado) → 06 → 07 → 04 de novo, num terminal novo → fechar o Laragon → renomear `C:\laragon` e `C:\composer` temporariamente → 04 de novo → devolver o nome do `C:\laragon` (ele continua em uso) → 08.

**Critérios de aceite**
- As 6 versões são NTS e carregam as 18 extensões do perfil sem avisos (`php -m`), com HTTPS funcionando.
- `where php` lista primeiro `C:\workbench\bin\php\current\php.exe`; o PATH do sistema não tem mais `bin\php`.
- `composer diagnose` passa, com `C:\laragon` e `C:\composer` renomeados.
- As outras entradas do PATH (usuário e sistema) estão idênticas ao backup, exceto as removidas de propósito (mortas/duplicadas listadas nos scripts 05 e 06).
- Nada foi apagado; as pastas TS estão em `_archive\php-ts`.

**Pare e pergunte se:** um download não existir, o checksum não bater, houver personalização de php.ini fora do perfil, ou o PATH do sistema tiver outras entradas de PHP.

---

## Fase 2 — Núcleo e CLI

**Objetivo:** `workbench-core` com toda a lógica, testado, e a CLI `wb`.

**Pré-requisitos (você instala antes):** `winget install --id Rustlang.Rustup -e` e Build Tools 2026 com C++ (`winget install --id Microsoft.VisualStudio.BuildTools -e --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"`).

**Tarefas**
- Workspace Cargo: `crates/workbench-core`, `crates/wb` (CLI). Preencher a seção "Comandos" do CLAUDE.md.
- Descoberta de versões (regex aceitando `-nts-` e sufixo de rebuild `8.5.12-1`; confirmação pelo recurso de versão do `php.exe`).
- Junção: ler alvo, trocar atomicamente, recriar se faltar.
- PATH do usuário: ler/gravar preservando o tipo encontrado (`REG_SZ` ou `REG_EXPAND_SZ`) e `%VARS%` não expandidas, backup/restauração, `WM_SETTINGCHANGE`.
- Diagnóstico: PHP no PATH do sistema, junção ausente, VC++ ausente, php.ini fora do perfil.
- Perfil: ler `profile.json` e comparar com o php.ini de cada versão.
- CLI: `wb php list`, `wb php current`, `wb php use <versão>`, `wb doctor`, `wb path backup|restore|ensure`.
  - `wb path ensure` (acrescentado em 12/11) põe `bin\php\current` no início do PATH do usuário quando falta. Sem `--apply`, só simula; com `--apply`, faz backup antes de gravar.
  - Os achados do `doctor` podem trazer uma correção automática (`fix`).

**Critérios de aceite**
- `cargo test` passa, usando registro e pastas falsas.
- `wb php use 8.3` troca a versão, e `php -v` muda num terminal já aberto.
- `wb doctor` aponta corretamente um conflito simulado no PATH do sistema.

---

## Fase 3 — App na bandeja

**Objetivo:** `Workbench.exe` residente na bandeja, trocando versões sem janela.

**Tarefas**
- App Tauri 2 + React 19 + TS + Vite no mesmo repositório, usando `workbench-core`.
- Ícone na bandeja com menu nativo: versões (marcando a ativa), "Abrir Workbench", "Integrar a este PC", "Desconectar deste PC", "Sair".
- Sem janela ao iniciar. "Abrir Workbench" cria a janela; fechar a destrói.
- Plugin `single-instance`; `data_directory` = `C:\workbench\data\webview2`; config em `C:\workbench\data`.
- Build e cópia do executável para `C:\workbench\Workbench.exe`.
- **`wb.exe`** (decidido em 12/11/2026): fica em `C:\workbench\bin\wb\wb.exe`. A pasta `bin\wb` entra no PATH do usuário como 4ª entrada da integração abaixo.
- **Confirmações** (decidido em 12/11/2026): TaskDialog nativa do Windows, sem WebView.
  - O texto mostra o plano.
  - Botões de opção escolhem a versão quando a junção falta.
  - Uma caixa de verificação troca um `COMPOSER_HOME` com outro valor.
- **Segunda cópia:** foca a janela; se não houver janela, a primeira cópia abre a janela.

**Integrar a este PC / Desconectar deste PC** (decidido em 12/11/2026)

O PC "integrado" é aquele em que o ambiente do usuário aponta para o `C:\workbench`. A lógica fica no núcleo, no módulo `integration`, no mesmo padrão do `userpath`: primeiro um plano (só leitura), depois a aplicação com backup. A CLI ganha `wb integrate [--apply]` e `wb disconnect [--apply]`, que só simulam sem `--apply`.

- **Integrar:**
  - **PATH do usuário:** acrescenta no início, nesta ordem, só as entradas que faltam: `C:\workbench\bin\php\current`, `C:\workbench\bin\composer`, `C:\workbench\data\composer\vendor\bin` e `C:\workbench\bin\wb`. Reaproveita `userpath::prepend`. Se o valor `Path` não existir, ele é criado como `REG_EXPAND_SZ`. As entradas que já existem ficam onde estão; o tipo do valor e as `%VARS%` são preservados.
  - **`COMPOSER_HOME`:** grava `C:\workbench\data\composer` no `HKCU\Environment` (`REG_SZ`) se não existir. Se existir com outro valor, o plano mostra o valor atual e só troca com confirmação explícita.
  - **Junção:** se `bin\php\current` faltar, cria (`junction::ensure`) apontando para a versão escolhida na confirmação; o padrão é a mais nova instalada.
  - **Aplicação:**
    - backup de tudo antes, numa pasta `data\backup\<ts>-integrate\` (PATH do usuário e `COMPOSER_HOME`);
    - um único `WM_SETTINGCHANGE` no fim;
    - se não houver nada a fazer, não grava nem cria backup.
- **Desconectar:**
  - Remove do PATH do usuário só essas quatro entradas, comparando normalizado. As demais ficam idênticas e na mesma ordem.
  - Remove `COMPOSER_HOME` só se ele apontar para `C:\workbench\data\composer`.
  - Não toca na junção, nem em nada em `C:\workbench`, nem no `HKLM`.
  - Não devolve valores antigos de antes da fase 1, como `%APPDATA%\Composer\vendor\bin`. Para isso existe `wb path restore`.
  - Faz backup antes (`data\backup\<ts>-disconnect\`) e manda `WM_SETTINGCHANGE`.
- **PATH do sistema:** nenhuma das duas ações mexe nele. Se houver PHP no PATH do sistema, a confirmação mostra o achado do `doctor` e a instrução do script elevado.
- **Menu:** "Integrar" fica habilitado quando falta algum item. "Desconectar" fica habilitado quando há algum item integrado. Os dois pedem confirmação com o plano (o que entra e o que sai) antes de aplicar.
- **`doctor`:**
  - ganha checagens de `bin\composer`, `data\composer\vendor\bin` e `bin\wb` no PATH do usuário e de `COMPOSER_HOME`;
  - essas checagens e a de `current` passam a oferecer a correção `integrate`, que aplica a integração completa;
  - `add-current-to-user-path` continua existindo para a correção pontual;
  - o campo `fix` virou `fixes` (lista, a mais específica primeiro): o achado do `current` oferece `[add-current-to-user-path, integrate]`.

**Critérios de aceite**
- Integrar e Desconectar, com registro e pastas falsos:
  - com PATH vazio, Integrar acrescenta as quatro entradas, cria `COMPOSER_HOME` e a junção;
  - uma segunda execução não muda nada;
  - Desconectar remove só o que a integração pôs, e o resto do PATH fica byte a byte igual ao de antes;
  - um `COMPOSER_HOME` com outro valor não é sobrescrito sem confirmação.
- Neste PC, que já está integrado, `wb integrate` responde que não há nada a fazer.
- Trocar a versão pelo menu funciona e reflete num terminal aberto.
- Com a janela fechada, nenhum `msedgewebview2.exe` do Workbench roda; memória em repouso medida e registrada no README.
- Nada é criado em `%APPDATA%` ou `%LOCALAPPDATA%`.
- Segunda cópia só foca a primeira.

---

## Fase 4 — Janela

**Objetivo:** interface completa do MVP com visual Windows 11.

**Tarefas**
- Barra lateral (PHP ativo; Node, MySQL, Nginx, Sites desabilitados com "em breve"; Diagnóstico; Ajustes).
- Cartões de versão no estilo Configurações do Windows 11: versão, compilador, NTS, ativa/"Usar esta", expansível (extensões vs perfil, caminho, php.ini).
- Ações: abrir pasta, editar php.ini, abrir terminal nessa versão, copiar caminho.
- Tela de diagnóstico com os achados do `doctor` (as mesmas checagens do `wb doctor`):
  - todas as configurações necessárias para o app funcionar, cada uma com estado ok, aviso ou erro;
  - os achados que têm `fixes` ganham um botão para cada correção;
  - o botão mostra antes o que vai mudar (o plano do núcleo) e aplica com backup;
  - exemplo: "`current` fora do PATH do usuário" → "Adicionar ao PATH", que chama `userpath::plan_ensure_current` + `userpath::apply`.
- Mica, cor de destaque do sistema (lida em Rust), tema claro/escuro automático, Segoe UI Variable e Segoe Fluent Icons.
- **Ícone definitivo** (decidido em 16/11/2026):
  - substitui o "W" provisório da fase 3;
  - desenho: uma bancada de trabalho minimalista. A ideia inicial era em tons de madeira (marrom, bege); na escolha, em 16/11, ficou em azul: bancada branca sobre um quadrado azul arredondado, tampo fino e pés em W com travessas;
  - precisa ser legível a 16 px na bandeja, nos temas claro e escuro;
  - fonte em `src-tauri\icons\source.svg`, gerado com `tauri icon`;
  - vou mostrar opções para você escolher antes de gerar.
- **Ajustes → "Iniciar com o Windows"** (decidido em 16/11/2026):
  - opção que liga e desliga o início automático do `Workbench.exe` no login;
  - grava só no usuário: o valor `Workbench` em `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, com `"C:\workbench\Workbench.exe"`. Nunca usa o `HKLM`;
  - a lógica fica no núcleo (módulo `autostart`: ler, ligar e desligar), testada com chave falsa em `HKCU\Software\WorkbenchTest\…`;
  - a CLI ganha `wb autostart [on|off]`, que só simula sem `--apply`;
  - desligado por padrão: o app nunca liga sozinho;
  - se o valor apontar para outro caminho, a tela mostra o caminho atual e só troca com confirmação.

**Critérios de aceite**
- Com `current` fora de um PATH de usuário falso, a tela de diagnóstico mostra o erro, e o botão de correção resolve. Depois de recarregar, o achado some.
- O ícone novo foi aprovado por mim, na bandeja e na barra de tarefas, nos temas claro e escuro.
- "Iniciar com o Windows":
  - ligar e desligar com chave falsa: liga, desliga e não toca em outros valores da chave;
  - neste PC, depois de ligar, o Workbench abre sozinho no próximo login. Depois de desligar, não abre mais.
- Visual aprovado por mim lado a lado com o app Configurações, nos temas claro e escuro, acompanhando a troca de tema ao vivo.
- Tempo de abertura da janela e memória com a janela aberta medidos e registrados.

---

## Fase 5 — Gerenciamento de versões

**Objetivo:** baixar, atualizar, apagar e padronizar versões pelo app.

**Tarefas**
- Lista de versões disponíveis (releases.json + archives), só NTS x64; progresso via eventos do Tauri.
- Download com checksum, extração em pasta temporária e movimentação atômica; php.ini gerado pelo perfil; PECL do perfil.
- Atualizar patch (baixa ao lado e reaplica o perfil; a antiga vai para a Lixeira por padrão, desde 18/11/2026).
- Apagar: nunca a ativa; confirmação com tamanho; envio para a Lixeira.
- Tela de extensões: perfil vs cada versão, "Aplicar perfil", ativar/desativar pontual.

**Decidido em 17/11/2026**
- **Checksum obrigatório:** só é instalável o que tem SHA-256 publicado, no `releases.json` ou no SBOM `<zip>.spdx.json` do archives (hoje, 18 dos 182 zips NTS x64 do archives). Os outros não aparecem na lista (desde 18/11/2026; antes apareciam desabilitados).
- **Lista:** todas as versões de 7.4 a 8.5, inclusive a 8.1. Cada uma aparece como instalada (pronta para uso), baixada (instala sem rede), ou disponível (ação "Baixar e instalar").
- **Sobras** de uma instalação interrompida (pasta em `tmp\staging`, `.part` que não dá para retomar) vão para a Lixeira. O zip com checksum errado fica como `.bad-<data>`.
- **Atualizar patch** (decidido em 18/11/2026): depois de instalar e conferir a versão nova, a anterior vai para a Lixeira por padrão. Uma caixa de verificação (na CLI, `--keep-old`) mantém as duas. A anterior nunca sai enquanto for a ativa: se a junção não passar para a nova, ela fica.
- **Validação com download real** numa raiz falsa em `%TEMP%\workbench-tests\phase5` (`scripts\phase5\fake-root.ps1`), sem mexer no `bin\php` real.

**Critérios de aceite**
- Download termina com checksum conferido e `php -m` igual ao perfil; rede caindo no meio não deixa nada pela metade em `bin\php`.
- Apagar recusa a versão ativa e manda para a Lixeira.
- "Aplicar perfil" mostra o que não pôde ser aplicado e por quê.

---

## Fases seguintes (planejadas em 19/11/2026)

**Meta:** substituir o Laragon por completo. Hoje ele ainda serve:
- 24 sites `.test` no Nginx (porta 80, com HTTPS na 443);
- o MySQL 8.4, com 311 MB de dados em `C:\laragon\data\mysql-8.4`;
- o Mailpit, o ngrok, o Redis 5, o Apache (porta 8080) e um Python 3.13.

O Node já está no `C:\workbench`, pelo nvm-windows: v16.20.2 e v24.16.0, com o `C:\workbench\nodejs` (symlink) e o `C:\workbench\nvm` no PATH do sistema. O PostgreSQL 17 está instalado à parte, como serviço do Windows.

**Ordem e motivo:**

| Fase | Tema | Por que nesta ordem |
|---|---|---|
| 6 | Identidade, bandeja e perfil editável | Ajustes no que já existe. A organização por grupos vem antes dos módulos novos, para eles já nascerem no lugar certo. |
| 7 | Node.js (Node, npm, pnpm) | Reaproveita quase tudo da fase 5 (catálogo, download, instalação atômica, junção). É a fase de menor risco entre as novas. |
| 8 | Serviços: supervisor, MySQL e Mailpit | Cria o "iniciar/parar" que o Nginx e os sites vão usar. O MySQL precisa migrar os dados do Laragon com cuidado. |
| 9 | Web: Nginx, PHP-CGI, sites e HTTPS | É o maior passo. No fim dela, o Laragon pode ser desligado. |
| 10 | Domínios e confiança: DNS próprio, `.localhost` e a CA fora do navegador | Incluída em 26/11/2026, com os achados da fase 9 no PC: subdomínios sem curinga, o script elevado a cada site novo, e o PHP e o Node sem confiar na CA. |
| 11 | Limpeza: projetos, caches e temporários | Incluída em 25/11/2026. Usa a lista de projetos (sites) da fase 9. É de baixo risco, sem administrador nem origem nova, e as fases seguintes só acrescentam as limpezas delas. |
| 12 | Bancos: PostgreSQL gerenciado e interface de banco | Incluída em 24/11/2026. O PG 17 de hoje funciona; trazê-lo pede administrador e uma origem nova, e a fase 9 vem antes por desligar o Laragon. |
| 13 | Compartilhar e criar: túnel público e novos projetos | Depende dos sites da fase 9. |
| 14 | Python (e a avaliação de outras linguagens) | Pedido para "depois". Usa o mesmo modelo de versões. |
| 15 | Repositório para colaboradores (privado) | Da proposta de 03/12/2026 (fases 15 a 24, mais abaixo). O CI protege as fases seguintes, a começar pela reorganização da 16. |

**Regras que valem para todas as fases:**
- Cada fase começa com a investigação somente leitura e o plano para sua aprovação (Etapa 1), como nas anteriores.
- As decisões marcadas como **Decidir** são perguntadas na Etapa 1, com a recomendação.
- **Origens novas de download** (regra 5 do `CLAUDE.md`): cada fase lista as que precisa. Elas só entram com a sua aprovação, e a regra 5 é atualizada no mesmo commit.
  - Para o que vem do GitHub: `github.com` e o host para onde os downloads de release redirecionam (`release-assets.githubusercontent.com` / `objects.githubusercontent.com`).
- **Processos sem admin:** serviços rodam como processos filhos do Workbench, não como serviços do Windows. Ficam presos ao `127.0.0.1`, o que evita o aviso do Firewall. No Windows, portas abaixo de 1024 (80, 443) não exigem admin.
- **Testes:** sempre com raiz e chaves falsas. Download real só no fim, com sua confirmação, como na fase 5.
- **Limpeza de fim de fase** (incluída em 24/11/2026): no fim de cada fase, levantar o que ficou sem uso no repositório e o tamanho do `target\`, mostrar a lista com o motivo de cada item, e remover só o que você aprovar (`git rm`, Lixeira ou `cargo clean`), registrando no relatório. As regras estão no `CLAUDE.md` ("Fluxo de trabalho").

---

## Fase 6 — Identidade, bandeja e perfil editável

**Objetivo:** o ícone e as cores novas do projeto; a bandeja e a barra lateral organizadas por grupos; o perfil do PHP editável no painel, aplicado a todas as versões, mas mantendo os ajustes próprios de cada uma.

**Tarefas**
- **Ícone novo** (desenho aprovado em 19/11/2026, fontes em `docs/design/icon/`, ver o README da pasta):
  - O ícone é `workbench-icon.svg`: o redesenho em vetor do logo final feito no GPT. A versão para 16 a 32 px é `workbench-icon-small.svg`. Os dois substituem o `src-tauri\icons\source.svg` da fase 4.
  - O símbolo `workbench-mark.svg` (o W com o gradiente, sem o quadrado) é usado dentro do app nos dois temas, no lugar do `public/icon.png` da barra lateral, e também em "Sobre" e nas telas vazias.
  - Gerado com `npx tauri icon` (só os 6 arquivos do Windows). O `.ico` combina a versão pequena (16 a 32 px) com a normal. Antes do build, `cargo clean --release -p workbench-app`.
  - Conferir a legibilidade a 16 px na bandeja e na barra de tarefas real, nos temas claro e escuro.
- **Cores do projeto:**
  - Paleta tirada do gradiente do ícone (`#0080FF` → `#3B32FC` → `#8A0FFC`), como tokens `--brand-*` em `src/styles/tokens.css`, com variações para os temas claro e escuro e contraste AA no texto sobre a cor.
  - **Decidido em 19/11/2026:** a cor do projeto substitui a cor de destaque do Windows por padrão, e Ajustes ganha "Usar a cor de destaque do Windows" (desligado por padrão, gravado em `data\settings.json`).
  - Rampa a partir de `#3B32FC` (o centro do gradiente): preenchimento `#3B32FC` no claro e `#9F9AFE` no escuro; texto `#2C22FC` no claro e `#BCB9FE` no escuro. Todos com contraste AA.
- **Bandeja:**
  - Clique direito abre a janela. Clique esquerdo abre o menu de acesso rápido. O duplo clique continua abrindo a janela.
    - O Tauri mostra o menu no clique direito por padrão. A investigação confere como inverter: tratar `TrayIconEvent::Click` com o botão direito e abrir o menu nativo pelo esquerdo (`TrackPopupMenu`, se o Tauri não permitir).
    - O padrão do Windows é o contrário (esquerdo abre o app, direito abre o menu); como foi pedido, fica como você disse.
    - **Decidido em 19/11/2026:** sem opção para trocar os botões.
    - **Corrigido em 20/11/2026,** depois do seu teste no app: o pedido era o padrão do Windows. O clique esquerdo abre a janela e o direito abre o menu de acesso rápido.
    - Caminho: `show_menu_on_left_click(false)` (o menu fica no clique direito, padrão do Tauri) e o clique esquerdo tratado em `TrayIconEvent::Click`. A versão de 19/11 (o inverso) usava `with_inner_tray_icon` e fixava o `tauri` em `~2.12`; com a correção, isso saiu.
  - Menu por grupos, com submenus:
    - "Abrir Workbench";
    - **PHP** (versões);
    - **Node** (fase 7);
    - **Serviços** (fase 8: iniciar e parar cada um, e "Iniciar todos");
    - **Sites** (fase 9: abrir no navegador);
    - **Ferramentas** (terminal, pasta do Workbench, Mailpit);
    - Integrar/Desconectar;
    - Sair.
  - Os grupos de módulos que ainda não existem não aparecem.
- **Barra lateral por grupos:**
  - **Linguagens:** PHP, Node, Python;
  - **Serviços:** MySQL, E-mail;
  - **Web:** Sites, Nginx, Compartilhar;
  - **Sistema:** Perfil do PHP, Diagnóstico, Ajustes.
  - Os grupos não ocupam espaço até ter conteúdo; o que ainda não existe aparece como "em breve", como hoje.
- **Perfil editável (tela "Perfil do PHP"):**
  - Extensões: acrescentar ao perfil e tirar dele qualquer extensão disponível (as DLLs das versões instaladas), inclusive as PECL e Zend do perfil. Incluir uma PECL nova (com versão e URL) fica para depois.
  - **Parâmetros mais usados com campos próprios** (decidido em 19/11/2026): memória, tempos, envio de arquivos, erros, fuso horário, sessão, OPcache e outros, com tipo e validação. O resto fica em "Outras configurações", como chave/valor.
  - Configurações: inclusão, remoção e validação simples (chave no formato do php.ini; avisos para valores de caminho).
  - Linhas a manter comentadas (`commentOut`).
  - **Salvar:** diff do `etc\php\profile.json`, backup datado em `data\backup\<ts>-profile\` e gravação.
  - **"Salvar e aplicar a todas":** um plano por versão instalada (diff do php.ini, o que não pode ser aplicado), uma confirmação só, backup datado de cada php.ini (regra 3), e `php -m` em cada uma no fim.
- **Ajustes por versão (camada sobre o perfil):**
  - Arquivo `etc\php\overrides\<pasta-da-versão>.json` com as extensões ligadas ou desligadas e as configurações próprias daquela versão.
  - O gerador de php.ini passa a usar **perfil + ajustes da versão**. Assim, "Aplicar perfil" e "Salvar e aplicar a todas" mantêm o que cada versão tem de próprio, em vez de apagar, como acontece hoje.
  - As chaves da tela Extensões passam a gravar um ajuste da versão, além do php.ini.
  - Cada ajuste pode ser desfeito ("voltar ao perfil") ou levado ao perfil ("usar em todas").
  - **O perfil tem prioridade** (decidido em 19/11/2026): quando uma configuração ou extensão muda no perfil, o valor novo vale para todas as versões, e o ajuste daquele item sai de cada versão (o diálogo mostra antes). Os ajustes de itens que o perfil não mudou continuam valendo, inclusive em "Aplicar perfil".
  - O Diagnóstico compara cada versão com perfil + ajustes. Um ajuste aparece como observação, não como aviso.
  - Migração: as diferenças que existirem hoje entre um php.ini e o perfil são oferecidas como ajustes da versão (com sua confirmação), para não se perderem.
- **CLI:** `wb php profile show|set <chave> <valor>|unset|ext on|off <nome> [--apply]` e `wb php override <versão> …`. Ficam no mesmo padrão de simulação.

**Critérios de aceite**
- Ícone e cores aprovados por você na bandeja, na barra de tarefas e na janela, nos temas claro e escuro.
- Clique esquerdo abre a janela; clique direito abre o menu, agrupado (corrigido em 20/11/2026; antes estava invertido).
- Com raiz falsa e duas versões, cada uma com um ajuste próprio:
  - mudar `memory_limit` no perfil e usar "Salvar e aplicar a todas" atualiza as duas, com backup e sem avisos no `php -m`;
  - a versão com ajuste em outra chave mantém o valor dela; a versão com ajuste no próprio `memory_limit` passa ao valor do perfil (decidido em 19/11/2026).
- Ligar uma extensão numa versão e depois aplicar o perfil não desliga essa extensão.

---

## Fase 7 — Node.js (Node, npm e pnpm)

**Objetivo:** instalar, trocar e remover versões do Node pelo Workbench, com npm e pnpm, sem o nvm-windows.

**Alternativas avaliadas**

| Opção | Prós | Contras |
|---|---|---|
| **Nativo no núcleo** (recomendado) | Mesmo modelo do PHP: catálogo, SHA-256, instalação atômica, junção `bin\node\current` trocada sem admin. Funciona pela bandeja, pela janela e pela CLI. Sem outro programa no meio. | Mais código nosso (pouco, porque reaproveita a fase 5). |
| nvm-windows (atual) | Já funciona; você gosta dos comandos. | Está numa versão "de transição" enquanto o autor escreve o sucessor (Runtime), ainda sem data. Usa symlink, que pede admin ou o Modo Desenvolvedor (por isso os `elevate.*`). Mora no PATH do sistema. Não conversa com a bandeja. |
| fnm (Rust) | Rápido; lê `.nvmrc` e `.node-version`. | Pensado para trocar por terminal (ganchos de shell e um link por sessão). Não combina com a troca global pela bandeja. |
| Volta | Fixa as versões por projeto no `package.json`. | Funciona por shims e por projeto: é outro modelo, que não combina com a troca global pela bandeja. |
| Código do nvm-windows (Go, MIT) | Lógica pronta. | Seria trazer Go para o projeto. As ideias que valem (pastas por versão, `.nvmrc`) se reescrevem em pouco Rust. |

**Tarefas**
- **Catálogo:** `https://nodejs.org/dist/index.json`, com versão, data, LTS e arquivos (`win-x64-zip`).
  - SHA-256 do `SHASUMS256.txt` de cada versão. **Decidir:** conferir também a assinatura GPG do `SHASUMS256.txt.asc`.
  - Na lista, LTS e "Current" separados.
- **Instalação:** `bin\node\node-v<versão>-win-x64`, atômica (staging + rename), como no PHP.
- **Junção:** `bin\node\current`. A troca reescreve o alvo, sem admin.
- **PATH do usuário:** `bin\node\current` entra como item da integração ("Integrar a este PC").
- **npm:**
  - pacotes globais por versão (o padrão do Node no Windows, como no nvm), porque módulos nativos dependem da versão;
  - cache em `data\npm-cache` (`npm config` no `npmrc` global de cada versão).
- **pnpm:**
  - até o Node 24, o `corepack` vem junto; a partir do Node 25, ele não vem mais;
  - **Decidir:**
    - (a) recomendado: o Workbench gerencia o pnpm à parte (binário oficial `pnpm-win-x64.exe` das releases do GitHub, em `bin\pnpm\<versão>`, junção `bin\pnpm\current`, `PNPM_HOME` e a store em `data\pnpm`), independente da versão do Node;
    - (b) `npm i -g pnpm` em cada versão.
  - Hoje há um pnpm avulso em `%LOCALAPPDATA%\pnpm`. Ele sai do PATH, sem apagar nada (regra de não apagar fora do plano: ele fica onde está).
- **Migração do nvm-windows:**
  - reinstalar a v24.16.0 e a v16.20.2 pelo catálogo, com checksum. Você confirma se a v16 ainda é necessária;
  - mover `C:\workbench\nvm` e o symlink `C:\workbench\nodejs` para `_archive\nvm`;
  - script elevado (você roda) que tira `C:\workbench\nvm`, `C:\workbench\nodejs`, `NVM_HOME` e `NVM_SYMLINK` do ambiente do sistema, com backup e `-Undo`.
- **Telas e CLI:**
  - tela Node igual à de PHP (instaladas, disponíveis, fila, atualizar, Lixeira);
  - submenu Node na bandeja;
  - `wb node list|current|use|available|install|update|remove`;
  - `wb pnpm …`, conforme a decisão sobre o pnpm.
- **Projeto:** "Abrir terminal" detecta `.nvmrc`, `.node-version` ou `engines.node` do projeto e abre o terminal com aquela versão (só naquele terminal). Também vira ideia para a fase 9: versão do Node por site.

**Origens novas:** `nodejs.org`; GitHub (pnpm), se escolhido (a).

**Decidido em 20/11/2026** (Etapa 1 da fase 7)
- **GPG:** não. Só o SHA-256 do `SHASUMS256.txt`, por HTTPS do `nodejs.org` (pediria um crate de OpenPGP e as chaves dos releasers, de outra origem). Fica nas ideias.
- **pnpm:** opção (a), gerenciado à parte: `bin\pnpm\<versão>`, junção `bin\pnpm\current`, `PNPM_HOME = data\pnpm`, cache e estado em `data\` (variáveis `pnpm_config_cache_dir` e `pnpm_config_state_dir`). O SHA-256 vem do campo `digest` da API de releases do GitHub (a release não publica arquivo de checksum).
- **Origens aprovadas:** `nodejs.org`, `api.github.com`, `github.com`, `release-assets.githubusercontent.com` e `objects.githubusercontent.com`. A regra 5 do `CLAUDE.md` mudou no mesmo commit.
- **Versões:** 26.13.1 (LTS ativa), 24.22.3 (último patch da 24, no lugar da 24.16.0) e 16.20.2, todas pelo catálogo. A junção começa na 24.
- **npm:** globais por versão (o `prefix` padrão do zip é a pasta da versão) e `cache=data\npm-cache` no npmrc global do prefixo, `<versão>\etc\npmrc` (o embutido se perde num `npm i -g npm`).
- **Migração:** `wb node migrate-nvm` tira `NVM_HOME`/`NVM_SYMLINK` do usuário e `%LOCALAPPDATA%\pnpm` do PATH do usuário, e move `nvm` e `nodejs` para `_archive\nvm`. O que é do sistema sai pelo script elevado `scripts\phase7\nvm-system-ADMIN.ps1`, que você roda.

**Critérios de aceite**
- Instalar a LTS mais nova numa raiz falsa, com SHA-256 conferido; `node -v`, `npm -v` e `pnpm -v` funcionam.
- Trocar a versão pela bandeja muda o `node -v` num terminal já aberto (pela junção).
- No PC real: `where.exe node` lista primeiro `C:\workbench\bin\node\current\node.exe`, e o nvm saiu do PATH do sistema (pelo seu script elevado). Nada foi apagado.

---

## Fase 8 — Serviços: supervisor, MySQL e Mailpit

**Objetivo:** iniciar, parar e acompanhar serviços pelo Workbench, começando pelo MySQL (com os dados do Laragon) e pelo Mailpit.

**Tarefas**
- **Supervisor de processos** (núcleo + app):
  - iniciar, parar e reiniciar;
  - estado, PID e portas;
  - log em `data\logs\<serviço>.log`, com rotação;
  - reinício automático se cair (com limite);
  - "Iniciar com o Workbench" por serviço;
  - aviso de porta ocupada, dizendo qual processo a ocupa.
  - Os filhos ficam num Job Object do Windows, então fechar o Workbench (ou ele cair) não deixa processo solto. Sair pela bandeja para tudo, com confirmação.
  - Tela "Serviços" e submenu na bandeja; `wb service list|start|stop|restart|logs`.
- **MySQL 8.4 LTS:**
  - zip oficial `mysql-8.4.x-winx64.zip`;
  - **Decidir o checksum:** a Oracle publica MD5 e assinatura GPG, sem SHA-256. As opções:
    - (a) recomendado: conferir o MD5 publicado e gravar o SHA-256 no manifesto no primeiro download, como no PECL;
    - (b) verificar a assinatura GPG, o que pede uma dependência nova;
    - (c) trocar para o MariaDB, que publica SHA-256. Não recomendo: os dados do Laragon são de MySQL 8.4.
  - Binários em `bin\mysql\mysql-8.4.x-winx64` e dados em `data\mysql\8.4`, separados dos binários. Assim, um patch novo troca os binários e mantém os dados.
  - `etc\mysql\my.ini` gerado: porta 3306, `127.0.0.1`, `datadir`, `log-error`, charset utf8mb4.
  - Instalação nova: `--initialize-insecure` e senha do root definida pela tela.
  - **Migração do Laragon:**
    - com o MySQL do Laragon parado, **copiar** (não mover) `C:\laragon\data\mysql-8.4` para `data\mysql\8.4`;
    - subir o MySQL do Workbench e conferir os bancos e a contagem de tabelas;
    - a senha do root continua a mesma de hoje;
    - o Laragon fica intacto até a fase 9 terminar.
  - Backup: `mysqldump` de todos os bancos em `data\backup\mysql\<ts>\`, por botão e (opcional) agendado.
  - `wb mysql …` (status, shell, backup).
- **Mailpit** (caixa de e-mails local, substitui o MailHog):
  - Por quê: o MailHog não tem release desde 2020 e não é mais mantido. O Mailpit é o sucessor (MIT, binário único para Windows, ativo, interface web e API) e é o que o Laragon já usa (1.22.3).
  - Binário das releases do GitHub (`axllent/mailpit`), com o arquivo de checksums da release, em `bin\mailpit\<versão>`.
  - SMTP em `127.0.0.1:1025` e interface em `127.0.0.1:8025`. Mensagens em `data\mailpit`.
  - **Perfil do PHP:** no Windows o `sendmail_path` é ignorado; o PHP usa `SMTP` e `smtp_port`. O perfil ganha `SMTP = 127.0.0.1` e `smtp_port = 1025`, aplicados a todas as versões pelo fluxo da fase 6.
  - "Abrir caixa de e-mails" na janela e na bandeja, e contador de e-mails novos na tela.
- **Redis:** o Laragon tem uma porta antiga e não oficial (5.0.14). **Decidir:**
  - Memurai Developer (porta oficial parceira da Redis, gratuita para desenvolvimento, mas é um instalador/serviço);
  - Garnet, da Microsoft (MIT, compatível com o protocolo, mas sem Streams);
  - ou deixar para as ideias.
- **PostgreSQL:** o seu PG 17 (serviço do Windows) só aparece como estado no Painel. Gerenciar fica para a fase 10 (hoje 12: 11 desde 25/11/2026, 12 desde 26/11/2026).

**Origens novas:** `dev.mysql.com` / `cdn.mysql.com`; GitHub (Mailpit).

**Decidido em 24/11/2026** (Etapa 1 da fase 8, plano aprovado)
- **Checksum do MySQL:** (a). O MD5 publicado é conferido (pelo CNG do Windows, sem crate novo), e o SHA-256 do primeiro download fica no manifesto e é conferido nos seguintes.
- **Versão:** o patch mais novo da 8.4 (8.4.13.1 em 24/11/2026, com quatro números). A primeira subida atualiza os dados só na cópia.
- **Senha do root:** pedida a cada uso; "Lembrar neste PC" opcional, protegida pelo DPAPI do usuário em `data\secrets\mysql-root.dpapi`. Só no ambiente (`MYSQL_PWD`) ou na entrada do processo filho.
- **Dono dos processos:** só a bandeja. A CLI fala com ela por um named pipe e a abre quando está fechada.
- **Acesso de fora:** só local, `127.0.0.1` e `::1` (o `::1` evita a espera do `localhost`). `mysqlx=OFF`.
- **Redis:** fica para as ideias (nenhum projeto usa Redis como cache, fila ou sessão).
- **Mailpit:** sem arquivo de checksums nas releases; o SHA-256 vem do `digest` do GitHub, como no pnpm. Pastas `bin\mailpit\mailpit-<v>-win-x64`, fora do PATH.
- **Origens:** o GitHub passou a ser liberado por caminho (`pnpm/pnpm`, `axllent/mailpit` e, para a lista de versões do MySQL, as tags do `mysql/mysql-server`); o MySQL vem do CDN oficial, `cdn.mysql.com`, só em `/Downloads/MySQL-8.4/` e `/archives/mysql-8.4/`, com o `.md5` publicado ao lado de cada zip.
- **Corrigido em 24/11/2026,** no primeiro teste com download real: as páginas de `dev.mysql.com` e `downloads.mysql.com` (e o link `/get/`) respondem 403 a clientes automáticos, por isso saíram. O CDN e a API do GitHub aceitam o Workbench com a identidade dele, sem se passar por navegador. Aprovado por você.
- **Perfil do PHP:** `SMTP = 127.0.0.1` e `smtp_port = 1025` em `docs/spec/profile.json` e em `KNOWN_SETTINGS`; no PC, só pelo fluxo da fase 6, com o seu ok.
- **Painel (pedido seu, 24/11/2026):** a tela Serviços virou o "Painel", item isolado no topo da barra lateral e página inicial da janela: serviços do Workbench, serviços do Windows (só o estado) e as versões ativas. O grupo Serviços ficou com MySQL e E-mail. O Nginx entra no Painel na fase 9.
- **PostgreSQL e interface de banco:** ficam para a fase 10, nova (decidido em 24/11/2026; as fases seguintes passaram uma posição para a frente). Desde 25/11/2026 é a fase 11, depois da Limpeza, e desde 26/11/2026 a 12, depois de Domínios.

**Critérios de aceite**
- Com o Laragon parado, o MySQL do Workbench sobe com os dados copiados, e os bancos e tabelas conferem com os de antes.
- Um `mail()` de PHP aparece no Mailpit.
- Matar o processo do Workbench não deixa `mysqld`/`mailpit` rodando (Job Object), e porta ocupada é avisada antes de iniciar.

---

## Fase 9 — Web: Nginx, PHP-CGI, sites e HTTPS

**Objetivo:** servir os projetos com Nginx e PHP por site, com domínio local e HTTPS confiável. No fim da fase, o Laragon pode ser desligado.

**Tarefas**
- **Nginx:**
  - zip oficial do `nginx.org` (versão mainline ou estável; **Decidir**);
  - **Decidir o checksum:** o nginx.org publica só assinatura PGP. Opções: gravar o SHA-256 no primeiro download, ou verificar a assinatura;
  - configuração gerada (`etc\nginx\nginx.conf` + `etc\nginx\sites\*.conf`), `nginx -t` antes de aplicar, recarregar sem derrubar (`nginx -s reload`), logs em `data\logs\nginx`.
- **PHP para o Nginx:**
  - No Windows não existe PHP-FPM. Cada versão de PHP usada por algum site ganha um grupo de `php-cgi.exe` (as builds NTS são as recomendadas para FastCGI);
  - porta própria por versão, alguns processos, reciclados por `PHP_FCGI_MAX_REQUESTS` e reiniciados pelo supervisor da fase 8.
  - Diferente do Laragon: **cada site escolhe a versão do PHP** (o padrão é a ativa).
- **Sites:**
  - Automáticos: cada pasta em `C:\workbench\www` vira `<pasta>.test`, com detecção de `public\` (Laravel e afins).
  - Manuais: qualquer pasta, com domínio, versão do PHP e regras extras.
  - Tela "Sites": lista, abrir no navegador, abrir a pasta, abrir terminal (com as versões do site), logs e "Compartilhar" (fase 13).
- **Domínio local. Decidir:**
  - (a) recomendado, para manter os projetos atuais: **`.test`** pelo `hosts`. Editar o `hosts` exige admin, então o Workbench gera um script elevado que você roda, e ele mantém um bloco próprio (`# BEGIN Workbench … # END Workbench`), com backup. O script só roda quando um site novo entra ou sai;
  - (b) **`.localhost`**, sem admin e sem `hosts`: o Chrome, o Edge e o Firefox resolvem `*.localhost` para `127.0.0.1` sozinhos (RFC 6761), e o curl recente também. Mas outras ferramentas e o próprio Windows podem não resolver;
  - dá para ter os dois: `.localhost` como padrão e `.test` por site.
- **HTTPS local:**
  - CA própria do Workbench (`etc\ssl\ca`) e certificado por site;
  - instalada no repositório "Autoridades de Certificação Raiz Confiáveis" **do usuário**, sem admin (o Windows mostra uma confirmação);
  - Firefox: ligar `security.enterprise_roots.enabled`;
  - **Decidir a geração:**
    - (a) crate `rcgen` (nova dependência; tudo no núcleo, sem programa externo);
    - (b) binário `mkcert` (GitHub, BSD);
    - recomendo (a).
- **Migração do Laragon:**
  - importar os 24 sites, com domínios, `root` e SSL;
  - **Decidir:**
    - (a) os sites apontam para `C:\laragon\www\<projeto>` enquanto você migra aos poucos;
    - (b) os projetos são movidos para `C:\workbench\www` com um script seu (o plano descreve cada movimento; nada é apagado).
  - O certificado do Laragon não é reaproveitado; cada site ganha o seu.
- **Apache:** o Laragon também tem Apache (porta 8080). **Decidir** se algum projeto precisa dele (`.htaccess` sem equivalente no Nginx). A recomendação é não trazer.
- **Desligar o Laragon:**
  - roteiro final, com o Laragon fechado e a pasta renomeada temporariamente, como no teste da fase 1;
  - depois, `C:\laragon` vai para `_archive`, ou fica, conforme você decidir. Nunca é apagado.

**Origens novas:** `nginx.org`; GitHub (`mkcert`), se escolhido.

**Decidido em 25/11/2026** (Etapa 1 da fase 9, plano aprovado)
- **Nginx:** a linha estável (1.30). O `update` fica na linha; `available --all` mostra a mainline.
- **Checksum do Nginx:** o nginx.org publica só a assinatura PGP. O SHA-256 do primeiro download fica no manifesto (como no PECL), e o tamanho é conferido com o da listagem. A assinatura fica como ideia (pede um crate de OpenPGP).
- **Origem:** `nginx.org` só em `/download/` (a listagem e os zips).
- **PHP-CGI:** o `PHP_FCGI_CHILDREN` funciona no Windows desde o PHP 7.1 (o Laragon usa). Um grupo por linha do PHP usada por algum site: um `php-cgi.exe` pai com 4 filhos e reciclagem a cada 500 requisições, na porta `9000 + 10·major + minor`. O perfil do PHP não muda (`cgi.fix_pathinfo` fica no padrão; o `try_files $fastcgi_script_name =404` fecha o problema conhecido).
- **Domínio local:** `.test` pelo `hosts`, por um script elevado que você roda (`scripts\phase9\hosts-ADMIN.ps1`, bloco próprio, backup), que também devolve a permissão padrão do `hosts` quando o Laragon sair (`-RestoreAcl`). `.localhost` fica como apelido opcional por site: o PHP e o Node deste PC não resolvem `*.localhost`.
- **HTTPS:** crate `rcgen` (traz `pem` e `yasna`). CA ECDSA P-256 de 10 anos, limitada por *name constraints* a `.test`, `.localhost` e `localhost`; a chave só no DPAPI (`data\secrets\ssl-ca.key.dpapi`); confiada no Root do **usuário** (o Windows pergunta). Um certificado por site, de 825 dias.
- **Projetos:** durante a fase, `C:\laragon\www` é uma raiz extra dos sites; antes de desligar o Laragon, `scripts\phase9\move-projects.ps1` move cada projeto para `C:\workbench\www` (mesmo disco: rename; o domínio não muda).
- **Apache:** não vem (nenhum `.htaccess` fora do padrão do Laravel).
- **`C:\laragon` no fim:** vai para `_archive\laragon`.
- **Firefox:** não está instalado neste PC. O critério passa a ser Chrome e Edge (decisão sua).
- **O Laragon fica fechado** a partir da troca das portas: ao abrir, ele sobe o Nginx dele (80/443) e regrava o `hosts`; ao parar, manda `SHUTDOWN` para a 3306 e roda `taskkill /f /im mysqld.exe`.

**Critérios de aceite**
- Com o Laragon fechado e renomeado, os 24 sites abrem em HTTPS sem aviso no Chrome e no Edge (decidido em 25/11/2026; antes, Firefox), cada um com a versão do PHP escolhida.
- Os dados do MySQL estão lá, e os e-mails chegam ao Mailpit.
- Trocar a versão do PHP de um site e recarregar não derruba os outros.
- `nginx -t` falhando impede a aplicação e mostra o erro.

---

## Fase 10 — Domínios e confiança: DNS próprio, `.localhost` e a CA fora do navegador

**Objetivo:** qualquer nome `*.test` ou `*.localhost`, inclusive subdomínios, resolve para os sites em todo o PC (navegadores, PHP, Node e Windows) sem editar o `hosts` a cada site novo. E o PHP e o Node confiam na CA do Workbench, para um projeto chamar outro por HTTPS.

**Por que logo depois da fase 9** (incluída em 26/11/2026, pedido seu; Limpeza, Bancos, Compartilhar e Python passaram uma posição para a frente)
- Achados da fase 9 no PC (relatório da fase 9, seção 6, itens 10, 12 e 13):
  - o `hosts` não tem curinga: `tenant.<site>.test` não resolve fora do navegador;
  - cada site novo pede o script elevado do `hosts`;
  - `*.localhost` só resolve no Chrome, no Edge e no `curl.exe`, e não no Windows, no PHP nem no Node;
  - o PHP (cURL/OpenSSL, pelo `etc\ssl\cacert.pem`) e o Node não confiam na CA do Workbench.
- Mexe no uso diário. A Limpeza não depende disso.

**Tarefas**
- **DNS da bandeja:** um respondedor mínimo no processo da bandeja, em `127.0.0.53:53` (UDP e TCP).
  - A porta abre sem administrador (testado em 26/11/2026). O `0.0.0.0:53` é do ICS (`SharedAccess`), e um endereço próprio não conflita.
  - Responde só a `*.test` e `*.localhost`, com `127.0.0.1` e `::1` (A e AAAA). Para o resto, recusa: nunca encaminha consultas.
  - Sem crate nova, a princípio: o formato das mensagens DNS para isso é simples. **Decidir** na Etapa 1, se aparecer uma crate que valha a pena.
  - **Decidir:** responder a qualquer `*.test` (os nomes sem site recebem o 404 do Nginx) ou só aos nomes dos sites; e se o DNS é um serviço do supervisor ou parte fixa da bandeja.
- **Regra do Windows (NRPT):** `.test` e `.localhost` enviados a `127.0.0.53`, criada uma vez por um script elevado que você roda (`scripts\phase10\dns-ADMIN.ps1 [-Apply] [-Undo]`, com simulação e backup).
  - Conferir se o Windows envia consultas `.localhost` ao DNS: a RFC 6761 permite que o resolvedor responda sozinho.
- **Navegadores:** conferir que o Chrome e o Edge respeitam a regra, inclusive com o "DNS seguro" ligado.
- **`hosts`:** com o DNS ativo, o bloco do Workbench deixa de ser necessário. **Decidir:** mantê-lo como reserva (os nomes principais funcionam sem a bandeja) ou tirá-lo.
- **`.localhost` em todos os sites:** `<site>.localhost` e `*.<site>.localhost` no `server_name` e no certificado de cada site (hoje é um apelido opcional por site). O `.test` continua sendo o principal, e cada projeto migra quando você quiser.
- **A CA fora do navegador:**
  - **PHP:** a CA num bloco marcado do `etc\ssl\cacert.pem` (com backup, regravado quando a CA muda) ou num bundle próprio apontado pelo perfil. **Decidir.**
  - **Node:** `NODE_EXTRA_CA_CERTS` no ambiente do usuário (pela integração, com backup), apontando para o certificado da CA.
  - **`curl.exe` do Windows (Schannel):** pede `--ssl-no-revoke`, porque a CA não publica revogação. **Decidir:** documentar ou publicar uma lista de revogação local.
- **Diagnóstico:** o DNS rodando na porta, a regra NRPT presente e apontando para o endereço, uma resolução de teste pelo Windows, e a CA no bundle do PHP e no Node.
- **Tela e CLI:** o estado do DNS na tela Nginx; `wb dns status|test <nome>`; o comando do script elevado copiado pela tela, como o do `hosts`.
- **Testes:** o respondedor numa porta alta, com consultas falsas. A regra NRPT só no PC real, com volta (`-Undo`).

**Origens novas:** nenhuma. **Dependências novas:** nenhuma prevista.

**Decidido em 27/11/2026** (Etapa 1 da fase 10, plano aprovado)
- **Respondedor:** código próprio no núcleo (`dns`), sem crate (o `hickory-proto` é grande demais para o uso; o `simple-dns` deixaria quase todo o código do mesmo jeito).
- **Nomes:** qualquer `*.test` e `*.localhost` (um nome sem site cai no 404 do Nginx); o resto é recusado, nunca encaminhado.
- **Onde roda:** parte fixa da bandeja (`dns.enabled`, ligado por padrão), fora do supervisor.
- **`hosts`:** o bloco fica como reserva dos nomes `.test` principais, sem ser obrigatório.
- **PHP:** um bundle próprio, `etc\ssl\cacert-workbench.pem` (o `cacert.pem` intacto + a CA), apontado pelo perfil; a troca do perfil é uma vez, com o diff e o backup.
- **`curl.exe` do Windows:** documentar `--ssl-revoke-best-effort` (ou `--ssl-no-revoke`), sem lista de revogação.
- **Achados da Etapa 1:** o Windows envia `*.localhost` ao DNS (não responde sozinho); com qualquer regra NRPT, o Chrome e o Edge no "DNS seguro" automático deixam o DoH de lado e usam o resolvedor do Windows (código do Chromium, `dns_client.cc`); no modo seguro com provedor escolhido, a regra não vale para eles.

**Critérios de aceite**
- `tenant.<site>.test` e `<site>.localhost` abrem no Chrome e no Edge, e resolvem no PHP (`gethostbyname`), no Node (`dns.lookup`) e no Windows (`Resolve-DnsName`).
- Um site novo funciona sem rodar script elevado.
- Um projeto chama outro por `https://<site>.test` no PHP (cURL) e no Node (`fetch`), sem desligar a verificação do certificado.
- O `-Undo` do script devolve o estado anterior.

---

## Fase 11 — Limpeza: projetos, caches e temporários

**Objetivo:** uma tela "Limpeza" que mostra quanto espaço os projetos e o próprio Workbench ocupam com o que dá para recriar, e libera esse espaço com segurança. Ela substitui o `scripts\maintenance\clear-dependencies.ps1` (pedido em 25/11/2026, depois de a limpeza manual liberar cerca de 16 GB de dependências e 15 GB de pastas antigas do Node no `AppData`).

**Por que logo depois da Web** (incluída em 25/11/2026 como fase 10; as fases Bancos, Compartilhar e Python passaram uma posição para a frente. Desde 26/11/2026 é a fase 11, depois de Domínios)
- A lista de projetos vem dos sites da fase 9.
- É de baixo risco: não pede administrador, nem origem nova, nem dependência nova. Reaproveita a fila de trabalhos, a Lixeira e as medições do script.
- As fases seguintes só registram as limpezas delas, sem refazer a tela:
  - Bancos: backups e logs do PostgreSQL;
  - Python: `.venv` e os caches do pip e do `uv`.

**O que entra (só no contexto do Workbench)**

1. **Projetos:** as pastas dos sites da fase 9, `C:\workbench\www`, `C:\workbench\apps` e as raízes que você adicionar em Ajustes. O repositório do Workbench fica de fora por padrão.
   - **Dependências** (o que o script já faz):
     - `node_modules`, só com um `package.json` ao lado;
     - `vendor`, só com um `composer.json` ao lado.
     - Cada item mostra o comando que o reinstala: `pnpm install`, `npm ci`, `yarn install` ou `composer install`.
   - **Saídas de build** que o projeto recria: `.next`, `.nuxt`, `.svelte-kit`, `.turbo`, `.angular\cache`, `.parcel-cache`, `coverage`, e `dist` ou `build`.
     - Só quando o git ignora a pasta (`git check-ignore`).
     - Num projeto sem git, só as dependências.
   - **Caches do Laravel:**
     - recriados sozinhos: `storage\framework\cache\data` e `storage\framework\views`;
     - opcionais: `storage\framework\sessions` (desconecta quem está logado) e `storage\logs\*.log`.
   - **Filtro "projetos parados há N dias"** (pela última mudança), para limpar só o que não está em uso.
2. **Caches do Workbench:**
   - **npm:** `data\npm-cache`;
   - **pnpm:**
     - `pnpm store prune` no `data\pnpm`, que tira do store os pacotes que nenhum projeto usa mais;
     - `data\pnpm-cache`;
   - **Composer:** `data\composer\cache`;
   - **downloads** (`data\downloads`):
     - zips de versões que não estão mais instaladas, `.part` abandonados, `.bad-*` e o catálogo em cache;
     - o `manifest.json` fica, porque guarda os hashes para a próxima instalação conferir;
   - **cache do WebView2** (`data\webview2`: `Cache`, `Code Cache`, `GPUCache`), só com a janela fechada.
3. **Temporários e logs:**
   - `tmp\`: sessões do PHP vencidas, sobras de `tmp\staging` e o `tmp\mysql`;
   - o log de erros do PHP;
   - os logs já rotacionados em `data\logs` (e os do Nginx, da fase 9).
4. **Backups e versões:**
   - **Retenção de `data\backup`:** os backups do PATH, dos `php.ini`, do "aplicar a todas", e os backups e inventários do MySQL.
     - Fica sempre o mais recente de cada tipo, mais os que forem mais novos que N dias (**Decidir** N).
   - **Versões instaladas sem uso:** PHP, Node, pnpm, MySQL e Mailpit que não estão ativos nem são usados por algum site.
     - Aparecem só como sugestão, com o botão "Remover" que já existe (Lixeira).
   - **`_archive`:** só o tamanho e "Abrir pasta". O app nunca apaga nada ali.

**Fora do escopo:** o que não é do Workbench nem dos projetos:
- o `AppData` de outros programas, o `%TEMP%` do Windows e a Lixeira;
- o Docker e o `C:\laragon` (até ir para o `_archive`, na fase 9);
- os dados do MySQL (`data\mysql`), o `data\mailpit`, o `data\secrets`, o `etc\` e o `bin\` (o `bin\` só pelas remoções de versão que já existem).

**Regras de segurança** (as do script, que passam para o núcleo, com testes)
- Nunca segue junções nem symlinks, nem para medir nem para apagar. O pnpm usa junções para pastas de fora, e uma pasta de fora precisa ficar intacta.
- Uma junção quebrada não interrompe a limpeza: o link é removido, nunca o destino. Foi o erro de 25/11/2026 no `.next\node_modules`.
- Nada versionado no git é removido.
- Dependências só saem quando há lockfile, salvo se você marcar o item. Sem lockfile, a reinstalação traria outras versões.
- Tudo começa por uma **análise sem efeito**:
  - a lista por categoria e por projeto, com o tamanho, o motivo e o que acontece depois;
  - você marca o que sai, e o app confirma o total antes.
- Um arquivo em uso (servidor de desenvolvimento, editor) não para a limpeza: aquele item fica, com o motivo, e os outros seguem.
- **Espaço liberado:**
  - medido pela diferença de espaço livre no disco;
  - a estimativa conta só os arquivos sem outros hard links (o `nNumberOfLinks`), porque um `node_modules` ligado ao store do pnpm libera pouco;
  - a tela mostra "estimado" e, depois, "liberado".

**Decidir na Etapa 1**
- **Como remover:**
  - (a) tudo para a Lixeira: dá para desfazer, mas é lento com centenas de milhares de arquivos, e a Lixeira do Windows tem limite de tamanho (conferir o que o crate `trash` faz quando o item não cabe);
  - (b) **recomendado:** remoção definitiva para o que o gerenciador de pacotes ou o build recria (dependências, saídas de build, caches), com a confirmação dizendo isso; Lixeira para logs, sessões, backups e versões.
- **Lembrete:** um aviso no Painel quando o que dá para liberar passar de X GB, a partir da última análise, sem limpar nada sozinho. A outra opção é deixar isso para as ideias.
- **Agrupamento na tela:** por categoria ou por projeto (as duas visões, com uma como padrão).

**Tarefas**
- **Núcleo:**
  - módulo `cleanup`, com uma fonte por categoria (análise → itens com caminho, tamanho, tamanho estimado a liberar, motivo, como remover e o comando de reinstalação; e aplicação);
  - as fases seguintes acrescentam fontes;
  - as medições e as remoções do script passam para Rust (sem seguir links, caminhos longos com `\\?\`);
  - o `pnpm store prune`, o `npm cache clean` e o `composer clear-cache` rodam pelo `exec`, com o ambiente do Workbench.
- **App:**
  - tela "Limpeza", no grupo de baixo da barra lateral, junto de Diagnóstico;
  - a análise e a limpeza rodam na fila (`jobs.rs`), com progresso e cancelamento;
  - um resumo no fim: o que saiu, o que ficou e por quê, o espaço liberado e os comandos de reinstalação, com "Abrir terminal" no projeto;
  - um cartão "Espaço" no Painel, com o resultado da última análise.
- **CLI:** tudo simulado sem `--apply`:
  - `wb clean scan [--category <c>]… [--json]`;
  - `wb clean run [--category <c>]… [--project <pasta>]… [--idle-days N] [--include-without-lock] [--apply]`.
- **Ajustes:** raízes e exclusões de projetos, dias de retenção dos backups e o lembrete (se decidido), em `data\settings.json`.
- **No fim:** o `scripts\maintenance\clear-dependencies.ps1` sai na limpeza de fim de fase (com o seu ok), e o `CLAUDE.md` passa a citar o `wb clean`.

**Origens novas:** nenhuma. **Dependências novas:** nenhuma prevista.

**Decidido em 28/11/2026** (Etapa 1, com o plano aprovado)
- **Como remover:** definitivo para o que é recriado (dependências, saídas de build, caches do Laravel, `npm-cache`, `pnpm-cache`, `composer\cache`, zips e catálogo, cache do WebView2, caches do Pint e do Symfony em `tmp`); Lixeira para logs, sessões, backups, `php.ini.bak-*`, sobras de `etc\ssl\sites` e versões. Se a Lixeira não comporta o item, ele fica, com o motivo, e nunca vira definitivo. O crate `trash` 5.4.0 abre o diálogo "Este arquivo é muito grande para a Lixeira. Deseja excluí-lo permanentemente?" e espera (visto no teste em D:); por isso a `RecycleBin` do Workbench compara antes o tamanho com a capacidade do disco.
- **Retenção de `data\backup`:** 30 dias, e ficam sempre o mais novo e o mais antigo de cada tipo (o estado de antes do Workbench). A mesma regra vale para os `php.ini.bak-*` de cada versão.
- **Lembrete:** o cartão "Espaço" do Painel se destaca a partir de 5 GB (ajustável), sem limpar nada sozinho.
- **Agrupamento:** por categoria, com a troca para "por projeto"; dentro das dependências e das saídas de build, uma linha por projeto.
- **Regra 2:** o novo texto está no `CLAUDE.md`.
- **Sobras de `etc\ssl\sites`:** entram como item da Lixeira, desmarcado.
- **Logs do Nginx:** fica a rotação no início do Nginx (fase 9); a Limpeza lista os antigos.
- **Saídas de build extras:** `.expo`, `.cxx` e `.gradle`, sempre só quando o git as ignora.
- **Em uso:** uma pasta é renomeada antes de ser apagada (o rename falha com um arquivo aberto, a pasta atual de um processo ou um vigia); um programa carregado (`.node`) é visto antes pela lista de módulos dos processos.

**Critérios de aceite**
- **Numa raiz falsa** (`%TEMP%`), a análise lista o esperado, com tamanhos, e a limpeza remove só o marcado. Ela tem:
  - projetos pnpm, npm, yarn e Composer;
  - um `vendor` versionado e um sem `composer.json`;
  - um projeto sem lockfile;
  - um `.next` ignorado pelo git e um `dist` versionado;
  - uma junção para uma pasta de fora e uma junção quebrada;
  - um arquivo travado.
- Nessa limpeza:
  - a pasta de fora fica intacta;
  - o arquivo travado aparece como "não removido", com o motivo, e o resto segue;
  - a reinstalação pelo comando mostrado funciona.
- **No PC real, com o seu ok:**
  - o `pnpm store prune` e a limpeza dos caches liberam o que a análise estimou (com margem);
  - os backups mais recentes de cada tipo continuam em `data\backup`.

---

## Fase 12 — Bancos: PostgreSQL gerenciado e interface de banco

**Objetivo:** o PostgreSQL passa a ser um serviço do Workbench, como o MySQL, com uma tela "Bancos" para as tarefas do dia a dia e um cliente de banco moderno, que abre os dois já conectado.

**Por que numa fase própria, depois da fase 9** (decidido em 24/11/2026)
- O PG 17 de hoje funciona e não bloqueia nada. A prioridade é a fase 9, que permite desligar o Laragon.
- Trazer o PG 17 pede coisas que a fase 8 não tem:
  - parar e desativar um serviço do Windows, que exige administrador (regra 4: script que você roda);
  - dados em `C:\Program Files\PostgreSQL\17\data`, com permissões do `NETWORK SERVICE`;
  - uma origem de download nova (os binários zip da EnterpriseDB);
  - a parada limpa própria do PostgreSQL e a senha do `postgres`.
- Colocar isso na fase 8 atrasaria os critérios de aceite dela, que estão quase todos cumpridos.

**PostgreSQL**
- **Binários:** o zip oficial "binaries" da EnterpriseDB, sem instalador e sem serviço (a página de downloads do postgresql.org indica esse zip para quem embute o PostgreSQL em outro programa). Em `bin\postgresql\postgresql-<versão>-windows-x64`, com a junção `current`.
  - **Decidir:** a origem exata (o host da EnterpriseDB) e o checksum (o que ela publica, ou o SHA-256 do primeiro download no manifesto, como o MySQL).
- **Serviço:** `postgres.exe -D data\postgresql\<major>`, filho da bandeja no Job Object, preso ao `127.0.0.1` e ao `::1`, com o log em `data\logs\postgresql.log`. A parada limpa usa o `pg_ctl stop -m fast`, conferido no log ("database system is shut down").
- **Migração do PG 17. Decidir:**
  - (a) recomendado: `pg_dumpall` do serviço atual (com a sua senha, no seu console), `initdb` novo e restauração. Não exige administrador para ler os dados e já permite ir para o PG 18;
  - (b) cópia da pasta de dados com o serviço parado: exige administrador para parar o serviço e ler a pasta, e prende a versão no 17.
  - Em ambos: inventário antes e depois (bancos, tabelas, linhas), como no MySQL.
- **O serviço do Windows:** só depois da conferência, um script elevado (você roda) muda o `postgresql-x64-17` para início manual e o para. Nada é desinstalado; a pasta dele fica como caminho de volta.
- **Senha do `postgres`:** o mesmo modelo do MySQL (pedida a cada uso, "Lembrar neste PC" pelo DPAPI), entregue só pelo ambiente (`PGPASSWORD`) ou pela entrada.
- PATH: `bin\postgresql\current\bin` (`psql`, `pg_dump`) na integração.
- Limpeza (fase 11): os backups e os logs rotacionados do PostgreSQL entram na retenção.

**Interface de banco: decidido em 24/11/2026, o caminho misto com o Beekeeper Studio** (pesquisa de 24/11/2026, revista no mesmo dia com os projetos que você sugeriu, com os dados do GitHub)

O Workbench é MIT. Copiar código de um projeto AGPL obrigaria a trocar a licença dele; dos projetos AGPL só dá para aproveitar ideias.

| Opção | Licença | Tecnologia e tamanho | Situação em 24/11/2026 | Encaixe no Workbench |
|---|---|---|---|---|
| **Beekeeper Studio** Community | GPL-3.0 (a Ultimate é paga) | Electron; `portable.exe` de 268 MB | 23,9 mil estrelas; 6.3.3 de 19/11; `digest` nas releases | O visual mais amigável e o mais maduro. MySQL e PostgreSQL completos na Community; IA, alguns bancos e o visualizador de JSON ficam na Ultimate. Grava em `%APPDATA%\beekeeper-studio` (a versão portátil, a conferir). |
| **DbGate** Community | GPL-3.0 (corrigido: não é MIT; há uma edição Premium paga) | Electron; zip `win_x64` | 7,4 mil estrelas; 7.3.6 de 12/11; `digest` | Mais recursos na versão gratuita (importação, exportação, diagramas). Também roda como aplicação web. Visual menos polido. |
| **PlatypusDB** | AGPL-3.0 | Rust + Tauri 2 + React, como o Workbench; instalador de 20 MB | Criado em 12/11/2026; 12 estrelas; 0.6.10 de 24/11 | O melhor encaixe técnico: leve, modo portátil com a pasta `data` ao lado do executável. Mas tem duas semanas de vida, só publica instaladores (`.exe`/`.msi`) e se atualiza sozinho. |
| **Tabular** | AGPL-3.0 ou licença comercial | Rust nativo (egui); zip de 40 MB | 38 estrelas; 1.9.0 de 15/11; `digest` | Rápido e com muitos recursos, mas com visual próprio do egui (não parece Windows) e comunidade pequena, de uma empresa só. |
| Dory | Apache-2.0 | Next.js + Electron; 196 a 256 MB | 329 estrelas; ainda beta (0.37.4-beta.1) | Foco em agentes de IA (MCP) e conta de usuário. Não recomendo como cliente do dia a dia agora. |
| Bytebase | MIT no núcleo, partes "enterprise" pagas | Servidor (Go) com PostgreSQL próprio | 14,7 mil estrelas | Governança de mudanças para equipes (revisão, aprovação, auditoria). Não é um cliente de banco local. Descartado. |
| HeidiSQL | GPL-2.0 | Nativo (Delphi) | O que você usa hoje | Continua funcionando; visual antigo. |

**Interface própria no Workbench (avaliada a seu pedido)**
- **É viável:** a pilha é a mesma do PlatypusDB (Tauri, React, Rust), e o Workbench já tem a senha do root (DPAPI), as portas e o cliente do MySQL.
- **O que exigiria** (dependências novas, com a sua aprovação):
  - no Rust, `sqlx` (MySQL e PostgreSQL) ou `mysql_async` + `tokio-postgres`;
  - no front, CodeMirror 6 (editor SQL) e `@tanstack/react-table` + `@tanstack/react-virtual` (grade de resultados).
- **Tamanho:**
  - uma primeira versão (bancos e tabelas, dados paginados, editor SQL com resultados, exportar CSV) é uma fase do tamanho da fase 8;
  - editar linhas, desenhar tabelas e diagramas seriam fases seguintes, e a manutenção não acaba.
- **Web ou janela:** na janela. A versão web pediria um servidor HTTP local que executa SQL, exposto a qualquer página aberta no navegador (DNS rebinding, CSRF). Isso exigiria token e cuidados que a janela não precisa. Só valeria para acessar de outro aparelho, e nada pede isso.

**Decidido (24/11/2026): o caminho misto, com o Beekeeper Studio.**
1. **No Workbench (fase 12), o que só ele sabe fazer:**
   - uma tela "Bancos" com os bancos do MySQL e do PostgreSQL (tamanho e tabelas);
   - criar banco e usuário para um projeto (gerando o `.env`);
   - importar e exportar `.sql`;
   - backups;
   - "Abrir no cliente".
   - Isso usa os clientes que já estão instalados (`mysql`, `psql`), sem dependência nova.
2. **Cliente externo: Beekeeper Studio Community**, instalado como ferramenta (`bin\beekeeper\…`, `digest` do GitHub, `wb beekeeper install|update|remove`). Na Etapa 1:
   - conferir onde a versão portátil grava (o objetivo é `data\beekeeper`);
   - conferir como abrir já conectado sem gravar a senha.
   - Se não der para manter fora do `%APPDATA%`, você decide.
3. **O PlatypusDB fica para reavaliar** na Etapa 1 da fase 12. Se ele amadurecer (versões estáveis e um zip portátil), é o que mais combina com o Workbench.
4. **A interface própria completa fica nas ideias.** A tela "Bancos" do passo 1 já é o começo dela, se um dia quisermos ir além.

**Origens novas:** EnterpriseDB (binários do PostgreSQL); GitHub, só no caminho `beekeeper-studio/beekeeper-studio` (releases).

**Decidido na Etapa 1 (30/11/2026)**
- **Versão:** PostgreSQL 18 (18.7). O 19.0 saiu em 19/11/2026 e fica para quando tiver versões de correção.
- **Migração:** (a), por dump e restauração, com as ferramentas do 18: `pg_dumpall --globals-only` e `pg_dump -Fc` de cada banco, `psql` e `pg_restore --create`, com inventário antes e depois.
- **Conferência do download:** o `.sha256` publicado pela EDB (`get.enterprisedb.com/postgresql/`, versões pela página `www.enterprisedb.com/download-postgresql-binaries`).
- **Autenticação no loopback:** `scram-sha-256`. A senha só chega ao servidor como verificador SCRAM.
- **Tela "Bancos":** bancos com tamanho e tabelas, criar banco e usuário para um projeto (gravar o `.env` com confirmação, diff mascarado e backup), importar e exportar, backups e conferir as conexões dos projetos.
- **Beekeeper Studio: fora da fase** (sua decisão). A interface para gerenciar bancos e tabelas fica para outro momento, sem fase marcada. A origem do GitHub acima não foi aberta. O HeidiSQL fica como está.
- **PostGIS:** os bancos de um projeto com dados geográficos usam PostGIS 3.6.2. O pacote 3.7.0 do `download.osgeo.org` (só `/postgis/windows/pg18/`, `.md5` conferido) entra na versão do PostgreSQL; origem aprovada na mesma data.

**Critérios de aceite** (o do Beekeeper saiu com a decisão acima)
- O PostgreSQL do Workbench sobe com os dados do PG 17 restaurados, e o inventário confere com o de antes; o serviço do Windows fica em início manual e parado.
- Matar o Workbench não deixa `postgres.exe` rodando.
- A tela "Bancos" cria um banco e um usuário para um projeto, no MySQL e no PostgreSQL.

---

## Fase 13 — Compartilhar e criar

**Objetivo:** expor um site local na internet temporariamente (para webhooks, testes no celular, cliente) e criar projetos novos rapidamente.

**Túnel público: alternativas**

| Opção | Licença e conta | Observações |
|---|---|---|
| **Cloudflare Quick Tunnel (`cloudflared`)** (recomendado como padrão) | Apache-2.0; **sem conta** | URL `*.trycloudflare.com` aleatória a cada início; sem garantia de disponibilidade; até 200 requisições simultâneas; sem Server-Sent Events. Opção de exigir PIN por e-mail (`--allowed-mail`). |
| ngrok | Agente proprietário; conta e token | Você já tem conta e token, que estão no Laragon. Comparativos de 2026 dizem que o plano gratuito ficou mais restrito. Fica como segunda opção, com o seu token. |
| zrok (OpenZiti) | Apache-2.0; conta no serviço público ou próprio | Bom se você quiser servidor próprio no futuro. |
| frp | Apache-2.0 | Precisa de um servidor seu. |
| Expose (PHP) | Open source | Pensado para PHP, mas também precisa de servidor ou do serviço pago. |
| localtunnel | MIT | Simples, mas instável. Não recomendo. |

**Tarefas**
- **"Compartilhar" em cada site:**
  - inicia o `cloudflared tunnel --url https://127.0.0.1:443`, com o `Host` do site (`--http-host-header`);
  - mostra e copia a URL pública;
  - encerra junto com o site ou com o Workbench (supervisor da fase 8).
- **ngrok opcional:** usar o seu token (lido do Laragon na migração, com sua confirmação, e guardado em `data\`). É escolhido por site.
- **Novo projeto:**
  - Laravel (`composer create-project`), WordPress (zip oficial do `wordpress.org`, com checksum) ou em branco;
  - cria a pasta em `www`, o site, o banco no MySQL e o `.env`/`wp-config.php` com as credenciais e o SMTP do Mailpit.
- **Banco do projeto:** usa a tela "Bancos" da fase 12 (o banco do usuário `workbench`, com o `.env` gravado com diff e backup). O cliente de banco saiu da fase 12 (decisão de 30/11/2026).

**Origens novas:** GitHub (`cloudflared`); `wordpress.org`; ngrok, se usado.

**Critérios de aceite**
- Um site local abre pela URL pública do Quick Tunnel no celular (fora da rede) e para de responder quando o compartilhamento é encerrado.
- "Novo projeto Laravel" termina com o site abrindo em HTTPS e conectado ao MySQL.

---

## Fase 14 — Python e outras linguagens

**Objetivo:** gerenciar versões do Python como o PHP e o Node, e avaliar outras linguagens.

**Alternativas avaliadas**
- **Builds do `python-build-standalone`** (recomendado): são as mesmas distribuições que o `uv` (Astral) usa, com SHA-256 publicado no GitHub. Ficam em `bin\python\<versão>`, com junção `current`, no mesmo modelo do PHP e do Node.
- **`uv` como motor:** excelente para projetos (venv, dependências). Ele mesmo pode instalar Pythons, mas grava no registro do Windows por padrão e tem pastas próprias. Recomendo trazê-lo como **ferramenta** (`bin\uv`) para os projetos, e não como gerenciador das versões.
- python.org (instalador ou o zip "embeddable"): o embeddable é limitado (sem pip nem venv), e o instalador mexe no sistema. Não recomendo.

**Tarefas**
- Catálogo, instalação atômica, junção `bin\python\current`, `pip`/`venv` funcionando, `PIP_CACHE_DIR` em `data\`.
- Cuidado com o `py.exe` (Python Launcher) e com os aliases da Microsoft Store (`python.exe` em `WindowsApps`): o Diagnóstico mostra conflitos no PATH.
- `uv` opcional como ferramenta.
- Limpeza (fase 11): `.venv` dos projetos (só com `requirements.txt`, `pyproject.toml` ou lockfile ao lado) e os caches do pip e do `uv` em `data\`.
- Tela Python, submenu na bandeja, `wb python …`.
- Avaliação (só relatório): Go, Java (JDK) e Ruby no mesmo modelo, e o que cada um exigiria.

**Origens novas:** GitHub (`python-build-standalone`, `uv`).

**Critérios de aceite**
- Instalar o 3.13 e o 3.12, trocar pela bandeja, e `python -V`, `pip -V` e `python -m venv` funcionam num terminal aberto.
- O Python 3.13 do Laragon deixa de ser necessário.

---

## Fase 15 — Repositório para colaboradores (privado)

**Objetivo:** deixar o repositório pronto para colaboradores que você conhece e convida, sem abri-lo. Também cria a rede de segurança (CI) para a reorganização da fase 16. Nada no comportamento do app muda.

**Decidido (03/12/2026):** o repositório continua privado, com colaboradores convidados por você nas configurações do GitHub; a abertura com a licença MIT fica para a fase 24. Sem plano pago, a proteção da `main` não é imposta pelo GitHub: vale o combinado no `CONTRIBUTING`.

**Tarefas**
- **CI** (GitHub Actions, `windows-latest`), em PR e em push na `main`: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`, `npm ci` + `npm run typecheck`, e o build. Com cache, cancelamento do run anterior do mesmo branch e um tempo medido, para estimar o gasto da cota de minutos do repositório privado.
- **Testes no runner:** levantar o que depende deste PC (registro, Lixeira, certificados, DPAPI, junções, portas, ferramentas instaladas) e acertar para o CI passar, sem enfraquecer os testes. Os `real_*` (`--ignored`) continuam fora do CI.
- **Versão:** SemVer, com uma só fonte (o `Cargo.toml` do workspace, o `package.json` e o `tauri.conf.json` andam juntos) e um jeito de subir a versão nos três de uma vez.
- **Releases** por tag `v*`: `Workbench.exe`, `wb.exe` e `SHA256SUMS`, com as notas tiradas dos Conventional Commits. Num repositório privado, só quem tem acesso as vê.
- **Documentos:**
  - `README.md` em inglês e `README.pt-BR.md`, atualizados (o README de hoje fala só do PHP), com o que é, os requisitos, como compilar, a estrutura e prints. Os prints de agora saem do modo navegador (`npm run dev`, dados de exemplo) e são trocados depois da interface nova (fase 17).
  - `CONTRIBUTING`, com o fluxo (branch, PR, Conventional Commits, CI verde, revisão), os comandos e as regras que valem para todos (as do `CLAUDE.md` que não são só suas).
  - Modelos de issue e de PR, `CODEOWNERS` e Dependabot (Cargo, npm e Actions).
- **O `CLAUDE.md` para mais gente:** separar as regras do projeto (que valem para qualquer colaborador e o agente dele) das suas preferências e decisões pessoais, sem perder nada.
- **O que o repositório expõe:** levantar dados pessoais e segredos no que é versionado e no histórico (caminhos com o seu nome de usuário, e-mails, tokens), para os colaboradores agora e para a abertura na fase 24. Nada é reescrito no histórico sem o seu ok.
- **Configurações do repositório** (só com o seu ok para cada uma): o tipo de merge, apagar o branch depois do merge, o Dependabot. Os convites aos colaboradores são seus.

**Origens novas:** nenhuma para o app. As Actions usadas no CI são dependências: as oficiais (`actions/*`) e o `gh` do runner primeiro; qualquer Action de terceiros só com a sua aprovação, presa por SHA.

**Critérios de aceite**
- Um PR de teste roda o CI e fica verde; uma quebra proposital (por exemplo, a formatação) num branch de teste o deixa vermelho. O branch de teste não é mergeado.
- Uma tag de teste gera uma release (rascunho ou pré-release) com os dois executáveis e o `SHA256SUMS`, e os hashes conferem com os arquivos baixados.
- Os READMEs, o `CONTRIBUTING`, os modelos e o Dependabot estão no repositório, e os links funcionam.
- `cargo test --workspace`, clippy, fmt e o typecheck continuam passando no PC, e o app se comporta como antes.

**Concluída em 03/12/2026** (relatório em `docs/reports/phase-15.md`): CI no GitHub Actions, versão `0.15.0` e a release `v0.15.0`, READMEs e CONTRIBUTING em inglês e português, `CLAUDE.md` para todos e o `CLAUDE.local.md` do mantenedor.

---

## Fase 16 — Estrutura do projeto (reorganização sem mudar comportamento)

**Objetivo:** reorganizar as pastas e dividir os arquivos grandes do núcleo, da CLI, do app e do front, para as fases 17 a 24 mexerem em lugares previsíveis. **Nada no comportamento muda**: os mesmos comandos, as mesmas saídas, os mesmos formatos de arquivo, os mesmos nomes de comandos do Tauri e de eventos. O CI da fase 15 é a rede de segurança: verde do começo ao fim.

**Estado (03/12/2026):** cerca de 87 mil linhas. Núcleo com 51,5 mil (73 arquivos soltos em `crates/workbench-core/src`, só 10 subpastas, quase todas de testes); CLI com 10,6 mil (o `main.rs` tem 2.914 linhas); app com 9 mil (25 arquivos, já separados por área); front com 16,5 mil (29 arquivos em `src/pages`, o `api.ts` com 1.556 linhas e o `mock.ts` com 2.194). Os maiores do núcleo: `doctor.rs` (1.829), `tool.rs` (1.763), `dbtools.rs` (1.734), `download.rs` (1.647).

**Tarefas**
- **Núcleo agrupado por domínio** (proposta a confirmar na investigação): `platform/` (Windows: `winapi`, `winproc`, `junction`, `env`, `userpath`, `pathvar`, `secret`, `autostart`, `vcredist`), `install/` (`download`, `archive`, `staging`, `current`, `catalog`, `github`, `remove`, `version`, `semver`), `tools/` (PHP, Node, pnpm, Python, uv, MySQL, PostgreSQL, Nginx, Mailpit, cloudflared, com o `tool` comum), `php/` (perfil, ajustes, `ini`, `inigen`, extensões), `services/` (supervisor, `ipc`, os serviços), `web/` (sites, `nginxconf`, SSL, DNS, compartilhar), `db/` (`dbtools`, clientes, dados, `scram`, PostGIS), `projects/` (projetos, Novo projeto, WordPress, versão por projeto), `doctor/`, `cleanup/`. Os arquivos grandes divididos por assunto.
- **CLI por comando:** o `main.rs` fica só com o `clap` de cima e o despacho; cada grupo de comandos (`php`, `node`, `service`, `site`, `db`…) num módulo.
- **App:** o que for preciso para acompanhar o núcleo (os comandos do Tauri já estão por área); o `tray.rs` dividido se fizer sentido.
- **Front por funcionalidade:** `src/features/<área>/` com a página, os componentes e as chamadas; o `api.ts` e o `mock.ts` divididos por área; `src/components` para o que é comum. É a base da interface nova (fase 17).
- **Garantias de "nada mudou":** os testes só mudam de lugar (as asserções ficam iguais); a saída do `wb --help` de todos os comandos igual antes e depois; os nomes dos comandos e eventos do Tauri iguais; os prints do modo navegador iguais; `git mv` para manter o histórico dos arquivos (`git log --follow`).
- **O `CLAUDE.md`** com os caminhos novos (os relatórios antigos ficam como estão, com os caminhos da época).
- **Versão `0.16.0`** e a release `v0.16.0` no fim, com o ok do mantenedor.

**Origens novas:** nenhuma. **Dependências novas:** nenhuma.

**Critérios de aceite**
- `cargo test --workspace`, clippy, fmt e o typecheck passam no PC e no CI em cada passo que chega ao GitHub.
- A saída do `wb --help` (e do `--help` de cada subcomando) é idêntica à de antes; a simulação de `wb php apply-profile` nas versões reais continua "Nothing to do".
- Os comandos e eventos do Tauri têm os mesmos nomes, o app abre e as telas mostram o mesmo de antes; os prints do modo navegador são iguais aos da fase 15.
- Nenhum arquivo do núcleo passa de ~800 linhas sem um motivo registrado; nenhum arquivo solto na raiz de `crates/workbench-core/src` além do `lib.rs` (e do que a investigação justificar).
- `git log --follow` acha o histórico dos arquivos movidos.

### Fase 16 — parte 2: as pastas de `C:\workbench` (decisão do mantenedor, 04/12/2026)

**Objetivo:** a reorganização da parte 1 ficou dentro do repositório; a ideia era também reavaliar a raiz do Workbench. A investigação (só leitura) achou a raiz com arquivos soltos (`heidiSQL.config.txt`, `tools\cmder` sem uso, 24 cópias de executáveis soltas em `_archive`), `tmp` com 44 arquivos do PHP soltos (40 `sf_proc_*`, as sessões, os caches do Pint) ao lado do `php_errors.log` e do `workbench-window.log`, e `data` com 17 entradas misturadas (`npm-cache`, `pnpm-cache`, `pnpm-state`, `uv-cache`, `pip-cache`, `python-user` ao lado das pastas das ferramentas). Aprovados os quatro itens: raiz limpa, `tmp` organizado, `data` por ferramenta e `_archive\builds`. Esta parte **muda os caminhos de propósito** (aprovado); o resto segue os princípios da parte 1 (nada apagado, só movido; sem dependência nova; sem admin; `www`, `apps`, `bin` e `etc` como estão; tudo com backup e simulação).

**O layout novo**

| Antes | Depois |
|---|---|
| `data\npm-cache` | `data\npm\cache` |
| `data\pnpm-cache`, `data\pnpm-state` | `data\pnpm\cache`, `data\pnpm\state` (dentro do `PNPM_HOME`, que fica) |
| `data\uv-cache` | `data\uv\cache` |
| `data\pip-cache`, `data\python-user` | `data\python\pip-cache`, `data\python\user` |
| `tmp\` (sessões, uploads, `sys_temp_dir` do PHP) | `tmp\php` |
| `tmp\php_errors.log`, `tmp\workbench-window.log` | `data\logs\` |
| `heidiSQL.config.txt`, `tools\` | `_archive\heidisql\`, `_archive\tools\` |
| `_archive\wb-exe-*`, `_archive\workbench-exe-*` | `_archive\builds\` |

O `PNPM_HOME` (o store guarda o caminho) e o `COMPOSER_HOME` ficam.

**Tarefas**
- `Layout` com os caminhos novos e `Layout::old_locations`; o perfil do repositório com os quatro caminhos novos do PHP (`error_log`, `session.save_path`, `upload_tmp_dir`, `sys_temp_dir`).
- A integração troca no lugar, sem pedir, uma variável que ainda tem o valor antigo do Workbench (`VarState::Obsolete`); o "Desconectar" também a tira.
- **`wb layout migrate [--apply] [--undo <pasta>]`** (`integration::layout_migrate`): renomeia as pastas (recusa a que está em uso e nunca substitui nada), leva os temporários do PHP para `tmp\php`, aponta as variáveis do usuário e o npmrc de cada Node para os lugares novos, troca no perfil só os caminhos que ainda têm o padrão antigo (o que foi mudado à mão fica, com aviso) e grava todos os php.ini com o diff e o backup (regra 3); backup antes em `data\backup\<ts>-layout`, de onde o `--undo` desfaz. Depois, os grupos do PHP reiniciam.
- **Diagnóstico:** o achado `layout-old` oferece a migração como correção (`migrate-layout`), também no app.
- **Limpeza:** os temporários do PHP em `tmp\php` (e ainda em `tmp\`, de antes), o log do PHP em `data\logs`.
- **`scripts\phase16\root-tidy.ps1 [-Apply] [-Undo <moves.json>]`**: a raiz limpa.
- **Regra nova:** as releases do GitHub substituem as cópias de executáveis em `_archive`; a partir daqui não se guardam mais.

**Critérios de aceite**
- Os testes das fases anteriores passam sem mudar as asserções (só caminhos); testes novos da migração (aplicar, desfazer, valor do perfil mantido, conflito recusado) e do achado.
- No PC real, com o ok do mantenedor a cada passo: a simulação e a aplicação do `wb layout migrate` e do `root-tidy.ps1`, conferidas antes e depois (a árvore, o ambiente, os php.ini, o `wb doctor` sem `layout-old`, os sites respondendo).

## Fase 17 — Interface nova e idiomas

**Objetivo:** o visual no estilo PowerToys e Ajustes do Windows 11, a navegação reorganizada, o Painel como dashboard e a interface em pt-BR e inglês, tudo de uma vez, para cada tela ser mexida uma vez só. A CLI continua em inglês, e nada muda fora da interface.

**Estado (04/12/2026, depois da fase 16):**
- **Front:** a estrutura é `src/features/<área>/`, com 20 telas, `api.ts` e `mock.ts` por área.
  - As peças comuns ficam em `src/components/Settings.tsx`: `PageHeader`, `SettingsGroup`, `SettingsCard`, `Expander`, `ExpanderRow` e `InfoBar`.
  - Já existem os tokens do WinUI, a Mica, a fonte Segoe Fluent Icons e a barra lateral por grupos (`NavPane.tsx`).
  - A interface é só pt-BR. São cerca de 40 arquivos do front com texto em português, mais o `src/lib/text.ts` (835 linhas, com os textos do Diagnóstico montados por código).
- **App Rust:** cerca de 170 textos, sobretudo no `dialog.rs`, no `tray.rs` e no `tray/menu.rs`.
- **Núcleo:** as mensagens de erro são em inglês e chegam à interface.

**Tarefas**
- **Navegação:**
  - a árvore nova, com o "Perfil do PHP" como subitem de PHP, ao lado de Extensões;
  - subpáginas com trilha;
  - busca, se a investigação recomendar;
  - os ids de página continuam valendo para a bandeja (`navigate` e a página inicial).
- **Peças comuns padronizadas:**
  - cabeçalho de página com ilustração própria (SVG) e descrição;
  - cartão, expander, barra de aviso, listas, diálogos, estados vazios e de carregamento;
  - todas as telas usando as mesmas peças.
- **Barra lateral** com ícones coloridos por área.
- **Painel como dashboard:**
  - cartões por área: serviços, versões ativas, sites e compartilhados, projetos com pendências, espaço, downloads em andamento;
  - ações rápidas;
  - a ordem dos cartões salva em `data\settings.json`.
- **Idiomas:**
  - pt-BR e inglês no front e na bandeja, nos diálogos e no título da janela;
  - o idioma vem do Windows (`GetUserDefaultUILanguage`), com a troca em Ajustes, guardada em `data\settings.json`;
  - datas, números e tamanhos pelo `Intl`;
  - a biblioteca do front (ou um catálogo próprio) é decidida na investigação.
- **Modo navegador:** a troca de idioma e de tema; os prints de todas as telas nos dois idiomas e nos dois temas.
- **README:** os prints novos (`docs/images`) no `README.md` e no `README.pt-BR.md`.
- **O `CLAUDE.md`:**
  - a seção "Idioma": a UI em pt-BR e inglês;
  - a "Stack", com o que for aprovado;
  - a estrutura e as telas.
- **Versão `0.17.0`** e a release `v0.17.0` no fim, com o ok do mantenedor.

**Origens novas:** nenhuma.

**Dependências novas:** a decidir na investigação, cada uma com a aprovação do mantenedor:
- a biblioteca de i18n do front (por exemplo, `i18next` + `react-i18next`), ou um catálogo próprio;
- no Rust, um crate de catálogo ou um módulo próprio;
- algum componente do Radix, se for preciso.

**Critérios de aceite**
- `cargo test --workspace`, clippy, fmt, o typecheck e o build passam no PC e no CI em cada passo que chega ao GitHub. Os testes das fases anteriores mantêm as asserções.
- Os comandos e eventos do Tauri existentes mantêm os nomes; o `wb --help` e as saídas da CLI são os mesmos de antes (`scripts/phase16/check-unchanged.ps1`).
- Todas as telas usam as peças comuns, e o "Perfil do PHP" fica dentro de PHP. A bandeja abre as mesmas telas de antes.
- **Os idiomas:**
  - nenhum texto visível fica fora dos catálogos, conferido por script, no front e no app Rust;
  - o catálogo pt-BR guarda os textos de antes, com as mudanças de propósito listadas no relatório;
  - a troca de idioma em Ajustes vale para a janela e a bandeja;
  - sem idioma escolhido, vale o do Windows.
- O Painel mostra os cartões por área, e a ordem escolhida sobrevive a fechar e abrir o app.
- Os prints de todas as telas, nos dois idiomas e nos dois temas, foram conferidos, sem texto cortado. Os prints do README foram trocados.
- O app compilado foi aberto (numa raiz falsa ou no PC, com o ok do mantenedor), com a bandeja e o menu conferidos.

---

## Fase 18 — Composer e Git (0.18.0)

**Objetivo:** pôr o Composer e o Git dentro do Workbench, como as outras ferramentas. Aprovada em 08/12/2026, **sem o WP-CLI** (decisão do mantenedor, fica para depois) e com o **Git gerenciado** (versão e configuração), em vez de só a configuração que a proposta de 03/12/2026 recomendava.

**Decisões do mantenedor (08/12/2026):**
- **Git:** o PortableGit do Git for Windows (Bash, `git-lfs`, GCM e OpenSSH) em `bin\git\git-<v>-win-x64`, com a junção `current` e **uma versão só**: o Workbench detecta a atualização, a aplica e manda a anterior para a Lixeira. No PATH do usuário entra `bin\git\current\cmd`, logo depois de `bin\wb` (a única asserção de teste que muda é a lista de `paths_derive_from_root`). O Git do sistema sai da frente por um script elevado que o mantenedor roda (`scripts\phase18\git-system-ADMIN.ps1`, simulação por padrão, `-Apply`, `-Undo`); o programa fica instalado, e o `winget uninstall Git.Git` depende de outro ok.
- **A configuração do sistema do Git:** `etc\git\gitconfig` é do Workbench e sobrevive às atualizações; o `etc\gitconfig` de cada versão ganha um `[include]` para ele. Na migração, os valores de hoje do Git for Windows vêm com o diff antes de gravar (o `http.sslCAInfo` antigo não vem: o padrão é o `schannel`).
- **Composer:** o modelo do `cloudflared` (arquivo solto): `bin\composer\composer-<v>\composer.phar` e a junção `bin\composer\current`. O PATH continua com `bin\composer` (o `path_entry` fica vazio) e os lançadores `composer.bat` e `composer` são fixos, escritos pelo Workbench, e recusam o `self-update` (bloqueado no lançador e detectado pelo Diagnóstico, porque o Composer não tem chave nativa que o desligue).
- **Limpeza:** os `*-old.phar` de `data\composer` (backups do `self-update`) vão para a Lixeira, desmarcados, como item de `leftovers` (muda a regra 2).
- **`%USERPROFILE%`:** o Workbench só escreve em três lugares, sempre pelas telas e comandos do Git, com o diff, o backup datado e o ok de quem usa: o `.gitconfig` global, o arquivo de exclusões global e as chaves novas de `.ssh` (só pelo `ssh-keygen`, sem sobrescrever). Uma chave privada nunca é lida, mostrada, copiada nem registrada.
- **SQLite** continua na fase 21.

**Tarefas**
1. **Origens e regras:** as origens abaixo entram na regra 5 e no `ORIGINS`; a regra do `%USERPROFILE%` e o item dos `*-old.phar` na regra 2; a arquitetura ganha o Git.
2. **Composer:**
   - `tools::composer` (`Tool::Composer`): o catálogo do `getcomposer.org/versions` (estável, LTS 2.2 com a data de fim do suporte, preview só com `--all`; sem `snapshot` nem 1.x), o `min-php` contra os PHPs instalados, o SHA-256 do `.sha256sum`, o `check_build` e os lançadores fixos;
   - o resolvedor `tools::composer::phar(&Layout)` (o `current` e, sem ele, o phar antigo), usado pelo Novo projeto e pela Limpeza, **antes** da migração;
   - a migração (`wb composer migrate [--apply] [--undo <pasta>]` e a correção `migrate-composer`): confere o SHA-256 do phar de hoje, move-o para `composer-<v>`, cria o `current` e guarda os lançadores antigos em `data\backup\<ts>-composer`; sem download e sem apagar;
   - `wb composer list|current|use|available|install|update|remove|info`, o `--composer-version` do `integrate`, os achados `composer-*` e a tela Composer (subpágina de PHP: versões, globais, cache, hosts do `auth.json` sem tokens), o "Composer…" na bandeja e a linha no Painel.
3. **Git como ferramenta:**
   - `tools::git` (`Tool::Git`): o catálogo pelas releases de `git-for-windows/git`, o `PortableGit-<v>-64-bit.7z.exe` conferido pelo `digest` SHA-256 e pela assinatura Authenticode **antes** de rodar, o `post-install.bat`, `git --version` e `git lfs version`;
   - uma versão só (`install` recusa se já há uma; `update` troca o `current` e manda a anterior para a Lixeira);
   - a entrada `bin\git\current\cmd` no PATH, o `etc\git\gitconfig` com o `[include]`, `wb git current|available|install|update|remove`, o `--git-version`, os achados `git-*` e a atualização no Painel, na tela, no Diagnóstico e na bandeja;
   - `scripts\phase18\git-system-ADMIN.ps1`.
4. **Configuração do Git e SSH:**
   - a leitura com escopo (`git config --list --show-origin --show-scope -z`, valores sensíveis mascarados) e a gravação **só no global**: cópia em `tmp\git`, `git config --file`, diff, backup em `data\backup\<ts>-gitconfig`, conferência do hash e troca;
   - identidade, branch padrão, `core.autocrlf`, editor, `pull.rebase`, credenciais (só mostradas), assinatura por SSH e o ignore global;
   - as chaves: listar só os `.pub` (impressão digital por `ssh-keygen -lf <nome>.pub`), gerar `ed25519` num console (recusa um nome existente; a frase-senha só é digitada no `ssh-keygen`), copiar só a pública, adicionar ao agente;
   - `wb git status|config|ignore|ssh`, a tela Git (subitem de Projetos), o "Git…" na bandeja e `scripts\phase18\ssh-agent-ADMIN.ps1` (`-Apply`, `-Undo`, `-StartType`).
5. **Conferência:** `scripts\phase18\fake-root.ps1`, os testes do núcleo e da CLI (nenhum toca o `%USERPROFILE%`: `GIT_CONFIG_GLOBAL`, `GIT_CONFIG_NOSYSTEM`, `HOME` e `XDG_CONFIG_HOME` numa pasta temporária, com uma guarda contra o perfil real) e os prints.
6. **Documentos e versão `0.18.0`**, e a release `v0.18.0` no fim, com o ok do mantenedor.

**Origens novas (regra 5):**
- `getcomposer.org`: `/versions` (consulta) e `/download/<v>/composer.phar` com o `.sha256sum` (baixa; SHA-256 publicado);
- `api.github.com`: `/repos/git-for-windows/git/` (consulta); `github.com`: `/git-for-windows/git/releases/download/`, só o `PortableGit-<v>-64-bit.7z.exe` (baixa; `digest` SHA-256 e Authenticode).

**Dependências novas:** nenhuma.

**Critérios de aceite**
1. **Migração do Composer:** `wb composer migrate --apply` leva o `composer.phar` de hoje para `composer-<v>` sem download, conferido, com os lançadores antigos em backup. Depois, `composer --version` roda com cada PHP instalado, `composer self-update` é recusado e o `--undo` volta ao estado anterior.
2. **Versões do Composer:** `wb composer available` mostra a estável e a LTS com o PHP mínimo e a data; `install`, `use`, `update` e `remove` funcionam numa raiz falsa, e um hash errado é recusado.
3. **Novo projeto e Limpeza** funcionam com o Composer migrado e com o antigo; o `integrate` e o `disconnect` dão o mesmo `COMPOSER_HOME` e as mesmas entradas do Composer.
4. **Git, instalação e atualização:** `wb git install --apply` instala o PortableGit conferido, com `git --version`, `git lfs version` e o GCM por `bin\git\current\cmd`; com uma versão mais velha instalada (raiz falsa), o `update` mantém uma só e manda a anterior para a Lixeira; a versão nova aparece no Painel, na tela, no Diagnóstico e na bandeja.
5. **Configuração do sistema:** os valores do Git for Windows vão para o `etc\git\gitconfig` pelo diff; o `[include]` sobrevive a uma atualização; o `http.sslBackend` é o `schannel` e um `git ls-remote` por HTTPS funciona.
6. **Git do sistema:** o `git-system-ADMIN.ps1` simula por padrão, aplica com `-Apply` e desfaz com `-Undo`; depois dele, o `where git` mostra o do Workbench primeiro e o `git-system-path` some.
7. **Tela Git:** mostra os valores com o escopo; toda gravação mostra o diff, faz o backup datado e só grava com o ok; um valor global retirado volta ao do Workbench.
8. **SSH:** a lista mostra só os dados das públicas; gerar recusa um nome existente e a frase-senha só é digitada no `ssh-keygen`; copiar leva só a pública; nenhum teste, log ou tela mostra uma chave privada; o `ssh-agent-ADMIN.ps1` tem simulação, `-Apply` e `-Undo`.
9. **Diagnóstico:** os achados novos aparecem na raiz falsa nos casos previstos e somem depois da correção.
10. **Nada do que existe muda:** o `check-unchanged.ps1 -Action Compare` só mostra as diferenças esperadas (comandos e `--help` novos, os campos `composer` e `git` no `get_state`, a entrada `bin\git\current\cmd` nas saídas do `integrate`, do `disconnect` e do `path`, os achados novos e as telas novas); a única asserção mudada é a do `paths_derive_from_root`. `fmt`, `clippy -D warnings`, `test`, `typecheck` e `build` passam no PC e no CI.
11. **Prints e textos:** as telas novas e mexidas, nos dois idiomas e nos dois temas, olhadas uma a uma, com o `overflow.txt` e o `contrast.txt` limpos; `texts.mjs check` e `parity` com 0.
12. **Fim de fase:** `docs/reports/phase-18.md`, com a limpeza de fim de fase e o tamanho do `target\`.

## Fase 19 — Gerenciadores de pacotes do Node: Yarn, Bun e Deno (0.19.0)

**Objetivo:** gerenciar o Yarn (todas as versões), o Bun e o Deno no modelo do pnpm, escolher o gerenciador padrão e tirar o Yarn MSI da frente. Aprovada em 08/12/2026.

**O que a varredura achou (08/12/2026):**
- O Yarn 1.22.22 do PC é o MSI (`Program Files (x86)\Yarn\bin\` no PATH do sistema). O `%LOCALAPPDATA%\Yarn` (cache de 511 MB e os globais `create-game` e `depcheck`, com a entrada `AppData\Local\Yarn\bin` no PATH do usuário) fica como está: o `AppData` é intocável.
- O Yarn 1 do PC já falha hoje em `yarn cache dir` e `yarn global dir`: o `.npmrc` do perfil cita uma variável que não existe no ambiente. O Workbench não mexe no `.npmrc`; os testes e a raiz falsa usam um `npm_config_userconfig` e um `HOME` temporários.
- 15 projetos têm `yarn.lock`, todos do Yarn 1; 8 deles têm também `package-lock.json`, e 2 apps declaram `packageManager: yarn@1.22.22`. Nenhum usa a Berry.
- O Corepack vem no Node 16 e no 24, não no 26; nenhuma versão tem os shims do `corepack enable`, e nenhum projeto depende dele.
- Os assets do `yarnpkg/yarn` no GitHub não têm `digest`, e as releases do `yarnpkg/berry` não têm assets: o registry do npm é a única fonte conferível das duas linhas.

**Decisões do mantenedor (08/12/2026):**
- **Yarn:**
  - um `Tool::Yarn` com o 1.x e o 2+, os dois do registry do npm (o pacote `yarn` só para o 1.x, o `@yarnpkg/cli-dist` para o 2+), conferidos pela `integrity` SHA-512 (`Expect::Sha512`, com o `sha2` que já existe), com o SHA-256 do primeiro download no manifesto. As `signatures` e as `attestations` do registry não são conferidas (pediriam um crate de criptografia). As pré-releases não são oferecidas;
  - as versões em `bin\yarn\yarn-<v>` (o pacote, sem a raiz `package\`), rodadas pelo `node` do PATH (o do terminal do projeto) ou pelo `bin\node\current`;
  - os lançadores fixos `bin\yarn\yarn.cmd`, `yarnpkg.cmd` e `yarn` (sh) chamam o `wb yarn exec`, que escolhe a versão: o `yarnPath` de um `.yarnrc.yml`; o `packageManager: yarn@X` (a X instalada, ou a mais nova da mesma major com um aviso, ou um erro com o comando de instalação; nunca baixa sozinho); o `packageManager` de outro gerenciador é recusado; sem nada, o `current`. O projeto nunca é escrito;
  - o cache e os globais por major, só no processo do Yarn (nenhuma `YARN_*` no `HKCU\Environment`): no 1.x, `data\yarn\cache`, `data\yarn\global` e os globais em `data\yarn\bin`; no 2+, `data\yarn\berry` (o `YARN_CACHE_FOLDER` nunca, para não quebrar o zero-install);
  - o `self-update` recusado pelo lançador; o `yarn set version` e o `yarn policies set-version` passam (gravam só no projeto, a pedido de quem usa);
  - o Corepack é ignorado: o Workbench nunca roda `corepack enable`, e os lançadores vêm antes do Node no PATH.
- **Bun e Deno nesta fase, numa parte própria:** os zips oficiais do GitHub com o `digest` SHA-256 (o Bun `-baseline` numa CPU sem AVX2; o `bunx.exe` criado ao lado do `bun.exe`). As variáveis (`BUN_INSTALL`, `DENO_DIR`, `DENO_INSTALL_ROOT`) só com uma versão do Workbench instalada. O `bun upgrade` e o `deno upgrade` são detectados pelo SHA-256 do exe contra o manifesto, não bloqueados. A versão do projeto é só lida.
- **O `yarn.lock` vence o `package-lock.json`:** a ordem passa a ser o `packageManager` do `package.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock(b)`, o Deno (`deno.lock` ou `deno.json(c)` sem lockfile do Node) e, por último, o `package-lock.json`; dois lockfiles viram a pendência `lockfiles-multiple`. Os 8 projetos de hoje com os dois passam a aparecer como Yarn.
- **O gerenciador padrão:** `node.packageManager` no `data\settings.json` (`pnpm`, `npm`, `yarn` ou `bun`). Ausente, é "Automático", igual a hoje: os apps com o pnpm, os kits do Laravel com o npm e o "Rodar" sem lockfile com o npm. Escolhido, vale nos apps, nos kits e no "Rodar" sem lockfile. O Deno fica fora (os criadores e os kits não o suportam).
- **O Yarn MSI:** sai do PATH do sistema por `scripts\phase19\yarn-system-ADMIN.ps1`, que o mantenedor roda, depois de o Yarn do Workbench estar conferido; o `winget uninstall Yarn.Yarn` depende de outro ok.

**Tarefas**
1. **Origens e regras:** as origens abaixo na regra 5 e no `ORIGINS` (com caminhos exatos para os metadados do registry); os caches novos na regra 2.
2. **Yarn:**
   - o `Expect::Sha512` e o `util::base64`;
   - `tools::yarn`: o catálogo, a instalação, o `resolve` e os lançadores;
   - `wb yarn list|current|use|available|install|update|remove`, `wb yarn which [<pasta>]`, o `wb yarn exec` (oculto) e o `--yarn-version` do `integrate`;
   - as entradas `bin\yarn` e `data\yarn\bin` no PATH, antes de `bin\pnpm\current`;
   - os achados `yarn-*` e `node-corepack-shims`;
   - a Limpeza (a categoria `yarn`);
   - `scripts\phase19\yarn-system-ADMIN.ps1 [-Apply] [-Undo <pasta>]`.
3. **O gerenciador padrão e os projetos:**
   - a chave nova e o `wb node manager [auto|pnpm|npm|yarn|bun] [--apply]`;
   - o `--manager` do `wb new` e o `Request.manager` (o `--npm`, o `--pnpm` e o `Request.pnpm` ficam);
   - a detecção pelo `packageManager` e pelos lockfiles, na tela Projetos e na Limpeza;
   - as pendências `lockfiles-multiple`, `yarn-version-missing`, `yarn-missing`, `bun-missing` e `deno-missing`;
   - o "Rodar" (`deno task dev` para o Deno) e o terminal com os lançadores à frente do Node do projeto;
   - o achado `node-manager-missing`.
4. **Bun e Deno:**
   - `tools::bun` e `tools::deno`, `wb bun|deno …`, o `--bun-version` e o `--deno-version`;
   - as entradas `bin\bun\current`, `data\bun\bin`, `bin\deno\current` e `data\deno\bin` e as variáveis;
   - os achados `bun-*` e `deno-*` (com o `*-modified`) e a Limpeza (`bun`, `deno`).
5. **A interface:**
   - as telas Yarn, Bun e Deno (subpáginas de Node: `yarn`, `bun`, `deno`);
   - o "Gerenciador padrão" na tela Node, a escolha no Novo projeto, as pendências nos Projetos e as linhas no Painel;
   - a bandeja (Yarn no submenu Node, como o pnpm; Bun e Deno abrem as telas), os ícones e os textos nos dois idiomas.
6. **Conferência:** `scripts\phase19\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, os testes e os prints.
7. **Documentos e a versão `0.19.0`.** A release `v0.19.0`, com o ok do mantenedor.

**Origens novas (regra 5):**
- `registry.npmjs.org`:
  - `/yarn` e `/@yarnpkg/cli-dist` (consulta dos metadados, caminho exato);
  - `/yarn/-/yarn-<v>.tgz` e `/@yarnpkg/cli-dist/-/cli-dist-<v>.tgz` (baixa; `integrity` SHA-512 e o SHA-256 do primeiro download no manifesto).
- `api.github.com`: `/repos/oven-sh/bun/` e `/repos/denoland/deno/` (consulta).
- `github.com`, para baixar, com o `digest` SHA-256:
  - `/oven-sh/bun/releases/download/`, só o `bun-windows-x64[-baseline].zip`;
  - `/denoland/deno/releases/download/`, só o `deno-x86_64-pc-windows-msvc.zip`.

**Dependências novas:** nenhuma.

**Critérios de aceite**
1. **O Yarn, as versões:** `wb yarn available` mostra a 1.22 e a 4.x mais novas (e a 3.x e a 2.x com `--all`); `install`, `use`, `update` e `remove` funcionam numa raiz falsa, com o 1.x e o 2+ lado a lado; uma `integrity` errada é recusada.
2. **O Yarn por projeto:** num projeto com `yarnPath`, o `yarn` roda o do projeto; com `packageManager: yarn@X` instalada, roda a X; sem ela, a mais nova da major, com o aviso, ou recusa com o comando de instalação; num projeto de outro gerenciador, recusa; sem nada, roda a ativa. O `yarn self-update` é recusado; nenhum arquivo do projeto muda (hash antes e depois); o `wb yarn which` explica a escolha.
3. **O cache e os globais:** o 1.x usa `data\yarn\cache` e `data\yarn\bin`, e o 2+ usa `data\yarn\berry`, sem nenhuma `YARN_*` no `HKCU\Environment`; o zero-install de um projeto Berry continua no `.yarn\cache` dele.
4. **O Yarn do sistema:** o `yarn-system-ADMIN.ps1` simula por padrão, aplica com `-Apply`, desfaz com `-Undo` e recusa sem o Yarn do Workbench; depois dele, o `where yarn` mostra o do Workbench primeiro e o `yarn-system-path` some.
5. **O Bun e o Deno:** `install`, `use`, `update` e `remove` funcionam na raiz falsa; o `bunx` funciona; as variáveis só entram com uma versão instalada e saem no `disconnect`; uma troca do exe (como a de um `upgrade`) aparece como `*-modified`.
6. **O gerenciador padrão:** sem a chave, o Novo projeto e o "Rodar" dão os mesmos comandos de hoje; escolhido o Yarn ou o Bun, um app, um kit do Laravel e um projeto sem lockfile usam o escolhido; um padrão removido volta ao Automático, com o achado.
7. **Os projetos:** os lockfiles do Yarn, do Bun e do Deno aparecem no Projetos, no "Rodar" e na Limpeza; dois lockfiles dão a pendência; os 8 projetos de hoje com `yarn.lock` e `package-lock.json` aparecem como Yarn.
8. **O Diagnóstico:** os achados novos aparecem na raiz falsa nos casos previstos e somem depois da correção.
9. **Nada do que existe muda:** o `check-unchanged.ps1 -Action Compare` só mostra as diferenças esperadas (listadas no relatório); a única asserção mudada é a do `paths_derive_from_root`; `fmt`, `clippy -D warnings`, `test`, `typecheck` e `build` passam no PC e no CI.
10. **Prints e textos:** as telas novas e mexidas, nos dois idiomas e nos dois temas, olhadas uma a uma, com o `overflow.txt` e o `contrast.txt` limpos; `texts.mjs check` e `parity` com 0.
11. **Fim de fase:** `docs/reports/phase-19.md`, com a limpeza de fim de fase e o tamanho do `target\`.

---

## Fase 20 — Java (JDK): o Temurin, o `JAVA_HOME` e o Android SDK apontado (0.20.0)

**Objetivo:** gerenciar o JDK Temurin (as LTS) no modelo do Node, com o `JAVA_HOME` do usuário em `bin\java\current`, tirar o JDK do sistema da frente por um script elevado, apontar o Android SDK (só leitura) e ler a versão do JDK de cada projeto. Aprovada em 09/12/2026.

**O que a varredura achou (09/12/2026):**
- O único JDK é o MSI `EclipseAdoptium.Temurin.17.JDK` 17.0.20.101 (`Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot`), assinado pela Eclipse Foundation. A entrada dele é a 1ª do PATH do sistema (escrita com `\\bin`), e o `JAVA_HOME` do sistema (`REG_SZ`, terminado em `\`) aponta para ele. Não há `JAVA_HOME` do usuário.
- Um `JAVA_HOME` do usuário vence o do sistema, mas o PATH do sistema vem antes do do usuário: depois do `integrate`, o Gradle e o `expo run:android` já usam o JDK do Workbench, e o `java` de um terminal só muda depois do script.
- As sobras do Temurin 11 do Chocolatey já saíram em 03/12 (`data\backup\20261203-132206-dotnet-chocolatey`).
- O Android SDK fica em `C:\Android\Sdk` (`ANDROID_HOME` do sistema; `platform-tools`, `emulator` e `cmdline-tools\latest\bin` no PATH do sistema). O `GRADLE_USER_HOME` (`C:\Android\.gradle`, 4,3 GB) e o `ANDROID_USER_HOME` (`C:\Android\.android`) já são variáveis do usuário, fora do perfil.
- Os 4 apps Expo/RN não declaram o JDK. Dois têm o `android\` do prebuild (ignorado pelo git), com o Gradle 9.4.1 e 9.3.1 no wrapper e o RN 0.88.

**Decisões do mantenedor (09/12/2026):**
- **O JDK:**
  - o Temurin da Adoptium, só o JDK (sem o JRE): as LTS 17, 21 e 25, mais a 8, a 11 e a não LTS mais nova só com `--all`, e nunca as `ea`;
  - só a versão mais nova de cada linha é instalável;
  - a pasta `bin\java\jdk-<maj>.<min>.<sec>[.<patch>]-win-x64`, com o `+build` no manifesto, a junção `current` e nenhuma junção por linha;
  - a conferência pelo `checksum` SHA-256 da API e pela assinatura Authenticode do `java.exe`.
- **O `JAVA_HOME` e o PATH:** `JAVA_HOME = bin\java\current` e `bin\java\current\bin` no PATH do usuário, só com um JDK do Workbench instalado (o `disconnect` remove sempre). Um `JAVA_HOME` do usuário que não é do Workbench só é trocado com `--replace JAVA_HOME`.
- **O Gradle:** o `GRADLE_USER_HOME` e o `ANDROID_USER_HOME` não são tocados; a tela só mostra. O Maven e o Gradle gerenciados ficam fora.
- **O JDK do sistema:** `scripts\phase20\java-system-ADMIN.ps1` tira do PATH do sistema as entradas do Java e o `JAVA_HOME` do sistema (`-KeepJavaHome` o mantém). O mantenedor o roda depois de o JDK do Workbench estar integrado e conferido com um build real de Android. O `winget uninstall EclipseAdoptium.Temurin.17.JDK` vem logo depois, com outro ok: um `winget upgrade` do MSI regravaria as entradas.
- **O Android:** não é gerenciado. O Diagnóstico confere o `ANDROID_HOME`, o `ANDROID_SDK_ROOT`, as pastas do SDK no PATH e o JDK contra o Gradle do wrapper; o `local.properties` só é lido. O JDK contra as cmdline-tools saiu na execução: o `sdkmanager` das cmdline-tools 23 só repassa para a Android CLI do Google, que traz o próprio JRE.
- **Os projetos:** a versão só é lida (`.java-version`, `.sdkmanrc`, `.tool-versions`, a toolchain e o `sourceCompatibility` do Gradle; o `react-native` 0.73 ou mais novo dá o mínimo 17, "inferido"), sem lançador nem troca por projeto.

**Tarefas**
1. **Origens e regras:** as origens abaixo na regra 5 e no `ORIGINS`.
2. **O JDK:**
   - `tools::java` (o catálogo da Adoptium, o `expect`, o `check_build`, o `env_vars`) e o `Tool::Java`;
   - `wb java list|current|use|available|install|update|remove`, `wb java which [<pasta>]` e `wb java env`;
   - o `--java-version` e o `--replace JAVA_HOME` do `integrate`, e a entrada `bin\java\current\bin` no PATH;
   - a recusa de remover uma versão com processos `java.exe` rodando dela.
3. **O Diagnóstico e a Limpeza:**
   - o grupo "Java e Android" (`java-*`, `android-*`) e o `system-path-java`;
   - os downloads e as versões na Limpeza, e o teste do `android\build` dos apps Expo.
4. **O script:** `scripts\phase20\java-system-ADMIN.ps1 [-Apply] [-Undo <pasta>] [-KeepJavaHome]`.
5. **Os projetos:**
   - o `ProjectJava`, o tipo `java` e o chip nos apps Android;
   - as pendências `java-missing`, `java-not-active`, `java-not-understood` e `java-gradle-incompatible`.
6. **A interface:**
   - a tela Java (grupo Linguagens, id `java`), com os expanders "Android SDK" e "Gradle";
   - a bandeja (o submenu Java), o Painel, os Projetos, o ícone e os textos nos dois idiomas.
7. **Conferência:** `scripts\phase20\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, os testes e os prints.
8. **Documentos e a versão `0.20.0`.** A release `v0.20.0`, com o ok do mantenedor.

**Origens novas (regra 5):**
- `api.adoptium.net`: `/v3/info/available_releases` (caminho exato) e `/v3/assets/latest/` (consulta).
- `github.com`: `/adoptium/temurin<N>-binaries/releases/download/` (o zip `OpenJDK<N>U-jdk_x64_windows_hotspot_*.zip`; o `checksum` SHA-256 da API e a assinatura Authenticode), com o redirecionamento para o `githubusercontent.com` que já existe. No `ORIGINS` entra o prefixo `/adoptium/temurin`, com o formato exato conferido no hook.

**Dependências novas:** nenhuma.

**Critérios de aceite**
1. **As versões:** `wb java available` mostra as LTS 17, 21 e 25 (e a 8, a 11 e a não LTS mais nova com `--all`); `install`, `use`, `update` e `remove` funcionam numa raiz falsa com duas linhas; um checksum errado é recusado; uma versão com um `java.exe` rodando não sai.
2. **O `JAVA_HOME`:** depois do `integrate --apply` na raiz falsa, o `JAVA_HOME` do usuário é `bin\java\current`, o `java -version` e o `javac` pela junção funcionam, e um `Hello.java` compila e roda; o `disconnect` tira o `JAVA_HOME` e a entrada; um `JAVA_HOME` de outro só sai com `--replace`; o `GRADLE_USER_HOME` e o `ANDROID_USER_HOME` não mudam.
3. **O JDK do sistema:** o `java-system-ADMIN.ps1` simula por padrão, aplica com `-Apply`, desfaz com `-Undo` e recusa sem o JDK do Workbench integrado. Contra a chave falsa, com a entrada `…\\bin` e o `JAVA_HOME` terminado em `\`, só as entradas do Java saem, com o tipo do valor preservado. No PC, depois dele, o `where java` mostra o do Workbench primeiro e o `system-path-java` some.
4. **Os projetos:** cada marcador de versão é lido na raiz falsa e aparece no Projetos e no `wb java which`; as pendências aparecem nos casos previstos; nenhum arquivo dos projetos muda (hash antes e depois).
5. **O Diagnóstico:** os achados `java-*`, `android-*` e `system-path-java` aparecem na raiz falsa nos casos previstos e somem depois da correção, quando há uma.
6. **O PC real** (cada passo com o ok do mantenedor): o JDK instalado e integrado; um `gradlew assembleDebug` de um app Expo com o JDK do Workbench; o script; o `winget uninstall`.
7. **Nada do que existe muda:** o `check-unchanged.ps1 -Action Compare` só mostra as diferenças esperadas (listadas no relatório); a única asserção mudada é a do `paths_derive_from_root`; `fmt`, `clippy -D warnings`, `test`, `typecheck` e `build` passam no PC e no CI.
8. **Prints e textos:** as telas novas e mexidas, nos dois idiomas e nos dois temas, olhadas uma a uma, com o `overflow.txt` e o `contrast.txt` limpos; `texts.mjs check` e `parity` com 0.
9. **Fim de fase:** `docs/reports/phase-20.md`, com a limpeza de fim de fase e o tamanho do `target\`.

---

## Fase 21 — SQLite nos Bancos: o CLI de 64 bits e os `.sqlite` dos projetos (0.21.0)

**Objetivo:** gerenciar o CLI oficial do SQLite (64 bits) como ferramenta opcional, mostrar e cuidar dos arquivos SQLite dos projetos na tela Bancos, ganhar o `--db sqlite` no Novo projeto (Laravel) e conferir o `pdo_sqlite` no Diagnóstico. Aprovada em 10/12/2026.

**O que a varredura achou (10/12/2026):**
- O `www.sqlite.org` responde e só publica **SHA3-256** (o bloco CSV "Download product data for scripts to read" do `download.html`: versão, caminho, tamanho e hash). O zip atual é o `2026/sqlite-tools-win-x64-3550000.zip` (sem `Accept-Ranges`); as versões anteriores continuam no ar, mas sem hash publicado.
- O único `sqlite3` do PC é o 3.50.6 de **32 bits** do `platform-tools` do Android (PATH do sistema).
- Nenhum `.env` da raiz dos projetos usa `DB_CONNECTION=sqlite`. Há 7 `database\*.sqlite` de Laravel, 1 `prisma\dev.db` e 40 cópias de teste numa pasta oculta de um app.

**Decisões do mantenedor (10/12/2026):**
- **O download:** o catálogo é o bloco CSV; só a versão atual é instalável (uma anterior, só pelo SHA-256 que o manifesto guardou no primeiro download). `Expect::Sha3_256` e o tamanho conferidos; o `sqlite3.exe` tem de ser de 64 bits (o cabeçalho PE e o `-version`). Pasta `bin\sqlite\sqlite-<v>-win-x64`, junção `current`, linhas `3.x`.
- **O PATH:** o app e o `wb` chamam sempre `bin\sqlite\current\sqlite3.exe` pelo caminho completo; a entrada entra no PATH do usuário; sem script elevado (o `platform-tools` tem o `adb`). O Diagnóstico explica que o do Android vem antes num terminal novo.
- **A ferramenta** é opcional (0.20.1), sem variáveis de ambiente.
- **Os arquivos:** do `.env` (`DB_CONNECTION=sqlite`) e uma busca até 3 níveis nos projetos, conferidos pelo cabeçalho; **listar nunca roda o `sqlite3`**. Fora das raízes: só backup e exportar.
- **As ações:** backup por `VACUUM INTO` em `data\backup\sqlite`; importar numa cópia, com `-safe`, `integrity_check` e troca; esvaziar e excluir para a Lixeira, com os `-wal`, `-shm` e `-journal`; um `.sqliterc` nunca é lido (arquivo de início vazio e `HOME` próprio).
- **O Novo projeto:** `--db sqlite` explícito, sem mudar o `--db none`.
- **A CLI:** `wb sqlite …` (o modelo das outras, mais `backup <arquivo>`) e `wb db … sqlite …`; o arquivo é um caminho, `<projeto>` ou `<projeto>:<caminho>`.
- **A tela:** o grupo "SQLite" em Bancos, num arquivo próprio, e a subpágina `sqlite` com as versões.
- **O SQLite não entra no `db::Engine`:** ele tem módulo, comandos e trabalhos próprios.
- **O Excluir projeto** de um projeto SQLite passa a dizer que o arquivo sai junto com a pasta (hoje diz que o banco fica).

**Tarefas**
1. **Origens, regras e dependência:** `www.sqlite.org` na regra 5 e no `ORIGINS`; a exceção da regra 2; a `sha3` no `CLAUDE.md`.
2. **A ferramenta:** `Expect::Sha3_256`, `tools::sqlite` (catálogo, `expect`, `check_build` com o PE de 64 bits), `Tool::Sqlite`, `wb sqlite …`, `--sqlite-version` no `integrate` e a entrada `bin\sqlite\current`.
3. **Os arquivos:** `db::sqlite` (lista pelo cabeçalho, backup, exportar, importar, esvaziar, excluir), `wb db … sqlite`, `wb sqlite backup`.
4. **O Diagnóstico e a Limpeza:** o grupo `sqlite-*`, `php-sqlite-off` e `php-sqlite-dll-missing`; `data\backup\sqlite` na retenção.
5. **O Novo projeto:** `--db sqlite` (Laravel), a recusa sem o `pdo_sqlite`, a opção na tela.
6. **A interface:** o grupo "SQLite" na tela Bancos, a subpágina `sqlite`, a fila, o Painel, o ícone e os textos nos dois idiomas.
7. **Conferência:** o `real_sqlite` (`--ignored`), `scripts\phase21\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, os testes e os prints.
8. **Documentos e a versão `0.21.0`.** A release `v0.21.0`, com o ok do mantenedor.

**Origem nova (regra 5):** `www.sqlite.org` só em `/download.html` (caminho exato) e nos zips `/<aaaa>/sqlite-tools-win-x64-<7 dígitos>.zip` (o formato conferido no hook; o SHA3-256 e o tamanho da página, e o SHA-256 do primeiro download no manifesto).

**Dependências novas:** `sha3` 0.11 (com o `keccak`).

**Critérios de aceite**
1. **As versões:** `wb sqlite available` mostra a versão atual da página; `install`, `use`, `update`, `remove` (até nenhuma) e `delete-package` funcionam numa raiz falsa; um SHA3 ou um tamanho errados são recusados; um `sqlite3.exe` de 32 bits é recusado; uma versão antiga sem SHA-256 no manifesto é recusada; o pacote sai depois da instalação conferida.
2. **A integração:** depois do `integrate --apply` na raiz falsa, `bin\sqlite\current` está no PATH do usuário falso e o `disconnect` o tira; o PATH do sistema e o Android SDK não mudam; o `sqlite-system-shadowed` aparece com um `sqlite3` de 32 bits falso no PATH de sistema falso.
3. **Os arquivos:** na raiz falsa, a lista mostra os do `.env` (relativo e absoluto), os de `database\`, o do Prisma e o do Django; não mostra o da pasta oculta nem o `.db` que não é SQLite; um fora das raízes aparece só com backup e exportar. Listar não muda nenhum arquivo (hash antes e depois, inclusive com um `-wal`).
4. **As ações:** backup, exportar e importar de ida e volta preservam o conteúdo (hash das linhas, com `\n`, não ASCII e BLOB); um import com comandos de ponto, `ATTACH`, `writefile()`, `load_extension()` ou `VACUUM INTO` é recusado e não cria arquivo nem muda o banco; um import que falha no meio deixa o original igual; esvaziar e excluir levam os `-wal`/`-shm`/`-journal` juntos para a Lixeira, com o backup antes por padrão; nada é feito com o arquivo preso; um `.sqliterc` no perfil não muda nenhuma saída.
5. **O Novo projeto:** `wb new laravel x --db sqlite` dá o mesmo projeto do `--db none` e é recusado sem o `pdo_sqlite`; o `--db none` imprime o mesmo que antes; um diário antigo é retomado.
6. **O Diagnóstico e a Limpeza:** `sqlite-*`, `php-sqlite-off` e `php-sqlite-dll-missing` aparecem nos casos previstos e somem depois da correção, quando há uma; os backups do SQLite entram na retenção; nenhum `.sqlite` de projeto é selecionado pela Limpeza.
7. **O PC real** (cada passo com o ok do mantenedor, simulado antes): o SQLite instalado e integrado; a lista dos arquivos conferida; um backup e um exportar de um banco escolhido pelo mantenedor.
8. **Nada do que existe muda:** o `check-unchanged.ps1 -Action Compare` só mostra as diferenças esperadas (listadas no relatório); a única asserção mudada é a do `paths_derive_from_root`; `fmt`, `clippy -D warnings`, `test`, `typecheck` e `build` passam no PC e no CI.
9. **Prints e textos:** as telas novas e mexidas, nos dois idiomas e nos dois temas, olhadas uma a uma, com o `overflow.txt` e o `contrast.txt` limpos; `texts.mjs check` e `parity` com 0.
10. **Fim de fase:** `docs/reports/phase-21.md`, com a limpeza de fim de fase e o tamanho do `target\`.

---

## Fase 22 — Conflitos e versões por projeto (0.22.0)

**Objetivo:** juntar num lugar só o que passa na frente do Workbench ou disputa as portas dele (um grupo no Diagnóstico e um cartão no Painel), completar as versões por projeto (um `.workbench.json` opcional, o `require.php`, o Bun e o Deno) e dar o gancho do terminal (`wb shell hook`, PowerShell), que põe as versões do projeto à frente do PATH **só daquele terminal**. Aprovada em 11/12/2026.

**O que a varredura achou (10/12/2026):**
- Já há códigos do Diagnóstico para todas as portas do Workbench e para o PATH do sistema na frente (PHP, Composer, Node, Git, Yarn e Java). Não há detecção de Docker, IIS, Apache, Chocolatey, Scoop nem do `laragon.exe`.
- Os resolvedores de Node, Python e Java já sobem pelas pastas; não há um resolvedor de PHP por projeto, e nada lê a versão do Bun ou do Deno.
- O PowerShell do PC é o 5.1, sem `LocationChangedAction` (o gancho envolve o `prompt`); a política de execução do usuário é `RemoteSigned`; não há `$PROFILE`; o `pwsh` 7 não está instalado.
- Nos projetos reais não há nenhum `.php-version`, `.bun-version`, `.dvmrc` nem `.workbench.json`: as fontes novas não mudam nenhum resultado que já existe.
- O `wb.exe` leva ~20 ms para responder.

**Decisões do mantenedor (11/12/2026):**
- **Os conflitos:** um grupo novo (`conflict-*`), sem mudar o nome nem o grupo de um código que já existe, e sem variante nova em `ConflictKind`. A varredura é barata (sem rodar o `doctor` inteiro) e as fontes são injetáveis nos testes. Nada é encerrado nem mudado pelo Workbench; um serviço do Windows que atrapalha ganha o `scripts\phase22\windows-service-ADMIN.ps1`, que quem está no PC roda (deixa manual e parado, com `-Undo`; nunca desinstala). O dono de uma porta é classificado (Docker, `http.sys`, Laragon, serviço, outro); o nome do contêiner não é buscado.
- **O cartão "Conflitos":** os avisos e erros, antigos e novos, com a conta das notas; some sem avisos. O "Do Windows (só o estado)" continua e passa a listar também os outros serviços.
- **O `.workbench.json`:** opcional, escrito só por ação explícita, com diff e backup. Num site o PHP vem só do `etc\sites.json`. Nada é baixado porque um projeto pede.
- **Um resolvedor só** (`projects::versions`), usado pela tela, pelos `which`, pelo terminal do app e pelo gancho.
- **O gancho:** o bloco no `CurrentUserCurrentHost` só carrega o `etc\shell\hook.ps1`; o PATH e o `JAVA_HOME` mudam só no processo daquele terminal; em qualquer pasta, as entradas do Workbench sombreadas vão para a frente (o `sqlite3` do Android); o `cmd` e o Git Bash ficam fora.
- **Os perfis do Windows Terminal** ficam para depois (moram no `%LOCALAPPDATA%`).
- **Dependências e origens novas:** nenhuma.

**Tarefas**
1. **Os documentos:** esta seção; no `CLAUDE.md`, a regra 8 (o perfil do PowerShell), a escrita do `.workbench.json` e o item de arquitetura "Versões por projeto e o terminal".
2. **Os conflitos:** `conflicts` com o `ConflictEnv`, o grupo `Check::Conflicts` e os códigos `conflict-*`; a classificação do dono nas dicas de porta; `wb conflicts`; o script ADMIN; `get_conflicts`, o evento `conflicts-changed`, o cartão do Painel e os outros serviços na lista "Do Windows".
3. **As versões por projeto:** `projects::versions`, o `.workbench.json`, o PHP fora dos sites, o Bun e o Deno; `wb project versions|pin` e `wb php|bun|deno which`; a tela Projetos (as etiquetas, "Fixar versões…", as pendências); o terminal do app pelo resolvedor.
4. **O gancho:** `wb shell hook show|install|remove|undo` e `wb shell env`, o `etc\shell\hook.ps1` e a camada de base; os Ajustes > Terminal; o teste num PowerShell filho com `-NoProfile`.
5. **A conferência:** o `check-unchanged.ps1 -Action Capture` na `main` limpa antes de tudo; `scripts\phase22\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`; os testes e os prints.
6. **Os documentos e a versão `0.22.0`.** A release, com o ok do mantenedor.

**Critérios de aceite**
1. **Os conflitos:** na raiz falsa e nos testes, cada `conflict-*` aparece no caso previsto e some quando a causa sai; um dono Docker, `http.sys` ou Laragon de uma porta do Workbench aparece classificado na dica do código que já existe; `wb conflicts --json` e o cartão mostram os mesmos itens; o cartão some sem aviso nem erro; o script ADMIN simula por padrão e o `-Undo` volta o estado; nenhum processo é encerrado e nenhum serviço é mudado pelo Workbench.
2. **As versões:** as tabelas de precedência passam para todas as ferramentas; num site, o PHP é o do `sites.json`; uma versão não instalada dá a pendência e o comando, sem baixar; um `.workbench.json` inválido ou hostil não muda nada e não sai do `bin`; `wb project pin` mostra o diff, grava só com `--apply` e faz o backup quando o arquivo já existia; o terminal do app abre com as mesmas pastas de antes num projeto sem arquivos novos.
3. **O gancho:** num PowerShell filho, entrar num projeto põe as versões dele à frente do PATH e o `JAVA_HOME`, e sair volta tudo; um terminal do app não fica com duplicatas nem perde entradas; o `$LASTEXITCODE` é preservado; com um `sqlite3` falso numa entrada de antes, o do Workbench vem primeiro em qualquer pasta; uma falha do `wb` não muda nada; sem o bloco no perfil nenhum terminal muda; menos de 80 ms por troca de pasta e de 1 ms por prompt; `install`, `remove` e `undo` preservam o resto do arquivo, a codificação e as quebras de linha; com `--root`, o perfil real é recusado.
4. **O PC real** (cada passo com o ok do mantenedor, simulado antes): `wb conflicts` e o cartão conferidos; `wb project versions` em projetos escolhidos; o gancho instalado, testado num terminal novo e, se quiser, removido.
5. **Nada do que existe muda:** o `check-unchanged.ps1 -Action Compare` só mostra as diferenças esperadas (os comandos e eventos novos, os códigos `conflict-*`, os textos novos, a versão); nenhuma asserção das fases anteriores muda além de um texto ou de uma lista de caminhos; `fmt`, `clippy -D warnings`, `test`, `typecheck` e `build` passam no PC e no CI.
6. **Prints e textos:** o Painel, o Diagnóstico, a tela Projetos (com o diálogo) e os Ajustes > Terminal, nos dois idiomas e nos dois temas, olhados um a um, com o `overflow.txt` e o `contrast.txt` limpos; `texts.mjs check` e `parity` com 0.
7. **Fim de fase:** `docs/reports/phase-22.md`, com a limpeza de fim de fase (o tamanho do `target\` e os branches).

---

## Fase 23 — Raiz portátil, primeira execução, importar e exportar (0.23.0)

> **As decisões abaixo foram tomadas pelo mantenedor em 11/12/2026** e não se reabrem na Etapa 1, a não ser que um fato as contradiga. A Etapa 1 confere os achados, resolve o que está marcado como aberto e traz o plano de execução, com as tarefas e os critérios de aceite revisados, para a aprovação.

**Objetivo:** o Workbench funcionar num PC que nunca o teve e numa pasta que não seja `C:\workbench`:
- a raiz é a pasta do `Workbench.exe`;
- numa raiz vazia, um assistente oferece **"Começar do zero"** (escolher a stack) ou **"Importar configurações"**;
- as configurações saem num arquivo, sem senhas nem dados, e entram em outro PC;
- uma raiz movida ou copiada é reconhecida, e a integração é refeita.

**O que a varredura achou (11/12/2026, só leitura):**
- **A raiz é fixa.** Sem `--root`, o app e o `wb` usam sempre `layout::DEFAULT_ROOT` (`C:\workbench`), onde quer que o `.exe` esteja. O front também a tem escrita: `NavPane.tsx`, `NewProjectPage.tsx` e o `appsEmpty` do `projects.json`, nos dois idiomas.
- **"É a raiz real?" é uma comparação com `C:\workbench`**, em 13 arquivos:
  - no núcleo, `doctor/conflicts.rs`, `doctor/services.rs`, `doctor/web/domains.rs`, `tools/pep514.rs`, `git/mod.rs`, `integration/java_env.rs`, `shell/profile.rs` e `shell/script.rs`;
  - na CLI, `cmd/dns.rs`; no app, `dns.rs`, `state.rs`, `services.rs` e `web.rs`.
  - É essa comparação que hoje impede um teste de chegar ao `.gitconfig`, ao `.ssh`, ao perfil do PowerShell, à PEP 514 e ao `hosts` reais. Com a raiz portátil, uma instalação de verdade em `D:\workbench` seria tratada como teste.
  - O `HKCU\Environment` não tem essa proteção: o `--root` sem `--user-env-key` já usa a chave real.
- **Uma raiz vazia não se monta sozinha.** Com o `wb` 0.22.0 numa pasta vazia, o `wb doctor` deu `no-builds`, `junction-missing` e `profile-missing` (e `user-path-unreadable`, porque a chave de teste usada não existia).
  - O `docs/spec/profile.json` só está embutido nos testes (`testing/mod.rs`). Sem o `etc\php\profile.json`, o `php::install` para no `profile::load`.
  - Nada no código baixa o `cacert.pem`: sem ele, a instalação do PHP só deixa o aviso `CacertMissing`. A origem `curl.se` já está na regra 5, e ela publica o SHA-256 (`/ca/cacert.pem.sha256`).
- **Os scripts elevados só existem no repositório.** O Diagnóstico e a tela de Domínios os citam por `scripts\…`, e o `dns/status.rs` e o `web.rs` do app montam `<raiz>\apps\workbench\scripts\…`. Quem baixa só a release não os tem. Os das fases 7 a 22 aceitam `-Root`; o `scripts\phase1\05-system-path-ADMIN.ps1`, que o Diagnóstico indica para um PHP do sistema na frente, não: tem a raiz e as pastas deste PC escritas no código e não serve a outro.
- **A release traz o `Workbench.exe`, o `wb.exe` e o `SHA256SUMS` soltos.** Só com o `Workbench.exe` faltam o `bin\wb\wb.exe` (no PATH, nos lançadores do Yarn e no gancho do terminal) e os scripts.
- **O que guarda o caminho absoluto da raiz** (e quebra quando ela muda de lugar):
  - as junções (`current` e as linhas do Python);
  - `etc\mysql\my.ini`, os `php.ini`, o `root` do `profile.json` (hoje só texto: nada o lê), as raízes do `etc\sites.json`, os arquivos do `etc\nginx` (27 neste PC) e o `etc\shell\hook.ps1`;
  - o `etc\npmrc` de cada Node, o `[include]` do `etc\gitconfig` de cada Git, os `pip*.exe` e as ferramentas do uv em `data\uv\tools` e `data\uv\bin` (o caminho fica dentro do executável);
  - no usuário, o PATH e as variáveis do `HKCU\Environment`, a PEP 514, o valor do `Run` e o bloco do perfil do PowerShell;
  - nos projetos, o `pyvenv.cfg` dos venvs.
  - Não guardam: os `data\settings.json` sem pastas extras, os lançadores do Composer e do Yarn (relativos) e o `postgresql.conf`.
- **O que não sai do PC:** os segredos do DPAPI (as senhas do MySQL, do PostgreSQL e do usuário `workbench`, e a chave da CA), a confiança da CA no Root do usuário, a regra NRPT e o bloco do `hosts`. Uma CA de outro PC já é reconhecida (`CaState::Foreign`, o achado `ssl-ca-foreign`, `wb ssl init --replace`).
- **Uma instância só por usuário** (`tauri-plugin-single-instance`, pelo identificador `local.workbench`), qualquer que seja a raiz.
- **As quatro que não são opcionais** (0.20.1): Nginx, MySQL e PostgreSQL pelo `Tool::optional`; o PHP não é um `Tool`, e tem o seu próprio caminho de remoção.

**Decisões do mantenedor (11/12/2026):**
1. **A raiz:**
   - *A ordem:* `--root`; senão, a raiz que contém o executável (o `Workbench.exe` na raiz, o `wb.exe` em `bin\wb`); senão, o assistente, que pergunta se abre a raiz de `C:\workbench`, quando ela existe, ou cria outra. Um executável em `target\` e um `wb.exe` solto continuam usando `C:\workbench`.
   - *O que é uma raiz:* uma pasta com o `etc\php\profile.json` ou o `data\settings.json`.
   - *O modo de teste é explícito:* passa a vir do `--root` e das chaves falsas, e não de "a raiz é diferente de `C:\workbench`". Um só lugar decide, e os 13 arquivos perguntam a ele. No modo de teste, o `--root` sem as chaves falsas é recusado para escrever no registro. O gancho do terminal, que hoje passa `--root` numa raiz diferente de `C:\workbench`, deixa de passar: o `wb.exe` acha a raiz dele.
2. **Onde a raiz pode ficar:** em qualquer pasta de um disco local NTFS, com o caminho só em ASCII; o `C:\workbench` é o padrão recomendado pelo assistente, que explica as regras. Substitui a decisão "Local" de 28/10/2026.
   - *Testado em 11/12/2026* com cópias dos programas instalados: com espaço, PHP, Nginx, MySQL, PostgreSQL, Python e as junções funcionam; com acento ou ideogramas, PHP (extensões), Nginx, MySQL e PostgreSQL falham.
   - *Recusados, com a explicação:* um caminho com caracteres fora do ASCII (como uma pasta do usuário com acento), disco removível ou de rede, um sistema de arquivos sem junções, a raiz de um disco, `Windows`, `Program Files`, uma pasta do OneDrive e uma pasta que já tem outras coisas.
   - *Em aberto:* o tamanho máximo do caminho, que a Etapa 1 mede.
3. **Uma raiz integrada por usuário do Windows:** o PATH, a PEP 514, o `Run`, o perfil do PowerShell e as portas 53, 80 e 443 são um só. Uma segunda raiz abre, diz qual é a integrada e só troca com o ok.
4. **A estrutura que falta é criada:** as pastas, o `profile.json`, o `cacert.pem`, os ajustes e os certificados (sempre gerados no próprio PC, nunca copiados).
5. **O assistente** (na janela, numa raiz vazia; a bandeja só oferece abri-lo), com "Começar do zero" ou "Importar configurações":
   - *A stack:* o que for detectado no PC tem prioridade e vem marcado, na mesma linha de versão quando o catálogo a tem. Só quando nada é detectado vale a sugestão: PHP, Composer, Node, pnpm, Nginx, MySQL e Mailpit.
   - *Tudo pode ser desmarcado.* Marcar um item marca o que ele exige, com o aviso e o motivo; desmarcar um exigido avisa o que sai junto. As dependências: Composer → PHP; Yarn → Node; PostGIS → PostgreSQL; Compartilhar (`cloudflared`) → Nginx. A Etapa 1 confere a tabela no código.
   - *Antes de aplicar,* o resumo: o que baixa, o tamanho, o que escreve no registro e o que pede administrador. *Pular* deixa a raiz criada e vazia.
   - *Fechar no meio:* a fila vive só na memória da bandeja; retomar pede um diário, como o do Novo projeto.
6. **O que já está no PC:** Git, Composer, Java, Yarn, nvm, Laragon, e Node, Python, Bun ou Deno no PATH. Nada de fora é copiado, desinstalado ou mudado sem pedido. As migrações que já existem (`migrate-nvm`, `composer migrate`, `import_laragon`, a cópia do MySQL do Laragon) ficam nas telas delas, com um atalho no fim do assistente.
7. **PHP, Nginx, MySQL e PostgreSQL opcionais,** também depois do assistente, no modelo da 0.20.1. Os dados (`data\mysql`, `data\postgresql`) nunca saem com a versão. Sem PHP ou sem Nginx, "não instalado" só é achado quando há um site que precisa dele.
8. **Os scripts elevados vão dentro do executável,** e não baixados: o repositório é privado até a fase 24, e baixar pediria um token em cada PC. São os 10 de `scripts\phase*` (cerca de 90 KB); o do PHP no PATH do sistema (fase 1) ganha uma versão geral, com `-Root` e `-Undo`, que tira só as entradas que o Diagnóstico achou. O de `scripts\maintenance` fica de fora.
9. **O app pede administrador** (muda as regras 1 e 4):
   - só na hora, pelo pedido do Windows (UAC), e só para uma lista fechada de ações, cada uma com o plano mostrado antes, o backup e o desfazer. No assistente, tudo junto num pedido só. Recusar o pedido não quebra o resto;
   - a parte elevada mexe só no que é do sistema (`HKLM`, serviços, `hosts`, a regra do DNS). O que é do usuário fica com o app sem elevação: com a senha de outro administrador, o `HKCU` do processo elevado é o do administrador, e três scripts leem de lá o ambiente do usuário (`git-system`, `yarn-system` e `java-system`): passam a recebê-lo do app;
   - um script gravado numa pasta que o usuário escreve pode ser trocado antes de rodar: o lado elevado confere o que vai executar. A Etapa 1 propõe e prova o mecanismo;
   - num PC limpo, só a regra do DNS e, se faltar, o VC++ pedem administrador. Até a assinatura (fase 24), o Windows pode mostrar "editor desconhecido";
   - **o agente continua sem elevar nada** num PC real.
10. **O arquivo exportado:** um `.json` com `format` e `version`, legível e sem caminhos absolutos (`{root}` no lugar da raiz).
    - *Leva:* o perfil e os ajustes do PHP, as ferramentas com as versões e a ativa, o `sites.json`, os ajustes do app e as opções da integração.
    - *Não leva:* senhas, chaves, certificados, bancos, `.env`, projetos, a identidade do Git, tokens, as regras do `etc\nginx\extra` (só o aviso de que existem) e o que está fora da raiz (entra na lista "fica de fora").
    - *Antes de gravar,* mostra o conteúdo e o que fica de fora.
11. **Importar:**
    - é um plano com diff e caixas por parte, nunca direto; não remove versão nem site que já existe; o que muda ganha backup;
    - o arquivo é dado de fora: um `version` mais novo é recusado, um caminho fora da raiz é ignorado, só os nomes conhecidos entram, e uma chave do perfil que carrega código (`auto_prepend_file`, `extension` com caminho) é recusada;
    - uma versão que não é mais instalável (o SQLite só tem a atual; o Java e o Python, a mais nova de cada linha) vira a mais nova da mesma linha, com aviso.
12. **A pasta movida:** é detectada sozinha ao abrir o app; uma tela mostra o que será refeito, e **um clique** aplica (nunca sem perguntar: mexe no registro e no perfil do PowerShell).
    - *O que se refaz:* tudo o que guarda o caminho, com os serviços parados, na ordem junções → arquivos gerados → registro → perfil do PowerShell, com diário e desfazer no modelo do `layout_migrate`.
    - *Os resíduos:* saem só os registros e as configurações que apontam para o caminho antigo. **Nenhum arquivo é removido.**
    - *Se a pasta antiga ainda existe,* foi uma cópia: o app pergunta qual das duas fica integrada.
    - *No mesmo PC,* mover não deve pedir administrador: a regra do DNS e o bloco do `hosts` não citam a raiz (conferido em 11/12/2026).
    - Os venvs dos projetos só são apontados (`wb python venv fix`, um por um). O Workbench não move a pasta: quem move é quem usa.
13. **Outro PC ou outro usuário:** uma CA nova (o Windows pede a confirmação para confiar nela), os certificados refeitos e as senhas dos bancos digitadas de novo.
14. **O que falta no Windows:**
    - *VC++ ausente ou velho para a versão de PHP escolhida:* o app baixa o instalador da Microsoft, confere a assinatura Authenticode ("Microsoft Corporation") e o instala com o ok e o pedido de administrador;
    - *WebView2 ausente:* um TaskDialog com o link, porque o assistente precisa da janela.
15. **A release** ganha um `workbench-<versão>.zip` com a estrutura (`Workbench.exe`, `bin\wb\wb.exe`), ao lado dos executáveis soltos e do `SHA256SUMS`. Testada por uma pré-release `v0.23.0-rc.1`, criada com o ok do mantenedor na hora.
16. **A CLI**, simulada sem `--apply`: `wb setup [--stack …] [--apply]`, `wb root [status|repair] [--apply]`, `wb export [<arquivo>]` e `wb import <arquivo> [--apply]`.
17. **Uma fase em duas partes,** com uma parada para o ok entre elas e uma versão só no fim.
18. **O teste num Windows limpo é no Windows Sandbox.** Quase não ocupa disco (a Microsoft pede 1 GB livre), cada abertura é um PC novo, o que serve também para o "outro PC" do importar, e uma pasta do PC entra só para leitura com o zip da release.
    - Está desligado neste PC. O mantenedor o liga, num PowerShell elevado: `Enable-WindowsOptionalFeature -FeatureName "Containers-DisposableClientVM" -All -Online` (pode pedir para reiniciar).
    - *O que ele não cobre:* o Windows 10 e um PC sem WebView2 (ele roda a mesma versão do Windows do PC); e, a conferir na primeira abertura, o pedido de administrador com um usuário comum. O Bloco de Notas e o Windows Terminal não existem nele: os terminais do app têm de abrir sem o `wt.exe`.
    - Uma VM no Hyper-V (já ligado neste PC; de 30 a 40 GB, estimados) fica como reserva, só se algo importante não puder ser testado no Sandbox, e com outro ok.

**Dependências novas:** nenhuma prevista. **Origens novas** (aprovadas em 11/12/2026, entram na regra 5): para o VC++, `aka.ms` só em `/vc14/vc_redist.x64.exe` (e no `/vs/18/release/vc_redist.x64.exe` para onde ele redireciona) e `download.visualstudio.microsoft.com` só em `/download/pr/`, como redirecionamento. O `cacert.pem` vem do `curl.se`, já na regra 5, conferido pelo `.sha256` publicado.

**Regras do `CLAUDE.md` que mudam** (o texto sai da Etapa 1, a partir destas decisões): a 1 (o PATH do sistema só muda pela ação elevada que quem usa pede, tirando o que passa na frente, com backup e desfazer), a 4 (o app pede administrador para a lista fechada; o agente, nunca), a 5 (o VC++) e a 6 (o modo de teste explícito); um item de arquitetura "Raiz portátil e primeira execução"; "Ferramentas opcionais" com as quatro; e o "Mapa de C:\workbench", que passa a valer para qualquer raiz.

**Decisões da Etapa 1 (aprovadas pelo mantenedor em 11/12/2026):**
- **O modo de teste vem da raiz, e o padrão é o teste.** O `--root` sozinho não basta: as raízes falsas das fases 10 a 22 copiam o `wb.exe` para `<raiz>\bin\wb`, e o lançador do Yarn, o gancho e o PATH falso o chamam sem flags. Por isso:
  - `Layout::new` é sempre de teste; só o `root::resolve` cria uma raiz real;
  - uma raiz é de teste com o `--root`, com o marcador `etc\test-root.json` (as chaves falsas e o `--home`) ou dentro do `%TEMP%`;
  - uma raiz de teste sem as chaves falsas recusa gravar no registro (`test-root-real-key`);
  - os 14 lugares que comparam com `C:\workbench` passam a perguntar `layout.is_real()`.
  - Mudam só as asserções de `tools/pep514.rs` (`company_key(&Layout::default_root())`) e do `--root` do `hook.ps1` (`shell/script.rs` e `crates/wb/tests/shell_hook.rs`); cada caso vai no relatório.
- **O `appDirectoriesOverride`** (hoje `C:\workbench\data\app` no `tauri.conf.json`) passa a ser definido na hora, a partir da raiz.
- **O caminho da raiz** tem no máximo **80 caracteres** (260, menos 143 do venv mais fundo, menos a folga). O `node_modules` passa de 260 até em `C:\workbench` e funciona porque o Node usa `\\?\`; o Diagnóstico ganha a nota `long-paths-off`. A ação elevada que liga o `LongPathsEnabled` **fica de fora** da lista (só a nota, com o comando).
- **As dependências do assistente** (código novo, `setup::stack`): Composer → PHP, Yarn → Node, PostGIS → PostgreSQL 18 e Compartilhar → Nginx, mais uv → Python.
- **Duas raízes:** a instância é uma só por usuário. Abrir o `Workbench.exe` de outra raiz mostra um diálogo ("Continuar com A" ou "Fechar A e abrir B"); o `wb` de outra raiz só avisa. A integrada se descobre pelo PATH do usuário, sem chave nova no registro.
- **O passo 0 do assistente é nativo** (TaskDialog e seletor de pasta, antes de existir uma raiz); o achado `wb-missing` cobre uma raiz criada sem o `wb.exe`.
- **O `data\root.json`** (o caminho e os hashes do `MachineGuid` e do SID) denuncia a raiz movida (`root-moved`), copiada (`root-copied`) ou de outro PC (`root-other-pc`).
- **O administrador:** o lado elevado é o próprio `Workbench.exe` com `--admin <ação> --plan-sha256`, que roda só o script embutido, entregue ao `powershell.exe` pela entrada padrão; nenhum arquivo de uma pasta que o usuário escreve é executado; o plano é lido uma vez e conferido pelo SHA-256; `git-system`, `yarn-system` e `java-system` passam a receber o ambiente do usuário no plano. O risco que fica (o `.exe` numa pasta que o usuário escreve; "editor desconhecido" até a fase 24) vai para o relatório.
- **Importar** recusa o que carrega código (`auto_prepend_file`, `auto_append_file`, `opcache.preload`, `ffi.*`, `sendmail_path`, `include_path`, `extension` com caminho), domínios fora de `.test` e `.localhost`, endereços fora do loopback, caminhos fora da raiz e nomes reservados do Windows.

**Tarefas**

*Parte 1*
1. **Os documentos:** esta seção aprovada e as regras do `CLAUDE.md`.
2. **A raiz:** a raiz pelo executável, o que é uma raiz, as recusas de lugar (o caminho de até 80 caracteres), o modo de teste explícito nos 14 lugares (o padrão é o teste, o marcador `etc\test-root.json` e o `%TEMP%`), o `appDirectoriesOverride` na hora, a instância única com duas raízes e a raiz de verdade no front.
3. **A raiz vazia:** as pastas, o `profile.json` embutido, o `cacert.pem` baixado e conferido, os scripts elevados embutidos (com o do PHP do sistema refeito para qualquer PC), o passo 0 nativo e o comprimento do caminho medido com as ferramentas rodando.
4. **O pedido de administrador:** a lista fechada de ações, a conferência do que roda elevado (o `Workbench.exe` com o script embutido e o plano conferido pelo SHA-256), o que é do usuário fora dele, o VC++ e o aviso do WebView2; os botões no Diagnóstico e nas telas que hoje só mostram o comando do script.
5. **As opcionais:** PHP, Nginx, MySQL e PostgreSQL (a remoção da última versão, a integração, o Diagnóstico, o Painel, os Sites e a bandeja sem eles).
6. **O "Começar do zero":** a detecção do que há no PC, a stack com as dependências, o resumo, a fila retomável, `wb setup` e o assistente.

*Parada para o ok do mantenedor.*

*Parte 2*

7. **Exportar e importar:** o formato e a sua versão, o plano do importar, `wb export|import`, as telas (nos Ajustes e no assistente).
8. **Refazer a integração:** a raiz movida e o outro PC, o diário e o desfazer, `wb root status|repair`, o achado do Diagnóstico com a correção.
9. **A release:** o zip no `release.yml` e o guia de instalação nos READMEs.
10. **A conferência, os documentos e a versão `0.23.0`:** o `check-unchanged.ps1 -Action Capture` na `main` limpa antes de tudo; `scripts\phase23\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`; os testes e os prints. A release, com o ok do mantenedor.

**Critérios de aceite**
1. **A raiz e o modo de teste:**
   - o mesmo executável em `C:\workbench` se comporta como antes; numa outra pasta, usa a pasta dele, e o `wb` de `bin\wb` acha a mesma raiz, inclusive pelo PATH e pelos lançadores;
   - no modo de teste, com qualquer raiz, nada chega ao `HKCU\Environment`, ao `Run`, à PEP 514, ao `.gitconfig`, ao `.ssh`, ao perfil do PowerShell nem ao `hosts` reais (um teste para cada um);
   - uma raiz de verdade fora de `C:\workbench` não é tratada como teste;
   - cada lugar recusado dá a sua mensagem, e nada é criado nele;
   - um `wb.exe` dentro de uma raiz com o marcador, chamado sem flags (pelo lançador do Yarn e pelo gancho), continua em modo de teste;
   - com a raiz fora de `C:\workbench`, nenhuma pasta `C:\workbench` é criada (conferido no Sandbox).
2. **A raiz vazia e o assistente:** um `Workbench.exe` solto cria a raiz pelo passo nativo; o detectado vem marcado no lugar da sugestão; marcar um item marca o que ele exige, com o aviso; de uma pasta vazia, "Começar do zero" com a stack sugerida chega a um site de teste respondendo em HTTPS e a um banco criado, com o `wb doctor` sem erros; com a stack vazia, a raiz abre sem erro em nenhuma tela; fechar no meio e abrir de novo retoma.
3. **O pedido de administrador:** só as ações da lista elevam, cada uma com o plano, o backup e o desfazer; nada é escrito no `HKCU` pelo lado elevado; um script trocado entre a gravação e a execução é recusado, e um `scripts\…` plantado na raiz nunca é lido pelo lado elevado; recusar o pedido deixa o resto funcionando. Os testes usam chaves e arquivos falsos, sem elevar.
4. **As opcionais:** a última versão de cada uma das quatro sai sem deixar junção nem variável, os dados ficam, e nenhuma tela, menu da bandeja ou comando quebra sem elas.
5. **Exportar e importar:**
   - o arquivo exportado não contém senha, chave, token, e-mail, o nome do usuário do Windows nem um caminho absoluto (um teste com iscas em cada um);
   - exportar, importar numa raiz vazia e exportar de novo dá o mesmo conteúdo;
   - importar não remove nada, faz backup do que muda e recusa um arquivo mais novo, quebrado ou hostil sem mudar nada (cada tipo de arquivo hostil acima tem o seu teste);
   - uma versão que saiu do ar é trocada pela da mesma linha, com o aviso.
6. **A raiz movida:** depois de mover a pasta de uma raiz falsa completa, o `wb root status` lista tudo o que aponta para o lugar antigo; o `repair` acerta, o `wb doctor` fica como antes da mudança e nenhum arquivo fora do `_archive`, dos backups, dos logs, dos caches e dos projetos cita a raiz antiga; o desfazer volta, e nenhum arquivo é removido. Uma cópia, com a pasta antiga ainda no lugar, é perguntada. Com segredos de outro usuário, o plano diz o que tem de ser refeito e não apaga nada.
7. **Sem o repositório:** com só o conteúdo do zip da release, toda dica que cita um script elevado tem a ação no app ou um arquivo que existe.
8. **O PC real** (cada passo com o ok do mantenedor, simulado antes): a 0.23.0 em `C:\workbench` sem assistente e sem nenhuma mudança no PATH, nas variáveis ou nos arquivos gerados; `wb root status` sem pendências; uma exportação conferida por ele, gravada onde ele disser.
9. **Um Windows limpo** (o Sandbox, com o mantenedor): do zip da pré-release ao primeiro site; numa segunda abertura, importar o arquivo exportado. Com o `LongPathsEnabled=0` do Sandbox, o Python e um venv num caminho de 80 caracteres e o `pnpm install` de um app funcionam. O que apareceu (SmartScreen, UAC, VC++) e o que o Sandbox não deixou testar vão para o relatório.
10. **Nada do que existe muda:** o `check-unchanged.ps1 -Action Compare` só mostra as diferenças esperadas; nenhuma asserção das fases anteriores muda além de um texto, de uma lista de caminhos ou do modo de teste explícito (cada caso listado no relatório); `fmt`, `clippy -D warnings`, `test`, `typecheck` e `build` passam no PC e no CI.
11. **Prints e textos:** o assistente passo a passo, a raiz vazia em todas as telas, exportar, importar e refazer a integração, nos dois idiomas e nos dois temas, olhados um a um, com o `overflow.txt` e o `contrast.txt` limpos; `texts.mjs check` e `parity` com 0.
12. **Fim de fase:** `docs/reports/phase-23.md`, com a limpeza de fim de fase (o tamanho do `target\` e os branches).

**Fora da fase:** a atualização pelo app, o repositório público e a assinatura dos executáveis (fase 24); um instalador; levar bancos e projetos no arquivo exportado; mais de uma raiz integrada ao mesmo tempo; rodar do pen drive.

---

## Fase 24 — Abertura do repositório, assinatura e atualização pelo app (0.24.0)

> Plano aprovado pelo mantenedor em 16/12/2026 (Etapa 1). A decisão do repositório público com a licença MIT é de 03/12/2026.

**Objetivo:**
- o projeto aberto: um repositório público com a licença MIT, sem nada pessoal no que fica público, e as regras da `main` ligadas;
- os executáveis assinados, se a SignPath Foundation aceitar o projeto;
- o Workbench vê que há uma versão nova, mostra as notas e troca os próprios executáveis com o ok de quem usa.

**O que a varredura achou (16/12/2026, só leitura; só o tipo, o arquivo e a contagem):**
- **No conteúdo versionado (674 arquivos):**
  - a pasta do usuário do Windows: 12 arquivos, todos em `docs/`;
  - o nome curto 8.3 dela: 11 arquivos, também em código (`platform/winapi/files.rs`, `web/nginxconf.rs` e o seu teste) e nos scripts da fase 1;
  - o nome e o sobrenome: 13 arquivos, os `docs/` e o `mock.ts` do Git;
  - nomes de projetos inteiros deste PC: 21 arquivos com 182 ocorrências (relatórios, os testes de `nginxconf`, `ssl`, `sites`, `dns` e `db`, os `mock.ts` e o `move-projects.ps1`);
  - bancos deste PC: 2; o nome do PC: 1;
  - e-mail: nenhum;
  - binários: 25 PNG e 1 ICO, que não dá para varrer como texto.
- **No histórico (339 commits):**
  - projetos em 40 commits, o nome em 16, a pasta do usuário em 14;
  - o e-mail pessoal como autor em 336 commits;
  - segredos e arquivos sensíveis (`.env`, chaves, certificados, bancos): nenhum.
- **No GitHub:**
  - 83 PRs, 1 comentário, 19 releases e as suas notas, sem nenhum termo;
  - 146 runs do Actions, nenhum artefato e nenhum segredo.
- **Reescrever o histórico no próprio repositório não basta:** os `refs/pull/*` dos 83 PRs continuam mostrando as diffs antigas, e só o suporte do GitHub os remove.

**Decisões do mantenedor (16/12/2026):**
1. **A abertura:** um repositório público novo, `guuhgalvao/workbench`, com um commit inicial limpo; o atual é renomeado para `workbench-archive` e fica privado, com os PRs, as releases e as tags.
   - *Descartados:* o atual público como está (publicaria o e-mail, o nome e os nomes de clientes do histórico) e o atual com o histórico reescrito (os PRs guardam as diffs antigas, e todos os SHAs, tags e releases mudam).
   - *O que se perde no público:* o histórico, os PRs, as releases antigas e os links de PR, de run e de release nos relatórios, que viram texto, com uma nota no topo de cada relatório afetado; os commits (SHAs) e os números de PR citados no plano e nos relatórios são do repositório anterior. A primeira release pública é a `v0.24.0-rc.1`; quem tem a 0.23.0 troca à mão uma vez.
   - *Neste PC:* o clone atual é renomeado para `apps\workbench-archive`, com o `origin` no arquivo; o público é um clone novo em `apps\workbench`, sem o arquivo como remoto, e com um `pre-push` local (não versionado) que recusa commit fora do histórico público e roda a varredura. Até ele existir, o push sem pedir fica suspenso.
   - *O autor:* o e-mail `noreply` do GitHub, no `git config` do clone novo (nunca o `--global`).
2. **Os `docs/`** (plano, relatórios e prompts) vão para o público, limpos por script.
3. **A assinatura:** a SignPath Foundation (grátis para open source; o certificado sai em nome dela, que é o editor que o UAC mostra; MFA, a página "Code signing policy" e a aprovação do mantenedor em cada release). O pedido é do mantenedor, depois da `rc.1` pública; se não sair a tempo, a 0.24.0 vai sem assinatura, e a assinatura entra num 0.24.x. O Certum (pago, com o nome da pessoa como editor) e o Azure Artifact Signing (pessoa física só nos EUA e no Canadá) ficam de fora.
4. **O `LICENSE`:** MIT, `Copyright (c) 2026 the Workbench contributors`.

**O que sai ou muda antes da abertura:**
- **Os termos:** a lista dos termos pessoais fica em `.git/info/public-scan-terms.txt`, nunca versionada: gerada das pastas de `www` e `apps`, dos bancos, do nome, do e-mail, do usuário e do PC. Ela só detecta; a única troca automática é a pasta do usuário por `%USERPROFILE%`. O resto o agente avalia caso a caso (decisão do mantenedor, 16/12/2026): nomes de projetos, de bancos e de pessoas saem, não ganham um substituto, e os scripts descobrem o ambiente de quem usa (que pode até estar vazio).
- **As trocas:**
  - nos dados de exemplo (`src/lib/mock.ts` e os `mock.ts` das features), nomes neutros em inglês (`acme-shop`, `health-cms`…) e uma identidade do Git falsa;
  - nos testes (`web/nginxconf/tests.rs`, `web/ssl/tests.rs`, `web/sites/tests.rs`, `web/dns/tests.rs`, `db/tests.rs` e `db/mod.rs`, e também a pasta de exemplo de um teste do `projects/python_project.rs`), só os nomes, sem mudar nenhuma asserção; e os comentários que citavam um projeto (`db/postgres_real_tests.rs`, `tools/postgis.rs`) e o texto do PostGIS na tela Bancos (`locales/*/databases.json`) e na regra 5 do `CLAUDE.md`;
  - no código com o nome curto 8.3, o exemplo `USERNA~1`;
  - nos scripts da fase 1, `%TEMP%`/`$env:TEMP` no lugar do caminho; os scripts que listam projetos já os descobrem (`move-projects.ps1`);
  - nos `docs/` e no `CLAUDE.md`, `%USERPROFILE%`, e as frases que citavam um projeto, um banco ou o PC reescritas sem o nome ("um projeto", "um site WordPress", `<nome-do-PC>`).
- **Os prints** de `docs/images` são refeitos com os dados de exemplo novos; nenhum PNG entra sem ser refeito ou conferido um a um.
- **Os executáveis das releases** vêm só do CI: os feitos num PC levam o caminho do `.cargo` do usuário.

**Os arquivos de um projeto aberto:**
- o `LICENSE` e o `"license": "MIT"` no `package.json` (o `Cargo.toml` já o tem);
- o `THIRD-PARTY-NOTICES.txt`, gerado por `scripts/release/notices.mjs` (Node, sem dependência nova) a partir do `cargo metadata`/`cargo tree` do `Workbench.exe` e do `wb.exe` e do `npm ls --omit=dev`, com os textos das licenças; vai no zip e na release;
- o `SECURITY.md`: o "Private vulnerability reporting" do GitHub, as versões suportadas e o que é sensível (o lado elevado, a atualização, o DNS, a CA); e o limite do `SHA256SUMS` (prova que o arquivo chegou inteiro, não quem o publicou);
- o `CODE_OF_CONDUCT.md` (Contributor Covenant 2.1) só com um contato dado pelo mantenedor;
- os READMEs: a instalação pelo zip público, a atualização pelo app, a licença e a seção "Code signing policy" (os papéis e as frases que a SignPath pede, com a de privacidade); o `CONTRIBUTING`: os forks, as regras automáticas e o administrador como é desde a fase 23.

**As regras da `main` (rulesets, gratuitos num repositório público):**
- **`main-checks`, sem exceção:** PR obrigatório, as três verificações do CI verdes (`changes and public scan`, `fmt, typecheck, front build` e `clippy and tests (Windows)`; a primeira também, porque, se ela falha, as outras duas são puladas e um job pulado conta como verde), o branch atualizado, sem force push nem apagar e histórico linear.
- **`main-review`:** 1 aprovação e a revisão do `CODEOWNERS`, com exceção para o administrador só por PR (o GitHub não deixa o autor aprovar o próprio PR, e o agente mescla com o usuário do mantenedor). O agente só mescla os PRs dele, com o CI verde, e nunca aprova nada.
- **As tags `v*`:** só o administrador cria, muda ou apaga.

**O CI num repositório público:**
- os runners padrão são gratuitos; o `concurrency` fica e os `paths-ignore` saem (com eles, um PR só de `docs/` nunca reporta a verificação obrigatória). No lugar, um job `changes` (`git diff --name-only`, sem Action nova), e os jobs pesados com `if:` (um job pulado conta como verde);
- forks: só `pull_request`, o `GITHUB_TOKEN` em leitura, as Actions sem aprovar PR, o CI de quem é de fora só com aprovação;
- o único segredo, `SIGNPATH_API_TOKEN`, num environment `release` com o mantenedor como revisor obrigatório, só no `release.yml`;
- refeitas no repositório novo as configurações da fase 15 (só squash, apagar o branch, "Update branch", Dependabot, a lista de Actions e o SHA exigido), mais o secret scanning e a push protection.

**A atualização do próprio Workbench (`selfupdate`, no núcleo):**
- **Onde e quando:**
  - só nas releases do repositório público (a origem nova da regra 5);
  - só a pedido ("Procurar agora", `wb self status --refresh`), ou com "Procurar automaticamente" ligado, que vem **desligado** (a SignPath pede que o programa não fale com a rede sem o pedido de quem usa): ao abrir e a cada 24 h;
  - o cache em `data\downloads\catalog\workbench.json`, com o `ETag` (sem token, o GitHub dá 60 pedidos por hora).
- **As versões:** o canal `stable` por padrão e o `pre` por opção; só uma versão **mais nova** é oferecida, com a ordem das pré-releases (`rc.2 < rc.10 < final`), código novo, sem mudar o `util::semver`. A versão em uso vem da tag embutida no build (`WB_RELEASE`); o `wb --version` não muda.
- **A conferência (um arquivo que não confere nunca é executado):**
  1. o zip e os dois `.exe` pelo `SHA256SUMS` da release, e os de dentro do zip iguais aos soltos;
  2. o `Workbench.exe` novo, sem rodá-lo: o `ProductName` e o `FileVersion` (a base da tag);
  3. a assinatura Authenticode: um build em uso assinado só aceita um novo do mesmo editor; um sem assinatura aceita o novo sem assinatura ou assinado pelo esperado.
- **A troca** (o diário em `tmp\staging\self-update.json`):
  1. o download e a conferência em `tmp\staging\self-update-<v>`;
  2. uma **cópia** dos executáveis em uso para `data\backup\<ts>-update`, com o `update.json` e cópias do `data\settings.json` e do `etc\sites.json`;
  3. os serviços param de forma limpa, e o diário guarda os que estavam rodando;
  4. o guardião é a cópia antiga, `data\backup\<ts>-update\Workbench.exe --update-guard <diário>`, tratada no início do `main`, como o `--admin`; a bandeja larga a instância única, inicia o guardião e sai;
  5. o guardião troca cada executável por `MoveFileEx` com substituição, no mesmo volume: a raiz nunca fica sem um `Workbench.exe`;
  6. ele abre o novo e espera o `Ping` do IPC com a versão nova (até 60 s); sem resposta, encerra o novo, põe os antigos de volta, abre o antigo e explica num TaskDialog;
  7. a bandeja nova sobe os serviços que estavam rodando e mostra "O que há de novo";
  8. um diário pela metade é terminado ou desfeito pelo próximo `Workbench.exe` ou `wb.exe` que abrir.
- **Os dados:** os formatos só ganham chaves; desde a 0.24.0, o `data\settings.json` guarda as chaves que não conhece (hoje o `appsettings::save` as apaga). Voltar para a 0.23.0 perde as chaves novas da 0.24.
- **As tarefas de uma versão** (`wb layout migrate`, `wb root repair`) nunca rodam sozinhas: o Diagnóstico as acha, e "O que há de novo" aponta o achado.
- **A CLI**, simulada sem `--apply`: `wb self status [--refresh] [--json]`, `wb self update [<versão>] [--pre] [--apply]`, `wb self rollback [--apply]` (volta ao último `data\backup\*-update`, só a pedido: é a única volta), `wb self config [--auto on|off] [--channel stable|pre] [--apply]` e o oculto `wb self finish`. Com a bandeja aberta, o `wb` pede a ela pelo IPC.
- **A tela:** Ajustes > Sobre (a versão, o canal, "Procurar automaticamente", "Procurar agora", as notas, "Atualizar e reiniciar" e "Voltar à versão anterior"), uma InfoBar no Painel e, na bandeja, "Atualizar para <v>…" quando uma versão já foi achada. Só nomes novos no Tauri (`get_self_update`, `check_self_update`, `plan_self_update`, `apply_self_update`, `rollback_self_update`, `set_self_update_settings`, o evento `self-update-changed`).

**O administrador e a atualização:**
- antes de pedir o UAC, o app abre o `Workbench.exe` da raiz só para leitura (o "pino", que impede trocá-lo ou renomeá-lo até o processo elevado sair), confere por esse handle que ele é a imagem em uso e, num build assinado, o editor; o lado elevado de um build assinado recusa rodar com outro editor;
- sem a assinatura, o pino só fecha a janela entre conferir e elevar: um programa do mesmo usuário ainda pode pedir o UAC com o próprio executável (o UAC não é fronteira de segurança). Com ela, o UAC mostra "SignPath Foundation" no executável certo e "editor desconhecido" num trocado;
- a troca da atualização nunca é elevada.

**Dependências novas:** nenhuma. **Actions novas** (aprovadas em 16/12/2026): `actions/upload-artifact` (do GitHub) e `signpath/github-action-submit-signing-request` (da SignPath), presas por SHA, só no `release.yml`. **Origem nova** (aprovada em 16/12/2026, regra 5): `api.github.com` só em `/repos/guuhgalvao/workbench/releases` e `github.com` só em `/guuhgalvao/workbench/releases/download/`, com os redirecionamentos de sempre.

**Regras do `CLAUDE.md` que mudam:** a 2 (a atualização guarda os executáveis antigos em `data\backup\<ts>-update` e não apaga nada), a 4 (o pino e o editor), a 5 (a origem), a 6 (o transporte falso só numa raiz de teste); um item de arquitetura "Atualização do próprio Workbench"; e o "Fluxo de trabalho" (o repositório público, os rulesets, os forks, o CI sem `paths-ignore`, o clone e o `pre-push`), quando a abertura acontecer.

**Passos no GitHub que só o mantenedor faz** (ou o agente, com o ok para aquele passo): o rename e o "Archive" do atual; criar o público; as configurações e os três rulesets; o environment `release` e o segredo; o "Private vulnerability reporting"; as tags e as releases; a conta e o pedido da SignPath; o e-mail `noreply`.

**A ordem** (a cota do repositório privado está zerada até 01/01/2027, e a atualização e a SignPath precisam de releases públicas, por isso a abertura vem antes da atualização):

| Passo | Onde | O quê | Portão |
|---|---|---|---|
| 1 | privado | esta seção e as regras do `CLAUDE.md` | só docs |
| 2 | privado | a varredura com iscas, os termos revistos pelo mantenedor, as trocas e os prints refeitos | a suíte local (4 jobs e 4 threads), `clippy`, `fmt`, `typecheck` e `build`; `check-unchanged` antes e depois; o merge com o ok do mantenedor (sem CI) |
| 3 | privado | os arquivos do projeto aberto e o CI sem `paths-ignore` | o mesmo |
| **parada** | — | a varredura final do que vai sair | o ok do mantenedor |
| 4 | GitHub | o rename, o repositório novo, o commit limpo, as configurações e os rulesets | um passo de cada vez, com o ok (feito em 17/12/2026) |
| 5 | público | a atualização pelo app, com os testes do transporte falso | CI verde |
| 6 | público | a `rc.1` (tag do mantenedor), a troca à mão neste PC, a `rc.2` pela atualização | o ok em cada troca |
| 7 | público e SignPath | o pedido do mantenedor; a assinatura no `release.yml`, quando aprovada | o environment `release` |
| 8 | público | a `0.24.0`, os prints, o relatório e a limpeza | o ok na tag |

**Tarefas**
1. Esta seção e as regras do `CLAUDE.md`.
2. **A varredura e as trocas:** `scripts/phase24/public-scan.mjs` (Node, sem dependência) com os padrões genéricos (caminhos de usuário, e-mails fora de `noreply`/`example`, segredos, nomes de arquivos sensíveis, o texto dos PNGs), os termos privados quando existem e o `--self-test` com iscas; as trocas da seção acima; os prints refeitos.
3. **O projeto aberto:** `LICENSE`, `THIRD-PARTY-NOTICES.txt`, `SECURITY.md`, READMEs, `CONTRIBUTING` e o CI.
4. **A abertura**, passo a passo com o mantenedor; o clone novo e o `pre-push`. Feita em 17/12/2026: o commit inicial limpo, as configurações, os três rulesets e a troca dos clones.
5. **A atualização:** `selfupdate` no núcleo, `wb self`, o guardião, a bandeja, Ajustes > Sobre, a InfoBar, o `appsettings` que guarda as chaves desconhecidas, o pino do administrador e os textos nos dois idiomas.
6. **Os testes:** o transporte falso (uma pasta com `releases.json` e os arquivos, pelo `--update-dir` oculto, só com `--root` e recusado numa raiz real), com as falhas injetadas; o guardião com um `Workbench.exe` falso; `scripts\phase24\fake-root.ps1 -Action Setup|Scenario|Launch|Cleanup` com dois builds de `WB_RELEASE` diferentes; e as pré-releases de verdade.
7. **A assinatura** no `release.yml`, quando a SignPath aprovar.
8. **A conferência, os documentos e a versão `0.24.0`:** o `check-unchanged.ps1 -Action Capture` na `main` limpa antes de tudo, o relatório e a limpeza de fim de fase.

**Critérios de aceite**
1. **A varredura:** o `public-scan.mjs --self-test` acha todas as iscas (conteúdo, mensagem de commit, nome de arquivo e texto de PNG); o que vai para o público dá 0 achados; nenhum PNG entra sem ser refeito ou conferido.
2. **O repositório público:** as configurações e os três rulesets relidos pelo `gh api`; um PR só de docs é mesclável, um com o CI vermelho fica bloqueado e um push direto na `main` é recusado.
3. **As licenças:** o `THIRD-PARTY-NOTICES.txt` cobre todos os crates e pacotes npm do build e vai no zip.
4. **A atualização:**
   - um teste para cada caso: a atualização normal; um `SHA256SUMS` errado; um arquivo trocado; um `.exe` do zip diferente do solto; uma versão mais velha ou a mesma; uma pré-release no canal estável; o `ProductName` ou o `FileVersion` errados; a rede caindo e a retomada; o editor da assinatura; a ordem das pré-releases;
   - o guardião: o novo que não responde volta ao antigo; o diário interrompido depois de cada passo é terminado ou desfeito; a raiz nunca fica sem um `Workbench.exe`; nada é removido;
   - na raiz falsa, a troca vai e volta pelo `rollback`;
   - neste PC, `rc.1` → `rc.2` → `0.24.0` pela atualização, com os serviços de volta e nada removido.
5. **Nada muda para quem não pede:** a 0.24.0 numa raiz que já existe não faz nenhum pedido de rede sozinha; o `check-unchanged.ps1 -Action Compare` só mostra nomes novos; nenhuma asserção das fases anteriores muda (os nomes trocados nos testes ficam listados no relatório).
6. **O administrador:** um arquivo trocado entre a conferência e o pedido é recusado (o pino); o editor é conferido num build assinado (com um runner falso).
7. **A assinatura:** com a SignPath aprovada, os dois `.exe` da release assinados por "SignPath Foundation" e a atualização recusando um não assinado; sem a aprovação, fica como pendência no relatório.
8. **Telas e textos:** os prints de Ajustes > Sobre (nada, procurando, nova versão, baixando, erro de conferência) e da InfoBar, nos dois idiomas e nos dois temas, olhados um a um, com o `overflow.txt` e o `contrast.txt` limpos; `texts.mjs check` e `parity` com 0; `fmt`, `clippy -D warnings`, `test`, `typecheck` e `build` passam no PC e no CI.
9. **Fim de fase:** `docs/reports/phase-24.md`, a limpeza de fim de fase (o `target\` e os branches) e os executáveis de `C:\workbench` atualizados pela própria atualização, com o ok do mantenedor.

**Fora da fase:** um instalador (MSI ou MSIX), a loja da Microsoft, o winget, a telemetria, as notificações do Windows e uma atualização silenciosa.

---

## Fase 25 — Ferramentas em uso, telas sob demanda, CLIs e Docker (0.25.0)

> Plano aprovado pelo mantenedor em 21/12/2026, com as três origens novas da regra 5. A escolha da fase (as CLIs com o Docker só detectado) é de 18/12/2026.

**Objetivo:**
- quem usa escolhe as áreas do app que usa; as outras somem da interface e deixam de ser varridas, sem nada sair do disco;
- a janela carrega só a tela aberta;
- uma tela "CLIs" que mostra, numa lista só, as CLIs que o Workbench gerencia e as que ele só detecta: a versão, onde está, se há atualização, a conta conectada e o link oficial;
- o Docker detectado, com o Compose a pedido na tela Projetos.

**Decisões do mantenedor (18 e 21/12/2026):**
1. **Sem sistema de complementos.** Plugins com código (como os do Lerd, um `plugin.yaml` com scripts) foram descartados: o tamanho e o desempenho do app vêm do que ele varre e carrega, não de tirar código do executável. No lugar dos "Complementos", a tela **"Ferramentas em uso"**; os manifestos das CLIs existem, mas só por dentro.
2. **As telas sob demanda** entram nesta fase.
3. **"Verificar conta":** os comandos locais rodam ao abrir a tela; os que vão à rede, só a pedido. Só o campo da identidade (o usuário ou o e-mail) é mostrado, nunca um token.
4. **As CLIs gerenciadas** (a escolha foi delegada ao agente, "de acordo com o projeto e boas práticas"): o GitHub CLI, o flyctl e o kubectl, cada um com **uma entrada própria no PATH**, `bin\<cli>\current`, como o Bun, o Deno, o uv e o SQLite.
   - *Por quê:* a troca de versão já é atômica pela junção, um exe em uso não impede a atualização, a assinatura e o selo ficam no arquivo original, e a ordem do PATH segue a regra de sempre.
   - *Descartado:* uma pasta só com hard links de todas as CLIs (quebra com um exe em uso e duplica a lógica do `current`).
   - *A configuração e as contas* ficam onde cada CLI as guarda (`%APPDATA%\GitHub CLI`, `%USERPROFILE%\.fly`, `%USERPROFILE%\.kube`): o Workbench só as lê pela própria CLI, e um login que já existe continua valendo. Nenhuma variável muda essas pastas.

**1. Ferramentas em uso (Ajustes > Ferramentas)**
- Um interruptor por área: PHP (com o Composer), Node (pnpm, Yarn, Bun e Deno), Python (uv), Java, MySQL, PostgreSQL, SQLite, Mailpit, Web (Nginx, Sites e Domínios), Compartilhar, Git, CLIs e Docker. Sempre ligados: Painel, Projetos, Diagnóstico, Limpeza e Ajustes.
- Uma área desligada some da barra lateral, da busca, do Painel, da bandeja e do Novo projeto, e o `snapshot` (`src-tauri/src/state.rs`), o Diagnóstico, os conflitos e a Limpeza deixam de varrê-la. Nada sai do disco, e a integração (o PATH, as variáveis) não muda.
- O padrão é o que está instalado mais o essencial; o assistente marca conforme a escolha; instalar uma ferramenta pela CLI ou por um importar liga a área sozinho. Uma área com um serviço rodando ou usada por um site não é desligada (o motivo aparece).
- `features` no `data\settings.json` (só ganha chaves; um arquivo antigo lê o padrão), pelo `set_features`, que emite `settings-changed`. A CLI não esconde nada: `wb` continua com todos os comandos.

**2. Telas sob demanda**
- `React.lazy` por página, sem dependência nova; o registro das páginas (`src/lib/pages.ts`) continua o mesmo.
- Medido antes e depois: o tamanho do bundle inicial (hoje 1,16 MB num arquivo só) e o tempo até a janela pintar.

**3. As CLIs: o motor**
- Um manifesto JSON por CLI, embutido no núcleo (`include_str!`), lido por um motor comum que reaproveita o `install::github`, o `Expect`, o `Runner::signer` e o `tools::seal`. Um teste confere que toda URL de manifesto está em `ORIGINS`.
- O `Tool` não muda: as CLIs têm ids próprios (`wb cli …` e comandos novos do Tauri).
- As versões em `bin\<cli>\<cli>-<v>-win-x64`, com a junção `current`; o PATH ganha a entrada da CLI só com ela instalada (o `disconnect` a remove sempre). Uma versão só por CLI, como o Git: `update` troca o `current` e manda a anterior para a Lixeira.

**4. As três CLIs gerenciadas (conferido em 21/12/2026)**
- **GitHub CLI** (`gh`): as releases do `cli/cli`, o `gh_<v>_windows_amd64.zip`, conferido pelo `digest` SHA-256 da API. Não se atualiza sozinho; `GH_NO_UPDATE_NOTIFIER=1` só com ele instalado. A conta: `gh auth status --json hosts` (gh 2.81 ou mais novo; vai à rede, só a pedido).
- **flyctl:** as releases do `superfly/flyctl`, o `flyctl_<v>_Windows_x86_64.zip`, conferido pelo `digest`. **Atualiza-se sozinho por padrão:** o selo do exe acha a troca (`*-modified`), e a forma de desligar a checagem é conferida na raiz falsa antes de entrar. A conta: `fly auth whoami` (rede, a pedido). O flyctl de `%USERPROFILE%\.fly\bin` fica como está e vira um achado de conflito.
- **kubectl:** o `dl.k8s.io`, com o `stable.txt` e os `stable-1.<N>.txt` para as linhas, o `kubectl.exe` solto e o `.sha256` ao lado (sem redirecionamento). Sem atualização sozinho. A "conta" é o contexto atual (`kubectl config current-context`, local). O `kubectl` do Docker Desktop vira um achado de conflito.
- A assinatura Authenticode de cada exe é conferida na instalação de teste; a que houver entra na conferência, como no Bun e no Deno.

**5. As CLIs só detectadas**
- AWS, gcloud, Azure, Docker, EAS, Vercel, Netlify, Firebase e Wrangler: a versão, onde está, quem instalou (o Workbench, o sistema, o usuário, o npm de cada Node) e o link oficial. Os comandos de conta de cada uma são conferidos na implementação; o Docker fica sem conta (o arquivo de login pode ter credenciais e não é aberto).
- **A versão mais nova** (21/12/2026, origens aprovadas pelo mantenedor: a fonte oficial de cada fabricante), só a pedido ("Procurar agora", `wb cli available <id> [--refresh]`), com cache em `data\downloads\catalog\<id>\latest`; ao abrir a tela, só o cache:
  - AWS CLI: as tags do `aws/aws-cli` (`api.github.com/repos/aws/aws-cli/tags`, a mais nova da linha 2);
  - Azure CLI: a release mais nova do `Azure/azure-cli` (`api.github.com/repos/Azure/azure-cli/releases/latest`, a tag `azure-cli-<v>`);
  - Google Cloud CLI: o arquivo de componentes que o próprio `gcloud` lê (`dl.google.com/dl/cloudsdk/channels/rapid/components-2.json`, o campo `version`);
  - EAS, Vercel, Netlify, Firebase e Wrangler: o `latest` do pacote no registry do npm (`registry.npmjs.org/<pacote>/latest`);
  - Docker: sem, porque o Docker Desktop tem o próprio atualizador.

**6. Docker (só detectado)**
- O motor rodando, o contexto e a versão do Compose; no Diagnóstico, as portas 80, 443, 3306 e 5432 presas por ele. Na tela Projetos, "Subir" e "Parar" do Compose de um projeto com `compose.yaml`, a pedido. O Workbench não instala, não atualiza e não remove nada do Docker, nem imagens, contêineres ou volumes (regra 2).
- **Na implementação (21/12/2026):** o motor só é consultado por um pipe deste PC que existe (o endpoint vem do `docker context inspect`; um contexto `ssh://` ou `tcp://` nunca é contatado), com prazo e sem o `docker info`. O "Subir" é `docker compose up -d` (o Compose recria um serviço cujo arquivo mudou, e baixa as imagens pelas origens que o arquivo diz) e o "Parar" é `docker compose stop`, num terminal na pasta do projeto; nunca `down`. As portas presas pelo Docker já eram os achados de porta de cada serviço, com a dica do Docker (fase 22). O Docker fica na área "CLIs" das Ferramentas em uso.

**Ordem dos PRs**
1. Esta seção e as regras do `CLAUDE.md` (a regra 5 com as três origens, a arquitetura e o mapa).
2. Ferramentas em uso (núcleo, app e front).
3. Telas sob demanda, com a medição.
4. O motor das CLIs, a detecção e a tela "CLIs".
5. As três CLIs gerenciadas e os achados de conflito.
5b. A versão mais nova das CLIs só detectadas (21/12/2026).
6. O Docker e o Compose. Depois: a versão `0.25.0`, o relatório e a limpeza de fim de fase.
6b. Os testes da `0.25.0-rc.1` (21/12/2026, aprovado pelo mantenedor): num site, "Abrir" é a ação principal na tela Projetos; o "Abrir a pasta" das CLIs (o Explorer abria a pasta Documentos com um caminho com espaço) e os botões da tela; e "Tirar do PATH…" para outra cópia de uma CLI gerenciada instalada pelo Workbench: o PATH do usuário pelo Workbench, com backup; o do sistema pela ação elevada nova `cli-system` (a lista fechada da regra 4 ganha um item); recusado numa pasta com outros programas, de atalhos ou do npm; nada é desinstalado ("Desinstalar pelo Windows" abre Configurações > Aplicativos). Sai na `0.25.0-rc.2`.

**Critérios de aceite**
1. Com só o PHP ligado, o `snapshot` e o Diagnóstico só varrem o PHP (teste); religar uma área não perde nada.
2. O bundle inicial menor e a janela pintando mais rápido que na 0.24.0, com os números no relatório.
3. O motor com um catálogo falso (`--catalog-dir`): instalar, atualizar e remover, o selo, e um checksum errado recusado; o teste das URLs dos manifestos contra `ORIGINS`.
4. A raiz falsa da fase 25 (`scripts\phase25\fake-root.ps1`) com as três CLIs reais; neste PC, só a detecção, sem instalar nada sem o ok do mantenedor.
5. A conta nunca mostra um token: um teste com a saída de cada CLI contendo um token falso.
6. As telas nos dois idiomas e nos dois temas, `texts.mjs check` e `parity` com 0, o `check-unchanged.ps1 -Action Compare` só com nomes novos, e o CI verde.
7. Fim de fase: `docs/reports/phase-25.md` e a limpeza de fim de fase.

**Fora da fase:** plugins com código, instalar ou atualizar o Docker, as CLIs instaladas por MSI (só detectadas), e as outras fases candidatas (avaliadas de novo depois desta).

---

## Próximas fases — proposta de 03/12/2026

Avaliação dos itens que você pediu com prioridade, das ideias da lista abaixo que chamaram a sua atenção e de uma varredura do PC. Você aprovou a direção em 03/12/2026 e pediu três acréscimos: os gerenciadores de pacotes do Node (Yarn, Bun e Deno), o Java (JDK) e o SQLite nos Bancos. O resto da varredura ficou como ideia para depois destas fases. Ficam abertas as decisões do fim desta seção; cada fase ainda começa em plan mode.

### O que existe hoje (base da avaliação)

- **Código:** cerca de 82 mil linhas: núcleo com 48 mil em 97 arquivos, quase todos soltos em `crates/workbench-core/src`; CLI com 9 mil; app com 8,5 mil; front com 15,7 mil.
  - Há arquivos grandes: `crates/wb/src/main.rs` (2.834 linhas), `src/lib/mock.ts` (2.133), `doctor.rs` (1.752), `dbtools.rs`, `tool.rs`, `download.rs` e `src/lib/api.ts` (1.386).
- **Raiz fixa:** `C:\workbench` é uma constante (`layout::DEFAULT_ROOT`), usada também pelo DNS, pela web e pelos serviços. Outra raiz só existe nos testes (`--root`).
- **Composer:** um `composer.phar` solto em `bin\composer`, sem versões nem catálogo; `COMPOSER_HOME` em `data\composer`.
- **Git:** não é gerenciado. O Workbench só lê o estado de cada projeto (branch e arquivos alterados). O Git for Windows 2.56 está instalado, com `Program Files\Git\cmd` no PATH do **sistema**.
- **Idioma:** a interface é só pt-BR, com os textos espalhados pelo código (cerca de 900 linhas com texto em português no front e 175 no app Rust: bandeja e diálogos).
- **Repositório:** privado, numa conta pessoal no plano gratuito do GitHub; sem CI, sem releases, sem o arquivo de licença, e o README em português e desatualizado (fala só do PHP).
  - **Colaboradores:** um repositório privado aceita colaboradores convidados, com acesso de escrita, no plano gratuito. Não é preciso ser público para eles trabalharem.
  - **Proteção de branch e rulesets:** existem em repositórios privados, mas só nos planos pagos (Pro, Team, Enterprise). No plano gratuito, só em repositórios públicos. A tentativa de 03/12/2026 recebeu "Upgrade to GitHub Pro or make this repository public".
  - **GitHub Actions:** repositório privado gasta a cota mensal de minutos do plano (os runners Windows contam com multiplicador); público, os runners padrão são gratuitos. A cota é conferida na fase 15.
  - **Releases:** num repositório privado, só quem tem acesso baixa os arquivos. A atualização do próprio Workbench precisaria de um token em cada PC.
- **Versões por projeto (já existe em parte):**
  - cada site tem o seu PHP (`etc\sites.json`), e o Diagnóstico avisa quando ele não atende o `require.php` do `composer.json`;
  - a tela Projetos lê o `.nvmrc`, o `.node-version`, o `engines.node` e o `.python-version`;
  - o "Rodar" e o "Terminal" de um projeto abrem com o Node e o Python dele, e há o `wb node which` e o `wb python which`.
  - **O que falta:** um terminal qualquer, aberto fora do Workbench, ainda usa a versão ativa global (as junções `current`). E não há um arquivo do Workbench por projeto.

### Varredura do PC (03/12/2026, só leitura)

| Ferramenta | Onde está | Situação |
|---|---|---|
| Git 2.56 e Git LFS | `Program Files\Git`, PATH do sistema | instalador do Git for Windows |
| GitHub CLI 2.103 | `Program Files\GitHub CLI`, PATH do sistema | |
| Java (Temurin 17) | `Program Files\Eclipse Adoptium`, PATH e `JAVA_HOME` do sistema | usado pelo Android/Gradle |
| Android SDK | `C:\Android\Sdk` (`adb`, `emulator`, `cmdline-tools`), PATH e `ANDROID_HOME` do sistema | há `.expo` no perfil: apps React Native |
| .NET | só runtimes: x86 3.1 e 6.0; x64 6.0, 8.0 e 10.0; **nenhum SDK** | o `dotnet --version` falha por falta de SDK, não por defeito. O x86 vinha antes do x64 no PATH do sistema; a ordem é acertada pela manutenção abaixo |
| Yarn 1.22 (MSI) | `Program Files (x86)\Yarn`, PATH do sistema (instalado pelo Chocolatey; o winget o vê como `Yarn.Yarn`) | à frente de qualquer Yarn do Workbench; 15 projetos têm `yarn.lock` |
| Docker Desktop 29 | `AppData\Local\Programs\DockerDesktop`, WSL `docker-desktop` | traz o `kubectl` |
| Rust 1.99 | `.cargo` / `.rustup` (rustup) | o próprio rustup já gerencia versões |
| Scoop | `mysql` e outro CLI | **removido em 03/12/2026** (manutenção abaixo) |
| Chocolatey | `ngrok`, sobras do Temurin 11 | **sai pela manutenção abaixo** (o Compartilhar usa o `cloudflared`) |
| PostgreSQL 17 (serviço do Windows) | `Program Files\PostgreSQL` | manual e parado (fase 12) |
| sqlite3 | só o 3.50 **32 bits** do Android SDK | o Laravel usa SQLite por padrão |
| Editores, CLIs de nuvem e utilitários | instaladores próprios / winget | fora do escopo de "ambiente" |
| Não instalados | Go, Bun, Deno, Ruby, Redis, Meilisearch, MinIO, Ollama, WP-CLI, Symfony CLI | |

**O que entra nas próximas fases (sua decisão, 03/12/2026):**
1. **Gerenciadores de pacotes do Node: Yarn, Bun e Deno** (detalhes na avaliação abaixo), com a escolha do gerenciador padrão. O pnpm continua o recomendado para os projetos novos.
2. **Java (JDK, Temurin)** para Android, React Native e Gradle: a API da Adoptium com SHA-256 e o `JAVA_HOME` em `bin\java\current`. O JDK e o `JAVA_HOME` do sistema vêm antes do usuário, e por isso precisam de um script elevado, como o do nvm na fase 7. O Android SDK fica onde está, só apontado (`ANDROID_HOME`, Diagnóstico).
3. **SQLite nos Bancos** (o Laravel usa SQLite por padrão): o CLI de 64 bits e os `.sqlite` dos projetos na tela Bancos.
4. **WP-CLI** (o WordPress que o Novo projeto cria): um `.phar` das releases do GitHub com SHA-512, no modelo do Composer. Pequeno; vai junto do Composer.

**Ideias para depois destas fases (sua decisão, 03/12/2026: sem necessidade por ora):**
- **Redis** (filas e cache do Laravel): não há build oficial para Windows. As opções são o **Garnet** (Microsoft, compatível com Redis, MIT, zips oficiais), builds da comunidade (`redis-windows`) ou o Memurai (comercial). O Garnet seria o primeiro a avaliar, como serviço do supervisor.
- **Meilisearch** (Laravel Scout): binário oficial para Windows nas releases do GitHub, como serviço do supervisor.
- **Go e Ruby:** avaliados no relatório da fase 14.
- **Só detectar, sem gerenciar:** o Docker (estado e portas presas por contêineres) e o Rust (o rustup já cuida). Entram na detecção de conflitos.

### Manutenção do PC (03/12/2026, fora do Workbench)

Pedida por você junto com a proposta, **sem virar funcionalidade**: o Windows fica só com o winget como gerenciador de programas.
- **Scoop:** removido. A entrada do PATH do usuário saiu, com backup em `data\backup\20261203-131300-scoop`. A pasta foi para a Lixeira: o MySQL 8.3 dela tinha só os esquemas do sistema, e havia outro CLI.
- **Chocolatey e a ordem do .NET:** feito em 03/12/2026 por um script elevado avulso que você rodou (simulação por padrão, `-Apply` e `-Undo <pasta>`; tirado do repositório na fase 24, por ser manutenção deste PC e não do Workbench). Backup em `data\backup\20261203-132206-dotnet-chocolatey`; conferido depois: o `dotnet` é o x64, e `choco`, `scoop` e `ngrok` não existem mais.
  - O `C:\Program Files\dotnet\` (x64) passa para antes do x86 no PATH do sistema.
  - O `C:\ProgramData\chocolatey\bin` sai do PATH do sistema.
  - As variáveis `Chocolatey*` saem.
  - A pasta `C:\ProgramData\chocolatey` (com o `ngrok` e as sobras do Temurin 11) é **movida** para `data\backup\<ts>-dotnet-chocolatey`, com o PATH e as variáveis de antes.
  - O Yarn 1.22, instalado pelo Chocolatey como MSI, continua instalado: é um programa do Windows, e o winget o vê como `Yarn.Yarn`. Sai na fase dos gerenciadores de pacotes, quando o Yarn do Workbench existir.

### Avaliação dos itens pedidos

| Item | Tamanho | Depende de | Observações |
|---|---|---|---|
| **Composer gerenciado** | pequeno | — | O modelo do `cloudflared` (arquivo solto): versões e SHA-256 do `getcomposer.org` (origem nova: `getcomposer.org/versions` e `/download/<v>/composer.phar.sha256sum`), `bin\composer\composer-<v>\composer.phar` com junção `current` e o `composer.bat` fixo. O `self-update` fica desligado (a troca é do Workbench), com a anterior arquivada. Tela com globais (`data\composer\vendor\bin`), cache e o `auth.json` (sem mostrar tokens). Junto: **WP-CLI**. |
| **Git** | médio | conflitos | **Recomendo gerenciar a configuração, não a versão.** O Git do sistema vence qualquer Git no PATH do usuário, e o Git for Windows se atualiza sozinho (`git update-git-for-windows`). Tela Git: versão e atualização disponível, identidade (`user.name`/`email`), branch padrão, `autocrlf`, editor, credenciais (GCM), chaves SSH (gerar `ed25519`, copiar a pública, o `ssh-agent` desligado pede admin), assinatura de commits, `.gitignore` global, e o estado dos projetos (já existe). Alternativa: um MinGit portátil em `bin\git`, que exigiria tirar o Git do PATH do sistema (script elevado). |
| **Perfil do PHP dentro de PHP** | mínimo | — | Muda o `NavPane.tsx`: "Perfil do PHP" vira subitem de PHP, ao lado de Extensões. Pode sair já, ou na fase da interface. |
| **Painel como dashboard** | médio | interface | Cartões por área (serviços, versões ativas, sites e compartilhados, projetos com pendências, conflitos, espaço, downloads em andamento), ações rápidas e a ordem dos cartões salva em `data\settings.json`. |
| **Interface no estilo PowerToys / Ajustes do Windows 11** | grande | estrutura | O visual já usa os tokens do WinUI e a fonte Segoe Fluent Icons. Falta: barra lateral com ícones coloridos por área (como o PowerToys), cabeçalho de página com ilustração e descrição, os componentes "SettingsCard"/"SettingsExpander" padronizados, e a navegação reorganizada. |
| **Estrutura de pastas e arquivos** | grande | CI (para refatorar com rede de segurança) | Núcleo agrupado por domínio (`platform/`, `install/`, `tools/` com PHP, Node, Python, MySQL…, `services/`, `web/`, `db/`, `projects/`, `doctor/`, `cleanup/`), sem mudar comportamento; os arquivos grandes divididos (a CLI por comando; o `api.ts` e o `mock.ts` por área); o front por funcionalidade (`src/features/<área>/` com página, componentes e chamadas). Os testes atuais garantem que nada mudou. |
| **Inicializador, importar e exportar** | grande | estrutura; idealmente interface | Hoje a raiz é fixa em `C:\workbench`. **Raiz portátil:** a pasta do `Workbench.exe` é a raiz; sem estrutura, abre o assistente. Na primeira execução: **"Começar do zero"** (escolher a stack: PHP, Node, Python, MySQL…, com o que já está instalado no PC detectado e marcado) ou **"Importar configurações"**. Exportar: um arquivo `.json` só com o essencial (o perfil e os ajustes do PHP, as versões instaladas e ativas, os sites e as raízes, os ajustes do app, as opções da integração), **sem** senhas, chaves, bancos ou caminhos pessoais. O importar instala as versões pelos downloads conferidos e refaz a integração. Mover a pasta inteira para outro PC também funciona: o assistente detecta a raiz nova e oferece refazer a integração (PATH, PEP 514, CA). Junta a ideia "Exportar/importar o ambiente". |
| **Repositório para colaboradores** | médio | — | **Privado, com colaboradores convidados** (sua decisão, 03/12/2026). GitHub Actions no `windows-latest` (fmt, clippy, testes, typecheck, build), com cache do Cargo para poupar a cota de minutos; releases por tag `v*` (com `Workbench.exe`, `wb.exe` e `SHA256SUMS`, changelog pelos Conventional Commits), visíveis a quem tem acesso; versão SemVer, `CONTRIBUTING`, modelos de issue e de PR, `CODEOWNERS`, Dependabot. As regras da branch `main` (PR obrigatório, CI verde) ficam escritas no `CONTRIBUTING` e só passam a valer de fato com o repositório público ou com um plano pago. A licença MIT e a abertura ficam para a fase 24. README em inglês (`README.md`) e português (`README.pt-BR.md`), com prints (os prints finais depois da interface nova). Para outros devs, também vale a **assinatura do executável** (sem ela, o SmartScreen avisa ao abrir): decidir mais tarde. |
| **Multilíngue (idioma do sistema)** | grande | estrutura; melhor junto com a interface | Uma biblioteca de i18n no front (ex.: `i18next` + `react-i18next`, dependência nova a aprovar) e um catálogo no Rust para a bandeja e os diálogos; o idioma vem do Windows (`GetUserDefaultUILanguage`), com troca nos Ajustes. Começa com pt-BR e inglês. A CLI continua em inglês. Os textos do Diagnóstico já são montados por código (`text.ts`), o que facilita. |
| **Detecção de conflitos** | médio | — | Um grupo próprio no Diagnóstico e um cartão no Painel: o PATH do sistema na frente do Workbench (Git, e o Java e o Yarn até as fases deles), serviços do Windows (IIS/`W3SVC`, `postgresql-x64-17`, outros MySQL), processos e contêineres do Docker nas portas 80/443/3306/5432, o Laragon aberto, outros gerenciadores (Chocolatey, Scoop, nvm) que voltarem. Cada um com a explicação e, quando couber, um script elevado que você roda. |
| **Atualização do próprio Workbench** | médio | repositório público; raiz portátil | Ler as releases do GitHub do projeto (origem nova), conferir o SHA-256 (e a assinatura, se houver), trocar o `.exe` com a bandeja reiniciando e o antigo em `_archive`. Com repositório privado, cada dev precisaria de um token: por isso vem junto da abertura do repositório. |
| **Versões por projeto** | médio | — | Completar o que existe: um `.workbench.json` opcional (PHP, Node, Python) e a leitura do `require.php`; e a **integração com o terminal**: um gancho do PowerShell (`wb shell hook`, no perfil, com o seu ok) que, ao entrar na pasta de um projeto, põe as versões dele à frente do PATH **só daquele terminal**, sem trocar as junções globais. Junto: perfis do Windows Terminal. |
| **Gerenciadores de pacotes do Node (Yarn, Bun, Deno)** | médio | Node (fase 7) | O modelo do pnpm: versões em `bin\<ferramenta>\<ferramenta>-<v>-win-x64`, junção `current`, caches em `data\` (para a Limpeza). **Yarn:** o 1.x (clássico) é o global; o Yarn 2+ é por projeto (`packageManager` no `package.json` e `.yarn\releases`), e o Workbench só o detecta e respeita. **Bun e Deno:** também são runtimes; o zip oficial de cada um nas releases do GitHub, com o checksum publicado (a confirmar na fase). **Padrão:** `data\settings.json` guarda o gerenciador padrão entre os instalados; o pnpm é o recomendado e o padrão do Novo projeto, que oferece os outros. Projetos: o gerenciador pelo lockfile (`yarn.lock`, `bun.lock`, `deno.json`/`deno.lock`) no "Rodar", na Limpeza e no Diagnóstico. O Yarn MSI do PATH do sistema sai por um script elevado que você roda (ou pelo `winget uninstall Yarn.Yarn`), depois de o Yarn do Workbench estar instalado. Origens novas: as releases do GitHub de cada um. |
| **Java (JDK)** | médio | — | O modelo do Node: o Temurin (Adoptium) LTS (17, 21, 25…) em `bin\java\jdk-<v>-win-x64`, junção `current`, `JAVA_HOME` do usuário em `bin\java\current` e `bin\java\current\bin` no PATH. O Temurin 17 (MSI) e o `JAVA_HOME` do sistema vencem o usuário: um script elevado os tira do sistema (como o do nvm na fase 7), e o MSI sai pelo winget com o seu ok. O Android SDK fica em `C:\Android\Sdk`: o Diagnóstico confere o `ANDROID_HOME` e o JDK que o Gradle usa. Versão por projeto: `.java-version` e a toolchain do Gradle, só lidas. Origens novas: `api.adoptium.net` e as releases `adoptium/temurinNN-binaries`. |
| **SQLite nos Bancos** | pequeno a médio | Bancos (fase 12) | O CLI de 64 bits do `sqlite.org` (só SHA3-256 publicado: a crate `sha3`, dependência nova, ou o SHA-256 do primeiro download no manifesto) em `bin\sqlite`, junção `current` no PATH. Na tela Bancos, um grupo "SQLite" com os arquivos dos projetos (`DB_CONNECTION=sqlite` do `.env`, `database\*.sqlite`): tamanho, abrir a pasta, backup (`VACUUM INTO`), exportar e importar SQL, esvaziar e excluir (para a Lixeira, com o nome digitado). O Novo projeto (Laravel) ganha `--db sqlite`. A extensão `pdo_sqlite` do perfil é conferida pelo Diagnóstico. |

### Ordem recomendada

1. **Fase 15 — Repositório para colaboradores (privado):** CI, releases, versão, README EN/PT, guias de contribuição. Pequena, e protege todas as outras.
2. **Fase 16 — Estrutura do projeto:** a reorganização sem mudar comportamento, com o CI verde do começo ao fim.
3. **Fase 17 — Interface nova e idiomas:** o visual PowerToys/Ajustes, a navegação (com o Perfil do PHP dentro de PHP), o Painel como dashboard e o i18n (pt-BR e inglês) ao mesmo tempo, para cada tela ser mexida uma vez só. Os prints do README.
4. **Fase 18 — Composer e Git:** o Composer gerenciado e o Git gerenciado (versão, configuração e chaves SSH). O WP-CLI saiu em 08/12/2026 (ficou para depois).
5. **Fase 19 — Gerenciadores de pacotes do Node:** Yarn, Bun e Deno, o gerenciador padrão (pnpm recomendado) e o Yarn MSI fora do sistema.
6. **Fase 20 — Java (JDK):** o Temurin, o `JAVA_HOME`, o JDK do sistema fora do PATH e o Android SDK apontado.
7. **Fase 21 — SQLite nos Bancos.**
8. **Fase 22 — Conflitos e versões por projeto:** a detecção de conflitos (com o cartão do Painel) e o gancho do terminal, já com todas as ferramentas acima.
9. **Fase 23 — Portátil, primeira execução, importar e exportar** (o "Começar do zero" e o arquivo exportado já com Yarn, Bun, Deno, Java e SQLite; ver as notas abaixo e as decisões na seção "Fase 23").
10. **Fase 24 — Abertura e atualização do próprio Workbench:** o repositório público com a licença MIT (sua decisão, 03/12/2026), as regras da branch `main` ativadas, as releases públicas e a atualização pelo app.
11. **Depois destas fases:** as ideias da varredura (Redis/Garnet, Meilisearch, Go, Ruby) e as da lista abaixo.

Se preferir ver funcionalidade antes da fundação, as fases 18 a 21 podem vir logo depois da 15, aceitando mexer de novo nesses arquivos na reorganização. A 21 (SQLite) é pequena e pode ir junto da 18.

### Notas para a fase 23 (09/12/2026)

- **A stack é escolhida no primeiro uso.** Desde a 0.20.1, Node, Python, Java, Git, os gerenciadores de pacotes, o cloudflared e o Mailpit são opcionais; PHP, Nginx, MySQL e PostgreSQL também passam a ser (decisão de 11/12/2026).
- **Detectar o que já está no PC** e trazer marcado na escolha: Git, Composer, Java e Yarn do sistema, nvm, Laragon e Node, Python, Bun ou Deno no PATH. Reaproveitar `integration/system_path.rs`, `tools/nvm.rs`, `wb composer migrate`, o `import_laragon` dos sites e o `integration/java_env.rs`.
- **Importar e exportar:** o arquivo leva a stack e as versões; a importação baixa de novo, porque os pacotes não ficam guardados (0.20.1).

**Decisões que dependem de você**
- ~~Repositório público e licença~~: decidido em 03/12/2026. Privado com colaboradores convidados até a fase 24, que o abre com a licença MIT. Antes disso, a proteção da `main` só existe com um plano pago (GitHub Pro, na conta pessoal); sem ele, vale o combinado no `CONTRIBUTING`.
- A ordem acima.
- No Git: só a configuração (recomendado) ou também a versão portátil.
- A biblioteca de i18n (dependência nova).
- ~~No SQLite: a crate `sha3` (conferência pelo checksum publicado) ou o SHA-256 do primeiro download no manifesto, como no Nginx~~: decidido em 10/12/2026. A crate `sha3`, se a fase 21 confirmar que o `sqlite.org` só publica SHA3-256; o `sqlite.org` está aprovado como origem nova, com os caminhos exatos no plano da fase.

---

## Ajuste 0.20.1 — Ferramentas opcionais e pacotes baixados

Pedido e aprovado pelo mantenedor em 09/12/2026, entre as fases 20 e 21.

**Ferramentas opcionais**
- Yarn, Bun, Deno, pnpm, Composer, uv, Node, Python, Java, Git, cloudflared e Mailpit podem perder a única versão, mesmo sendo a ativa. Havendo outras versões, a ativa continua recusada. PHP, Nginx, MySQL e PostgreSQL ficam para a fase 23.
- Com a última versão saem a junção `current`, os lançadores fixos do Composer e do Yarn, as variáveis do usuário com o valor do Workbench (com backup) e o gerenciador padrão escolhido. O PATH fica como está.
- As variáveis do pnpm e o `COMPOSER_HOME` passam a entrar na integração só com a ferramenta instalada.
- Saem as notas `composer-missing` e `git-missing`: "não instalado" não é achado.

**Pacotes baixados**
- O pacote de uma versão é apagado depois de instalada e conferida, e ao removê-la (caixa marcada por padrão). A lista de versões ganha "Apagar o pacote baixado".
- Ficam o `manifest.json`, o PECL, o PostGIS, o WordPress, o `cacert` e os catálogos.
- A Limpeza passa a ver `.tar.gz`, `.tgz`, `.phar` e `.exe`, com os pacotes de versões instaladas marcados.

**Também:** o diálogo "Integrar este PC" lista todas as junções, e a leitura de uma junção em uso por outro processo não vira "não é junção".

---

## Ideias para as próximas fases (a escolher)

- **Versões por projeto:** um arquivo `.workbench.json` (ou a leitura de `composer.json` > `require.php`, `.nvmrc`, `.python-version`) define PHP, Node e Python do site e do terminal daquele projeto.
- **Xdebug por versão:** ligar e desligar com um clique (download do `xdebug.org`, com checksum, como ajuste da versão da fase 6).
- **Cliente de banco próprio** na janela (editor SQL, grade de dados, edição de linhas), a partir da tela "Bancos" da fase 12; avaliado em 24/11/2026: viável, do tamanho de uma fase por etapa.
- **Visualizador de logs:** PHP, Nginx, MySQL e Mailpit numa tela só, com filtro e "seguir".
- **Composer:** versão gerenciada (com `self-update` e backup da anterior). A limpeza do cache foi para a fase 11.
- **Backups agendados** dos bancos e do `etc\`, com retenção.
- **Exportar/importar o ambiente** (perfil, ajustes, sites, versões) para levar a outro PC no pen drive, como diz a decisão de "Local" do início.
- **Perfil do Windows Terminal** por versão (PHP/Node/Python) e o Cmder do Laragon substituído pelo Windows Terminal.
- **Paleta de comandos** (Ctrl+K) na janela: trocar versão, abrir site, iniciar serviço.
- **Notificações do Windows** quando um download termina ou um serviço cai (com a janela fechada).
- **Atualização do próprio Workbench** (verificar uma nova versão no GitHub do projeto; trocar o `.exe` com o antigo em `_archive`).
- **Redis**, conforme a decisão da fase 8 (o PostgreSQL ganhou a fase 12).
- **Detecção de conflitos:** IIS, Skype, outro Nginx/Apache ou o próprio Laragon ocupando 80/443/3306.
