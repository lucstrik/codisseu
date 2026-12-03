# Exploração de banco — correções de 26/10/2026

Requisito próprio do usuário e captura anexada: o menu de uma fonte contém duas
linhas, **Conectar** e **Propriedades…**. O clique direito seleciona a fonte sob o
ponteiro antes de mostrar o menu; Propriedades abre essa configuração. Duplo
clique direito conecta diretamente mesmo que o primeiro clique já tenha aberto
o popup sobre a linha. Duplo esquerdo também conecta. A conexão usa
ConnectRemembered no worker compartilhado e busca a credencial no provider já
configurado. Nenhuma senha é copiada para estado persistido ou logs.

Uma fonte já conectada não é reconectada por esses gestos, preservando consulta,
catálogo e transação. Operação em andamento, alterações locais e transação aberta
mantêm as recusas do serviço; o menu desabilita Conectar nessas condições.

A existência da sidebar não governa o ciclo de vida do catálogo. Ocultar/reabrir
preserva namespaces, páginas, filtros, expansão e colunas da mesma sessão.
Namespaces já carregados por outro caminho, inclusive completion com o painel
oculto, não são solicitados novamente pela sincronização da UI. Uma tentativa
por sessão, atualização explícita ou troca efetiva de sessão delimita a carga;
nenhum COUNT ou leitura de linhas é acrescentado.

O filtro conserva nome acessível e dica no campo, sem rótulo redundante ao lado.
Navegação de páginas só aparece quando existe página anterior ou seguinte.
Mensagens de erro, operação em andamento e transação permanecem visíveis; o
resumo transitório de sucesso não ocupa permanentemente o explorador.

## Verificação

Testes egui exercitam input real de botão direito, geometria de duas linhas,
seleção da fonte, propriedades e segundo clique com popup aberto. Um servidor
loopback mínimo do protocolo Memcached conta conexões do worker para testar os
gestos sem banco externo; isso comprova o caminho UI/worker, não compatibilidade
com servidor Memcached real. O teste de sidebar injeta metadados determinísticos
na sessão de apresentação e conta tentativas de comandos de catálogo, sem
atribuir essa fixture a uma conexão SQL real. TempDir recolhe todo perfil criado.

Referência DataGrip desta fatia é documentada pelo integrador separadamente;
este contrato não atribui os gestos próprios pedidos ao comportamento do original.

## Resultados desta execução

- `cargo test -p codisseu-ui --lib explorer_tests --locked --jobs 1 -- --test-threads=1`:
  6 aprovados, 1 ignorado explicitamente (MySQL), 0 falhas. Inclui recusa do worker
  ocupado, transação e edições locais. O harness usa120frames/s para representar
  os cliques dentro da janela de300ms do egui; o padrão250ms por evento da
  biblioteca de testes tornava a primeira tentativa uma sequência de cliques
  simples. Essa falha intermediária foi corrigida na fixture de input.
- `CODISSEU_SQL_MY_PORT=32769 cargo test -p codisseu-ui --lib real_mysql_sidebar_reopen_does_not_dispatch_catalog_queries --locked --jobs 1 -- --ignored --test-threads=1`:
  1 aprovado, 0 falhas, MySQL8.0 em container próprio descartável. Quatro ciclos
  do rail mantiveram catálogo e geração da sessão; contagem de tentativas de
  comandos de catálogo não aumentou. Nenhuma leitura de dados do usuário.

A causa da recarga relatada não foi reproduzida concretamente. O rail existente
apenas alternava a visibilidade e os testes do catálogo já carregado passaram.
A mudança torna a sincronização idempotente quando o catálogo é recebido por
outro caminho e acrescenta regressão para novas alterações de visibilidade;
não se atribui à referência nem ao código anterior uma consulta COUNT observada.

