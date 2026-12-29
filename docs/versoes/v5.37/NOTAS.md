# v5.37: cartões Cielo e Stone pela planilha de vendas da operadora

**Data:** 29/12/2026 · **PR:** este

## O que mudou
- **Planilha da operadora como base** (pedido do escritório): com `"vendas": "cielo"` ou `"vendas": "stone"` no banco (`bancos.json`), a Importação de Extrato lê o "Detalhado de vendas" da Cielo ou o "Report" da Stone no lugar do relatório do sistema. A planilha é achada pelas colunas, em qualquer subpasta de `EXTRATOS` do mês.
- Cada venda entra pelo valor bruto, na data da venda, com a forma, as parcelas e a bandeira no histórico. As classes são as do Sisplan (`VENDA NACIONAL` e `COMISSAO DE CARTAO`).
- **Taxa sem dobrar:** só entra com `"vendas_taxa": true`, uma linha por venda. Com `"vendas_banco"` (o banco onde o dinheiro cai), a taxa que o relatório desse banco já lançou fica como JA LANCADO, venda a venda: no mesmo recebimento, uma pode entrar líquida e outra pelo bruto com a taxa à parte. Procura também no mês seguinte, para as vendas do fim do mês.
- Venda não aprovada, negada ou cancelada fica de fora, com aviso. Contestada e cancelada em parte entram, com aviso.
- A planilha da Cielo é recusada se a lista não fecha com o total que ela mesma traz.
- **Versão** da Central nativa: 5.37.0.

## Testes
- `vendas_da_operadora_no_lugar_do_relatorio_do_sistema` e `taxa_que_o_banco_ja_lancou_nao_entra_de_novo`, com dados fictícios.
- Quatro meses de verdade das duas operadoras, sem lançamento pendente, com todas as taxas que o banco já tinha lançado reconhecidas.

## Pendências
- As planilhas resumidas (Cielo "resumo", Stone só com o total do dia) não são lidas.
