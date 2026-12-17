# Fase 10 — Domínios e confiança: DNS próprio, `.localhost` e a CA fora do navegador

Leia antes:
- `CLAUDE.md` (a conversa comigo é sempre em português do Brasil; commits e código em inglês);
- em `docs/plan.md`, a seção "Fase 10" e a "Fases seguintes" (as regras que valem para todas as fases, inclusive a limpeza de fim de fase);
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-9.md`: o Nginx, os sites (`etc\sites.json`), a CA (`ssl`), o `hosts` (`scripts\phase9\hosts-ADMIN.ps1`, `etc\hosts.workbench`), o grupo Web do Diagnóstico e a seção 6, em especial os itens 10 (a CA fora do navegador), 12 (desempenho) e 13 (domínios);
  - `phase-8.md`: o supervisor, o pipe da CLI com a bandeja e o que deu errado nos testes reais;
  - `phase-7.md`: como a integração mexe no ambiente do usuário (`HKCU\Environment`, com backup), que é o caminho do `NODE_EXTRA_CA_CERTS`.

Hoje os sites respondem como `<site>.test` pelo bloco do Workbench no `hosts`, que eu atualizo com um script elevado a cada site novo. A fase 9 deixou quatro problemas:
- o `hosts` não tem curinga: `tenant.<site>.test` não resolve fora do navegador, embora o Nginx e o certificado aceitem `*.<site>.test`;
- cada site ou domínio novo pede o script elevado;
- `*.localhost` resolve no Chrome, no Edge e no `curl.exe`, mas não no Windows (`Resolve-DnsName`, .NET), no PHP (`gethostbyname`) nem no Node (`dns.lookup`), testado em 26/11/2026;
- o PHP (cURL e OpenSSL usam `etc\ssl\cacert.pem`) e o Node não confiam na CA do Workbench: um projeto não consegue chamar outro por `https://<site>.test`. O `curl.exe` do Windows (Schannel) recusa com "the revocation status is unknown" e só funciona com `--ssl-no-revoke`.

A proposta aprovada: um DNS próprio na bandeja, em `127.0.0.53:53`, respondendo só a `*.test` e `*.localhost`. Uma regra NRPT do Windows, criada uma vez por um script elevado que eu rodo, manda essas consultas para ele. Junto vêm o `.localhost` em todos os sites e a CA confiada pelo PHP e pelo Node.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não crie a regra NRPT, não mexa no `hosts`, no `cacert.pem`, no ambiente do usuário nem no repositório de certificados. Pode abrir sockets em portas de teste e rodar consultas, sem deixar nada no ar.

**Estado atual neste PC**
- O DNS do Windows:
  - os servidores de cada interface (no Wi-Fi é o NextDNS; na Ethernet, `8.8.8.8`);
  - se há DNS sobre HTTPS configurado no Windows;
  - as regras NRPT existentes (`Get-DnsClientNrptRule`) e as políticas que as afetem.
- Quem usa a porta 53:
  - o `0.0.0.0:53` UDP é do ICS (`SharedAccess`, um `svchost`);
  - abrir `127.0.0.53:53` e `127.0.0.1:53` (UDP e TCP) sem administrador funcionou em 26/11/2026; confirme, e diga se o ICS, o WSL, o Docker Desktop ou o Hyper-V atrapalham.
- O "DNS seguro" do Chrome e do Edge: como está configurado, e como cada um se comporta quando existe uma regra NRPT. Traga a fonte (documentação do Chromium ou teste) e não presuma.
- `.localhost`:
  - o resolvedor do Windows envia consultas `*.localhost` ao DNS (e, portanto, à regra NRPT), ou responde sozinho? Confira no próprio Windows e não pela RFC;
  - o Windows aceita nomes `*.localhost` vindos do `hosts`? Isso precisa de administrador para testar: se for necessário, gere um script de teste com volta, para eu rodar.
