# Tempo da consulta no editor

Abra um console ou arquivo que o Codisseu já permite executar. Posicione o
cursor no corpo de uma instrução ou selecione explicitamente o comando. Ao
executá-lo pela barra ou por Ctrl+Enter, o editor exibe o cronômetro após o
código na primeira linha do trecho executado. A contagem usa segundos e o
tempo final usa milissegundos abaixo de um segundo e segundos nos demais casos.

O editor usa o intervalo que o executor já selecionou, com índices escalares
do documento. O scanner SQL identifica a primeira linha de código após
comentários iniciais. O scanner Mongo fornece o início do bloco sob o cursor.
Nos outros consoles, a posição corresponde ao primeiro conteúdo no intervalo
enviado. A duração usa apenas a largura do texto depois do fim da linha
lógica, acompanhando o último fragmento quando essa linha quebra. Um ícone
verde marca a conclusão na margem já existente. A margem e a posição de
início do código permanecem fixas. Os rótulos acessíveis informam a conclusão,
o número da linha e o tempo.

Após uma resposta bem-sucedida, o valor do worker substitui a contagem e
permanece visível na mesma versão do documento. Outra execução aceita no mesmo
documento substitui o indicador. Editar ou fechar o documento remove o
indicador. Trocar de aba preserva a marca no documento original. Cancelamentos
e falhas encerram a contagem. Próximas páginas, carregamento de tabelas e
exportações seguem seus fluxos existentes. A contagem enquanto o worker está
ocupado inclui a espera da interface por conexão e resposta.

O cenário usa comandos sintéticos e verifica a linha de uma instrução com
comentários e quebras, a troca de instrução, o tempo final, a invalidação ao
editar e a remoção após cancelamento. Os testes de motores remotos usam
fixtures locais.

A captura pública do DataGrip 2026.2 mostra a duração em texto atenuado após
o código na primeira linha da consulta. O Codisseu aplica esse posicionamento
com sua própria tipografia e paleta. [Captura oficial da JetBrains](https://blog.jetbrains.com/wp-content/uploads/2026/07/dg_20262_code_editor_execution_time.png) · [Query execution](https://www.jetbrains.com/help/datagrip/query-execution.html)
