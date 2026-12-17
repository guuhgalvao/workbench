# Fase 13 — Compartilhar e criar: túnel público e novos projetos

Leia antes:
- `CLAUDE.md` (a conversa comigo é sempre em português do Brasil; commits e código em inglês), sobretudo as regras 2 (com as exceções da fase 11), 4 (administrador), 5 (origens de download) e 7 (dependências e software novo);
- em `docs/plan.md`, a seção "Fase 13" (as alternativas de túnel) e a "Fases seguintes" (as regras que valem para todas as fases, inclusive a limpeza de fim de fase);
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-8.md`: o supervisor, o Job Object, a parada limpa e o Mailpit;
  - `phase-9.md` e `phase-10.md`: o Nginx, os sites (`etc\sites.json`), o HTTPS pela CA local, o DNS e as lições (sockets herdáveis, nomes 8.3, `ConvertTo-ArgText`);
  - `phase-12.md`: a tela "Bancos", o usuário `workbench` (um admin local com acesso a todos os bancos, decidido em 01/12/2026), o `.env` gravado com diff mascarado e backup, e as ocorrências da seção 6.

Hoje os sites só abrem neste PC (`<site>.test` e `<site>.localhost`, pelo Nginx, com HTTPS da CA local). Para mostrar um site fora dele (webhook, celular, cliente), não há caminho no Workbench; o ngrok do Laragon ainda está em `C:\laragon`. Criar um projeto novo é manual: a pasta em `www`, o `composer create-project`, o banco na tela "Bancos" e o `.env` à mão.

Esta fase traz o "Compartilhar" de um site por um túnel público, que o Workbench inicia e encerra, e o "Novo projeto", que cria a pasta, o site, o banco e o `.env` de uma vez.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não baixe nada, não abra nenhum túnel, não crie projeto nem banco, e não leia nem copie o token do ngrok. Pode ler as pastas, a configuração do Laragon e do Nginx, e consultar só os cabeçalhos das origens candidatas. O que exigir administrador ou um segredo meu, gere como comando para eu rodar.

**Estado atual neste PC**
- O ngrok do Laragon: onde está o executável, a versão, onde fica a configuração (`ngrok.yml`) e se há um token. Diga só se o token existe, nunca o valor.
- Se há outro `cloudflared` ou `ngrok` instalado ou no PATH.
- Os sites: quais usam HTTPS, quais têm `listen` próprio, e o que um túnel para o `127.0.0.1:443` precisa para chegar ao site certo (o `Host`, o SNI, a CA local que o túnel não conhece).
- O Laravel atrás de um túnel: o `APP_URL`, os proxies confiáveis (`TrustProxies`), as URLs assinadas e o conteúdo misto. Veja como os projetos em `www` estão hoje, sem imprimir valores dos `.env`.

**Compartilhar um site**
- **Cloudflare Quick Tunnel (`cloudflared`)**, o padrão recomendado no plano:
  - a origem exata dos binários (as releases do `cloudflare/cloudflared` no GitHub), o que é publicado para conferir (checksum, `digest`) e o tamanho;
  - o comando: `cloudflared tunnel --url https://127.0.0.1:443`, com o `Host` do site (`--http-host-header`), o SNI (`--origin-server-name`) e a CA local (`--origin-ca-pool` ou `--no-tls-verify`). Diga qual e por quê;
  - como ler a URL pública (`*.trycloudflare.com`) da saída, e o que acontece quando ela cai;
  - onde ele grava configuração, logs e credenciais (o objetivo é `data\`, nunca o `%USERPROFILE%\.cloudflared`), e se ele tenta se atualizar sozinho;
  - os limites do Quick Tunnel (sem conta, sem garantia, sem Server-Sent Events) e a opção de proteger com PIN por e-mail (`--allowed-mail`), se ainda existir.
- **O túnel no supervisor:** um processo por site compartilhado, no Job Object, que encerra junto com o site, com o Nginx ou com o Workbench; nada fica solto. Um site parado não é compartilhado.
- **ngrok, opcional:** usar o seu token (lido do Laragon na migração, com a minha confirmação, e guardado em `data\secrets` pelo DPAPI), escolhido por site. Diga o que o plano gratuito permite hoje e se vale manter.
- **Avalie** de novo as alternativas do plano (zrok, frp, Expose) só se o Quick Tunnel tiver mudado ou piorado.

**Novo projeto**
- **Laravel:** `composer create-project` (ou o instalador `laravel new`, se ele não exigir nada fora do Composer), com o PHP ativo ou o escolhido.
  - O que precisa no perfil do PHP. O `ext-pcntl` e o `ext-posix` não existem no Windows (um projeto Laravel precisou de `--ignore-platform-req` para o `laravel/horizon`): diga como o "Novo projeto" lida com pacotes que os exigem.
  - Os starter kits atuais (com Node e pnpm da fase 7) e o que cada um pede.
- **WordPress:** o zip oficial do `wordpress.org`, com o checksum que ele publica; o `wp-config.php` com as credenciais, as chaves geradas e o SMTP do Mailpit.
- **Em branco:** só a pasta com um `index.php` ou `index.html`.
- **Em todos:**
  - a pasta em `www`, o site (`<pasta>.test` e `.localhost`, pela fase 9, com HTTPS) e a versão do PHP do site;
  - o banco no MySQL ou no PostgreSQL, pela tela "Bancos" da fase 12, com o usuário `workbench`;
  - o `.env` (ou o `wp-config.php`) com o banco, o `APP_URL` em HTTPS e o SMTP do Mailpit;
  - o progresso na fila, e o que acontece quando um passo falha no meio (o que fica, o que volta).
- Traga o esboço das telas: "Compartilhar" na tela "Sites" (e no submenu Sites da bandeja) e "Novo projeto", no modelo de "Domínios e HTTPS", "Limpeza" e "Bancos": cada parte num expander, sem listas longas abertas.

**Integração com o que existe**
- O Painel: os sites compartilhados e as suas URLs.
- O Diagnóstico: achados novos (o `cloudflared` sem conferência, um túnel que caiu, um site compartilhado sem HTTPS…).
- A Limpeza (fase 11): os logs do túnel e os zips baixados entram nas fontes.
- A CLI: `wb share <site> [--stop]`, `wb share list`, `wb cloudflared list|current|use|available|install|update|remove` e `wb new laravel|wordpress|blank <nome> [--php] [--db mysql|postgres] [--apply]`, tudo simulado sem `--apply` quando altera.

**Origens novas de download** (regra 5), só com a minha aprovação:
- o GitHub, só no caminho `cloudflare/cloudflared` (releases), com os hosts de redirecionamento já aceitos;
- o `wordpress.org`, no host e no caminho exatos do zip e do checksum;
- o ngrok, se ficar, no host e no caminho exatos.
- O `composer create-project` baixa do Packagist e do GitHub pelo próprio Composer, como já acontece nos projetos: diga se isso precisa de alguma regra nova.

**Decidir** — traga a sua recomendação para cada um:
1. O túnel padrão (Quick Tunnel) e o ngrok: fica como opção, ou sai?
2. Como o túnel confia na CA local (`--origin-ca-pool` ou `--no-tls-verify`) e qual `Host` ele usa.
3. O que o "Compartilhar" muda no projeto (por exemplo, o `APP_URL` e os proxies confiáveis do Laravel), se mudar algo: nada sem diff e confirmação.
4. Os tipos do "Novo projeto" nesta fase (Laravel, WordPress, em branco) e os starter kits do Laravel.
5. O que fazer quando um passo do "Novo projeto" falha no meio.
6. O destino do ngrok e do token no Laragon (ficam, ou vão para `_archive` quando o Workbench cobrir o uso).

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o catálogo e a instalação do `cloudflared` (`ToolSpec`/`Hooks`, como o Mailpit), com testes no servidor falso;
  2. o túnel no supervisor (início, URL lida da saída, parada, Job Object), primeiro contra um servidor local falso;
  3. o "Compartilhar" nos sites, na bandeja e no Painel;
  4. o ngrok, se ficar;
  5. o "Novo projeto": em branco, depois Laravel, depois WordPress;
  6. o Diagnóstico, a Limpeza e a CLI.
- Os testes das fases anteriores têm de continuar passando, e a simulação de `wb php apply-profile` nas 6 versões reais tem de continuar "Nothing to do".
- Testes automáticos usam raiz falsa, chaves falsas e **portas altas** (nunca 5432, 3306, 80, 443, 53, 1025 e 8025), nunca os sites, os bancos nem os serviços reais.
- **Raiz falsa** (`scripts\phase13\fake-root.ps1 -Action Setup|Scenario|Launch|Wb|Cleanup`, no modelo das fases anteriores): o `cloudflared` baixado de verdade (com o meu ok), um site de exemplo no Nginx em porta alta, compartilhado e acessado pela URL pública, e encerrado; um projeto em branco e um Laravel criados com banco e `.env`.
- **Cada passo no PC real é confirmado por mim, um por um:**
  1. trocar os executáveis;
  2. o download e a instalação do `cloudflared`;
  3. compartilhar um site de verdade e abrir no celular, fora da rede;
  4. o ngrok, se ficar (o token, com a minha confirmação);
  5. um "Novo projeto Laravel" de verdade, até abrir em HTTPS e conectado ao banco.
- **Lições das fases anteriores:**
  - no PowerShell 5.1, o `Start-Process` não põe aspas nos argumentos, e o caminho do usuário tem espaço (`%USERPROFILE%\…`): use o `ConvertTo-ArgText`;
  - no PowerShell, não dê a funções nomes de aliases (`R` é `Invoke-History`, e a função nunca roda);
  - os scripts são só ASCII e rodam no Windows PowerShell 5.1; numa string com aspas duplas, `"$Var:"` quebra o parser (use `${Var}`); argumentos como `-h127.0.0.1` são mal lidos pelo PowerShell (use `--host=…`);
  - chaves de registro gravadas pelo seu shell não aparecem para o `Workbench.exe` aberto na minha sessão (e vice-versa), e variáveis novas do ambiente do usuário não chegam ao seu shell;
  - processos filhos herdam handles herdáveis (os sockets do DNS ficaram presos ao nginx na fase 10);
  - um programa pode iniciar o servidor de verdade como filho (o `mysqld` no Windows): matar só o processo iniciado deixa o filho rodando; pare pelo caminho do próprio programa;
  - um dump ou uma exportação pode trazer segredos do outro lado (o `globals.sql` trouxe a senha do `postgres` do PG 17 na fase 12): confira o que é aplicado, e teste com valores diferentes dos dois lados;
  - comandos de ferramentas recebem a pasta exata na linha de comando, e não só pelo ambiente (fase 11: `--store-dir`, `--cache`);
  - `git status` regrava o índice: use `--no-optional-locks`;
  - confira no próprio programa e no próprio Windows, e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada;
  - não imprima conteúdo pessoal na saída: senhas, tokens, valores de `.env`, conteúdo dos bancos;
  - feche a bandeja real antes de abrir a da raiz falsa.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- O visual segue o das telas "Domínios e HTTPS", "Limpeza" e "Bancos". A aprovação final é minha, no app rodando.
- **No fim:** a limpeza de fim de fase (lista com o motivo de cada item, e só o que eu aprovar sai), e o `CLAUDE.md` passa a citar o túnel, o "Novo projeto" e as origens novas.

## Critérios de aceite

Os da Fase 13 em `docs/plan.md`.

## Limites

- Nada que exija administrador; se surgir, vira um script elevado que eu rodo, com simulação por padrão, `-Apply` e `-Undo`.
- Nenhum túnel fica aberto sem eu pedir: cada compartilhamento é iniciado por mim e termina com o site, com o Nginx ou com o Workbench.
- O token do ngrok só é lido do Laragon com a minha confirmação, fica no DPAPI e nunca aparece na linha de comando, em arquivo de texto, em log ou na saída.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` fora das exceções da regra 2. `data\mysql`, `data\postgresql`, `data\mailpit` e `data\secrets` são intocáveis, também pela Limpeza.
- Não inicie, pare nem configure o MySQL, o PostgreSQL, o Nginx ou o Docker sem me perguntar, e não crie bancos nem projetos no PC real sem o meu ok para cada um.
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.

## Entrega

`docs/reports/phase-13.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase 14.
