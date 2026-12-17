# Fase 14 — Relatório: Python e uv

**Data:** 02/12/2026.

A fase trouxe o Python (os builds do `python-build-standalone`) e o `uv` para o Workbench, no modelo do Node e do pnpm. As versões ficam em `bin\python` e `bin\uv`, com a junção `current`, e trocam pela janela, pela bandeja e pela CLI. Também entraram:
- uma junção por linha (`bin\python\<x.y>`) e o registro PEP 514;
- os projetos Python na tela Projetos;
- um grupo Python no Diagnóstico;
- os venvs e os caches na Limpeza.

A avaliação de Go, Java e Ruby está na seção 8.

---

## 1. Investigação (Etapa 1, resumo)

**O que havia no PC**
- O Python 3.14.6 do **Python Install Manager** da PSF (pymanager 26.4, MSIX):
  - os aliases `python.exe`, `python3.exe` e `py.exe` no `WindowsApps`;
  - os hardlinks em `AppData\Local\Python\bin`;
  - a chave `HKCU\Software\Python\PythonCore\3.14`.
- O PATH do sistema não tinha Python.
- O uv 0.11.3, do instalador standalone, em `.local\bin`. Os Pythons dele (3.12.13 e 3.14.3) ficam em `AppData\Roaming\uv\python`, e o cache, de 4,9 GB, em `AppData\Local\uv\cache`.
- O Python do Laragon (3.13.0) estava só em `_archive\laragon\bin\python\python-3.13`, e nada o usava.
- Um só projeto Python, em `apps`, com uv, `.python-version` = 3.12 e um `.venv` de 2,4 GB sobre o 3.12 do uv do AppData.
- **O Python não resolve junções:** um `python -m venv` rodado pelo PATH grava `home = bin\python\current`. Esse venv quebraria em silêncio ao trocar de linha. Daí a junção por linha e a correção dos venvs.

**Decisões aprovadas**
1. **A distribuição:**
   - os builds `install_only_stripped` (`.tar.gz`, de 21 a 24 MB), lidos pelas crates `tar` e `flate2`, aprovadas com o plano;
   - a instalação inicial foi o 3.13 e o 3.12.
2. **O PATH do usuário:**
   - entram `bin\python\current`, `bin\python\current\Scripts`, `bin\uv\current` e `data\uv\bin`, à frente do `WindowsApps`;
   - cada versão ganha um `python3.exe`.
3. **A PEP 514:** uma chave `HKCU\Software\Python\Workbench\<x.y>` por linha, apontada para a junção da linha.
4. **O pip:**
   - `PIP_CACHE_DIR = data\pip-cache` e `PYTHONUSERBASE = data\python-user`;
   - sem `PIP_CERT`, porque o pip usa o `truststore`, que lê o Root do Windows, onde a CA já está.
