# Fase 22 — Relatório: conflitos e versões por projeto (0.22.0)

> Os commits, os números de PR e de run e as releases citados aqui são do repositório anterior (privado), de antes da abertura na fase 24.

11/12/2026. Plano aprovado: `docs/plan.md`, "Fase 22".

## 1. O que foi feito, por PR

| PR | O quê |
|---|---|
| #60 | A seção "Fase 22" do plano e as regras do `CLAUDE.md` (a regra 8 com o perfil do PowerShell, a escrita do `.workbench.json` e o item de arquitetura). |
| #61 | **Conflitos:** o grupo "Conflitos" no Diagnóstico, os códigos `conflict-*`, o dono classificado nas dicas de porta (Docker, `http.sys`, Laragon, serviço do Windows), o cartão do Painel, `wb conflicts [--json]` e `scripts\phase22\windows-service-ADMIN.ps1`. |
| #62 | **Versões por projeto:** o `projects::versions` (um resolvedor só), o `.workbench.json`, o PHP fora dos sites, o Bun e o Deno, `wb project versions\|pin`, `wb php\|bun\|deno which`, as etiquetas e o "Fixar versões…" da tela Projetos e o terminal do app pelo resolvedor. |
| #63 | **Gancho do terminal:** `wb shell hook show\|install\|remove\|undo`, `wb shell env`, o `etc\shell\hook.ps1`, os Ajustes > Terminal, o teste num PowerShell filho, o `fake-root.ps1`, os READMEs e a `0.22.0`. |

Nenhuma dependência e nenhuma origem nova. O crate `windows` ganhou duas *features* (`Win32_System_Com` e `Win32_UI_Shell`), para achar a pasta Documentos.

## 2. Como validar

```powershell
cargo test --workspace                                  # 526 testes, com o gancho num PowerShell filho
.\scripts\phase22\fake-root.ps1 -Action Setup -Apply    # copia as versões instaladas, sem rede
.\scripts\phase22\fake-root.ps1 -Action Scenario -Apply
.\scripts\phase22\fake-root.ps1 -Action Launch          # feche antes o Workbench da bandeja
.\scripts\phase22\fake-root.ps1 -Action Cleanup -Apply
```

No PC real, só leitura: `wb conflicts`, `wb project versions <projeto>`, `wb shell hook` e `wb shell env <pasta>`.

### Os critérios de aceite

- **Conflitos, versões e gancho:** cobertos pelos testes (`doctor::conflicts`, `projects::versions`, `shell`, `crates\wb\tests\shell_hook.rs`) e pelo cenário da raiz falsa.
- **Uma falha do `wb` no gancho** não tem teste automático; conferida à mão na raiz falsa: o PATH e o `JAVA_HOME` ficam como estavam (inclusive as versões do projeto anterior, até a próxima troca de pasta) e sai uma linha curta. Sem o `wb.exe`, o gancho não faz nada e não diz nada.
- **Tempos do gancho** (raiz falsa, 8 sessões):

  | Medida | Resultado | Meta do plano |
  |---|---|---|
  | Primeira troca de pasta da sessão | 141 a 164 ms (cerca de 1,1 s na primeira vez de um `wb.exe` recém-copiado) | 80 ms: **não atingida** |
  | Trocas seguintes (40 amostras) | mediana 38 ms, p90 52 ms, máximo 63 ms | 80 ms |
  | Prompt sem troca de pasta | 0,3 a 0,5 ms | 1 ms |

