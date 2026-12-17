# Fase 6 — Relatório: identidade, bandeja e perfil editável

Data: 19/11/2026 (ajustes de 20/11 na seção 6).

**Resultado:** os quatro critérios de aceite foram cumpridos (seção 2). Dois foram conferidos com testes automáticos e com o `wb.exe` de release numa raiz falsa, usando o `php.exe` real; o ícone, as cores e o app foram aprovados por você em 20/11. Os cliques da bandeja foram corrigidos depois do seu teste (seção 6), e os executáveis da fase 6 estão em `C:\workbench`.

- **Ajustes por versão:** `etc\php\overrides\<pasta-da-versão>.json` é uma camada sobre o perfil. "Aplicar perfil" mantém o que cada versão tem de próprio.
- **O perfil prevalece** (decidido por você na revisão do plano): quando um item muda no perfil, o ajuste daquele item sai de todas as versões. O diálogo mostra isso antes de gravar.
- **Perfil editável:**
  - a tela "Perfil do PHP" tem campos próprios para 29 parâmetros comuns;
  - permite acrescentar ao perfil e tirar dele qualquer extensão disponível;
  - "Salvar" e "Salvar e aplicar a todas" mostram os diffs e os backups antes.
- **CLI:** `wb php profile …` e `wb php override …`, tudo simulado sem `--apply`.
- **Bandeja:** o clique esquerdo abre a janela e o direito abre o menu, agora por grupos (corrigido em 20/11, seção 6).
- **Barra lateral:** por grupos (Linguagens, Serviços, Web, Sistema).
- **Identidade:** o ícone e o símbolo novos estão no app. A cor da marca é a cor de destaque padrão, e Ajustes ganhou "Usar a cor de destaque do Windows".
- **Testes:** `cargo test --workspace` passa com 147 testes (130 no núcleo, 16 na CLI e 1 no app). Eram 130 no fim da fase 5. `cargo clippy … -D warnings`, `cargo fmt --check`, `npm run typecheck` e `npm run build` passam.
- **PC real:** os testes não mudaram nada em `C:\workbench`. A simulação de "Aplicar perfil" nas 6 versões continua em "Nothing to do", e o `wb doctor` continua com 0 erros e 0 avisos. Em 20/11, com o seu ok, os executáveis foram trocados pelos da fase 6 (seção 6).

Legenda: ⚠ = divergência com o plano ou ponto de atenção.

---

## 1. O que existe

### 1.1 Núcleo (`workbench-core`)

| Módulo | O que faz |
|---|---|
| `overrides` (novo) | Formato do arquivo de ajustes, perfil efetivo, mudanças planejadas com backup, prioridade do perfil, cópia na atualização de patch, Lixeira na remoção, migração. |
| `profile_edit` (novo) | Rascunho do perfil, catálogo dos parâmetros comuns (`KNOWN_SETTINGS`), validação, extensões disponíveis, "Salvar", "Salvar e aplicar a todas" e "Usar em todas". |
| `appsettings` (novo) | `data\settings.json`: cor da marca ou do Windows. |
| `jsonfmt` (novo) | Grava JSON no estilo do `profile.json`, mantendo a ordem das chaves. |
| `profile` | `OrderedMap` para `paths` e `settings`. Os campos `root`, `build`, `note` e as chaves desconhecidas não se perdem. Novos desvios informativos para os ajustes. |
| `inigen` | Uma extensão ligada por ajuste é ativada na linha do template, onde ela está. |
| `extensions`, `install`, `remove`, `doctor` | Usam o perfil efetivo. A chave liga/desliga grava o ajuste. A atualização leva o ajuste e a remoção o manda para a Lixeira. O Diagnóstico mostra os ajustes como observações. |

**Ajustes por versão**

```json
{
  "schemaVersion": 1,
  "build": "php-8.4.27-1-nts-Win32-vs17-x64",
  "extensions": { "sockets": true },
  "settings": { "max_input_vars": "9000" }
}
```

- **Perfil efetivo:**
  - as `settings` do ajuste valem mais que as do perfil;
  - extensão `false` sai da lista;
  - extensão `true` entra. `xdebug` e `opcache` entram como Zend.
- **Chave liga/desliga** (tela Extensões e `wb php ext`): grava o php.ini e o ajuste juntos, com o backup dos dois na mesma pasta. Se o estado novo é o do perfil, a chave sai do ajuste.
- **Prioridade do perfil:**
  - `changed_items` compara o perfil salvo com o novo;
  - os itens mudados saem de todos os ajustes na mesma gravação, com backup;
  - um ajuste que fica vazio vai para a Lixeira (nada é apagado).
