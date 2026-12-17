# Fase 4 — Relatório: janela

Data: 16/11/2026.

**Resultado:** todos os critérios de aceite da fase 4 foram cumpridos. O visual, o ícone e "Iniciar com o Windows" foram aprovados por você no app rodando.

- **Janela:** barra lateral, tela PHP com cartões de versão que expandem, Diagnóstico com correções e Ajustes. Visual do app Configurações do Windows 11, com Mica, cor de destaque do sistema e tema claro/escuro acompanhando a troca ao vivo.
- **Ícone definitivo:** bancada branca sobre o quadrado azul (seção 1.5).
- **Executáveis instalados:**
  - `C:\workbench\Workbench.exe` e `C:\workbench\bin\wb\wb.exe` foram substituídos pelo build da fase 4, com o hash conferido.
  - Os da fase 3 foram movidos para `C:\workbench\_archive\workbench-exe-phase3\` e `C:\workbench\_archive\wb-exe-phase3\`.
- **Testes:**
  - `cargo test --workspace` passa com 87 testes: 75 no núcleo, 11 na CLI e 1 no app. Eram 78 no fim da fase 3.
  - Rodei a suíte 5 vezes seguidas, sem falha, depois da correção da seção 4.9.
  - `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` e `npm run build` passam.
- **Estado final:** a junção está na 8.4.27, como no começo da fase, e "Iniciar com o Windows" está desligado.

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. O que existe

### 1.1 Núcleo (`workbench-core`)

| Módulo | Novidade |
|---|---|
| `doctor` | Agrupamento das checagens e dados estruturados para a UI (detalhe abaixo da tabela). |
| `profile` | `build_report`: uma versão contra o perfil, extensão por extensão. |
| `autostart` (novo) | Valor `Workbench` na chave `Run` do usuário: `status`, `enable`, `disable`. |
| `layout` | `workbench_exe()` = `<raiz>\Workbench.exe`. |
| `error` | `AutostartOther { command }`: o valor aponta para outro caminho. |

- **`doctor`:**
  - `Check`: 7 grupos (`builds`, `junction`, `system-path`, `user-path`, `composer-home`, `vc-runtime`, `profile`).
  - `report()` devolve cada grupo com o estado (`ok`, `warning` ou `error`), um detalhe para o resumo (número de versões, versão ativa, `COMPOSER_HOME`, versão do VC++) e os achados. Os grupos sem problema também entram, porque a tela mostra todas as checagens.
  - Cada `Finding` ganhou `check`, `subject` (o caminho, a entrada ou a versão) e `deviation` (a diferença do perfil, estruturada). Assim a UI monta o texto em português sem traduzir a mensagem em inglês da CLI.
  - `Fix` agora também é desserializável, porque a janela o manda de volta ao app.
- **`profile::build_report`:**
  - Para cada uma das 18 extensões do perfil, diz se está ativa, embutida, faltando, ou embutida mas com uma linha `zend_extension=` sobrando.
  - Lista à parte as extensões fora do perfil e as outras diferenças (valores, linhas a comentar, php.ini ausente).
  - Roda o `php -n -m` uma vez só.
- **`autostart`:**
  - Grava `"C:\workbench\Workbench.exe"` como `REG_SZ` em `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` e recusa `HKLM`.
  - `disable` apaga só o valor `Workbench`; os outros valores da chave não são tocados.
  - Se o valor abre outro caminho, `enable` e `disable` só o trocam ou apagam quando isso é pedido explicitamente (`replace_other`).
  - A comparação do caminho ignora aspas, maiúsculas e o tipo de barra.

### 1.2 CLI

```
wb autostart [on|off] [--apply] [--replace]
```

- Sem argumento, mostra o estado. `on` e `off` só simulam sem `--apply`.
- Um valor que abre outro caminho só é trocado com `--replace`.
- A flag oculta `--run-key` aceita só chaves em `HKCU\Software\WorkbenchTest\…`.
- O `wb doctor --json` ganhou os campos `check`, `subject` e `deviation`. Nenhum campo saiu.

### 1.3 App (`src-tauri`)

| Arquivo | O que mudou |
|---|---|
| `window.rs` | Janela transparente com Mica (`Effect::Mica`), fundo do WebView transparente, `theme(None)` (segue o sistema), 1000×700. Grava o instante de abertura. Com as flags de teste, o título vira "Workbench (teste)". |
| `accent.rs` (novo) | Lê as 7 cores de destaque com `UISettings.GetColorValue` e assina `ColorValuesChanged`, que emite `accent-changed` quando a cor ou o tema mudam. |
| `actions.rs` (novo) | Abrir pasta (Explorador); editar php.ini (VS Code se `code.cmd` estiver no PATH, senão Bloco de Notas); terminal (Windows Terminal ou, sem ele, `powershell.exe`). |
| `commands.rs` | Os comandos novos, listados abaixo da tabela. |
| `state.rs` | Flags de teste, o plano pendente da correção e o `dir` de cada versão no `Snapshot`. |

- **Comandos novos:**
  - `doctor` agora devolve os grupos.
  - `get_build_details`, `open_folder`, `edit_ini`, `open_terminal`.
  - `plan_fix` e `apply_fix`.
  - `get_autostart` e `set_autostart`.
  - `get_app_info`, `get_accent` e `window_ready`.
- **Ações por versão:** recebem só o nome da pasta, que é resolvido pela descoberta. Nenhum caminho vem da página.
- **Terminal:**
  - O script do PowerShell vai em `-EncodedCommand`, o que evita problemas com aspas e com o `;`, que o Windows Terminal trata como separador.
  - O script põe a pasta da versão no início do PATH só daquela sessão e roda `php -v`.
  - O terminal abre em `C:\workbench\apps`.
- **Correções:**
  - `plan_fix` monta o plano do núcleo (`userpath::plan_ensure_current` ou `integration::plan_integrate`) e o guarda.
  - `apply_fix` aplica exatamente esse plano, com backup. Se o valor mudou no meio, o núcleo recusa.
  - Depois de aplicar, o app manda `WM_SETTINGCHANGE` (exceto em chave de teste) e atualiza a bandeja.
- **Flags de teste:** `--root`, `--user-env-key`, `--system-env-key` e `--run-key`. As três chaves só aceitam `HKCU\Software\WorkbenchTest\…`.
- **Tempo de abertura:** `window_ready` calcula o tempo desde o clique em "Abrir" e acrescenta uma linha em `C:\workbench\tmp\workbench-window.log`.
- **`Cargo.toml` do app:** o crate `windows` (já da stack) ganhou as features `Foundation`, `UI` e `UI_ViewManagement`. Nenhuma dependência nova.

### 1.4 Front (`src/`)

- **Tokens:** em `src/styles/tokens.css`, com os valores do WinUI 3 para os temas claro e escuro (cores, raios de 4 e 8 px, rampa tipográfica Segoe UI Variable Small/Text/Display). O Tailwind v4 os expõe como `bg-card`, `text-fg-2` etc.
- **Fundo:** o `body` é transparente, e o Mica aparece na barra lateral. A área de conteúdo tem uma camada leve, com o canto superior esquerdo arredondado.
- **Ícones:**
  - Os da interface usam a fonte Segoe Fluent Icons, pelo nome (`FluentIcon`).
  - Os de estado (ok, aviso, erro, observação) são o círculo com glifo do InfoBar do WinUI (`StatusIcon`).
- **Componentes shadcn/ui copiados:** `button`, `switch`, `dialog` (no estilo ContentDialog) e `collapsible`.
- **Telas:**
  - **PHP:** cartões de versão com "Usar esta" ou "Ativa". Expandido, o cartão mostra pasta, php.ini com estado contra o perfil, terminal, a grade das 18 extensões, as extensões fora do perfil e as configurações diferentes. Fecha com o cartão "Integração com este PC".
  - **Diagnóstico:** um cartão por grupo, que já abre expandido quando há problema. Cada achado tem texto em português, caminho e dica. As correções viram botões, e o diálogo mostra o plano antes de aplicar, com Cancelar como botão padrão. As observações (`info`) ficam num bloco à parte.
  - **Ajustes:** "Iniciar com o Windows" com chave liga/desliga. Se o valor apontar para outro caminho, a chave fica desabilitada e aparece um aviso com "Usar este Workbench" e "Remover", os dois com confirmação. Há também o bloco "Sobre", com a versão, a pasta e o tempo da última abertura.
- **Barra lateral:** abaixo de 760 px de largura, mostra só os ícones.
- **Dados de exemplo:** `src/lib/mock.ts` só é carregado em `npm run dev` fora do Tauri, para conferir o layout num navegador. O build não o inclui; conferi no `dist`.

### 1.5 Ícone

- **Desenho:** bancada branca sobre um quadrado azul em degradê (`#1a7fd6` → `#005fb8`), com cantos arredondados. O tampo é fino e passa dos pés nas laterais. Os pés formam um W, com duas travessas, em azuis bem claros (`#e3f0fc` e `#bcdcf8`).
- **Arquivos:**
  - A fonte está em `src-tauri\icons\source.svg`.
  - Gerei os ícones com `npx tauri icon … -o <pasta temporária>` e copiei só os 6 que o build do Windows usa. Assim não voltaram os ícones de Android, iOS e macOS.
  - O ícone da barra lateral é `public/icon.png`.
