# v5.19: relatório do Sisplan em CSV

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Relatório do Sisplan em CSV** (pedido do escritório): a Importação de Extrato lê a exportação em CSV do mesmo extrato por conta, em qualquer subpasta que já valia para o PDF, com o saldo conferido linha a linha. Com o CSV na pasta, o PDF nem é aberto. O PDF continua valendo.
- **Relatórios na pasta de outra empresa do grupo:** `outra_pasta_sistema` no `importacao_extrato.json` (caminho completo, com `{aaaa}` e `{mm}`) é olhada antes da pasta do mês. O relatório é achado pela conta e pelo mês dos lançamentos, então a pasta pode ter o ano inteiro.
- A descrição da conta vem inteira no CSV e cortada no PDF: as duas são a mesma conta.
- A classe comprida é cortada como na primeira linha do PDF, então as regras de contas e o histórico do TXT são os mesmos nos dois formatos.
- **Valor coberto no PDF:** a observação comprida passa por cima do valor e, onde os dois têm o mesmo algarismo no mesmo lugar, o leitor de PDF fica só com um ("0,00" vira ",00"). O relatório inteiro era recusado. Agora o valor sai do saldo da linha, e só vale se completa o que está escrito e se a linha fica com crédito ou débito, não os dois. Fora disso, o relatório continua recusado.
- **Versão** da Central nativa: 5.19.0.

## Testes
- `sisplan_csv_*`, `sisplan_acha_o_mes_na_pasta_da_outra_empresa` e `sisplan_com_csv_na_pasta_o_pdf_nem_e_aberto`, com dados fictícios. Um mês de verdade exportado nos dois formatos deu as mesmas linhas.
- `sisplan_completa_o_valor_que_a_observacao_cobriu`, com dados fictícios.
- Relatórios de verdade que eram recusados agora abrem, com o saldo fechando em todas as linhas.