- **Migração:** as diferenças de cada php.ini viram ajustes, e o php.ini não muda.
  - Viram ajustes: valores de `settings`, extensões a mais e extensões do perfil desligadas com a DLL presente.
  - Não viram ajuste, e ficam listados: caminhos, `commentOut`, configuração ausente do php.ini e extensão sem DLL.
  - Neste PC, hoje, não há nada a migrar.
- **Atualização de patch:** o ajuste da versão antiga é usado para gerar o php.ini da nova e copiado para o nome novo. Se a antiga vai para a Lixeira, o ajuste dela vai junto.

**Perfil editável**

- **Rascunho (`Draft`):** `settings` (com a ordem do arquivo), a lista de extensões (normais, PECL e Zend) e `commentOut`.
- **Extensões:**
  - uma extensão acrescentada vai para o fim da lista do perfil;
  - uma PECL do perfil pode sair e voltar, mas incluir uma PECL nova (com versão e URL) fica para depois.
- **Validação:**
  - **erros:** chave fora do formato do php.ini, chave de `paths`, quebra de linha, valor fora do tipo do catálogo;
  - **avisos:** caminho absoluto (com a sugestão de `{root}`), chave que não está no `php.ini-development` de nenhuma versão instalada, `post_max_size` < `upload_max_filesize` e `memory_limit` < `post_max_size`.
- **"Salvar":**
  - mostra o diff do `profile.json` e os ajustes que o perfil substitui;
  - recusa um arquivo que mudou depois do plano;
  - faz backup em `data\backup\<ts>-profile\`.
- **"Salvar e aplicar a todas":**
  - um plano de php.ini por versão, com o perfil novo e o ajuste de cada uma;
  - antes de gravar qualquer coisa, confere que nenhum arquivo mudou;
  - uma pasta `data\backup\<ts>-apply-all\` guarda `profile.json`, os ajustes e cada php.ini, e cada php.ini também ganha um `php.ini.bak-<ts>` ao lado (regra 3);
  - no fim roda `php -m` em cada versão. Uma falha numa versão não desfaz as outras.
- **"O que sai do php.ini"** compara com o perfil e o ajuste **salvos**, para a mudança planejada não aparecer como personalização perdida (commit `d27bd53`).

### 1.2 CLI

```
wb php profile show [--json]
wb php profile set <chave> <valor> | unset <chave> [--all] [--apply]
wb php profile ext add|remove <nome> [--all] [--apply]
wb php profile ext available [--json]
wb php profile comment add|remove <chave> [--all] [--apply]
wb php override show <versão> [--json]
wb php override set <versão> <chave> <valor> | unset <versão> <chave> [--apply]
wb php override ext <versão> on|off|reset <nome> [--apply]
wb php override promote <versão> <chave> | --ext <nome> [--apply]
wb php override migrate [--apply]
```

- `--all` grava também o php.ini de todas as versões, como o "Salvar e aplicar a todas".
- Cada comando mostra antes o diff do JSON e do php.ini.

### 1.3 App (`src-tauri`)

| Arquivo | O que mudou |
|---|---|
| `tray.rs` | Cliques e menu por grupos (detalhe abaixo da tabela). |
| `window.rs` | `data-accent` e a página inicial postos por um `initialization_script`, antes da página rodar (a cor do Windows não pisca). `open_page` e o evento `navigate`. |
| `profile.rs` (novo) | `get_profile`, `check_profile_draft`, `plan_profile_save`/`apply_profile_save`, `plan_profile_apply_all`/`plan_promote`/`apply_profile_apply_all`, `plan_migration`/`apply_migration`, `get_app_settings`/`set_app_settings`. |
| `versions.rs` | `plan_ini_edit` aceita `override-reset` ("Voltar ao perfil"). A tela Extensões recebe o ajuste de cada extensão. |
| `commands.rs` | O cartão de versão compara com perfil + ajuste. |

- **Cliques da bandeja** (desde 20/11, seção 6):
  - o clique esquerdo abre a janela (`TrayIconEvent::Click` com o botão esquerdo);
  - o direito abre o menu, que é o padrão do Tauri (`show_menu_on_left_click(false)`).
- **Menu:**
  - "Abrir Workbench";
  - **PHP 8.4.27** ▸ versões e "Perfil do PHP…";
  - **Ferramentas** ▸ "Terminal (PHP ativo)" e "Pasta do Workbench";
  - Integrar/Desconectar;
  - Sair.
- **Ícone da bandeja:** carrega a camada do `.exe` no tamanho `SM_CXSMICON` (`Image::from_app_icon_resource`), que é a do desenho pequeno.

### 1.4 Janela (`src/`)

- **Perfil do PHP** (nova, em Sistema):
  - **campos por tipo:** tamanho com unidade, segundos, números, chave liga/desliga, lista e texto com sugestões (fusos do WebView2 para `date.timezone`);
  - um parâmetro fora do perfil mostra o padrão do `php.ini-development` da versão ativa, e um botão tira o parâmetro do perfil;
  - cada campo mostra os ajustes das versões e avisa quando o perfil vai substituí-los;
  - **"Outras configurações"** como chave/valor;
  - **"Extensões do perfil":** grade por versão, com "—" onde falta a DLL, "Tirar" e "Adicionar extensão…";
  - **"Caminhos":** só leitura;
  - **"Linhas mantidas comentadas";**
  - **"Ajustes por versão":** "Voltar ao perfil" e "Usar em todas";
  - um aviso oferece a migração quando há diferenças;
  - uma barra fixa embaixo tem "Descartar", "Salvar…" e "Salvar e aplicar a todas…". O rascunho sobrevive à troca de tela.
- **Diálogos (`ProfileDialogs.tsx`):**
  - Salvar;
  - Salvar e aplicar a todas: o diff do perfil, os ajustes que saem e um expansor por versão com o plano do php.ini; o resultado vem por versão, com os avisos do `php -m`;
  - migração;
  - adicionar extensão.
- **Barra lateral:**
  - grupos Linguagens (PHP, Extensões recuada, Node, Python), Serviços (MySQL, E-mail), Web (Sites, Nginx, Compartilhar) e Sistema (Perfil do PHP, Diagnóstico, Ajustes);
  - no modo estreito, os títulos viram divisores;
  - no topo, o símbolo `public/mark.svg`.
- **Ajustes:** grupo "Aparência" com "Usar a cor de destaque do Windows" (desligado por padrão). "Sobre" usa o símbolo.
- **Extensões:** marca "ajuste desta versão" e tem o botão "Editar o perfil…". O diálogo do php.ini mostra também a mudança do arquivo de ajustes.
- **Cores:** tokens `--brand-*` em `tokens.css`.

| Token | Claro | Escuro | Contraste |
|---|---|---|---|
| `--brand` (preenchimento) | `#3B32FC` | `#9F9AFE` | 6,89:1 com branco / 8,53:1 com preto |
| `--brand-fg` (texto) | `#2C22FC` | `#BCB9FE` | 6,90:1 sobre `#F3F3F3` / 8,93:1 sobre `#202020` |
| `--brand-gradient` | `#0080FF → #0869FC → #3B32FC → #7E17FB → #8A0FFC` | igual | decorativo |

