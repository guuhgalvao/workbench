# Fase 8 — Serviços: supervisor, MySQL e Mailpit

Leia antes:
- `CLAUDE.md`;
- em `docs/plan.md`, a seção "Fase 8" e a "Fases seguintes" (as regras que valem para todas as fases);
- os relatórios em `docs/reports/`, sobretudo:
  - `phase-5.md`: catálogo, downloads conferidos, instalação atômica, fila da bandeja;
  - `phase-6.md`: perfil editável e "Salvar e aplicar a todas" (o `SMTP` e o `smtp_port` entram por esse fluxo);
  - `phase-7.md`: `tool`, `staging`, `archive`, `current`, e a seção 6, com o levantamento inicial desta fase.

A parte de versões reaproveita a fase 7. O que é novo é o supervisor de processos e a migração dos dados do MySQL, que é a parte de maior risco até aqui. O ponto de partida é ver o que dá para generalizar no núcleo, e não copiar.

## Etapa 1 — Investigação e plano (somente leitura)

Nesta etapa, não inicie nem pare o Laragon, o MySQL, o Mailpit ou o PostgreSQL, e não escreva em `C:\laragon`.

**Estado atual do MySQL**
- O `my.ini` do Laragon inteiro, mostrando no relatório só as configurações. Se houver senha no arquivo, não a copie nem a mostre.
- Versão, `datadir`, bancos, tamanho, `lower_case_table_names`, charset e collation padrão, `sql_mode` e plugin de autenticação, no que der para saber sem subir o servidor. O que só der para saber com ele rodando vira um script que eu rodo.
- **Desligamento limpo:** o `.pid` de 16/11 ainda está na pasta de dados, e os dados mudaram até 19/11, então o último desligamento pode não ter sido limpo. Diga como confirmar e qual é o roteiro seguro antes da cópia.
- **Quem usa este MySQL:** o do Laragon escuta em `0.0.0.0`, e o do Workbench vai ficar em `127.0.0.1`. Procure o que depende do acesso de fora, como containers do Docker (`host.docker.internal`), outro aparelho na rede ou os `.env` dos projetos. Liste só host e porta, nunca senhas.

**Convivência com o Laragon até a fase 9**
- O Laragon continua servindo os sites, e os dois MySQL usam a porta 3306.
- Depois da cópia, os dados do Laragon ficam parados no tempo. Diga qual é a fonte da verdade a partir daí e como evitar que eu grave no banco errado.
- Proponha o que acontece se eu clicar em "Iniciar tudo" no Laragon com o MySQL do Workbench rodando.

**Catálogo e downloads**
- MySQL: de onde vem a lista das versões 8.4.x, a URL do zip `winx64`, o MD5 publicado e os redirecionamentos. Diga qual é o patch mais novo e o que muda em relação à 8.4.3.
- Mailpit: nome do asset Windows x64, arquivo de checksums da release e versão mais nova, comparada com a 1.22.3 do Laragon.
- Proponha como `tool`, `catalog` e `download` passam a servir MySQL e Mailpit, sem mudar o comportamento de PHP, Node e pnpm.
- Hoje `download::ALLOWED_HOSTS` é por host: aceita qualquer URL de `github.com`, mas a regra 5 só libera as releases do pnpm. Proponha restringir a URL inicial por caminho (`/pnpm/pnpm/`, `/axllent/mailpit/`, e o equivalente na API), mantendo os hosts de redirecionamento.

**Supervisor de processos**
- **Dono dos processos:** o Job Object vive no processo da bandeja. Diga o que `wb service start` faz com a bandeja aberta e com ela fechada, e como a CLI fala com a bandeja, se precisar.
- **Parada limpa do `mysqld`:**
  - o Job Object mata os filhos de forma abrupta, o que serve para não deixar processo solto, mas não é um desligamento limpo;
  - descubra como parar o `mysqld` de forma limpa no Windows sem depender da senha do root;
  - diga o que acontece com os dados quando o Workbench cai, e como é a recuperação.
- Estados, PID, portas, log com rotação em `data\logs`, reinício automático com limite, "Iniciar com o Workbench", e aviso de porta ocupada dizendo qual processo a ocupa.
- O que acontece com a fila de downloads e com os serviços ao sair pela bandeja.

