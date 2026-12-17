# Fase 9 — Web: Nginx, PHP-CGI, sites e HTTPS

Leia antes:
- `CLAUDE.md`;
- em `docs/plan.md`, a seção "Fase 9" e a "Fases seguintes" (as regras que valem para todas as fases, inclusive a limpeza de fim de fase);
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-5.md` e `phase-7.md`: catálogo, downloads conferidos, instalação atômica, `tool`, `staging`, `current`;
  - `phase-6.md`: perfil efetivo e ajustes por versão (o PHP-CGI usa o `php.ini` de cada versão);
  - `phase-8.md`: o supervisor (Job Object, parada limpa, reinício, log com rotação, porta ocupada, conflito), o pipe da CLI com a bandeja, o Painel e as seções 6 e 7 (o que deu errado nos testes reais e por quê).

Esta é a fase que permite desligar o Laragon. O supervisor da fase 8 é a base: Nginx e os grupos de `php-cgi.exe` são serviços dele. O que é novo é a configuração gerada do Nginx, os sites, o domínio local e o HTTPS.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não inicie, pare nem configure o Laragon, o Nginx ou o Apache dele, e não escreva em `C:\laragon` nem no `hosts`.

**Estado atual do Laragon (web)**
- O Nginx do Laragon: versão, `nginx.conf`, como ele inclui os sites (`etc\nginx\sites-enabled`, arquivos `auto.*` e manuais), portas 80 e 443, logs, e como ele chama o PHP (porta do FastCGI, quantos processos, qual versão).
- **Os 24 sites:** para cada um, só o nome, o domínio, a pasta (`root`), se usa `public\`, se tem SSL, regras extras (rewrites, `client_max_body_size`, proxies) e qual PHP ele espera (`composer.json` > `require.php`). Nada de `.env` além de host e porta, e nunca senhas.
- O SSL do Laragon: onde ficam a CA e os certificados, e se a CA está instalada no repositório do usuário ou da máquina. Não mexa em nenhum.
- O bloco do Laragon no `hosts` (`C:\Windows\System32\drivers\etc\hosts`): só leitura.
- O Apache (8080): algum projeto depende dele, ou de `.htaccess` sem equivalente no Nginx?
- O que mais o Laragon ainda faz e que alguém usa (ngrok, Redis, Python, atalhos, terminal Cmder), para o roteiro de desligar.

**Nginx no Workbench**
- De onde vem a lista de versões e o zip do Windows no `nginx.org`, mainline e estável, e o que é publicado para conferir (só a assinatura PGP?). Versão mais nova de cada linha.
- Pastas (`bin\nginx\nginx-<versão>`, junção `current`), `etc\nginx\nginx.conf` + `etc\nginx\sites\*.conf` gerados, `data\logs\nginx`, `tmp\nginx` (o Nginx no Windows precisa das pastas `temp` e `logs` relativas ao prefixo: diga como fica com `-p`).
- Como validar (`nginx -t` antes de aplicar), recarregar sem derrubar (`nginx -s reload`) e parar de forma limpa no Windows (`nginx -s quit`), e como isso conversa com o supervisor (o Nginx também tem processo mestre e processos filhos, como o monitor do `mysqld` da fase 8: o conflito de porta tem de reconhecer os filhos).
- Portas 80 e 443 sem admin no Windows: confirme. Diga o que acontece se o Nginx do Laragon estiver com elas.

**PHP para o Nginx (PHP-CGI)**
- No Windows não há PHP-FPM, e o `php-cgi.exe` não cria filhos sozinho (`PHP_FCGI_CHILDREN` não vale no Windows): confirme e proponha o modelo (quantos processos por versão, uma porta por processo ou por grupo, `upstream` com vários servidores, `PHP_FCGI_MAX_REQUESTS` para reciclar).
- Só sobem os grupos das versões que algum site usa. O que acontece ao trocar a versão de um site, ao atualizar uma versão do PHP (fase 5) ou ao mudar o perfil (fase 6) com o grupo rodando.
- O `php.ini` de cada versão já é gerado pelo perfil: diga se o PHP-CGI precisa de algo diferente do CLI (por exemplo `cgi.fix_pathinfo`) e como isso entra no perfil ou nos ajustes por versão.

**Sites**
- Automáticos (cada pasta em `C:\workbench\www` vira `<pasta>.test`, com `public\` detectado) e manuais (qualquer pasta, domínio, versão do PHP e regras extras).
- Onde fica a definição dos sites (`etc\sites.json`?), o modelo do `.conf` gerado e como as regras extras entram sem permitir quebrar o `nginx.conf`.
- Tela "Sites" e o Nginx no Painel (o Painel da fase 8 já mostra os serviços): o esboço.

**Domínio local**
- `.test` pelo `hosts` (precisa de admin: script elevado que eu rodo, com bloco próprio `# BEGIN Workbench … # END Workbench` e backup) e `.localhost` sem `hosts`: o que resolve `*.localhost` hoje neste PC (Chrome, Edge, Firefox, `curl`, PHP, Node).
- Como o bloco do Workbench convive com o do Laragon até desligar o Laragon.