### 1.5 Ícone

- `src-tauri\icons` foi gerado com `npx tauri icon` a partir de `workbench-icon.svg`.
- O `icon.ico` tem 16, 24 e 32 px de `workbench-icon-small.svg` e 48, 64 e 256 px da versão normal. Ele é montado por `scripts\phase6\merge-ico.ps1`, que sem `-Out` só mostra as camadas.
- **Conferido no `.exe` de release:** a camada de 16 px é o desenho pequeno (o quadrado ocupa tudo) e a de 32 px é o desenho normal.
- Os arquivos da fase 4 foram movidos (não apagados) para `docs\design\icon\archive\phase4\`. O `public\icon.png` está lá como `sidebar-icon.png`.

### 1.6 Scripts (`scripts/phase6/`, PowerShell 5.1)

- `merge-ico.ps1` (seção 1.5).
- **`fake-root.ps1`:** `-Action Setup|Scenario|Launch|Wb|Cleanup`. `Setup`, `Scenario` e `Cleanup` só simulam sem `-Apply`.
  - **Setup:** copia duas versões de `bin\php` (a 8.3 e a 8.4 mais novas) para `%TEMP%\workbench-tests\phase6`, sem rede, junto com o perfil, o `cacert.pem` e as chaves falsas `HKCU\Software\WorkbenchTest\phase6\…`. Depois aplica o perfil nas cópias e cria a junção.
  - **Scenario:** roda o critério de aceite com o `wb`.

---

## 2. Critérios de aceite

### 2.1 Ícone e cores aprovados por você na bandeja, na barra de tarefas e na janela, claro e escuro ✓

- Conferi as telas num navegador, com os dados de exemplo (`npm run dev`), nos dois temas.
- Conferi também a troca para a cor do Windows e de volta (`--accent` passa de `#3b32fc` a `#005fb8` e volta) e a barra lateral estreita, sem erros no console.
- Você testou no app rodando em 20/11 e aprovou ("está tudo certo").

