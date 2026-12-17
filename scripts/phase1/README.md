# Fase 1: scripts de saneamento

Scripts para Windows PowerShell 5.1. Todos rodam em **simulação** por padrão: mostram o que fariam e não alteram nada. Só aplicam com `-Apply`. Exceção: o `04` é só leitura e não tem `-Apply`.

Rode a partir desta pasta:

```powershell
cd C:\workbench\apps\workbench\scripts\phase1
.\01-backup.ps1            # simulação
.\01-backup.ps1 -Apply     # aplica
```

Marcadores na saída: `+` adiciona, `-` remove, `~` altera ou move, `=` mantém, `!` aviso, `x` erro, `v` ok.

## Ordem

| Passo | Comando | Quem |
|---|---|---|
| 1 | `.\01-backup.ps1 -Apply` | Claude |
| 2 | `.\02-download-php-nts.ps1 -Apply` | Claude |
| 3 | `.\03-apply-profile.ps1 -Apply` (mostra o diff de cada `php.ini` antes de gravar) | Claude |
| 4 | `.\04-validate-php.ps1` | Claude |
| 5 | `.\05-system-path-ADMIN.ps1 -Apply`, num PowerShell **elevado** | você |
| 6 | `.\06-junction-user-path.ps1 -Apply` | Claude |
| 7 | Num terminal **novo**: `.\04-validate-php.ps1 -Environment` e `where.exe php` | você |
| 8 | `.\07-composer.ps1 -Apply` | Claude |
| 9 | Num terminal **novo**: `.\04-validate-php.ps1 -Environment -Composer` | você |
| 10 | Fechar o Laragon e renomear `C:\laragon` para `C:\laragon.off` | você |
| 11 | Num terminal novo: `.\04-validate-php.ps1 -Environment -Composer` | você |
| 12 | Devolver o nome: `C:\laragon.off` → `C:\laragon` | você |
| 13 | `.\08-archive-ts.ps1 -Apply` | Claude |
No PowerShell, use `where.exe`: `where` sozinho é apelido do `Where-Object` e não retorna nada.

O `C:\composer` some no passo 8 (o `07` move a pasta para `bin\composer`). Por isso, no passo 10, só o `C:\laragon` é renomeado.

## Onde fica cada coisa

- **Backups:** `C:\workbench\data\backup\<aaaaMMdd-HHmmss>-NN-<nome>\`. Cada script que altera algo grava ali o estado anterior e um `actions.json`, usado pelo `-Undo`.
- **Downloads:** `C:\workbench\data\downloads\`. O `manifest.json` guarda o SHA-256 de cada arquivo; o do msgpack é calculado no primeiro download.
- **Prévias do `03`:** `data\backup\<ts>-03-preview\preview\<versão>\php.ini`.
- **Nada é apagado.** Arquivo com checksum errado vira `<arquivo>.bad-<ts>`, e sobras de execuções anteriores viram `.old-<ts>`. O que um `-Undo` tira do lugar vai para uma pasta `...-undo` dentro de `data\backup`.

## Como desfazer

Todo `-Undo` recebe a pasta de backup da execução com `-Apply`. Sem `-Apply`, ele só simula.

| Script | Desfazer | O que acontece |
|---|---|---|
| 01 | Não altera nada | É a fotografia de referência. `env-user.reg` e `env-system.reg` restauram o registro por duplo clique (o de sistema pede admin). |
| 02 | `.\02-download-php-nts.ps1 -Undo <pasta> -Apply` | Move as pastas NTS instaladas para `C:\workbench\_archive\php-nts-phase1\`. Recusa se a junção apontar para uma delas. |
| 03 | `.\03-apply-profile.ps1 -Undo <pasta> -Apply` | Devolve os arquivos substituídos (`php.ini`, `profile.json`, `cacert.pem`) e tira os criados (`php.ini` novo, `php_msgpack.dll`) para a pasta de undo. Cada `php.ini` substituído também tem `php.ini.bak-<ts>` ao lado. |
| 04 | Não altera nada | |
| 05 | `.\05-system-path-ADMIN.ps1 -Undo <pasta> -Apply`, elevado | Regrava o valor bruto e o tipo do PATH do sistema. Só funciona se o PATH não mudou depois. |
| 06 | `.\06-junction-user-path.ps1 -Undo <pasta> -Apply` | Regrava o PATH do usuário e move o link `bin\php\current` para a pasta de undo. O alvo do link não é tocado. |
| 07 | `.\07-composer.ps1 -Undo <pasta> -Apply` | Move `bin\composer` de volta para `C:\composer` e o conteúdo de `data\composer` de volta para `%APPDATA%\Composer`, e remove `COMPOSER_HOME`. |
| 08 | `.\08-archive-ts.ps1 -Undo <pasta> -Apply` | Move as pastas TS de volta para `bin\php`. |

Para desfazer tudo, siga a ordem inversa: 08 → 07 → 06 → 05 → 03 → 02.

Cache do Composer: com `COMPOSER_HOME` definido (passo 7), o Composer passa a usar `C:\workbench\data\composer\cache`. O cache antigo em `%LOCALAPPDATA%\Composer` deixa de ser usado e pode ir para a Lixeira.

## Arquivos

- `_common.ps1`: constantes (versões-alvo, entradas de PATH a remover) e funções compartilhadas: registro preservando o tipo do valor, `WM_SETTINGCHANGE`, execução de programas, diff, hashes.
- `probe.php`: chamado pelo `04` com o `php.exe` de cada versão. Imprime em JSON os valores efetivos do `php.ini` e o resultado do teste HTTPS.