- A CA fora do navegador:
  - `etc\ssl\cacert.pem`: de onde veio (fase 1, `curl.se`), como é atualizado e quem o usa (`curl.cainfo`, `openssl.cafile` no perfil);
  - o Node: `NODE_EXTRA_CA_CERTS` e a opção `--use-system-ca` (desde qual versão, e se as versões instaladas a têm);
  - o Composer e outras ferramentas que chamem sites locais por HTTPS;
  - o `curl.exe` do Windows: se uma lista de revogação local (ponto de distribuição no certificado) resolveria, e o custo disso.

**DNS da bandeja**
- O respondedor:
  - no processo da bandeja;
  - só A e AAAA para `*.test` e `*.localhost` (`127.0.0.1` e `::1`);
  - recusa todo o resto e nunca encaminha consultas;
  - UDP e TCP;
  - limites contra pacotes malformados.
- Escrito à mão (o formato é simples) ou com uma crate (`hickory-proto`, `simple-dns`…)? Traga os dois com prós e contras: tamanho, licença, manutenção, e quanto código próprio sobra.
- Responder a qualquer `*.test` (um nome sem site recebe o 404 do Nginx) ou só aos nomes dos sites e seus subdomínios?
- Serviço do supervisor (aparece no Painel, inicia e para) ou parte fixa da bandeja? O que acontece com os nomes quando a bandeja está fechada, e se o bloco do `hosts` deve ficar como reserva para os nomes principais.
- Porta e endereço configuráveis em `data\settings.json` (`web` ou uma seção nova), com os testes numa porta alta.

**A regra do Windows (NRPT)**
- Como criar e tirar a regra sem a GUI: `Add-DnsClientNrptRule` grava em política local? Diga onde fica no registro, se sobrevive a reinício e a atualização do Windows, e se conflita com GPO ou VPN.
- `scripts\phase10\dns-ADMIN.ps1 [-Apply] [-Undo <pasta>]`: simulação por padrão, com backup do estado anterior e volta completa. Diga se `.localhost` entra na mesma regra.
- O que acontece com o NextDNS e com o DNS sobre HTTPS do Windows quando a regra existe.

**`.localhost` em todos os sites**
- `<site>.localhost` e `*.<site>.localhost` no `server_name` e no certificado de cada site. O que muda no `sites.json` (hoje `localhost` é opcional por site) e no `etc\hosts.workbench`.
- O `.test` continua sendo o principal, e nenhum `.env` dos projetos muda nesta fase.

**A CA fora do navegador**
- PHP: um bloco marcado da CA no `etc\ssl\cacert.pem` (com backup, regravado quando a CA muda ou o `cacert.pem` é atualizado) ou um bundle próprio (`etc\ssl\cacert-workbench.pem` = o `cacert.pem` + a CA) apontado pelo perfil.
  - Se o perfil muda, é com o diff do `php.ini` mostrado antes e backup datado (regra 3).
- Node: `NODE_EXTRA_CA_CERTS` no ambiente do usuário, pela integração (`wb integrate`, com backup do `HKCU\Environment`), apontando para o certificado da CA, e a volta no `wb disconnect`.
- `curl.exe` do Windows: documentar o `--ssl-no-revoke` ou publicar uma lista de revogação local.

**Integração e Diagnóstico**
- Achados novos no grupo Web, por exemplo:
  - DNS parado;
  - porta ocupada e por quem;
  - regra NRPT ausente ou apontando para outro endereço;
  - um nome de teste que não resolve pelo Windows;
  - a CA fora do bundle do PHP;
  - `NODE_EXTRA_CA_CERTS` ausente ou apontando para outro arquivo.
- As correções que o app oferece (`doctor::Fix`), e o que é script elevado que eu rodo.

**Janela, bandeja e CLI**
- `wb dns status|test <nome>` e o que mais precisar, tudo simulado sem `--apply` quando altera.
- O estado do DNS na tela Nginx (ou numa seção nova) e no Painel; o comando do script elevado copiado pela tela, como o do `hosts`.
- O esboço das telas.

**Origens novas de download** (regra 5): nenhuma prevista. Se aparecer alguma, só com a minha aprovação.

