# v5.30: conciliação e fechar o mês em lote (design novo, etapa 9)

**Data:** 28/12/2026 · **PR:** este

## O que mudou
Conciliação Bancária, em "Conciliar lançamentos":
- **Uma tabela só**, com o extrato ao lado do razão. Os pares ficam na mesma linha e o que sobrou aparece só no lado dele ("falta no razão" ou "só no razão").
- **Só diferenças** é o que abre. "Tudo" e "Conciliados" ficam ao lado, com as quantidades.
- **Totais em cima:** movimento do extrato, do razão e a diferença.
- **Conciliar marcados** mostra a soma de cada lado antes. **Ctrl+Enter** concilia e **Esc** limpa a marcação.
- **Desfazer** volta a última conciliação feita à mão.

Fechar o mês em lote:
- **Os totais são os filtros:** precisam de atenção (o que abre), com erro, falta arquivo, com aviso, tudo certo, fora do lote e todas.
- **Uma lista só**, com empresa, automação, situação e o que encontrou. "Ver" abre os achados e "Abrir" abre a automação.

Em todas as telas:
- Os botões do cabeçalho descem para a linha de baixo quando não cabem ao lado do título.
- Na janela pequena, a tela da automação rola até o fim. Antes, o que não cabia ficava fora do alcance.

As regras de conciliação, os pares gravados, o TXT e o que cada automação confere não mudaram. **Versão** da Central nativa: 5.30.0.

## Testes
- `linhas_de_cada_vista` e `filtros`.
- Telas conferidas no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