### 2.2 Clique esquerdo abre a janela; clique direito abre o menu, agrupado ✓ (critério corrigido em 20/11)

No seu teste de 20/11, o menu agrupado funcionou, mas os botões estavam invertidos em relação ao que você queria. A correção está na seção 6. A bandeja real não pode ser clicada a partir do meu shell, então a nova ordem dos botões é conferida no seu próximo uso.

### 2.3 Raiz falsa com duas versões, uma com ajuste próprio ✓

O critério foi ajustado à prioridade do perfil: uma versão tem ajuste na mesma chave e a outra numa chave diferente.

- **Teste automático `profile_edit::save_and_apply_to_all`** (`FakePhp`):
  - a 8.3 tem o ajuste `memory_limit = 512M` e a 7.4 tem `max_input_vars = 9000` e `sockets`;
  - depois de `memory_limit = 1024M` + "Salvar e aplicar a todas", as duas ficam com 1024M;
  - a 7.4 mantém 9000 e `sockets`;
  - o ajuste da 8.3 foi para a Lixeira;
  - a pasta `-apply-all` tem o `profile.json`, o ajuste e os dois php.ini, e o `php -m` não mostra avisos.
- **Com o `wb.exe` de release** (`fake-root.ps1 -Action Scenario -Apply`), sobre cópias reais da 8.3.36-1 e da 8.4.27-1:

```
> wb php profile set memory_limit 1024M --all --apply
  ! warning: memory_limit is smaller than post_max_size
-    "memory_limit": "2048M",
+    "memory_limit": "1024M",
  - the profile replaces the override of php-8.3.36-1-nts-Win32-vs16-x64: memory_limit = 512M
override: ...\overrides\php-8.3.36-1-nts-Win32-vs16-x64.json (nothing is left: the file goes to the Recycle Bin)
...
Saved. backup: ...\data\backup\20261119-215310-apply-all
php-8.4.27-1-nts-Win32-vs17-x64: written
  php -m: no startup warnings
php-8.3.36-1-nts-Win32-vs16-x64: written
  php -m: no startup warnings
```

Resultado nos php.ini, conferido à parte com o `php.exe` de cada cópia:

```
== php-8.3.36-1-nts-Win32-vs16-x64
  max_input_vars = 5000
  memory_limit = 1024M
  php -m warnings: none
== php-8.4.27-1-nts-Win32-vs17-x64
  max_input_vars = 9000
  memory_limit = 1024M
  extension=sockets
  php -m warnings: none
```

O `wb doctor` da raiz falsa mostra os dois ajustes da 8.4 como observações (`i info override-setting`, `override-extension`) e nenhum aviso de perfil.

### 2.4 Ligar uma extensão numa versão e depois aplicar o perfil não a desliga ✓

- **Teste `extensions::an_extension_turned_on_stays_on_after_apply_profile`:**
  - ligar `sockets` grava o ajuste, e "Aplicar perfil" responde que não há nada a fazer;
  - desligar `xsl` (do perfil) grava `false`, e ligar de novo tira a chave do ajuste.
- **Na raiz falsa:** depois de `wb php override ext 8.4 on sockets --apply` e do "aplicar a todas", `wb php apply-profile 8.4` respondeu "Nothing to do", e `extension=sockets` continua no php.ini.

### 2.5 Regressão no PC real ✓

- `wb php apply-profile` (simulação) nas 6 versões: "Nothing to do". O gerador continua igual com o `OrderedMap`.
- `wb doctor`: 0 erros, 0 avisos, 0 observações.
- `wb php override migrate` (simulação): "Nothing to migrate".
- `wb php profile set memory_limit 1024M` (simulação): o diff do `profile.json` tem só aquela linha.
- O teste `saving_the_repo_profile_gives_the_same_text` confere que gravar o perfil sem mudanças dá o mesmo texto, byte a byte.

---

## 3. Como rodar e validar

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run typecheck
cargo clean --release -p workbench-app       # depois de trocar os ícones
npx tauri build --no-bundle                  # target\release\Workbench.exe
cargo build --release -p wb                  # target\release\wb.exe

# No PC real (só leitura):
wb php profile show
wb php override migrate
wb php profile set memory_limit 1024M        # simulação

