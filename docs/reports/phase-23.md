# Fase 23 — Relatório: raiz portátil, primeira execução, exportar e importar (0.23.0)

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

14/12/2026, revisto em 16/12/2026. Plano aprovado: `docs/plan.md`, "Fase 23". **Os 10 critérios estão cumpridos.** O 9 foi feito num segundo PC com um Windows limpo, e não no Windows Sandbox (seção 5.2). Os desvios da seção 6 foram aprovados pelo mantenedor em 16/12/2026.

## 1. O que foi feito, por PR

| PR | O quê |
|---|---|
| #65, #66, #67 | A seção "Fase 23" do plano, as decisões e as regras do `CLAUDE.md` (1, 4, 5 e 6). |
| #68 | **A raiz:** `root::resolve` pelo executável e o modo de teste explícito (`Layout::new` é sempre de teste). |
| #69 | **Raiz vazia:** onde a raiz pode ficar (as recusas), o que uma raiz vazia recebe e os scripts elevados embutidos, com o `system-path-php`. |
| #70 | **Administrador:** a lista fechada, o plano com SHA-256, o script pela entrada do PowerShell, o VC++, o WebView2 e `wb admin`. |
| #71 | **Opcionais:** PHP, Nginx, MySQL e PostgreSQL, com os dados preservados. |
| #72 | **Começar do zero:** `setup` no núcleo, `wb setup`, o assistente, o passo nativo "onde fica a raiz" e a segunda raiz. |
| #73 | **Exportar e importar:** `wb export|import` e Ajustes > Exportar e importar. |
| #74 | **Raiz movida ou copiada:** `data\root.json`, `wb root status|repair|integrate-here` e Ajustes > Raiz. |
| #75 | O zip da release, o guia de instalação nos READMEs e a `0.23.0`. |
| #76 | A raiz falsa e os ajustes que ela pediu, a leitura do PC real, o Sandbox, o estado vazio do modo navegador, o `CLAUDE.md` e este relatório. |
| #77 | O relatório com a `rc.2`, a troca no PC real e a limpeza de fim de fase. |
| #78, #79, #80, #81 | As correções dos testes num PC limpo (seção 5.2). |
| este | O resultado dos critérios 8 e 9. |

Nenhuma dependência nova. Origens novas, aprovadas no plano: o VC++ (`aka.ms` e `download.visualstudio.microsoft.com`) e o `cacert.pem` do `curl.se`. Nenhuma Action nova: o zip sai do `Compress-Archive`.

A pré-release `v0.23.0-rc.1` está publicada: o `SHA256SUMS` confere nos três arquivos, o zip tem `Workbench.exe` e `bin/wb/wb.exe` iguais aos soltos, e o `wb --version` diz 0.23.0. **Ela é anterior às correções deste PR** (seção 3); para o Sandbox, veja a seção 5.

Depois do merge do #76 saiu a `v0.23.0-rc.2`, no commit `3dd73c4`, com as correções da seção 3: o `SHA256SUMS` confere nos três arquivos, o zip (`workbench-0.23.0-rc.2.zip`) tem os dois executáveis iguais aos soltos, e o `wb --version` diz 0.23.0. É a que está no seu PC.

