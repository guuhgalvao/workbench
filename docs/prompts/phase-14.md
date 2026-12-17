# Fase 14 — Python (e a avaliação de outras linguagens)

Leia antes:
- `CLAUDE.md` (a conversa comigo é sempre em português do Brasil; commits e código em inglês), sobretudo as regras 1 (PATH do usuário), 2 (com as três exceções), 4 (administrador), 5 (origens de download) e 7 (dependências e software novo);
- em `docs/plan.md`, a seção "Fase 14" (as alternativas para o Python) e a "Fases seguintes" (as regras que valem para todas as fases, inclusive a limpeza de fim de fase);
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-5.md` e `phase-7.md`: o catálogo, a instalação atômica em `tmp\staging`, as junções `current`, o `tool::ToolSpec`/`Hooks` e a integração (a ordem das entradas do PATH do usuário);
  - `phase-8.md`: o Mailpit e o pnpm vindos das releases do GitHub (`github`, o `digest` SHA-256);
  - `phase-11.md`: as fontes da Limpeza e as regras do que sai de vez e do que vai para a Lixeira;
  - `phase-13.md`: a tela Projetos (tipos, pendências, "Rodar"), o Novo projeto dos apps, a barra por faixas (`Stage::Step` com `from`/`to`) e o Excluir projeto.

Hoje o PHP, o Node, o pnpm, o MySQL, o PostgreSQL, o Nginx, o Mailpit e o `cloudflared` são do Workbench. O Python não: o 3.13 do Laragon foi para `_archive\laragon\bin\python\python-3.13` junto com o resto do Laragon, e o que houver no PATH (o `py.exe`, os aliases da Microsoft Store em `WindowsApps`, outra instalação) não é gerenciado.

Esta fase traz o Python no mesmo modelo do PHP e do Node (versões em `bin\python`, junção `current`, troca pela janela, pela bandeja e pela CLI), o `uv` como ferramenta opcional para os projetos, e uma avaliação, só em relatório, de Go, Java e Ruby.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não baixe nada, não instale nada, não crie venv e não mude o PATH. Pode ler as pastas, o registro (só leitura) e o PATH, e consultar só os cabeçalhos e as listagens das origens candidatas. O que exigir administrador, gere como comando para eu rodar.

**Estado atual neste PC**
- Todo `python.exe`, `python3.exe`, `py.exe`, `pip.exe` e `uv.exe` encontrado no PATH do usuário e no do sistema, na ordem em que o Windows os acha, com a versão e de onde vêm (instalador do python.org, Microsoft Store, `WindowsApps`, Laragon, Chocolatey, outro).
- Os aliases de execução de aplicativo da Microsoft Store (`python.exe` e `python3.exe` em `%LOCALAPPDATA%\Microsoft\WindowsApps`): se estão ligados e o que acontece quando um deles vem antes do `bin\python\current` no PATH.
- O Python Launcher (`py.exe`): se existe, onde, e o que ele lista (`py -0p`). Diga se ele enxergaria as versões do Workbench (as chaves PEP 514 em `HKCU\Software\Python`) e se isso é desejável.
- O que ainda usa o Python do Laragon ou outro: projetos em `www` e `apps` com `requirements.txt`, `pyproject.toml`, `uv.lock`, `poetry.lock`, `Pipfile`, `.python-version` ou `.venv`; scripts das fases anteriores; ferramentas como o `node-gyp`. Não leia valores de `.env`.
- As variáveis do ambiente do usuário ligadas ao Python (`PYTHONHOME`, `PYTHONPATH`, `PIP_*`, `UV_*`, `VIRTUAL_ENV`), só os nomes e se existem.

**Python**
- **`python-build-standalone`** (recomendado pelo plano): a origem exata (as releases do `astral-sh/python-build-standalone` no GitHub), os nomes dos arquivos para Windows x64 (`install_only` ou `install_only_stripped`, e a diferença), o que é publicado para conferir (o `SHA256SUMS` da release, o `digest` da API) e o tamanho.
  - Como montar o catálogo das versões (3.12, 3.13 e a mais nova) sem baixar a lista inteira de assets de cada release.
  - O que vem dentro: `pip`, `venv`, `ensurepip`, `tkinter`, `sqlite3`, `ssl` (qual OpenSSL e onde ele procura as CAs), e o que falta em relação ao instalador do python.org.
  - A pasta: `bin\python\python-<versão>-win-x64`, no modelo do Node, e a junção `bin\python\current`.
- **O PATH do usuário:** quais entradas (`bin\python\current` e `bin\python\current\Scripts`), em que posição da lista da integração, e como elas ficam à frente dos aliases do `WindowsApps` sem tocar no PATH do sistema (regra 1).
- **pip e caches:** `PIP_CACHE_DIR` em `data\pip-cache`; o destino do `pip install --user` (`PYTHONUSERBASE` em `data\`, ou nada, porque cada versão tem os seus pacotes); o `pip.ini` global de cada versão, como o `npmrc` do Node; o `pip` confiar na CA local (o bundle `etc\ssl\cacert-workbench.pem` da fase 10, por `PIP_CERT`, `SSL_CERT_FILE` ou `REQUESTS_CA_BUNDLE`), e o que cada uma afeta.
- **`uv` como ferramenta** (`bin\uv\uv-<versão>-win-x64`, junção `current`): a origem (releases do `astral-sh/uv`), o checksum publicado, e como impedir que ele instale Pythons e grave no registro ou nas pastas próprias dele (`UV_PYTHON_PREFERENCE`, `UV_PYTHON_INSTALL_DIR`, `UV_CACHE_DIR`, `UV_TOOL_DIR`…), todas apontando para `data\` ou para o Python do Workbench. Diga se ele deve entrar nesta fase ou depois.
- **Versão por projeto:** o `.python-version` (e o `requires-python` do `pyproject.toml`), lidos como o `.nvmrc` da fase 7 (`wb python which [<pasta>]`).
- **A atualização:** o que muda numa troca de patch (3.13.x → 3.13.y) para os venvs criados com a versão anterior, já que o venv aponta para a pasta da versão. Diga como o Workbench avisa ou resolve isso, e se a remoção de uma versão com venvs que dependem dela deve recusar ou só avisar.

**Integração com o que existe**
- A tela Python (no modelo das telas Node e pnpm, com as peças de `ToolParts.tsx`), o submenu Python na bandeja e o Painel com a versão ativa.
- Projetos (fase 13): o tipo "Python" na lista, a versão pedida, a pendência "Python que falta" e o comando de dev do "Rodar", se houver um seguro de calcular dos arquivos.
- O Diagnóstico: os conflitos no PATH (aliases da Store, `py.exe`, outro Python antes do `current`), a versão ativa sem `pip`, o `pip` sem a CA.
- A Limpeza (fase 11): os `.venv` dos projetos (só com `requirements.txt`, `pyproject.toml` ou lockfile ao lado, e parados há N dias, como o `node_modules`), o `__pycache__`, e os caches do pip e do `uv` em `data\`.
- A CLI: `wb python list|current|use|available|install|update|remove|which`, e `wb uv …` se o `uv` entrar, tudo simulado sem `--apply` quando altera; `wb integrate --python-version`.

**Avaliação, só no relatório** (nada é instalado): Go, Java (JDK) e Ruby no mesmo modelo. Para cada um: a origem oficial dos zips para Windows x64 e o que ela publica para conferir, a pasta e a junção, as variáveis (`GOPATH`, `GOCACHE`, `JAVA_HOME`, `GEM_HOME`…) apontadas para `data\`, o que exigiria de administrador ou do sistema, e o tamanho do trabalho.

**Origens novas de download** (regra 5), só com a minha aprovação:
- o GitHub, só nos caminhos `astral-sh/python-build-standalone` e, se o `uv` entrar, `astral-sh/uv` (releases), com os hosts de redirecionamento já aceitos;
- o `pip` e o `uv` rodados nos projetos baixam do PyPI pelas próprias origens, como o Composer e o npm: diga se isso precisa de alguma regra nova.

**Decidir** — traga a sua recomendação para cada um:
1. A distribuição (`install_only` ou `install_only_stripped`) e as versões iniciais (3.13 e 3.12, conforme o plano).
2. As entradas do PATH e o que fazer com os aliases da Microsoft Store (eles só se desligam pelas Configurações do Windows: diga se o Diagnóstico só avisa).
3. O `py.exe`: as versões do Workbench aparecem nele (chaves PEP 514 no `HKCU`), ou não.
4. Onde ficam os pacotes do `pip install --user` e o `pip install` global de cada versão.
5. O `uv` nesta fase, ou depois, e como ele fica preso ao Python e às pastas do Workbench.
6. O que acontece com os venvs numa atualização ou remoção da versão.
7. O destino do Python do Laragon em `_archive` (fica onde está).

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o catálogo, a conferência e a instalação do Python (`ToolSpec`/`Hooks`), com testes no servidor falso;
  2. a troca pela junção, a integração (PATH do usuário, `PIP_CACHE_DIR` e o resto que for aprovado) e o `wb python which`;
  3. a tela Python, a bandeja e o Painel;
  4. o `uv`, se entrar;
  5. Projetos, o Diagnóstico, a Limpeza e a CLI;
  6. a avaliação de Go, Java e Ruby, no relatório.
- Os testes das fases anteriores têm de continuar passando, e a simulação de `wb php apply-profile` nas 6 versões reais tem de continuar "Nothing to do".
- Testes automáticos usam raiz falsa, chaves falsas (`HKCU\Software\WorkbenchTest`) e portas altas, nunca o PATH real, o `bin\python` real nem os projetos reais.
- **Raiz falsa** (`scripts\phase14\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, no modelo das fases anteriores): o 3.13 e o 3.12 baixados de verdade (com o meu ok), a troca entre eles, um venv criado e um pacote instalado de um wheel local (sem rede), a Limpeza achando o `.venv` e o cache.
- **Cada passo no PC real é confirmado por mim, um por um:**
  1. trocar os executáveis;
  2. o download e a instalação do 3.13 e do 3.12;
  3. a integração no PATH do usuário (com backup, regra 1);
  4. o `uv`, se entrar.