5. **O uv nesta fase:**
   - `UV_PYTHON_DOWNLOADS=never` e `UV_PYTHON_PREFERENCE=only-system`;
   - o cache, as ferramentas e os atalhos em `data\`.
6. **Os venvs:**
   - são classificados, e a correção só sai com o seu ok, um venv por vez;
   - remover uma versão avisa sobre os venvs afetados, mas não recusa.

**Origens novas (regra 5)**
- `astral-sh/python-build-standalone` e `astral-sh/uv` no GitHub (a API e as releases).
- O PyPI só é usado pelo pip e pelo uv rodados por você, como o Composer e o npm.

## 2. O que existe

**Núcleo**
- **`archive`:** extrai `.tar.gz`, com a mesma recusa a caminhos que escapam da pasta. O progresso é medido pelos bytes comprimidos.
- **`python`:**
  - **Catálogo:** vem das tags e do `SHA256SUMS` da release mais nova. Quando o `SHA256SUMS` dá 404, usa a tag anterior. O cache dura 12 h.
  - **`available`:** mostra só o patch mais novo de cada linha estável a partir da 3.10, porque é o que a release traz.
  - **`configure`:** cria o `python3.exe` e os lançadores `pip.exe`, `pip3.exe` e `pip3.X.exe` em `Scripts`. Eles são gerados offline pelo `distlib` do próprio pip e apontam para a junção da linha; o pacote não traz nenhum.
  - **`validate`:** confere `ssl`, `sqlite3`, `venv` e `pip`.
  - **`sync_lines`:** acerta as junções das linhas e a PEP 514 depois de cada instalação, atualização ou remoção.
- **`uv`:** o modelo do pnpm, pelas releases do GitHub e pelo `digest` SHA-256 do asset.
- **`pep514`:**
  - grava, lê e apaga as chaves;
  - uma raiz de teste usa `HKCU\Software\WorkbenchTest\pep514-<hash>`, apagada pelo `TestDir` no fim de cada teste.
- **`python_project`:**
  - lê o `.python-version` e depois o `requires-python` do `pyproject.toml`, com um mini PEP 440;
  - acha os venvs (`.venv`, `venv`) e classifica o `home`: linha, `current`, patch, outro ou quebrado;
  - `plan_fix`/`apply_fix` reescrevem o `home` e o `executable`, com backup em `data\backup\<ts>-venv`.
- **`integration`:**
  - as entradas novas no PATH;
  - as variáveis do pip só com um Python em `bin\python`, e as do uv só com um uv em `bin\uv`; um uv seu, sem o do Workbench, não é afetado;
  - o `disconnect` tira todas e a PEP 514.

**CLI**
- `wb python list|current|use|available|install|update|remove` e `wb uv …`.
- `wb python which [<pasta>]`.
- `wb python venv fix <venv ou projeto> [--apply]`.
- `wb integrate --python-version/--uv-version`.
- O `remove` lista os venvs afetados, e o `wb project list` mostra o Python pedido, o instalado e os venvs.

**App**
- As telas Python e uv (subitem de Python), com as peças das telas Node e pnpm:
  - o cartão da versão ativa mostra o pip e os pacotes globais;
  - há um botão de terminal com a versão no PATH;
  - as pastas do pip e do uv aparecem na tela.
- O submenu Python na bandeja, com as versões em rádio e o uv dentro, e a linha Python no Painel.
- Na tela Projetos:
  - os tipos `python` e `django`;
  - as pendências `python-missing`, `python-not-understood`, `venv-on-current`, `venv-on-patch` e `venv-broken`;
  - o "Rodar" abre o terminal com o venv no PATH e o `VIRTUAL_ENV`. Num Django, ele roda `[uv run] python manage.py runserver`.

**Diagnóstico** (grupo Python, só com Python ou uv instalados)
- As junções e as linhas.
- O PATH:
  - o `current` e o `Scripts` faltando;
  - um `python.exe` antes do `current`;
  - o alias do `WindowsApps` antes do `current`, com o caminho para desligá-lo.
- O pip faltando, e `PYTHONHOME`/`PYTHONPATH` definidos.
- As variáveis do pip e do uv.
- A PEP 514 desatualizada e os venvs.
- As outras instalações (o pymanager e o uv do AppData), como nota.

**Limpeza**
- O venv entra em `deps`, com remoção definitiva. O "depois" sugere `uv sync`, `poetry install`, `pipenv install` ou `pip install -r`. Sem lockfile nem `requirements`, o item fica desmarcado.
- Os `__pycache__` ignorados pelo git entram em `build`, como um item por projeto.
- A categoria nova `python` limpa:
  - o `data\pip-cache`, pelo `python -I -m pip cache purge --cache-dir`;
  - o `data\uv-cache`, pelo `uv cache clean --cache-dir`.
- O **Excluir projeto** apaga de vez o venv, como o `node_modules`, antes de mandar a pasta para a Lixeira.

## 3. Critérios de aceite

| Critério | Resultado |
|---|---|
| Instalar o 3.13 e o 3.12, trocar pela bandeja, e `python -V`, `pip -V` e `python -m venv` funcionam num terminal aberto | **Cumprido no PC real**, menos a troca pela bandeja, que espera a sua conferência no app. O 3.13.18 e o 3.12.16 estão instalados. Num ambiente montado como o de um terminal novo, `python -V` e `python3 -V` dão 3.13.18 e `pip -V` dá pip 26.3. Um `python -m venv` em `%TEMP%`, com o seu ok, funcionou e foi para a Lixeira. A troca pela junção foi conferida na raiz falsa, num terminal já aberto. |
| O Python 3.13 do Laragon deixa de ser necessário | **Cumprido.** Nada usa o `_archive\laragon\bin\python\python-3.13`, que fica onde está. |

## 4. Como rodar e validar

- `cargo test --workspace`: 340 testes no núcleo e 22 na CLI, com código de saída 0. Os novos cobrem:
  - o catálogo pelo `SHA256SUMS` falso, a queda para a tag anterior e o checksum errado;
  - o tar que escapa da pasta;
  - as junções das linhas numa atualização de patch;
  - a PEP 514 em `WorkbenchTest`;
  - o `which`, os venvs e a correção (também pela pasta do projeto);
  - os projetos, o Diagnóstico, a Limpeza e a CLI com `--catalog-dir`.
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` e `npm run typecheck`: sem avisos.
- A simulação do `wb php apply-profile` nas 6 versões reais continua "Nothing to do".
- **Raiz falsa:** `scripts\phase14\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`. O `Scenario` usa rede real e passou inteiro:
  - o 3.13.18 e o 3.12.16 foram instalados, com o SHA-256 do `SHA256SUMS`, e o uv 0.13.12, com o `digest`;
  - `python`, `python3` e `pip.exe` respondem pelo `current`;
  - o OpenSSL é o 3.5.10 e o SQLite o 3.54.1;
  - os caches e o `PYTHONUSERBASE` ficaram em `data\`;
  - o `wb python use 3.12` mudou o `python -V` no mesmo terminal;
  - um wheel montado na hora, sem rede, foi instalado num venv sobre `bin\python\3.12`, e o `wbdemo.exe` dele rodou;
  - um venv sobre o `current` foi corrigido pelo `wb python venv fix`, com backup;
  - o `uv venv` e o `uv pip install --offline` funcionaram;
  - a Limpeza achou os 3 `.venv` e o cache do uv;
  - a simulação da remoção do 3.12 listou os 2 venvs afetados;
  - o `AppData\Roaming\uv` não foi tocado.
- O `Launch` precisa do `Setup` rodado no seu PowerShell, porque as chaves gravadas pelo meu shell não aparecem para o app da sua sessão. As telas foram conferidas no modo navegador, com os dados de exemplo.

## 5. PC real, um passo por vez, cada um com o seu ok

1. **Executáveis trocados.** Os antigos estão em `_archive\workbench-exe-phase13-194bbc4` e `_archive\wb-exe-phase13-194bbc4`. O hash dos novos bate com o do build.
2. **Python 3.13.18 e 3.12.16 instalados**, com o SHA-256 igual ao publicado (`cf57a888…` e `952f83b1…`).
   - Há as junções `3.13`, `3.12` e `current` (no 3.13).
   - A PEP 514 está em `HKCU\Software\Python\Workbench\3.13` e `\3.12`.
   - O `PythonCore\3.14` do pymanager não foi tocado.
3. **Integração.**
   - As 4 entradas entraram no começo do PATH do usuário, que continua `REG_EXPAND_SZ`.
   - `PIP_CACHE_DIR` e `PYTHONUSERBASE` foram gravadas.
   - O backup está em `data\backup\20261202-180902-integrate`.
   - O TLS até o `pypi.org` funcionou: um GET de leitura no índice do pip.
4. **uv 0.13.12 instalado** (SHA-256 `12c4aa57…`, pelo `digest`).
   - As 6 variáveis `UV_*` foram gravadas, com o backup em `data\backup\20261202-180955-integrate`.
   - Num ambiente de terminal novo:
     - o `uv` é o do Workbench;
     - `uv python find` dá o `bin\python\current`, e `uv python find 3.12` dá o `bin\python\3.12`;
     - o cache e as ferramentas ficam em `data\`.

O Diagnóstico ficou sem erros. No grupo Python, só aparece a nota sobre o pymanager e o uv do AppData. Os dois avisos que restam não são desta fase: o DNS, com a bandeja fechada, e o domínio `.test` de um site, que falta no `hosts` de reserva.

## 6. Divergências e ocorrências

- **O `py.exe` do pymanager vê as versões do Workbench, mas não as usa como padrão.** Uma primeira conferência, logo depois da instalação, não as achou; refeita, `py list` mostra `Workbench\3.13` e `Workbench\3.12`, e `py -V:Workbench\3.12 -V` dá 3.12.16. O padrão do `py` continua sendo o Python mais novo que o próprio pymanager instalou (o 3.14.6), e o `py` não olha o PATH. A PEP 514 serve também ao uv (conferido: o uv que você já tinha em `.local\bin` achou o 3.13 só pelo registro) e às IDEs que leem o registro. Como combinado, o `py.exe` não foi mexido.
- **`python-launcher-other`**, previsto no plano, foi incorporado ao `python-other-installs`. O padrão do `py.exe` não pode ser lido sem rodá-lo.
- **A pré-versão (3.16.0a2) não aparece nem com `--all`.** O `--all` mostra as linhas antigas (abaixo da 3.10), não pré-versões. Uma pré-versão não seria instalável com segurança pelas junções de linha.
- **O pacote não traz `Scripts\pip.exe`:** está confirmado no pacote real. O `configure` gera os lançadores, e o `where pip` acha o do `current`.
- **O `uv python find 3.12` falha na raiz falsa.** Lá a PEP 514 fica em `WorkbenchTest`, que o uv não lê. No PC real funciona. O cenário passou a dar o 3.12 ao `uv venv` pelo caminho da junção.
- **`wb python venv fix`** aceitava só a pasta do venv. Passou a aceitar também a do projeto, e o teste cobre isso.
- **Textos:**
  - a instalação do Python dizia "npm pip 26.3" (herança do Node); foi corrigido;
  - o rótulo "zip:" do plano de instalação aparece também para o `.tar.gz` e fica como está.
- **`cargo test --workspace`:** uma rodada ficou parada sem imprimir nada e foi interrompida. Com a saída num arquivo, a rodada seguinte terminou em segundos. A causa provável é o filtro da saída (`grep`/`head`), mas isso não foi confirmado.
- **O teste do DNS da fase 10** (`PortBusy`) falhou uma vez em paralelo e passou isolado, como já registrado na fase 13.
- **O aviso do pymanager.** Na investigação, `py list` mostrou uma vez "Python install manager was successfully updated to 26.4". Nada foi instalado.

## 7. Limpeza de fim de fase

- **Saiu**, com o seu ok:
  - `target\`, com `cargo clean` (21,1 GiB);
  - a raiz falsa `%TEMP%\workbench-tests\phase14`, para a Lixeira;
  - as chaves `HKCU\Software\WorkbenchTest\phase14` e a PEP 514 da raiz falsa (`WorkbenchTest\pep514-a83258aeab6db4b4`). O `WorkbenchTest` ficou vazio e saiu.
- **Código morto:** nenhum. As funções novas estão todas em uso.
- **Ficou:**
  - `docs/prompts/phase-14.md` e `scripts\phase14\fake-root.ps1`, citados neste relatório;
  - `.claude/launch.json`, `dist\` e `src-tauri\gen\`, ignorados pelo git e usados no dia a dia.

## 8. Avaliação: Go, Java e Ruby

| | Go | Java | Ruby |
|---|---|---|---|
| Lista de versões | `go.dev/dl/?mode=json`, com SHA-256 por arquivo | API `api.adoptium.net/v3`, com SHA-256 | Releases do RubyInstaller2 no GitHub, com `digest` |
| Pacote | zip de `dl.google.com/go/`, cerca de 75 MB | zip do GitHub `adoptium/temurinNN-binaries`, de 135 a 196 MB | `.7z` (15 MB) ou `.exe` (Inno Setup) |
| Pasta | `bin\go\go-<v>-win-x64` | `bin\java\jdk-<v>`, com `JAVA_HOME` em `bin\java\current` | `bin\ruby\ruby-<v>-x64` |
| Variáveis | `GOPATH`, `GOMODCACHE` e `GOCACHE` em `data\`; `GOTOOLCHAIN=local`, para o Go não baixar outras versões sozinho | `JAVA_HOME` | `GEM_HOME` e o cache em `data\` |
| Obstáculos | nenhum: sem admin, sem dependência nova | **o JDK 17 (MSI) está no PATH do sistema**, que vem antes do PATH do usuário, e há um `JAVA_HOME` do sistema; tirá-los pede um script elevado, como o do nvm na fase 7. O Gradle e o Android, que você usa, dependem dele | o `.7z` pediria mais uma crate; as gems nativas pedem o devkit do MSYS2 (cerca de 1 GB, pelo `ridk install`) |
| Tamanho do trabalho | pequeno, do tamanho do Node | médio | o maior dos três |

**Recomendação:**
- **Go** é o próximo mais simples, quando houver uso para ele.
- **Java** vale se o JDK do sistema passar a incomodar, junto com o script elevado.
- **Ruby** só com uma necessidade concreta.

## 9. Pendências

- **A troca pela bandeja e a aprovação final no app são suas:** as telas Python e uv, a linha no Painel e o submenu Python. Depois de trocar pela bandeja, confira `python -V` num terminal novo.
- **O projeto Python de `apps`:** o `.venv` dele aponta para o 3.12 do uv do AppData (`Home::Other`, sem achado). Com `UV_PYTHON_PREFERENCE=only-system`, o próximo `uv sync` ou `uv run` ali deve recriar o venv sobre o `bin\python\3.12`, e o cache novo baixa os pacotes de novo (cerca de 2,4 GB). Isso só acontece quando você rodar o uv no projeto.
- **Fora do Workbench, como estavam:** o uv 0.11.3 de `.local\bin` e os Pythons e o cache dele no AppData. O Diagnóstico informa que existem. Desinstalá-los fica a seu critério (o pymanager saiu: seção 10).
- **A pasta vazia `AppData\Local\Python`** ficou depois do `--purge` do pymanager e não foi apagada.
- **Um `python -m venv` rodado pelo PATH grava `home = bin\python\current`:** é o comportamento do Python. A tela Projetos e o Diagnóstico apontam esses venvs, e o `wb python venv fix` os corrige. O uv também não resolve junções: quando acha o Python pelo PATH, grava o `current` do mesmo jeito. Para evitar isso, use `bin\python\<x.y>\python.exe -m venv` ou `uv venv --python C:\workbench\bin\python\<x.y>\python.exe`.

## 10. O Python Install Manager removido (03/12/2026, a seu pedido)

O `py` era o lançador do **Python Install Manager** da PSF, um gerenciador de versões do Python oficial, redundante com o Workbench. Antes de remover, conferi que nada nos projetos nem nas configurações do VS Code dependia dele. O 3.14 tinha só `openpyxl`, `pypdf` e `et_xmlfile` instalados à mão, que o `python` dos terminais já não usava desde a integração.

1. **Backup:** a chave `HKCU\Software\Python` (`.reg`) e o PATH do usuário, em `data\backup\20261203-115816-pymanager`.
2. **`py uninstall -y 3.14` e `py uninstall -y --purge`:**
   - saíram o 3.14.6, os atalhos de `AppData\Local\Python\bin`, o cache e a chave `PythonCore`;
   - o próprio pymanager tirou a entrada `AppData\Local\Python\bin` do PATH, mantendo o tipo e a ordem;
   - as chaves `Workbench\3.13` e `\3.12` ficaram intactas.
3. **`Remove-AppxPackage`** do `PythonSoftwareFoundation.PythonManager` 26.4, só do seu usuário e sem administrador. Saíram o `py` e os aliases dele no `WindowsApps`.
4. **O PATH do usuário:** a entrada `AppData\Local\Python\pythoncore-3.14-64`, que apontava para uma pasta que não existe mais, saiu com backup antes (`user-path-before-step3.txt`). O tipo `REG_EXPAND_SZ` foi mantido, e o Windows foi avisado (`WM_SETTINGCHANGE`).

Depois, num ambiente de terminal novo:
- `python` e `python3` só existem no `bin\python\current`, e o `py` não existe mais;
- o Diagnóstico ficou sem erros nem avisos, com só a nota sobre os Pythons do uv do AppData.
