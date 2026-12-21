# Fase 25 — Relatório: ferramentas em uso, telas sob demanda, CLIs e Docker (0.25.0)

21/12/2026. Plano aprovado: `docs/plan.md`, "Fase 25". **Rascunho:** os testes do mantenedor na `v0.25.0-rc.1` (seção 8), a medição da janela (seção 3) e a limpeza de fim de fase (seção 9) entram depois.

## 1. O que foi feito

| PR | O quê |
|---|---|
| #19 | A seção do plano e as regras do `CLAUDE.md` (a regra 5 com as três origens das CLIs gerenciadas). |
| #20 | **Ferramentas em uso:** um interruptor por área (Ajustes > Ferramentas em uso). Uma área desligada some da barra lateral, da busca, do Painel, da bandeja e do Novo projeto, e o `snapshot`, o Diagnóstico, os conflitos e a Limpeza não a varrem. Nada sai do disco, e a CLI não muda. |
| #21 | **Telas sob demanda:** cada página, menos o Painel, é carregada quando abre (`React.lazy`). |
| #22 | **O motor das CLIs:** um manifesto JSON por CLI, a detecção (o PATH do sistema e do usuário, e os globais de cada Node), a instalação de uma versão só, a conta (só a identidade) e a tela "CLIs" (subpágina de Projetos). |
| #23 | **As CLIs gerenciadas:** o GitHub CLI, o flyctl e o kubectl, e os achados `cli-shadowed` e `cli-other-copy` (também no cartão Conflitos). |
| #24 | **A versão mais nova das CLIs só detectadas**, lida da fonte oficial de cada fabricante, só a pedido. |
| #25 | **Docker:** o motor, o contexto e o Compose (só detectados), e o "Subir" e o "Parar" do Compose de um projeto. |
| este | A versão `0.25.0` e o rascunho deste relatório. |

Nenhuma dependência nova. As origens novas, aprovadas pelo mantenedor em 21/12/2026, estão na regra 5:
- as releases do `cli/cli` e do `superfly/flyctl`, e o `dl.k8s.io/release/`;
- para a versão mais nova das CLIs só detectadas, só lidas: as tags do `aws/aws-cli`, a release mais nova do `Azure/azure-cli`, o arquivo de componentes do Google Cloud CLI no `dl.google.com` (um host novo) e o `latest` de cinco pacotes no registry do npm.

## 2. Os critérios de aceite