**HTTPS local**
- CA própria em `etc\ssl\ca`, certificado por site, instalação no repositório "Autoridades de Certificação Raiz Confiáveis" **do usuário** (o Windows mostra uma confirmação, que eu respondo), e o Firefox (`security.enterprise_roots.enabled`).
- A chave privada da CA: onde fica e como é protegida (DPAPI, como a senha do MySQL na fase 8?).
- Geração: `rcgen` (crate novo) ou `mkcert` (binário do GitHub). Traga os dois com prós e contras.

**Migração do Laragon e desligamento**
- Importar os 24 sites (domínio, `root`, SSL, versão do PHP) e o que não dá para importar automaticamente.
- O momento da troca: o Nginx do Laragon sai das portas 80/443 e o do Workbench entra. Proponha o roteiro, um passo por vez, com a minha confirmação, e como voltar atrás.
- O destino de `C:\laragon` no fim (inclusive `C:\laragon\data\mysql-8.4`, que hoje é o caminho de volta do MySQL): `_archive` ou fica. Nada é apagado.
- **Lição da fase 8:** ao aplicar as preferências, o Laragon mandou `SHUTDOWN` como root para a 3306 e derrubou o MySQL do Workbench (o supervisor reiniciou). Antes do roteiro, liste o que mais o Laragon faz sozinho ao iniciar, parar ou sair (MySQL, Nginx, `hosts`, PATH), para nada derrubar o Workbench durante a troca.

**Integração e Diagnóstico**
- Se `nginx` entra no PATH (provavelmente não, como o Mailpit), e o que entra em "Integrar a este PC", "Desconectar" e no Diagnóstico (portas 80/443 ocupadas e por quem, `hosts` sem o bloco, CA não instalada, certificado vencendo, site com pasta que não existe, versão do PHP do site não instalada).

**Janela, bandeja e CLI**
- `wb nginx list|current|use|available|install|update|remove`, `wb site list|add|remove|set …`, `wb nginx test|reload` e o que mais precisar, tudo simulado sem `--apply` quando altera.
- Bandeja: Nginx e os grupos PHP-CGI no submenu Serviços; "Abrir site" por site.

**Origens novas de download** (regra 5)
- `nginx.org` (só os caminhos do zip do Windows e do que for usado para conferir), e o GitHub do `mkcert`, se escolhido.
- Só entram com a minha aprovação. A regra 5 do `CLAUDE.md` muda no mesmo commit.