- **Opções descartadas:** as 16 que mostrei, de madeira e de azul, ficaram em `C:\workbench\tmp\icon-options\`.

### 1.6 Scripts (`scripts/phase4/`, PowerShell 5.1)

- **`fake-env.ps1`:**
  - `-Action Setup|Launch|Show|Cleanup`. `Setup` e `Cleanup` só simulam sem `-Apply`.
  - Monta um ambiente falso: a pasta `%TEMP%\workbench-tests\phase4`, com a cópia de uma versão do PHP, o perfil e a junção, mais as chaves `HKCU\Software\WorkbenchTest\phase4\{Environment,SystemEnvironment,Run}`.
  - O PATH falso tem as entradas do Workbench, menos `bin\php\current`.
  - Precisa rodar num PowerShell seu (seção 4.7).
- **`measure-window.ps1`:**
  - Abre a janela com uma 2ª cópia e lê o tempo de abertura no log.
  - Mede a memória com `scripts\phase3\measure-idle.ps1`, fecha a janela com `WM_CLOSE` e confere que não sobrou WebView2.
  - Repete por N ciclos e dá as medianas.

### 1.7 Versões usadas (novas na fase)

| npm | Versão |
|---|---|
| `@radix-ui/react-collapsible` / `-dialog` / `-slot` / `-switch` | 1.2.1 / 1.3.1 / 1.5.0 / 1.4.1 |
| `class-variance-authority` | 0.7.1 |
| `clsx` / `tailwind-merge` | 2.1.1 / 3.7.0 |

As do Rust não mudaram (Tauri 2.12.5, `windows` 0.62.2).

---

## 2. Critérios de aceite

### 2.1 Com `current` fora de um PATH de usuário falso, o Diagnóstico mostra o erro e a correção resolve ✓

Seu teste de 16/11, com `fake-env.ps1`:

1. A janela "Workbench (teste)" mostrou "PATH do usuário" com o erro "bin\php\current não está no PATH do usuário".
2. "Adicionar ao PATH" abriu o diálogo com o plano (`+ …\phase4\bin\php\current`), e "Aplicar" gravou, com backup na pasta falsa.
3. O achado sumiu logo depois de aplicar, sem precisar de "Verificar de novo", porque aplicar já manda o Diagnóstico ler tudo de novo.
4. Por fim, você desfez o ambiente com `-Action Cleanup -Apply`.

Antes, conferi o mesmo ambiente com o `wb doctor`. O único erro era `user-path-missing-current`, e os 7 avisos de perfil são esperados: o php.ini copiado aponta para `C:\workbench`, e eu não editei a cópia.

Nos testes automáticos, o núcleo cobre o mesmo caso: `junction_and_user_path_problems` vê o grupo `user-path` em erro, aplica `userpath::apply` e confere que o achado sumiu.

### 2.2 Ícone aprovado na bandeja e na barra de tarefas, nos temas claro e escuro ✓

Aprovado por você em 16/11, depois de sete rodadas de ajuste:
- madeira;
- pés em W;
- azul inspirado nos dois exemplos do Flaticon que você mandou;
- pés em "AA";
- tampo fino e todo branco;
- por fim, os pés da opção N virados verticalmente.

Na primeira tentativa, o ícone só mudou na barra lateral (seção 4.6).

### 2.3 "Iniciar com o Windows" ✓

- **Chave falsa (testes automáticos):**
  - `enable_and_disable_touch_only_our_value`: liga, desliga, e os valores `OneDrive` (`REG_SZ` com argumento) e `Other` (`REG_EXPAND_SZ`) ficam idênticos.
  - `another_path_is_kept_unless_asked`: um valor que abre outro caminho não é trocado nem apagado sem confirmação.
  - `hklm_is_refused`: o `HKLM` é recusado.
  - Na CLI, `autostart_on_and_off_only_with_apply` e `autostart_refuses_a_real_run_key_override`.
- **Neste PC (seu teste de 16/11):** você ligou em Ajustes e conferiu o valor com `reg query`. No login seguinte, o Workbench abriu sozinho; depois de desligar, não abriu mais. Agora o `wb autostart` mostra `off (no value)`.

### 2.4 Visual aprovado lado a lado com o Configurações, claro e escuro, acompanhando a troca ao vivo ✓

Aprovado por você em 16/11 ("Ficou excelente, testei tudo e tudo funciona como o esperado"). Você conferiu as três telas, as ações por versão e a troca de tema e de cor de destaque com a janela aberta.

### 2.5 Tempo de abertura e memória com a janela aberta ✓

Medido em 16/11 com `scripts\phase4\measure-window.ps1 -Cycles 3`, usando o `C:\workbench\Workbench.exe` instalado. Os números estão no `README.md`.

| Ciclo | Abertura | Processos | Working set | Privado | WebView2 depois de fechar |
|---|---|---|---|---|---|
| 1 | 385 ms | 7 | 392,4 MB | 174,2 MB | 0 |
| 2 | 359 ms | 7 | 395,4 MB | 181,6 MB | 0 |
| 3 | 373 ms | 7 | 396,9 MB | 180,9 MB | 0 |
| **Mediana** | **373 ms** | 7 | **395,4 MB** | **180,9 MB** | 0 |

- **Abertura:** conta do clique em "Abrir" até a primeira tela com dados. A primeira abertura do dia, com o WebView2 frio, levou 451 ms.
- **Depois de fechar:** 1 processo, 0 WebView2, 33,4 MB de working set e 7,7 MB privados. Na fase 3 eram 28,2 MB e 5,9 MB.
- ⚠ **Janela aberta:** cerca de 56 MB a mais de working set e 32 MB privados a mais que a janela provisória da fase 3 (339,5 MB e 149,4 MB). Tudo isso está nos processos do WebView2 (a janela transparente com Mica e uma interface maior), e eles somem ao fechar.
- **`%APPDATA%` e `%LOCALAPPDATA%`:** continuam sem `local.workbench`, `Workbench` ou pastas do WebView2. O WebView2 segue em `C:\workbench\data\webview2`.

---

## 3. Como rodar e validar

```powershell
npm install
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run typecheck
cargo clean --release -p workbench-app       # só depois de trocar os ícones (seção 4.6)
npx tauri build --no-bundle                  # target\release\Workbench.exe
cargo build --release -p wb                  # target\release\wb.exe
wb autostart                                 # estado; on/off só simulam sem --apply