**MySQL no Workbench**
- O `etc\mysql\my.ini` gerado, item a item, comparado com o do Laragon. Tudo que mudar precisa de um motivo.
- Plano da cópia de `C:\laragon\data\mysql-8.4` para `data\mysql\8.4`: conferência da cópia, o que acontece se a versão for mais nova que a 8.4.3 (a atualização dos dados não tem volta, por isso só roda na cópia) e como voltar atrás.
- Como comparar bancos e tabelas antes e depois.
- `mysqldump`: formato, onde a senha entra sem aparecer na linha de comando, e `data\backup\mysql\<ts>\`.

**Mailpit**
- Linha de comando, `data\mailpit`, `127.0.0.1:1025` e `127.0.0.1:8025`, e como ler o contador de e-mails novos pela API.
- `SMTP` e `smtp_port` no perfil: o diff e o que muda em cada uma das 6 versões, pelo fluxo da fase 6. Confira se os dois entram em `KNOWN_SETTINGS`.

**Integração e Diagnóstico**
- Se `mysql`, `mysqldump` e `mailpit` entram no PATH do usuário e como (junção `current`, como no PHP e no Node?). A ordem das entradas importa, e o Laragon não pode ganhar do Workbench.
- O que entra em "Integrar a este PC", em "Desconectar" e no Diagnóstico.

**Janela, bandeja e CLI**
- O esboço da tela de serviços e das telas MySQL e E-mail, que hoje estão como "em breve" no grupo Serviços da barra lateral.
- O submenu Serviços na bandeja (iniciar e parar cada um, "Iniciar todos") e o Mailpit em Ferramentas.
- O PostgreSQL 17 aparece só como estado, sem ação.
- Os comandos `wb service …`, `wb mysql …` e o que precisar para versões de MySQL e Mailpit.

**Origens novas de download** (regra 5)
- `dev.mysql.com`, `cdn.mysql.com`, o que mais a investigação achar nos redirecionamentos e as releases do Mailpit no GitHub.
- Só entram com a minha aprovação. A regra 5 do `CLAUDE.md` muda no mesmo commit.

**Decidir** — traga a sua recomendação para cada um:
1. Checksum do MySQL:
   - (a) MD5 publicado + SHA-256 gravado no manifesto no primeiro download;
   - (b) assinatura GPG, com dependência nova;
   - (c) MariaDB.
2. Versão do MySQL: manter a 8.4.3 ou usar o patch mais novo da 8.4.
3. Senha do root para backup e conferências: pedir a cada uso, guardar protegida pelo Windows (DPAPI ou Gerenciador de Credenciais) ou outra opção.
   - Nada em texto puro, em log, na linha de comando ou em `%APPDATA%` por obra do Workbench.
4. Dono dos processos: a CLI só conversa com a bandeja, ou também pode iniciar serviços sozinha.
5. Acesso de fora: só `127.0.0.1`, como no plano, ou alguma exceção, conforme o que a investigação achar.
6. Redis: Memurai Developer, Garnet ou deixar para as ideias.

Pare e espere minha aprovação antes de implementar.

## Etapa 2 — Execução

- Ordem de trabalho:
  1. o núcleo comum, sem mudar o comportamento de PHP, Node e pnpm;
  2. o supervisor, com testes usando um processo falso;
  3. MySQL e Mailpit no núcleo;
  4. integração e Diagnóstico;
  5. a CLI;
  6. a janela e a bandeja.
- Os testes das fases anteriores têm de continuar passando. Rode também a simulação de `wb php apply-profile` nas 6 versões reais: antes de mudar o perfil, tem de continuar "Nothing to do".
- Testes automáticos usam raiz falsa, chaves falsas, zips locais e **portas altas**, nunca 3306, 1025 ou 8025.
- O download real e o MySQL real só entram no fim, numa raiz falsa (`scripts\phase8\fake-root.ps1`, no modelo do da fase 7), com uma **cópia** dos dados, em portas altas e com a minha confirmação.
- Cada passo no PC real é confirmado por mim, um por um: instalar, trocar os executáveis, integrar, copiar os dados, mudar o perfil do PHP.
- Se precisar de senha, o script pede no meu PowerShell. Você não digita, não recebe e não grava a senha.
- Chaves falsas gravadas pelo seu shell não aparecem para o `Workbench.exe` da minha sessão (relatório da fase 4, seção 4.7). Para testar a janela, eu rodo o `Setup` no meu PowerShell.
- Lições da fase 7:
  - confira caminhos com o próprio programa, e não pela documentação (o pnpm 12 usa `PNPM_HOME\bin`);
  - no PC real, o antivírus pode segurar um executável recém-rodado: use as tentativas de `staging::commit` em qualquer rename depois de rodar um programa;
  - shells abertos antes de uma mudança no ambiente têm o PATH antigo. Monte o PATH pelo registro antes de rodar `npm` ou conferir um comando;
  - confira o **código de saída** do typecheck e dos testes, e não só a ausência de erro na saída filtrada.
- Mensagens de commit: grave num arquivo UTF-8 sem BOM e use `git commit -F`. No PowerShell 5.1, um `-m` com aspas quebra, e o `Set-Content` põe BOM.
- O visual das telas segue o das telas PHP e Node. A aprovação final é minha, no app rodando.

## Critérios de aceite

Os da Fase 8 em `docs/plan.md`.

## Limites

- Nada que exija administrador: se aparecer algo assim, o script elevado sou eu que rodo.
- Nunca escrever no PATH do sistema. No do usuário, só com backup antes e preservando o tipo do valor.
- Nada é apagado em `C:\workbench`, `C:\laragon` ou `C:\composer`. Os dados do MySQL são **copiados**, e o Laragon fica intacto até o fim da fase 9.
- Não inicie, pare nem configure o Laragon, o MySQL dele ou o PostgreSQL sem me perguntar.
- `php.ini` só muda com diff mostrado antes e backup datado (regra 3).
- Nenhuma dependência nova e nenhuma origem de download nova sem me perguntar.
- Serviços sem admin, como processos filhos do Workbench, presos ao `127.0.0.1`, salvo decisão minha na Etapa 1.

## Entrega

`docs/reports/phase-8.md`. Commits em inglês (Conventional Commits). Pare e não comece a fase 9.