Regressões existentes: `cargo test -p codisseu-ui --test database_tree --test database_remote --test database_services --test database_catalog --locked --jobs 1 -- --test-threads=1`
aprovou4testes, com3ignorados explícitos por dependerem de Redis/MySQL próprios
com cenários distintos. A árvore SQLite real, propriedades, restauração e serviços
mantiveram seus resultados. `rustfmt --edition 2024 --check` nos dois arquivos
Rust desta fatia retornou0. Capturas nativas e verificação visual são feitas pelo
integrador e registradas no relatório geral da sessão.

## Explorer e arquivos no painel direito — 03/12/2026

As capturas fornecidas mostram schemas, tabelas, views, objetos de servidor,
uma visão de sessões e uma árvore separada de consoles e arquivos. A versão,
o tema e a escala das capturas são desconhecidos. O manifesto da instalação
local identifica DataGrip 2026.2.4, build 262.10315.24. Os agrupamentos são
documentados no [Database Explorer da JetBrains](https://www.jetbrains.com/help/datagrip/database-explorer.html).
A documentação descreve também a [janela de arquivos](https://www.jetbrains.com/help/datagrip/files-tool-window.html)
e as [views virtuais](https://www.jetbrains.com/help/datagrip/virtual-views.html).
As capturas servem de referência funcional. A apresentação usa o tema e os
componentes próprios do Codisseu.

- O painel Database contém o catálogo acima dos arquivos, à direita, com uma
  rolagem compartilhada. Selecionar uma conexão e expandir seus objetos são
  ações distintas. Recolher a árvore preserva a conexão e a página carregada.
- Expandir um schema exibe os grupos do driver. Expandir um grupo carrega uma
  página de metadados no worker, reutilizando a sessão ativa. Filtro por nome,
  paginação e atualização mantêm o catálogo limitado. Os indicadores mostram
  itens da página ou continuação. Abrir dados de tabela ou view continua sendo
  ação explícita, assim como expandir colunas.
- Objetos de servidor e a visão de sessões usam metadados autorizados pelo
  banco. A visão de sessões omite texto de consultas e permite leitura sem
  comandos administrativos. Tipos indisponíveis no driver ficam fora da árvore.
- A seção Arquivos usa os comandos de documento existentes. Consoles vinculados
  mantêm seus IDs e escopo. Rascunhos e recursos do Codisseu usam arquivos reais
  do perfil, sem importar ou executar conteúdo do DataGrip.
- O corpus deve abrir banco descartável, inspecionar ao menos uma tabela e view,
  consultar objetos do servidor e sessões, percorrer o painel por rolagem e
  criar, abrir e restaurar um arquivo do painel. A validação visual usa o
  Codisseu no perfil descartável.

## Progresso na conexão e busca sob demanda — 03/12/2026

As duas capturas relatam progresso e cancelamento separados da conexão que está
sendo usada, além do campo de filtro visível ao expandir Tables. O painel
coloca o indicador na linha da conexão alvo do comando aceito. Ele acompanha a
tentativa de conexão, a troca de conexão por um console vinculado e a
desconexão, mesmo quando a conexão ativa muda durante a operação. O botão de
parar aparece na mesma linha enquanto a operação admite cancelamento.

Ctrl+F abre a busca na seção Database Explorer ou Files sob foco ou ponteiro.
Expandir um grupo mantém o campo oculto. Escape fecha a busca e devolve o
painel à navegação. No editor, Ctrl+F continua acionando a busca do documento.
Filtros de catálogo usam o carregamento de metadados existente. Files busca
nomes em arquivos carregados, consoles, scratches e templates do escopo atual.

Os critérios incluem posição dos controles ao lado do nome da conexão em
duas fontes, limpeza do indicador ao terminar e isolamento da busca de cada
seção. A documentação da JetBrains descreve o Speed Search nas duas árvores.
[Database Explorer](https://www.jetbrains.com/help/datagrip/database-explorer.html) · [Files](https://www.jetbrains.com/help/datagrip/files-tool-window.html)
