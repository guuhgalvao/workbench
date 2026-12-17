# Como contribuir com o Workbench

*[Read in English](CONTRIBUTING.md)*

O Workbench é código aberto, sob a [licença MIT](LICENSE); ao contribuir, você concorda que a sua contribuição fica sob ela também. Qualquer pessoa contribui a partir de um fork; os colaboradores com acesso de escrita são convidados pelo mantenedor. Este guia é o combinado de como trabalhamos juntos. As regras detalhadas do projeto (arquitetura, regras invioláveis, os comandos de cada módulo) estão no [CLAUDE.md](CLAUDE.md), que vale para pessoas e agentes de IA.

## Fluxo

1. **Faça um fork do repositório** (ou, como colaborador, use o próprio) e **crie um branch a partir da `main`**, com o nome `tipo/assunto-curto` (por exemplo `feat/composer-versions`, `fix/junction-swap`, `docs/readme`).
2. **Commits pequenos**, com mensagens em inglês no formato [Conventional Commits](https://www.conventionalcommits.org/pt-br/): `feat:`, `fix:`, `refactor:`, `test:`, `docs:`, `ci:`, `build:`, `chore:` (o escopo é opcional: `fix(nginx): ...`; `!` marca uma mudança incompatível). As notas da release saem desses assuntos.
3. **Abra um pull request para a `main`** pelo modelo. Mantenha-o focado e diga como testou.
4. **O CI tem de ficar verde.** Ele roda em todo pull request (`.github/workflows/ci.yml`): formatação, TypeScript e o build do front no Linux, depois clippy e os testes no Windows. Mudanças só em `docs/` ou em arquivos Markdown rodam só o primeiro job (o que mudou e a varredura do público); os outros são pulados e contam como aprovados. Um pull request de quem não é colaborador do repositório espera o mantenedor aprovar cada execução do CI.
5. **Uma revisão do mantenedor** (`CODEOWNERS`) antes do merge.
6. **Squash merge.** O título do pull request vira o commit na `main`, então também segue os Conventional Commits. O branch é apagado depois do merge.

O GitHub impõe estas regras na `main` (rulesets): o pull request é obrigatório, as verificações do CI têm de passar num branch atualizado com a `main`, o histórico fica linear, e o force push e apagar a `main` são recusados. Só o mantenedor cria as tags `v*`.

## Antes de abrir um pull request

Na raiz do repositório, em PowerShell (os requisitos estão no [README](README.pt-BR.md)):

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck
```

O `npm run dev` mostra a janela num navegador com dados de exemplo (`src/lib/mock.ts`); o `npx tauri dev` roda o app de verdade.

## Regras para todos

Vêm do `CLAUDE.md`, que tem a lista completa:

- **Idioma:** código, identificadores, nomes de arquivo, chaves JSON, saída da CLI e mensagens de commit em inglês; a interface do app, o plano, os relatórios e os prompts das fases em português do Brasil. O README e este guia têm versão em inglês e em português.
- **Nenhuma dependência nova** (crate, pacote npm, GitHub Action) e **nenhuma origem de download nova** sem a aprovação do mantenedor. Os downloads vêm só das origens listadas no `CLAUDE.md` (regra 5) e são conferidos pelo SHA-256 ou pelo checksum publicado.
- **A stack e a arquitetura não mudam sem aprovação** (Tauri 2, React 19, o processo da bandeja primeiro, junções para as versões, tudo em `C:\workbench`).
- **Nunca escrever no PATH do sistema (`HKLM`) nem usar `setx`.** O PATH do usuário mantém o tipo de valor e as `%VARS%` não expandidas, com backup antes.
- **Nada em `C:\workbench` é apagado** fora das remoções que o próprio app oferece (a Limpeza, a remoção de versões, a exclusão de projeto), que perguntam antes e usam a Lixeira onde as regras mandam.
- **Nunca editar um `php.ini` sem backup datado e sem mostrar o diff antes.**
- **Administrador só para uma lista fechada de ações:** o app pede o administrador ao Windows (UAC) só para as ações do `admin::Action`, cada uma quando quem usa pede, com a simulação antes, o backup e o desfazer; o lado elevado roda só os scripts embutidos no `Workbench.exe`. Os mesmos scripts existem como `scripts\phase*\*-ADMIN.ps1` (simulação por padrão, `-Apply`, `-Undo`). Um agente de IA nunca roda nada elevado: prepara o plano e pede a quem está no PC.
- **Os testes usam chaves e pastas falsas:** chaves em `HKCU\Software\WorkbenchTest\...` e raízes em `%TEMP%\workbench-tests`, nunca o PATH real, o `bin\php` real ou a Lixeira (`--root`, `--trash-dir` e as outras flags ocultas de teste).
- **Os scripts rodam no Windows PowerShell 5.1**, são só ASCII e só alteram o sistema com `-Apply`.
- **Nenhum segredo e nada pessoal** no repositório, nos logs, nos prints ou no CI: senhas passam pelo DPAPI, por variáveis de ambiente ou pela entrada padrão, nunca pela linha de comando; caminhos usam `%USERPROFILE%`, e os dados de exemplo usam nomes inventados. O CI roda o `scripts/phase24/public-scan.mjs` em todo pull request.

## Versões e releases (mantenedor)

- A versão segue o SemVer; cada fase sobe o minor, e as correções sobem o patch. O `scripts/release/bump-version.ps1 -Version x.y.z` simula, e com `-Apply` troca o `Cargo.toml`, o `Cargo.lock`, o `package.json` e o `package-lock.json` juntos.
- Uma tag `v*` na `main` roda o `.github/workflows/release.yml`: compila o `Workbench.exe` e o `wb.exe`, junta os dois num zip com a estrutura de uma raiz (`workbench-<versão>.zip`), grava os avisos de terceiros (`scripts/release/notices.mjs`) e o `SHA256SUMS`, e publica a release com as notas do `scripts/release/notes.ps1`. Uma tag com hífen (`v0.16.0-rc.1`) vira pré-release.

## Issues

Use os modelos (bug ou ideia). Num bug, a saída do `wb doctor` e os passos para reproduzir ajudam mais; tire senhas, tokens e caminhos pessoais antes de publicar. Um problema de segurança vai pelo [SECURITY.md](SECURITY.md), não por uma issue.