**Decidir** — traga a sua recomendação para cada um:
1. Nginx mainline ou estável.
2. Checksum do Nginx: SHA-256 do primeiro download no manifesto (como o MySQL) ou verificar a assinatura PGP (dependência nova).
3. Domínio local: `.test` pelo `hosts`, `.localhost`, ou os dois (`.localhost` padrão e `.test` por site).
4. Geração dos certificados: `rcgen` ou `mkcert`.
5. Pastas dos projetos: os sites apontam para `C:\laragon\www\<projeto>` enquanto migro aos poucos, ou os projetos vão para `C:\workbench\www` com um script meu.
6. Apache: trazer ou não.
7. `C:\laragon` no fim: `_archive` ou fica.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o núcleo comum (Nginx como `tool`, sem mudar PHP, Node, pnpm, MySQL e Mailpit);
  2. a configuração gerada do Nginx e dos sites, com testes de texto (como o `inigen`) e `nginx -t` de verdade numa raiz falsa;
  3. os grupos de PHP-CGI no supervisor, com testes usando processos falsos;
  4. HTTPS (CA, certificados, instalação no repositório do usuário só no fim e com a minha confirmação);
  5. integração e Diagnóstico;
  6. a CLI;
  7. a janela, o Painel e a bandeja.
- Os testes das fases anteriores têm de continuar passando, e a simulação de `wb php apply-profile` nas 6 versões reais tem de continuar "Nothing to do" (salvo mudança no perfil aprovada por mim).
- Testes automáticos usam raiz falsa, chaves falsas, zips locais e **portas altas**, nunca 80, 443, 3306, 1025 ou 8025, e nunca o `hosts` real nem o repositório de certificados real.
- O download real só entra no fim, numa raiz falsa (`scripts\phase9\fake-root.ps1`, no modelo do da fase 8), em portas altas e com a minha confirmação. A bandeja da raiz falsa só abre com a bandeja real fechada (o plugin de instância única vale para o app inteiro).
- Cada passo no PC real é confirmado por mim, um por um: instalar, trocar os executáveis, integrar, o `hosts`, a CA, a troca das portas 80/443, desligar o Laragon.
- Lições da fase 8:
  - no PowerShell 5.1, o `Start-Process` não põe aspas nos argumentos, e o caminho da raiz falsa tem espaço (`%USERPROFILE%\…`): use o `ConvertTo-ArgText` do script da fase 8;
  - o `std::process::Command` deixa o filho herdar todos os handles herdáveis: um processo que deve sobreviver a quem o abriu usa `winproc::spawn_detached`;
  - servidores com processo mestre e filhos (o `mysqld`, e agora o Nginx): o PID dono da porta não é o que o supervisor iniciou; o conflito vem do Job, não do PID;
  - confira no próprio programa (`nginx -V`, `nginx -t`, o `@@log_error` do MySQL), e não pela documentação;
  - confira o **código de saída** dos comandos e testes, e não só a ausência de erro na saída filtrada.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`.
- O visual das telas segue o das telas PHP, Node e MySQL. A aprovação final é minha, no app rodando.
- **No fim:** a limpeza de fim de fase do `CLAUDE.md` (lista com o motivo de cada item, e só o que eu aprovar sai).

## Critérios de aceite

Os da Fase 9 em `docs/plan.md`.

## Limites

- Nada que exija administrador: o `hosts` e qualquer outra coisa assim vira um script elevado que eu rodo, com simulação por padrão e `-Apply`.
- Nunca escrever no PATH do sistema. No do usuário, só com backup antes e preservando o tipo do valor.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer` (fora a limpeza de fim de fase, só no repositório). Os projetos e o Laragon só mudam de lugar com o meu ok, e para `_archive`.
- Não inicie, pare nem configure o Laragon, o Nginx ou o Apache dele, o MySQL do Workbench ou o PostgreSQL sem me perguntar.
- `php.ini` só muda com diff mostrado antes e backup datado (regra 3).
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.
- Serviços sem admin, como processos filhos do Workbench, presos ao `127.0.0.1`, salvo decisão minha na Etapa 1.

## Entrega

`docs/reports/phase-9.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase 10.
