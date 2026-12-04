# Desenhos Excalidraw nativos — 20/11/2026

Pedido: desenhar dentro do Codisseu, com arquivos pertencentes ao projeto e
restauração ao reabrir a pasta, usando a organização existente de ferramentas.

O editor é uma implementação própria Rust/egui do formato aberto `.excalidraw`
JSON v2. Não incorpora a interface React nem executa a extensão VS Code.
Referências documentais: [formato oficial](https://github.com/excalidraw/excalidraw/blob/2c3dcc06ec807e81ab9437eceb1a8f7a3c590743/dev-docs/docs/codebase/json-schema.mdx),
[serialização](https://github.com/excalidraw/excalidraw/blob/2c3dcc06ec807e81ab9437eceb1a8f7a3c590743/packages/excalidraw/data/json.ts)
e [extensão](https://github.com/excalidraw/excalidraw-vscode/blob/06bb63cea9b52d4759fc16606e95f48c0accf14c/README.md),
consultadas em 20/11/2026 (`documented`, revisões upstream fixadas nos links; nenhuma medição
local da extensão). O editor é próprio; por pedido do usuário, o ícone usa o
LogoIcon oficial Excalidraw (MIT, Copyright (c) 2020 Excalidraw), sem fundo,
monocromático e nos mesmos tamanhos de rail/arquivo. Licença, revisão e hashes
em `reference/public/excalidraw-icon`. Compatibilidade não significa paridade
de todas as funções.

## Contrato

- Desenhos são documentos do editor comum: mesmas abas, dirty, Save, Undo/Redo,
  conflito externo, encerramento e workers de arquivos. Canvas é uma apresentação
  do JSON do documento; não mantém uma segunda fonte persistente de conteúdo.
- Painel Desenhos permite criar e abrir arquivos reais `.excalidraw` e
  `.excalidraw.json` dentro das raízes declaradas. Criação recusa sobrescrita,
  traversal e saída por symlink. Arquivo vazio abre como uma cena nova.
- Catálogo de caminhos fora do projeto usa a identidade canônica da pasta ou
  `.code-workspace`, dentro do perfil estável. Reabrir restaura desenhos
  registrados existentes, mesmo quando suas abas foram fechadas. Projetos
  diferentes e workspaces vizinhos não compartilham catálogo. Arquivos ausentes
  não são recriados; limite explícito de documentos continua valendo.
- I/O do catálogo/criação ocorre em worker com ACK; troca/saída aguarda operações
  aceitas. Resultados de outro projeto não abrem abas no projeto atual.
- Selecionar, criar formas/texto/linhas/setas/desenho livre, mover/redimensionar,
  excluir/duplicar, ajustar estilo, pan/zoom e enquadrar devem alterar a cena
  real. Uma ação de desenho corresponde a um grupo de Undo do documento.
- Campos desconhecidos, objetos não editáveis e `files` são preservados. A UI
  informa limitações de renderização. JSON inválido não vira cena vazia nem é
  sobrescrito automaticamente. Visualização de código permite corrigir o JSON.
- SVG é exportação explícita, sem execução de conteúdo ou acesso à rede.
  Não oferecer colaboração cloud, bibliotecas remotas, importação PNG/SVG com
  fonte embutida ou equivalência ao renderer rough.js sem implementação/teste.

## Aceitação

1. Criar desenho A, formas/texto/estilo, Undo/Redo, salvar e conferir JSON real.
2. Reiniciar e A→B→A: arquivos e desenhos restaurados, sem mistura de projetos.
3. Importar fixture JSON upstream-compatible com campos extras e regravar sem
   perder esses campos; entradas inválidas e conflito externo preservados.
4. Testar cliques/atalhos/drag/pan/zoom e inspecionar capturas reais em 1×/1,25×.
5. Build local instalado e pacote/CI/release conferidos antes de relatar deploy.

## Revisão visual solicitada pelo usuário

Em 20/11/2026, o usuário rejeitou a primeira barra de botões e forneceu duas
capturas do Excalidraw. Fontes reais e hashes em
`reference/user/excalidraw-20261120`; build e escala desconhecidos, aparência
clara observada somente nas imagens. Elas são referência de organização e não
ativos usados como interface. O produto continua sendo Rust/egui.

Requisitos da revisão: canvas ocupa a área de documento, barra compacta de
ícones centralizada e flutuante, seleção discreta, propriedades contextuais,
menu local, controles de zoom/histórico no rodapé e pequenos espaçamentos em
todos os lados. Evitar faixas largas de botões textuais. Geometrias de ícones
devem vir das fontes oficiais licenciadas, com procedência. Não expor ações
de colaboração/conta/voz sem um serviço implementado.

A aparência oferece Sistema, Claro e Escuro. Sistema segue a interface do
Codisseu, atualmente escura; a preferência explícita do desenho é preservada
sem reescrever cores originais de elementos/arquivo. A transformação visual
precisa manter traços/textos legíveis sobre o canvas. Grade é opcional e não
aparece por padrão. O modo escolhido e o tema não podem mover o canvas durante
um gesto nem produzir alterações de geometria.

Texto editado no canvas deve ser salvo antes de concluir Save/fechamento;
Undo/Redo, Código JSON e os conflitos externos mantêm o contrato de documento.
Repetir os fluxos de mouse/teclado e inspecionar os três temas, escalas100/125%
e largura reduzida antes de substituir o pacote publicado.

Resultados, limitações e limpeza constam de `docs/status.md` e do relatório da
entrega. Compilação isolada não comprova os cenários acima.

## Painel Desenhos por pasta e workspace — 04/12/2026

A captura do usuário mostra o painel vazio do Codisseu com um formulário de
caminho e a criação desabilitada. O build e a escala da captura são desconhecidos.
O novo painel segue o cabeçalho, os botões de ícone e os estados do próprio
Codisseu, tomando o escopo do Database Explorer como referência funcional.

- O cabeçalho oferece **Novo desenho** (`+`) e ações adicionais. O estado vazio
  também oferece **Novo desenho**. Um clique cria e abre um arquivo vazio em
  `drawings/` na primeira raiz disponível. O nome inicial é `Sem título` e
  conflitos recebem uma numeração, preservando arquivos existentes.
- **Novo desenho com nome…** aceita o nome ou caminho relativo e permite
  escolher uma das raízes em workspaces com mais de uma pasta. **Atualizar
  desenhos** refaz a descoberta de arquivos presentes no disco.
- O painel lista os arquivos Excalidraw das raízes da pasta ou workspace
  aberto, inclusive os que ainda não foram abertos no Codisseu. A descoberta
  usa um worker cancelável e é atualizada ao revelar o painel. Somente os
  arquivos registrados seguem a restauração anterior de abas. A busca ignora
  links simbólicos e diretórios usuais de dependências, build e controle de
  versão. A busca automática tem limites de 100 mil entradas, 2.048 desenhos
  e 64 níveis por varredura. O painel sinaliza uma busca parcial e mantém os
  desenhos registrados válidos nas raízes abertas.
- A lista usa rolagem, ícone de arquivo, seleção da aba atual e título curto
  para arquivos `.excalidraw`. A pasta ocupa uma parte limitada da linha para
  dar prioridade ao título em painéis estreitos. Mouse e teclado abrem a mesma
  aba do editor. Tooltip e nome acessível expõem o caminho completo.

Aceitação em pasta vazia e fixture com desenhos existentes, a 100% e 125%.
Abrir Desenhos, criar com um clique, verificar caminho e JSON, selecionar um
arquivo preexistente, trocar de pasta/workspace e confirmar o isolamento e a
restauração. Validar também nome repetido, múltiplas raízes e atualização após
uma inclusão externa.