- **`check-unchanged.ps1 -Action Compare`** contra a `main` de antes da fase: só o esperado (os testes novos; `wb conflicts`, `wb shell` e os `which`/`versions`/`pin` novos no `--help`; os comandos do Tauri novos; os códigos novos; os textos; as mensagens de porta, mudadas no #61). As saídas da CLI, o perfil e os avisos do `cargo doc` saíram iguais.
- **Prints:** o Painel, o Diagnóstico, os Projetos e os Ajustes, nos dois idiomas e nos dois temas, sem transbordo nem contraste baixo. Os estados "instalado" e "desatualizado" do grupo Terminal não têm print.

## 3. Diferenças em relação ao plano

**Conflitos (#61)**
- Não há o evento `conflicts-changed`: o `services-changed` já dispara nos mesmos momentos.
- O IIS é detectado só pelo `W3SVC` (o `WAS` não escuta porta).
- "Copiar o comando" aparece também nos achados `system-path-*`.

**Versões (#62)**
- Não há o comando `get_project_versions`: as versões vêm no `get_projects`.
- Os códigos são `bun-version-missing` e `deno-version-missing` (e não `bun-missing`/`deno-missing`).
- O "Rodar" passou a pôr o PHP do `require.php` numa pasta que não é site e o Bun do `packageManager`.

**Gancho (#63)**
- A primeira troca de pasta passa da meta (tabela acima). É a partida a frio do `wb.exe` e do PowerShell: um cache não a tiraria.
- Não há a flag oculta `--profile`: o `--home` da raiz falsa já cobre.
- As entradas movidas vão para logo antes da que as esconde, e não para o começo, para as pastas de um terminal do app continuarem à frente.
- Um site com o PHP "ativo" não acrescenta nada. As notas do gancho são em inglês, como a CLI.
- O `undo` de um perfil que não existia o deixa vazio (nada é apagado).
- A política de execução é lida do registro, sem abrir um PowerShell.
- O diff do perfil sai sem linhas de contexto: nenhuma outra linha dele é mostrada.

## 4. O que se achou pelo caminho

- O `CLAUDE.md` e os READMEs tinham caminhos sem as barras invertidas, gravados assim por commits de documentos (o #60 e um da 0.20.1). Corrigidos no #63; as linhas da fase 7 do `docs/plan.md`, no PR deste relatório.
- Um Vite deste repositório (`npm run dev`) está aberto na porta 1420 desde 10/12/2026, sem o processo que o criou (PID 8896). Não foi encerrado.

## 5. No PC real

11/12/2026, com o ok do mantenedor para cada item, nesta ordem:
1. **Executáveis:** com a bandeja fechada por ele, o `Workbench.exe` e o `wb.exe` da 0.22.0 (compilados da `main` em `99f3502`) foram copiados para `C:\workbench`, conferidos pelo SHA-256.
2. **`wb project versions`:** só no projeto de teste escolhido: o PHP é o do site e nada mais é pedido. Nenhum `.workbench.json` foi criado.
3. **Gancho:** simulado e instalado no perfil do Windows PowerShell, que não existia (backup em `data\backup\20261211-141935-shell-hook`). Num PowerShell novo, com o PATH do registro, o `sqlite3` do Workbench vem antes do de 32 bits do Android. O primeiro prompt levou 230 ms (logo depois da cópia do `wb.exe`) e a troca seguinte, 60 ms. A troca de versão por um arquivo do projeto não foi testada no PC real (o projeto de teste não pede nada); está coberta pela raiz falsa.

4. **Release:** a tag `v0.22.0` (anotada, em `99f3502`) e a release `v0.22.0`, com o `Workbench.exe`, o `wb.exe` e o `SHA256SUMS` (o `wb.exe` baixado confere com ele).

`wb conflicts`: nenhum erro nem aviso; uma nota (`sqlite-system-shadowed`, o `sqlite3` de 32 bits do Android). O `windows-service-ADMIN.ps1` não tem o que fazer neste PC.

## 6. Limpeza de fim de fase

Aprovada pelo mantenedor em 11/12/2026. No repositório, nada sem uso: os arquivos novos são importados, compilados ou citados.

| Item | O que se fez |
|---|---|
| `target\` (16,6 GB) | `cargo clean`, depois da cópia dos executáveis |
| `%TEMP%\workbench-phase22-unchanged` (a base da comparação e os prints) | Lixeira |
| `%TEMP%\workbench-tests\phase22` e as chaves `HKCU\Software\WorkbenchTest\phase22` | `fake-root.ps1 -Action Cleanup` (Lixeira) |
| Os branches `feat/project-versions` e `feat/shell-hook` | Apagados: PRs mesclados, sem commit além do mesclado |