| # | Critério | Estado |
|---|---|---|
| 1 | Só o PHP ligado | Feito: um teste confere que o `snapshot` e o Diagnóstico só varrem o PHP, e que religar uma área não perde nada (#20). |
| 2 | Bundle menor, janela mais rápida | O bundle inicial caiu 17% (seção 3). O tempo da janela é medido no app depois da `rc.1`. |
| 3 | O motor com um catálogo falso | Feito: instalar, atualizar, remover, o selo e um checksum errado recusado; e um teste das URLs dos manifestos contra `ORIGINS` (#22, #24). |
| 4 | A raiz falsa com as três CLIs reais | Feito pelo agente (seção 5). Neste PC, só a detecção; nada foi instalado. |
| 5 | A conta nunca mostra um token | Feito: um teste com a saída real de cada CLI e um token falso nela (#23). |
| 6 | Telas, textos, `check-unchanged` e CI | As telas nos dois idiomas e nos dois temas, `texts.mjs check` e `parity` com 0, o CI verde em todos os PRs. O `check-unchanged` está na seção 4. |
| 7 | Fim de fase | Este relatório (rascunho) e a limpeza (seção 9, pendente). |

## 3. As medições

**O bundle inicial** (`index.js`, build de produção):

| | 0.24.0 | 0.25.0 |
|---|---|---|
| bytes | 1.164.764 | 962.090 |
| gzip | 328,65 kB | 285,31 kB |

**O tempo até a página aparecer**, num build servido pelo `vite preview` e aberto pelo Edge sem janela (mediana de 25 execuções por página):
- a montagem do app e o Painel ficaram iguais, dentro do ruído (de 29 a 43 ms antes, de 33 a 43 ms depois);
- as outras páginas iniciais ficaram de 20 a 30 ms mais lentas nesse teste, porque ali o `get_state` falha na hora e o carregamento da página fica exposto. No app, ele acontece durante o `get_state`.

**No app:** o `data\logs\workbench-window.log` deste PC dá, para a 0.24.0, 9 aberturas desde 16/12 com mediana de 786 ms (de 475 a 984 ms). A parte do JavaScript é de cerca de 40 ms, e por isso um ganho fica dentro do ruído. A medida da 0.25.0 sai do mesmo log, depois das aberturas da `rc.1`. *(pendente)*

## 4. O `check-unchanged`

Contra a captura da base da fase (`cba73ef`), sem os prints, em 21/12/2026:
- **Só acréscimos:** nenhum teste, comando, opção, comando do Tauri ou evento sumiu.
- **Os testes:** o núcleo foi de 620 para 662.
- **A ajuda:** entrou o grupo `wb cli` (`list`, `docker`, `available`, `install`, `update`, `remove`, `delete-package`, `account`) e o `wb project compose`.
- **Os nomes do Tauri:** entraram os comandos das áreas (`get_features`, `set_feature`), das CLIs (`get_clis`, `get_cli_account`, `get_cli_catalog`, `get_cli_latest`, `install_cli`, `update_cli`, `plan_cli_remove`, `apply_cli_remove`, `open_cli_link`, `open_cli_folder`) e do Docker (`get_docker`, `run_project_compose`).
- **Iguais:** as saídas da CLI, o perfil e os avisos do `cargo doc`.

## 5. A raiz falsa (21/12/2026)

`scripts\phase25\fake-root.ps1` (o `Setup` e o `Scenario` com `-Apply`, pelo `wb` de debug), no `%TEMP%`, com as chaves em `HKCU\Software\WorkbenchTest\phase25`:
- **Instalação:** o gh 2.108.0, o flyctl 0.5.39 e o kubectl 1.38.0, baixados das origens aprovadas.
  - O gh tem a assinatura da GitHub; o flyctl e o kubectl não são assinados.
  - As três ganharam o selo, e o flyctl, o `fly.exe`.
  - Os pacotes baixados foram apagados depois de conferidos, e uma segunda instalação foi recusada.
- **Atualização:** a partir de uma pasta "2.0.0"; a versão antiga foi para a Lixeira de teste.
- **Integração:** o `integrate` pôs as três entradas no PATH e as duas variáveis, e o `disconnect` as tirou.
- **Diagnóstico:** o `cli-shadowed` (um kubectl falso no PATH do sistema falso), o `cli-other-copy` (um flyctl falso no fim do PATH do usuário) e o `cli-modified` depois de trocar um exe.
- **Conta:** a do kubectl, lida de um kubeconfig falso. A do gh e a do flyctl ficaram em "consulta um servidor" sem o pedido.
- **Remoção:** a do kubectl.

A configuração das CLIs ficou numa pasta falsa durante cada comando. A raiz e as chaves foram para a Lixeira no fim.

## 6. O que a fase achou

- **O `flyctl version` não é inofensivo.** Ele cria a pasta de configuração, pode encerrar um agente antigo e envia métricas com o token de quem está logado. Por isso:
  - uma cópia do flyctl achada no PATH nunca é executada, e a versão da cópia do Workbench vem do nome da pasta;
  - a conferência da instalação é a única execução, com a configuração numa pasta temporária e as métricas desligadas (`checkEnv`, nunca gravado).
- **O `dl.k8s.io`** responde direto, sem redirecionamento, ao `stable.txt`, aos `stable-1.<N>.txt`, ao `kubectl.exe` e ao `.sha256`.
- **As tags do `aws/aws-cli`** vêm em ordem de versão (`2.36.20` antes de `2.36.19`), e a leitura fica com a maior da linha 2.
- **O Docker:**
  - o motor só é consultado por um pipe deste PC que existe; a lista de `\\.\pipe\` é lida sem abrir o pipe;
  - o `docker info` nunca roda, porque mostra o login do registry;
  - um contexto `ssh://` ou `tcp://` nunca é contatado.
- **As portas presas pelo Docker** já eram os achados de porta de cada serviço, com a dica do Docker (fase 22), e não ganharam um código próprio.

## 7. Limites conhecidos

- **"Subir com o Compose"** é `docker compose up -d`: o Compose recria um serviço cujo arquivo mudou e baixa as imagens dos registries que o arquivo diz. O "Parar" é o `stop`, que não remove nada.
- **A conta do flyctl**, pedida por quem usa, roda o próprio flyctl, que pode enviar as métricas dele.
- **Um contexto do kubectl com cara de token** (longo, sem `:`, `@` nem `/`) é descartado e aparece como "nada para ler".
- **O "Subir" e o "Parar" do Compose** não rodaram contra um Docker de verdade pelo agente: isso baixaria uma imagem e criaria contêineres neste PC (seção 8).

## 8. Os testes do mantenedor na `v0.25.0-rc.1`

*(pendente: a atualização pelo app no canal de pré-releases e a lista de testes combinada em 21/12/2026)*

## 9. Limpeza de fim de fase

*(pendente)*
