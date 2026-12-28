# v5.23: conciliação do dia na Importação de Extrato (design novo, etapa 3)

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Duplo clique num dia da aba Dias** (ou o botão "Abrir dd/mm") abre a conciliação só daquele dia, com o valor do banco ao lado do que vai para o Domínio. Já vem escolhido um lançamento que pode explicar a diferença, com o motivo: repetido, só no sistema ou com o mesmo valor em outra data no banco.
- **O que dá para fazer ali:** tirar o lançamento do TXT (com Desfazer), mudar a conta ou escrever uma observação. A diferença do dia é calculada de novo na hora.
- **Setas** para o dia anterior e o próximo com diferença, e filtro **Com diferença** na lista de dias.
- **Mudar a conta** é o mesmo de antes: grava a regra no cadastro e vale para todos os lançamentos com aquele histórico e nome.
- **A observação é só um texto.** O dia continua contando como diferença e nada vai para o TXT. Fica no `importacao_extrato_historico.json`, na chave nova `_observacoes`, ao lado de `_decisoes`.
- **Duas empresas abertas ao mesmo tempo:** a Central lê o histórico de novo antes de gravar. Antes, a segunda aba apagava o que a primeira tinha gravado.
- Se o arquivo do histórico estiver com erro, a Central avisa e não grava por cima dele.
- Na janela estreita, o resumo dos lançamentos fica embaixo das abas, sem cobri-las.
- As regras da conciliação e o TXT não mudaram.
- **Versão** da Central nativa: 5.23.0.

## Testes
- `conciliacao_do_dia_soma_o_dia` (as linhas do dia somam o que a aba Dias mostra), `setas_pulam_para_os_dias_com_diferenca` e `observacoes_no_historico`.
- Tela conferida no Linux com dados fictícios, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
