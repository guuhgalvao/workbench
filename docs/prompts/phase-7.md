# Fase 7 — Node.js (Node, npm e pnpm)

Leia antes:
- `CLAUDE.md`;
- em `docs/plan.md`, a seção "Fase 7" e a "Fases seguintes", acima dela (as regras que valem para todas as fases);
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-5.md`: catálogo, downloads conferidos, instalação atômica, fila da bandeja;
  - `phase-6.md`: grupos da bandeja e da barra lateral, e os ajustes de 20/11.

A fase 7 reaproveita quase tudo da fase 5. O ponto de partida é ver o que dá para generalizar no núcleo, e não copiar.

## Etapa 1 — Investigação e plano (somente leitura)

**Estado atual do Node neste PC**
- O nvm-windows: `C:\workbench\nvm`, o symlink `C:\workbench\nodejs`, as versões instaladas e as variáveis `NVM_HOME` e `NVM_SYMLINK`.
- O que está no PATH do sistema e no PATH do usuário, e em que ordem.
  - O PATH do sistema vem antes do do usuário. Enquanto o nvm estiver no do sistema, `bin\node\current` no do usuário não ganha.
- O pnpm avulso em `%LOCALAPPDATA%\pnpm`.
- Se o Node 16 MSI em `C:\Program Files\nodejs` ainda existe (a fase 0 previa que você o desinstalasse).
- Onde ficam hoje os pacotes globais e o cache do npm.

**Catálogo e downloads**
- Confira o `index.json` de `nodejs.org/dist` (LTS, Current, `win-x64-zip`) e o `SHASUMS256.txt` de cada versão.
- Proponha como o `catalog` e o `download` da fase 5 passam a servir PHP e Node: cache, retomada, SHA-256, `manifest.json`, Lixeira.

**Instalação e troca**
- Instalação atômica em `bin\node\node-v<versão>-win-x64` (staging + rename).
- A junção `bin\node\current`: proponha como o módulo `junction` e o `php::use_version` viram algo comum às duas linguagens, sem mudar o comportamento do PHP.

**npm**
- Confira onde o npm grava os globais por padrão no Windows (`prefix`) e como deixá-los por versão, dentro da pasta da versão, como faz o nvm.
- Confira também como pôr o cache em `data\npm-cache`.
- Diga em qual `npmrc` isso fica: o embutido do npm ou o global do prefixo.
- Nada pode ir para `%APPDATA%` por obra do Workbench.

**pnpm**
- Compare as duas opções do plano, que estão na seção "Decidir" abaixo.
- Inclua o `corepack`, que sai do Node a partir da 25.

**Integração**
- `bin\node\current`, e `PNPM_HOME` se for a opção (a), entram em "Integrar a este PC", em "Desconectar" e no Diagnóstico, com backup do `HKCU\Environment`.
- A ordem das entradas no PATH do usuário importa.

**Migração do nvm-windows**
- A lista do que sai e para onde: `_archive\nvm`, nunca apagar.
- O esboço do script elevado que você roda:
  - tira `C:\workbench\nvm`, `C:\workbench\nodejs`, `NVM_HOME` e `NVM_SYMLINK` do ambiente do sistema;
  - faz backup antes;
  - simula por padrão, aplica só com `-Apply` e desfaz com `-Undo`.
- Diga se o pnpm avulso sai do PATH do usuário, também sem apagar nada.

**Janela, bandeja e CLI**
- O esboço da tela Node (instaladas, disponíveis, fila, atualizar, Lixeira) e do submenu Node na bandeja. Ele entra no grupo previsto na fase 6, e "Node" deixa de ser "em breve" na barra lateral.
- Os comandos `wb node …` e `wb pnpm …`.
- Como "Abrir terminal" detecta `.nvmrc`, `.node-version` ou `engines.node`.

**Origens novas de download** (regra 5)
- `nodejs.org` e, se for a opção (a) do pnpm, `github.com` mais o host para onde os downloads de release redirecionam.
- Só entram com a minha aprovação. A regra 5 do `CLAUDE.md` muda no mesmo commit.

**Decidir** — traga a sua recomendação para cada um:
1. Conferir também a assinatura GPG do `SHASUMS256.txt.asc`.
   - Se precisar de um crate novo, isso é dependência fora da lista e precisa da minha aprovação.
2. pnpm:
   - (a) gerenciado à parte pelo Workbench (`bin\pnpm\<versão>`, junção `bin\pnpm\current`, `PNPM_HOME` e store em `data\pnpm`);
   - (b) `npm i -g pnpm` em cada versão do Node.
3. Se a v16.20.2 ainda precisa ser reinstalada, além da v24.16.0.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o núcleo primeiro, com o que for comum ao PHP, sem mudar o comportamento dele;
  2. depois o Node, com testes em raiz falsa e chaves falsas (catálogo e zips locais, como o `fake_catalog` da fase 5);
  3. depois a CLI;
  4. depois a janela e a bandeja.
- Os testes da fase 5 e da fase 6 têm de continuar passando. Rode também a simulação de `wb php apply-profile` nas 6 versões reais: tem de continuar "Nothing to do".
- O download real só entra no fim, numa raiz falsa (`scripts\phase7\fake-root.ps1`, no modelo do da fase 6), com a minha confirmação.
- O script elevado de migração é gerado, explicado e entregue para eu rodar. Você não o executa (regra 4).
- Chaves falsas gravadas pelo seu shell não aparecem para o `Workbench.exe` da minha sessão (relatório da fase 4, seção 4.7). Para testar a janela, eu rodo o `Setup` no meu PowerShell.
- A pasta `target\` foi para a Lixeira em 20/11: o primeiro build recompila tudo e demora alguns minutos.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`. No PowerShell 5.1, um `-m` com aspas quebra, e o `Set-Content` põe BOM.
- O visual da tela Node segue o das telas PHP e Perfil do PHP. A aprovação final é minha, no app rodando.

## Critérios de aceite

Os da Fase 7 em `docs/plan.md`.

## Limites

- Nada que exija administrador: o script elevado sou eu que rodo.
- Nunca escrever no PATH do sistema. No do usuário, só com backup antes e preservando o tipo do valor.
- Nada é apagado em `C:\workbench`. O que sai de uso vai para `_archive`, e as sobras de operações vão para a Lixeira, como na fase 5.
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.
- Pacotes globais e cache do npm nunca em `%APPDATA%` ou `%LOCALAPPDATA%` por obra do Workbench.

## Entrega

`docs/reports/phase-7.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase 8.