- **Lições das fases anteriores:**
  - no PowerShell 5.1, o `Start-Process` não põe aspas nos argumentos, e o caminho do usuário tem espaço (`%USERPROFILE%\…`): use o `ConvertTo-ArgText`;
  - no PowerShell, não dê a funções nomes de aliases (`R` é `Invoke-History`, e a função nunca roda);
  - os scripts são só ASCII e rodam no Windows PowerShell 5.1; numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`);
  - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa), e variáveis novas do ambiente do usuário não chegam ao seu shell;
  - o Workbench não aceita junção como versão: numa raiz falsa, copie a versão em vez de apontar para a real;
  - comandos de ferramentas recebem a pasta exata na linha de comando, e não só pelo ambiente (fase 11: `--store-dir`, `--cache`);
  - um passo longo precisa de peso na barra (fase 13: `Stage::Step` com `from`/`to` e as linhas lidas), senão ela fica parada e salta para o fim;
  - no modo navegador (`npm run dev`), o mock tem de emitir os eventos (`mock:jobs-changed`) que o app real emite;
  - o Node ativo no PC é o 16: o `npm run typecheck` roda com um Node mais novo à frente no PATH do comando, sem trocar o `current`;
  - `git status` regrava o índice: use `--no-optional-locks`;
  - confira no próprio programa e no próprio Windows, e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
  - não imprima conteúdo pessoal na saída: senhas, tokens, valores de `.env`;
  - feche a bandeja real antes de abrir a da raiz falsa.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- O visual segue o das telas Node e pnpm. A aprovação final é minha, no app rodando.
- **No fim:** a limpeza de fim de fase (lista com o motivo de cada item, e só o que eu aprovar sai), e o `CLAUDE.md` passa a citar o Python (e o `uv`), as pastas no mapa de `C:\workbench` e as origens novas.

## Critérios de aceite

Os da Fase 14 em `docs/plan.md`.

## Limites

- Nada que exija administrador; se surgir, vira um script elevado que eu rodo, com simulação por padrão, `-Apply` e `-Undo`.
- Nunca o PATH do sistema nem o `setx` (regra 1). Os aliases da Microsoft Store e o `py.exe` não são mexidos pelo Workbench: no máximo, o Diagnóstico avisa e diz onde desligar.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2. O `_archive\laragon` fica como está.
- Nenhum venv, pacote ou projeto é criado ou apagado no PC real sem o meu ok para cada um.
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.

## Entrega

`docs/reports/phase-14.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase seguinte.
