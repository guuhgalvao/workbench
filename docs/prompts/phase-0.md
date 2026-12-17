# Fase 0 — Preparação e diagnóstico

Vamos começar o projeto Workbench. Leia `CLAUDE.md` e a seção "Fase 0" de `docs/plan.md`.

## Etapa 1 — Investigação (somente leitura)

Esta fase inteira é de leitura. Execute as 6 tarefas da Fase 0 do plano usando apenas comandos que não alteram nada fora deste repositório. Em especial:

- Leia o PATH direto do registro (`HKCU\Environment` e `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment`), mostrando o valor bruto e o tipo (`REG_SZ`/`REG_EXPAND_SZ`). Não use `$env:Path`, que vem expandido e misturado.
- Para os downloads, consulte só o `releases.json`, as listagens de diretório e os arquivos de checksum. Não baixe zips.
- Para VC++ e WebView2, use o registro ou `Get-ItemProperty`; não rode instaladores.

## Etapa 2 — Relatório

Escreva `docs/reports/phase-0.md` com:
1. Estado do PATH (usuário e sistema), `where php`, `where composer`, `COMPOSER_HOME`, conteúdo de `%APPDATA%\Composer`.
2. Inventário de `bin\php`, confirmando ou corrigindo a seção "Estado atual" do plano.
3. Personalizações de cada php.ini em relação ao `php.ini-development` (ou `-production`) da mesma versão, marcando as que NÃO estão em `docs/spec/profile.json`.
4. Pré-requisitos: o que existe, a versão, e o que eu preciso instalar (com o comando `winget` sugerido, sem executar).
5. Downloads: URL, tamanho e SHA-256 de cada item da tabela de versões-alvo, do msgpack 3.0.1 NTS e do `cacert.pem`, com qualquer item ausente destacado.
6. Divergências com o plano e perguntas para mim.

## Critérios de aceite

- Os 6 itens estão no relatório.
- `git status` mostra mudanças apenas dentro deste repositório.

## Limites

- Não instale nada, não altere PATH, registro, php.ini ou qualquer arquivo fora do repositório.
- Se algum comando pedir administrador, pare e me diga qual e por quê.

## Entrega

Inicialize o git se ainda não existir, faça commit do relatório (`docs: add phase 0 diagnostic report`) e pare.
