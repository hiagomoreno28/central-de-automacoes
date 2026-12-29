# v5.38: relatório "Extrato de Caixas / Bancos" na Importação de Extrato

**Data:** 29/12/2026 · **PR:** este

## O que mudou
- **Relatório novo:** a Importação de Extrato lê a planilha "Extrato de Caixas / Bancos", um banco por arquivo, reconhecida pelo título. O saldo é conferido em cada linha e com o total do período; se não fecha, o arquivo é recusado.
- **Conta pela razão social.** O nome que o relatório corta com "…" é completado pelo cadastro, quando só uma conta serve.
- **Conta pelo texto do histórico** (`regras_sistema`): para a própria empresa (transferência, salário, tarifa) e o governo (cada guia). O que nenhuma regra pega fica pendente, sem usar só o nome (`nomes_por_historico`).
- **Pastas por assunto e depois por mês:** `extratos`, `pasta_sistema` e `pasta_txt` aceitam `{aaaa}` e `{mm}`, a partir da pasta da empresa. Vale também para a Conciliação Bancária e o Fechar o mês.
- **OFX com a pessoa no campo NAME** (`"ofx_nome": true` no banco): as regras e o texto do lançamento gerado usam os dois campos.
- **Versão** da Central nativa: 5.38.0. Nada muda para as empresas que não usam essas opções.

## Testes
- `le_o_extrato_de_caixas_e_bancos`, `extrato_de_caixas_e_bancos_recusa_o_que_nao_fecha`, `pasta_por_assunto_e_depois_por_mes` e `ofx_com_o_nome_fora_do_memo`, com dados fictícios.
- Dois meses de verdade, de dois bancos, lidos com o saldo fechando e conferidos com o OFX.

## Pendências
- Relatório com mais de um banco no mesmo arquivo é recusado, com aviso.
