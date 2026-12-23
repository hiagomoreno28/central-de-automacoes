# v5.19: valor coberto pela observação no relatório do Sisplan

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Importação de Extrato (Sisplan):** a observação comprida passa por cima do valor e, onde os dois têm o mesmo algarismo no mesmo lugar, o leitor de PDF fica só com um ("0,00" vira ",00"). O relatório inteiro era recusado. Agora o valor sai do saldo da linha, e só vale se completa o que está escrito e se a linha fica com crédito ou débito, não os dois. Fora disso, o relatório continua recusado.
- **Versão** da Central nativa: 5.19.0.

## Testes
- `sisplan_completa_o_valor_que_a_observacao_cobriu`, com dados fictícios.
- Relatórios de verdade que eram recusados agora abrem, com o saldo fechando em todas as linhas.