Depois vieram as pré-releases dos testes num PC limpo (seção 5.2): `rc.3` (`825d451`, #78), `rc.4` (`6451189`, #79 e #80) e `v0.23.0-rc.5` (`b75b13d`, #81). Em cada uma, o SHA-256 do zip confere com o `SHA256SUMS`, e o zip tem `Workbench.exe` e `bin/wb/wb.exe`. A `rc.5` é a que passou.

A release final `v0.23.0` saiu à mão em 16/12/2026. A cota do Actions do mês tinha acabado, e o workflow da tag (`492dffa`) não começou. Com o ok do mantenedor, ela leva os executáveis da `rc.5`, conferidos pelo `SHA256SUMS` dela; de `b75b13d` para `v0.23.0`, só mudou este relatório (#82). O zip foi refeito com os mesmos dois arquivos e as mesmas entradas (`Workbench.exe` e `bin/wb/wb.exe`). As notas são as do `notes.ps1`, com uma linha que diz de onde vieram os executáveis.

## 2. Os critérios de aceite

| # | Critério | Situação |
|---|---|---|
| 1 | A raiz e o modo de teste | Testes (`root::tests`, um por lugar) e raiz falsa; a raiz em outro lugar, no PC limpo (seção 5.2). |
| 2 | Raiz vazia e assistente | Testes e simulação (`wb setup --suggested` numa raiz vazia); de ponta a ponta no PC limpo, com downloads, um site em HTTPS e os bancos. |
| 3 | Administrador | Testes com runner e chaves falsas. O agente não elevou nada; o UAC de verdade foi aceito por você no PC limpo. |
| 4 | Opcionais | Testes; as telas, no modo navegador com `?state=empty`, e no PC limpo, que começou sem nada. |
| 5 | Exportar e importar | Testes (iscas e um por tipo de arquivo hostil) e raiz falsa: exportar, importar numa raiz nova e exportar de novo deu o mesmo conteúdo. |
| 6 | Raiz movida | Raiz falsa (seção 4). |
| 7 | Sem o repositório | As dicas citam `wb admin …`. Sobra o comentário do `etc\hosts.workbench` gerado, que ainda cita o script do repositório (seção 6). |
| 8 | O PC real | **Cumprido** em 14/12/2026 (seção 5.1). |
| 9 | Windows limpo | **Cumprido** em 16/12/2026, com a `rc.5`, num segundo PC e não no Sandbox (seção 5.2). |
| 10 | Nada do que existe muda | Seções 2.1 e 2.3. |

### 2.1 Asserções das fases anteriores que mudaram

- `tools::pep514`: a chave da raiz real passa a ser montada com `Layout::real` (modo de teste explícito).
- `doctor::tests`, `doctor::conflicts::tests` e `crates\wb\tests\cli.rs`: as dicas do Git, do Yarn, do serviço do Windows e do nvm citam `wb admin …` no lugar dos `*-ADMIN.ps1` (texto).
- `the_core_of_the_sites_and_databases_stays` virou `…_leaves_and_the_data_stays`: a última versão agora sai e os dados ficam (decisão 7 do plano).

Como foi levantado: as linhas removidas ou mudadas, desde antes da fase, nos `tests.rs`, nos `crates\*\tests` e nos módulos `mod tests` dentro dos arquivos.

### 2.2 Telas

Prints no modo navegador, nos dois idiomas e nos dois temas: o assistente (PR 6), exportar, importar e a raiz (PR 7 e PR 8) e, neste PR, as telas com `?state=empty`; `overflow.txt` e `contrast.txt` limpos. **O `?state=empty` é parcial:** ele esvazia as listas de versões instaladas, os sites, os projetos e os bancos, mas os catálogos, a integração e alguns cartões continuam com os dados de exemplo (uma tela diz "Nenhuma versão" e, abaixo, "Mais nova instalada"). Ele mostra que as telas abrem sem nada instalado; não é a prova de uma raiz vazia de verdade, que é do Sandbox. Três falhas vistas eram dos dados de exemplo (Bancos, Perfil do PHP e os serviços do Painel), não do app. Pelo agente, nenhuma tela foi conferida no app compilado. O assistente, os diálogos nativos da primeira execução, a bandeja e a segunda raiz foram vistos por você no PC limpo (seção 5.2).

### 2.3 Conferências deste PR

- No PC: `cargo fmt --check` e `clippy -D warnings` limpos; `npm run typecheck` sem erros; `texts.mjs check|parity` com 0 (2820 chaves); `check-unchanged` (nomes do Tauri e perfil) só com nomes novos, nenhum removido.
- **Suíte completa local:** na primeira vez o sistema a interrompeu por falta de memória. Rodada de novo depois do merge, com 4 jobs e 4 threads: 609 testes passaram, 0 falharam, 13 ignorados (os `real_*`); o `npm run build` também passou (só o aviso de sempre, do tamanho do chunk). O critério 10 fica conferido no PC e no CI.

## 3. O que a raiz falsa achou (corrigido neste PR)

- Refazer a integração reescrevia o `etc\nginx` sem `nginx -t`. Agora testa antes de qualquer mudança e recusa o reparo inteiro.
- O `Workbench.exe` ignorava `--root=X` (só `--root X`).
- Uma cópia não listava as junções de linha do Python (`bin\python\3.13`).
- Sem o `etc\sites.json`, o exportado saía sem a raiz `{root}/www`.
- Três dicas ainda citavam scripts do repositório.

## 4. A raiz falsa (`scripts\phase23\fake-root.ps1`)

Com cópias das versões instaladas, sem rede, em `%TEMP%\workbench-tests\phase23`:

- **Movida:** `wb root status` lista o que aponta para o lugar antigo; depois do `repair`, o `wb doctor` fica com os mesmos achados, nenhum arquivo conferido cita a pasta antiga, o PATH falso é atualizado e nada é removido. O desfazer volta a "movida".
- **Cópia:** o reparo não toca na original.
- **Junções:** `Copy-Item` e `robocopy /E` transformam as junções `current` em pastas comuns (o reparo as lista). `robocopy /E /SJ` mantém as junções, e o reparo as aponta para a cópia. Os READMEs dizem isso. A cópia pelo Explorer não foi testada.
- **Outro PC:** o plano pede `wb ssl init --replace`, as senhas dos bancos, o DNS e o VC++, e nada muda sozinho.
- **Exportar → importar → exportar:** iguais (fora `exportedAt`, `exportedBy` e `shellHook`, que o importar nunca instala). Na raiz do teste, já com versões, as portas diferentes pediram `--replace`.
- **80 caracteres:** PHP, Node, Python, Nginx, MySQL 8.4.13 e PostgreSQL 18.7 rodam; um venv e o pip funcionam. Este PC tem `LongPathsEnabled=1`, então isso prova pouco: a conferência de verdade é no Sandbox.

```powershell
cargo test --workspace
.\scripts\phase23\fake-root.ps1 -Action Setup    -Exe <Workbench.exe> -WbExe <wb.exe> -Apply
.\scripts\phase23\fake-root.ps1 -Action Scenario -Exe <Workbench.exe> -WbExe <wb.exe> -Apply
.\scripts\phase23\fake-root.ps1 -Action Length   -Exe <Workbench.exe> -WbExe <wb.exe> -Apply
.\scripts\phase23\fake-root.ps1 -Action Cleanup  -Apply
```

## 5. Os critérios feitos por você

### 5.1 O PC real (critério 8)

Feito em 14/12/2026, com o seu ok:

- Leitura logo antes da troca: 205 itens, 0 diferenças contra a primeira.
- `C:\workbench\Workbench.exe` e `C:\workbench\bin\wb\wb.exe` trocados pelos do `rc.2`, com o Workbench fechado. Leitura depois: 0 diferenças. Para voltar, há os da 0.22.0 no GitHub.
- `wb root status`: raiz `C:\workbench`, integrada ela mesma, "no record yet" (o `data\root.json` é gravado quando o app abrir).
- `wb doctor`: 0 erros; o aviso `dns-not-responding` é de a bandeja estar fechada, e a nota é o `sqlite3` de 32 bits do Android.
- Exportado em `C:\Users\Public\wb-sandbox\export.json`: sem nome de usuário ou do PC, caminho absoluto, senha ou token; de fora, um arquivo do `etc\nginx\extra`. A simulação do importar na própria raiz diz "Nothing to change".

Depois, você abriu o Workbench:

- O assistente não apareceu, como esperado numa raiz já configurada.
- `wb root status`: `in place`.
- `real-root-check.ps1 -Action Compare` contra a leitura de antes da troca: a única diferença é o `data\root.json`, gravado ao abrir.

### 5.2 Um Windows limpo (critério 9)

**O Windows Sandbox não abriu neste PC.** A janela perdia a conexão uns 20 segundos depois de abrir, em toda tentativa: com e sem placa de vídeo, sem rede, sem o Windhawk, depois de reiniciar, de desligar e ligar o recurso e do DISM. Lendo os logs de dentro de um Sandbox aberto pelo `wsb`, sem janela, a causa apareceu:

- o `dwm.exe` de dentro do Sandbox trava a cada 2 segundos mais ou menos, no `udwm.dll` 10.0.26100.10248, com o código `0xc00001ad`;
- depois de uma sequência de travamentos, o Windows derruba a conexão (motivo 16);
- o `udwm.dll` e o `dwmcore.dll` 10248 vieram num update de 11/12/2026, e o Sandbox usa os arquivos do Windows do PC. No próprio PC, o `dwm.exe` não travou nenhuma vez.

É um defeito do Windows desta compilação (10.0.26300, de testes), não do Workbench nem do `.wsb`. Não foi corrigido: o critério foi feito num **segundo PC, com um Windows limpo**, por você, à mão, com o roteiro abaixo. O `LongPathsEnabled` dele é 0.

| Rodada | O que se viu | Correção |
|---|---|---|
| `rc.2` | O assistente não abria (o script de início da janela dava erro antes de dizer a página); o zip extraído em `C:\workbench` perguntava onde fica a raiz. | #78 |
| `rc.3` | Novo projeto Laravel + React com pnpm falhava (`ERR_PNPM_IGNORED_BUILDS`); `composer` e outras ferramentas não achados nos terminais abertos antes da integração; o terminal do Painel com "a versão 8.5.13 não está em bin\php"; `node-ca-env-missing` depois do assistente; uma segunda raiz com cerca de 20 achados de PATH; o caminho de 80 caracteres empurrando a barra lateral. | #79 |
| `rc.3` | Pedidos: o gerenciador instalado como padrão (decisão de 15/12/2026), a senha dos bancos no assistente, os dois cartões "Começar do zero" e "Importar configurações", um passo próprio para importar e o progresso geral. | #80 |
| `rc.4` | A barra do importar parada em cerca de 70%; o MySQL e o PostgreSQL importados sem dados; o aviso do `gitconfig` do Git; downloads do PostGIS e do Mailpit caindo na rede; `npm` bloqueado pela política de execução `Restricted` (decisão de 16/12/2026: o Workbench não a grava). | #81 |
| `rc.5` | Nada falhou. | — |

O que funcionou já na `rc.3` e foi mantido: o SmartScreen não apareceu; o site em HTTPS abriu no Chrome com o certificado certo; os bancos foram listados, criados, excluídos e conectados ao projeto; o importar em caminho de 80 caracteres rodou.

O roteiro, como foi escrito para o Sandbox (a pasta `C:\Users\Public\wb-sandbox`, no lugar do `%USERPROFILE%\Downloads\wb-sandbox` do plano, fica para quem tiver um Sandbox funcionando; o `.wsb` é versionado e precisa de um caminho fixo, sem o nome de ninguém):

**1ª abertura**
- Extrair o zip em `C:\workbench` e abrir o `Workbench.exe`: anote o que o SmartScreen mostrar.
- Assistente com a stack sugerida; anote o UAC (DNS e VC++).
- No meio do assistente, saia do Workbench e abra de novo: ele oferece retomar.
- Um site respondendo em HTTPS e um banco criado.
- `wb doctor` sem erros; os terminais abrem sem o `wt.exe`.
- O menu da bandeja e os textos das telas.
- Um `Workbench.exe` solto (fora de uma raiz) pergunta onde criar a raiz.
- Recusar um pedido de administrador: nada muda e o resto funciona.

**2ª abertura**
- Antes, confira `LongPathsEnabled` = 0: `Get-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem LongPathsEnabled`.
- Extrair numa pasta com **exatamente 80 caracteres** (`("C:\wb" + "\x" * 37).Length` dá 79; ajuste o último nome).
- Importar o `export.json`.
- `python -m venv` e `pip --version` nele; `pnpm install` num app.
- `wb --version` e `wb doctor` pelo `bin\wb`: nenhuma `C:\workbench` é criada. (Um `wb.exe` solto, fora de `bin\wb`, usa `C:\workbench` por desenho.)

## 6. Desvios do plano (aprovados pelo mantenedor em 16/12/2026)

- O reparo **reescreve o texto** dos arquivos gerados (`php.ini`, `my.ini`, Nginx, `hook.ps1`, npmrc) em vez de gerá-los de novo: mantém o que foi escrito à mão e não roda nada.
- Os serviços são parados por quem usa; o reparo não os para.
- Ficam só listados, para você refazer: junções do `node_modules`, ferramentas do uv, globais do pnpm, outros scripts do Python e os venvs.
- Um Novo projeto ou um assistente parados (`tmp\staging`) continuam citando a pasta antiga.
- O grupo dos Ajustes é "Raiz", à parte de "Exportar e importar".
- A CLI passou a rodar numa thread com pilha de 8 MB (a de depuração estourava).
- O assistente ficou menor que o esboço: sem os atalhos do último passo, sem o tamanho total e a lista do registro no resumo, sem "Cancelar" no andamento, sem limite de 5 s na detecção; o `wb setup --apply` roda no processo da CLI; o gancho do terminal fica nos Ajustes.
- O importar não cria a CA nem a regra do DNS e não instala o VC++; os nomes de extensão são conferidos pela forma. Os bancos ele cria desde o #81: quando instala o MySQL ou o PostgreSQL sem dados, pede a "Senha dos bancos", como o assistente.
- A política de execução do PowerShell não é gravada (regra 1): os terminais do app rodam com `-ExecutionPolicy RemoteSigned`, e o achado `node-scripts-blocked` dá o comando.
- O comentário do `etc\hosts.workbench` gerado ainda cita `scripts\phase9\hosts-ADMIN.ps1`; mudá-lo alteraria o arquivo gerado do seu PC.
- A `0.23.0` entrou no PR 9 (a tag `rc` precisa bater com ela).
- A pasta do Sandbox (seção 5.2).
- O critério 9 foi feito num segundo PC limpo, à mão, e não no Windows Sandbox (seção 5.2).

## 7. Riscos que sobram

- O `Workbench.exe` elevado fica numa pasta que o usuário escreve e é "editor desconhecido" até a assinatura (fase 24).
- Testes de tempo ou de socket que falham de vez em quando: `dns_and_the_ca_outside_the_browsers` (suíte em paralelo), `a_terminate_ends_the_whole_tree` (no CI) e os 4 de socket do `web::dns` (falharam uma vez na suíte completa local, durante o #80, e passaram em 3 novas rodadas).
- O Windows Sandbox desta compilação do Windows não abre (seção 5.2); o `docs\sandbox\workbench.wsb` não foi usado de ponta a ponta.
- Uma instalação enfileirada depois que um importar começou não é segurada.

## 8. Limpeza de fim de fase (feita em 14/12/2026, com o seu ok)

| Item | Motivo | Como saiu |
|---|---|---|
| `target\` (28 GiB) | é refeito pelo build | `cargo clean` |
| `dist\` (1,2 MB) | saída do `npm run build` | Lixeira |
| `src-tauri\gen\` (0,3 MB) | refeito pelo Tauri | Lixeira |

Os dois últimos estão no `.gitignore`. Arquivos versionados sem uso: nenhum achado (cada arquivo de `scripts\`, `docs\design` e `docs\sandbox` é citado pelo nome em outro arquivo).

Ficam: `scripts\phase1\05-system-path-ADMIN.ps1` (substituído pelo `system-path-php`, mas tem o `-Undo` do que foi aplicado no seu PC e é citado nos relatórios), `graphify-out\` e `.claude\` (das suas ferramentas). Branches: só a `main`; o deste PR sai depois do merge.

Os branches dos PRs #77 a #81 saíram depois de cada merge; em 16/12/2026, só a `main`, local e remota.

Fora do repositório: as raízes falsas do `%TEMP%` saem pelo `-Action Cleanup`; as leituras do PC real em `%TEMP%\workbench-phase23` têm o seu PATH e podem ser apagadas agora que o critério 8 passou.