# Diagnóstico com PATH falso (num PowerShell seu, com o Workbench da bandeja fechado):
.\scripts\phase4\fake-env.ps1 -Action Setup -Apply
.\scripts\phase4\fake-env.ps1 -Action Launch
.\scripts\phase4\fake-env.ps1 -Action Cleanup -Apply

# Medições (Workbench rodando, janela fechada):
.\scripts\phase4\measure-window.ps1 -Cycles 3
.\scripts\phase3\measure-idle.ps1 -Label "repouso"

# Layout no navegador, com dados de exemplo:
npm run dev                                  # http://localhost:1420
```

---

## 4. Divergências e ocorrências

1. ⚠ **Ícone azul, não de madeira.** O plano pedia tons de madeira. Depois de ver as opções de madeira, você decidiu voltar para o azul. O `plan.md` foi atualizado.
2. ⚠ **Ícones da interface:** a fonte Segoe Fluent Icons cobre todos os ícones da janela, e o `lucide-react` deixou de ser usado. Com a sua aprovação, o pacote foi removido em 16/11, e a stack do `CLAUDE.md` foi atualizada.
3. ⚠ **shadcn/ui copiado à mão**, sem o `npx shadcn`, só com os componentes usados. O `@radix-ui/react-tooltip` foi instalado e depois removido, porque nenhuma tela precisou dele.
4. ⚠ **Campos novos no JSON do `doctor`:** `check`, `subject` e `deviation`. Nada foi removido.
5. ⚠ **`no_redirection_bitmap` não foi usado.** O plano previa testar. A janela abriu sem o "flash" branco nos seus testes, então não foi necessário.
6. **O ícone não mudou na primeira tentativa.**
   - O `generate_context!` e o `build.rs` embutem os ícones na compilação, e o Cargo não percebe a troca dos arquivos de ícone. Por isso, a bandeja, o título, a barra de tarefas e o `.exe` continuaram com o "W" antigo.
   - Resolvi com `cargo clean --release -p workbench-app` antes do build, e conferi extraindo o ícone do `.exe`.
   - O passo entrou no `CLAUDE.md`.
7. ⚠ **As chaves de teste gravadas pelo meu shell não eram vistas pelo app.**
   - As chaves em `HKCU\Software\WorkbenchTest\phase4` existiam quando lidas pelo meu shell, e o `wb doctor` rodado ali as achava. O Workbench aberto na sua sessão não as via, e um PowerShell iniciado via WMI na sua sessão também não. Aconteceu também com o sandbox desligado.
   - O `HKCU\Environment` real aparecia igual dos dois lados.
   - A causa não foi confirmada. A primeira hipótese (virtualização de registro de app MSIX) estava errada, porque o shell não é um processo empacotado.
   - Rodar o Setup via WMI foi negado pelo controle de permissões, e eu não tentei contornar. Por isso, você rodou o `fake-env.ps1` no seu PowerShell.
   - Os testes automáticos não são afetados, porque rodam inteiros no mesmo shell.
8. **`FindWindow` não enxerga a janela a partir do meu shell.** O `measure-window.ps1` usa o `MainWindowHandle` do processo. Quando a janela está fechada, esse handle é a janela oculta do plugin single-instance (`local.workbench-siw`).
9. **Teste intermitente corrigido.**
   - Na verificação final, `env::tests::other_value_kinds_are_rejected` falhou uma vez ao criar a chave de teste.
   - A causa provável é antiga: ao terminar, um teste apaga o `Software\WorkbenchTest` vazio, enquanto outro cria a própria chave dentro dele.
   - Agora a criação tenta de novo. Commit `fix: retry creating test registry keys`.
10. **Executáveis anteriores arquivados, não apagados,** com a sua autorização: `_archive\workbench-exe-phase3\Workbench.exe` e `_archive\wb-exe-phase3\wb.exe`.
11. **Arquivos de teste ainda no disco:**
    - A pasta `C:\workbench\tmp\icon-options\` (as opções de ícone e as prévias).
    - O log `C:\workbench\tmp\workbench-window.log`, que o app acrescenta a cada abertura.

## 5. Pendências

- **Testes do app:** o crate do app tem só 1 teste automático (o `-EncodedCommand`). Telas, ações e Mica foram testadas à mão por você. A lógica que eles usam está testada no núcleo.
- **`tmp\icon-options` e `tmp\workbench-window.log`:** ficam como estão. Nada foi apagado.
- **Fase 5:** não começada.
