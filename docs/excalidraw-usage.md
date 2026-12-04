# Desenhos no Codisseu

Abra uma pasta ou workspace e clique em **Desenhos · Excalidraw** na barra
esquerda. **+ Novo desenho** cria e abre `drawings/Sem título.excalidraw` na
primeira pasta disponível do projeto. Se o nome já estiver em uso, o próximo
desenho recebe um número.

O painel atualiza os desenhos das pastas abertas ao ser revelado. Clique em
uma linha para abrir o desenho no editor. No menu **⋯**, **Novo desenho com nome…** aceita um nome
como `arquitetura` ou um caminho como `docs/fluxo.excalidraw`. Em um workspace
com várias pastas, você pode escolher o destino. Use **Atualizar desenhos**
nesse mesmo menu para incluir arquivos que chegaram ao disco durante a sessão.

Arquivos `.excalidraw` e `.excalidraw.json` também abrem pela árvore ou pelo
comando Abrir arquivo. O desenho ocupa uma aba normal, junto do código e das
outras ferramentas. **Código JSON** permite inspecionar ou editar sua fonte;
**Desenho** volta ao canvas. Arquivos vazios são cenas novas; JSON inválido
exibe o erro e continua disponível para correção.

Use a barra flutuante central para selecionar, mover a tela, desenhar retângulos,
elipses, losangos, setas, linhas, traços livres e textos, ou usar a borracha.
O cadeado mantém a ferramenta ativa para desenhar várias formas; desativado,
a seleção volta após concluir a forma. Selecione um objeto
para editar estilo, mover, redimensionar, duplicar, excluir ou alterar a ordem.
As propriedades aparecem no painel contextual. Texto é editado no próprio
canvas e pode ser aberto novamente pela seleção. Espaço e arraste movem a tela;
Ctrl+roda ajusta o zoom; **Enquadrar** mostra o desenho inteiro.

O menu do canto superior esquerdo reúne **Salvar desenho**, **Código JSON**,
**Copiar SVG**, aparência e grade. **Salvar desenho** ou Ctrl+S grava o arquivo. Ctrl+Z desfaz e Ctrl+Shift+Z ou
Ctrl+Y refaz usando o histórico comum do documento. Fechar com alterações segue
a confirmação normal dos arquivos. Conflitos com mudanças externas também usam
o fluxo comum do editor. **Copiar SVG** exporta a cena para a área de transferência.
Zoom, enquadramento e desfazer/refazer ficam no rodapé do canvas.

A aparência **Sistema** acompanha o Codisseu, escuro por padrão. No menu,
**Claro** e **Escuro** permitem escolher a exibição desse desenho. A preferência
é lembrada ao salvar. A troca de aparência preserva as cores originais dos
objetos e do arquivo; SVG usa essas cores originais. A grade fica desligada
por padrão e pode ser ativada no mesmo menu.

O painel mostra os arquivos presentes nas raízes declaradas e restaura as abas
dos desenhos registrados para a identidade da pasta ou do `.code-workspace`.
Workspaces que compartilham raízes veem os mesmos arquivos dessas pastas e
guardam seu histórico de abas por identidade. O limite comum é de 32 documentos
abertos. Outros desenhos da lista podem ser abertos após fechar algumas abas.

Este editor é próprio, em Rust/egui, compatível com o formato JSON Excalidraw v2.
Não executa a extensão do VS Code nem o componente React original. Imagens,
frames e outros objetos sem renderer nativo são preservados no arquivo e
identificados na interface. A aparência de traços/fontes e recursos como
bibliotecas, colaboração, bindings e exportação com fonte embutida não têm
paridade integral com o Excalidraw. SVG recusa objetos sem suporte em vez de
produzir uma exportação silenciosamente incompleta. Não há acesso à nuvem.
