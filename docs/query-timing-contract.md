# Tempo da consulta no editor

Abra um console ou arquivo que o Codisseu já permite executar. Posicione o
cursor no corpo de uma instrução ou selecione explicitamente o comando. Ao
executá-lo pela barra ou por Ctrl+Enter, a margem do editor exibe o cronômetro
na primeira linha do trecho executado. A contagem usa segundos e o tempo final
usa milissegundos abaixo de um segundo e segundos nos demais casos.

O editor usa o intervalo que o executor já selecionou, com índices escalares
do documento. O scanner SQL identifica a primeira linha de código após
comentários iniciais. O scanner Mongo fornece o início do bloco sob o cursor.
Nos outros consoles, a posição corresponde ao primeiro conteúdo no intervalo
enviado. O indicador ocupa uma faixa própria da margem e acompanha a primeira
linha visual mesmo com quebra automática. O rótulo acessível inclui o número
da linha e o tempo.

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

Referência funcional documentada no DataGrip 2026.2. O manifesto local indica
build DB-262.10315.24. A documentação da JetBrains descreve o progresso na
margem e a permanência do tempo na primeira linha após a consulta. O Codisseu
usa a própria margem, tipografia e paleta. [Query execution](https://www.jetbrains.com/help/datagrip/query-execution.html) · [Run queries](https://www.jetbrains.com/help/datagrip/run-a-query.html)