# Raiz falsa da fase 6 (num PowerShell seu, com o Workbench da bandeja fechado):
.\scripts\phase6\fake-root.ps1 -Action Setup -Apply
.\scripts\phase6\fake-root.ps1 -Action Scenario -Apply   # opcional: o critério 2.3 pela CLI
.\scripts\phase6\fake-root.ps1 -Action Launch
.\scripts\phase6\fake-root.ps1 -Action Cleanup -Apply

# Telas no navegador, com dados de exemplo:
npm run dev
```

---

## 4. Divergências e ocorrências

1. ⚠ **O perfil prevalece sobre os ajustes dos itens que muda.**
   - Você decidiu isso na revisão do plano. O critério de aceite do `plan.md` foi ajustado no mesmo dia.
   - "Só Salvar" já tira o ajuste do item mudado. Até aplicar, o Diagnóstico mostra a versão fora do perfil, e o diálogo avisa.
2. ⚠ **Ordem na CLI:** `wb php override <ação> <versão> …` (por exemplo, `override set 8.3 memory_limit 512M`), e não `override <versão> <ação>`. Assim `wb php override migrate` não se confunde com uma versão.
3. ⚠ **`wb php profile ext add|remove`, e não `on|off`:** segue a sua decisão de acrescentar ao perfil e tirar dele as extensões disponíveis.
4. ⚠ **Posição das extensões no php.ini:**
   - uma extensão ligada por ajuste é ativada na linha do template, onde ela está;
   - uma extensão acrescentada ao perfil entra depois da última do perfil (`extension=ffi` depois de `zip`), porque a ordem do perfil manda no gerador. As duas formas funcionam.
5. ⚠ **Cliques da bandeja invertidos em 20/11** (seção 6). Com isso o `with_inner_tray_icon` saiu, e o `tauri` voltou a `"2"` (ele ficou fixo em `~2.12` só enquanto o clique direito abria a janela).
6. ⚠ **Caminhos (`paths`) só para leitura** na tela, como no plano. Na CLI, `set` de uma chave de `paths` é recusado.
7. **Nenhuma dependência nova**, nem no Rust nem no npm. O formatador de JSON (`jsonfmt`) e o `OrderedMap` evitam a feature `preserve_order` do `serde_json`.
8. **Arquivos do ícone da fase 4:** foram para `docs\design\icon\archive\phase4\` (o `_archive` é só para `C:\workbench`).
9. **Chaves falsas:** o `Setup` da raiz falsa gravou `HKCU\Software\WorkbenchTest\phase6` pelo meu shell. O `wb` não as usa, e o `Cleanup -Apply` as removeu. A raiz falsa foi para a Lixeira. Para o teste da janela, o `Setup` precisa rodar no seu PowerShell (fase 4, seção 4.7).
10. **Cache do catálogo e PC real:** nenhuma das conferências no PC real gravou nada. Todas foram simulações ou leituras.

## 5. Pendências

- ~~Cliques da bandeja na nova ordem~~ **conferido** por você em 20/11, com o `C:\workbench\Workbench.exe` da fase 6: o clique esquerdo abre a janela e o direito abre o menu.
- **Pasta `target\`:** foi para a Lixeira em 20/11, a seu pedido (16,9 GB). O próximo `cargo test` ou build recompila tudo do zero.
- **Fase 7:** não começada.

## 6. Ajustes depois do seu teste (20/11/2026)

1. **Cliques da bandeja invertidos.**
   - Você testou e aprovou o app, mas o pedido era o padrão do Windows: o clique esquerdo abre a janela e o direito abre o menu de acesso rápido.
   - Agora `show_menu_on_left_click(false)` deixa o menu no clique direito (padrão do Tauri), e o clique esquerdo abre a janela em `TrayIconEvent::Click`.
   - O `with_inner_tray_icon` saiu, e o `tauri` voltou a `"2"`. O `Cargo.lock` não mudou.
   - O `plan.md` (decisão e critério de aceite) e o `CLAUDE.md` foram atualizados.
2. **Executáveis trocados**, com o seu ok:
   - `C:\workbench\Workbench.exe` e `C:\workbench\bin\wb\wb.exe` são os da fase 6, com o hash conferido contra o `target\release`:
     - `Workbench.exe` `1D3FBFB2…EF8B` (com a correção dos cliques);
     - `wb.exe` `71773F58…9FCB`;
   - os da fase 5 (de 18/11) foram movidos para `_archive\workbench-exe-phase5-1\` e `_archive\wb-exe-phase5-1\`;
   - depois da troca, o `wb doctor` instalado responde 0 erros e 0 avisos, e `wb php apply-profile 8.4` (simulação) responde "Nothing to do".
3. **Testes:** os 147 continuam passando; `clippy` e `fmt` limpos.