**Decidir** — traga a sua recomendação para cada um:
1. O respondedor de DNS: código próprio ou crate (e qual).
2. Responder a qualquer `*.test`/`*.localhost` ou só aos nomes dos sites.
3. O DNS como serviço do supervisor ou como parte fixa da bandeja.
4. O bloco do Workbench no `hosts`: fica como reserva ou sai.
5. A CA para o PHP: bloco no `cacert.pem` ou bundle próprio.
6. O `curl.exe` do Windows: documentar o `--ssl-no-revoke` ou publicar uma lista de revogação local.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o respondedor de DNS no núcleo, com testes de pacotes (consultas válidas, nomes de fora, pacotes malformados) e um teste de socket numa porta alta;
  2. o DNS na bandeja (ou no supervisor), com o estado e os ajustes;
  3. o script elevado da NRPT, testado com `-WhatIf`/simulação, nunca aplicado por você;
  4. o `.localhost` em todos os sites (o gerador do Nginx, os certificados e o `hosts.workbench`), com testes de texto e o `nginx -t` real (`WB_NGINX_EXE`);
  5. a CA para o PHP e para o Node (integração, com backup);
  6. o Diagnóstico;
  7. a CLI;
  8. a janela, o Painel e a bandeja.
- Os testes das fases anteriores têm de continuar passando, e a simulação de `wb php apply-profile` nas 6 versões reais tem de continuar "Nothing to do" (salvo mudança no perfil aprovada por mim).
- Testes automáticos usam raiz falsa, chaves falsas e **portas altas** (nunca a 53 nem as 80, 443, 3306, 1025 e 8025), nunca a regra NRPT real, o `hosts` real, o `cacert.pem` real nem o repositório de certificados real.
- Raiz falsa para testar o conjunto com a bandeja (`scripts\phase10\fake-root.ps1`, no modelo do da fase 9), com o DNS numa porta alta, consultado direto (sem NRPT). A bandeja da raiz falsa só abre com a bandeja real fechada.
- Cada passo no PC real é confirmado por mim, um por um: trocar os executáveis, ligar o DNS, a regra NRPT (eu rodo, elevado), o `.localhost` nos sites, a CA no PHP e no Node, e o teste nos navegadores.
- Lições das fases 8 e 9:
  - no PowerShell 5.1, o `Start-Process` não põe aspas nos argumentos, e o caminho do usuário tem espaço (`%USERPROFILE%\…`): use o `ConvertTo-ArgText` dos scripts das fases 8 e 9;
  - o Nginx recusa nomes curtos 8.3 (`USERNA~1`): todo caminho que vai para ele passa por `winapi::long_path`;
  - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa): testes que dependem disso, eu rodo;
  - confira no próprio programa e no próprio Windows, e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
  - um agente de IA em outro projeto pode iniciar processos por conta própria (um deles já abriu o MySQL do Laragon): o Diagnóstico deve deixar claro quem está na porta 53 quando não for o Workbench.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- O visual das telas segue o das telas Sites e Nginx. A aprovação final é minha, no app rodando.
- **No fim:** a limpeza de fim de fase do `CLAUDE.md` (lista com o motivo de cada item, e só o que eu aprovar sai).

## Critérios de aceite

Os da Fase 10 em `docs/plan.md`.

## Limites

- Nada que exija administrador: a regra NRPT, e qualquer outra coisa assim, vira um script elevado que eu rodo, com simulação por padrão, `-Apply` e `-Undo`.
- Nunca escrever no PATH do sistema nem em `HKLM` (a regra NRPT é feita pelo meu script). No ambiente do usuário, só com backup antes e preservando o tipo do valor.
- O DNS nunca encaminha consultas para fora e só responde a `.test` e `.localhost`, presos ao loopback.
- Nada é apagado em `C:\workbench` ou `C:\composer` (fora a limpeza de fim de fase, só no repositório). O `_archive\laragon` não é tocado.
- Não inicie, pare nem configure o MySQL do Workbench, o PostgreSQL ou o Docker sem me perguntar. O Nginx e os grupos do PHP só recarregam ou reiniciam pelo fluxo normal do Workbench, e eu sou avisado antes.
- `php.ini` só muda com diff mostrado antes e backup datado (regra 3).
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.

## Entrega

`docs/reports/phase-10.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase 11.
