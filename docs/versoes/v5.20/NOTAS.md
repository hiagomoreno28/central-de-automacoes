# v5.20: desconto de duplicatas à parte e crédito de PIS/COFINS dividido

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Desconto de duplicatas com cadastro próprio** (pedido do escritório): `desconto_duplicatas.json` na pasta da empresa tem os fundos, cada um com a sua conta contábil, e as contas dos clientes. Na Importação de Extrato os fundos aparecem ao lado dos bancos. As contas dos bancos não valem para os fundos nem as dos fundos para os bancos, e a conta digitada na tela é gravada no cadastro de quem está escolhido.
- O relatório do fundo é o mesmo extrato por conta do Sisplan (CSV ou PDF). O desconto que entrou e a recompra paga já saem no TXT do banco, então ficam fora do TXT do fundo.
- **Relatório em PDF com o nome do cliente por cima do valor:** os pedaços do valor são juntados e o que falta sai do saldo da linha, com a mesma conferência de antes.
- **Crédito de PIS/COFINS dividido em matéria-prima e revenda** (com a devolução de vendas), pela base da "Demonstração dos Créditos Apurados no Período". Vale para a empresa que usa `*_credito_materia_prima` e `*_credito_revenda` nos lançamentos. Sem o demonstrativo na pasta, o crédito todo vai como matéria-prima, com aviso.
- **Versão** da Central nativa: 5.20.0.

## Testes
- `desconto_de_duplicatas_tem_as_contas_a_parte_dos_bancos`, `sisplan_junta_os_pedacos_do_valor_e_do_cliente` e `credito_separado_em_materia_prima_e_revenda`, com dados fictícios.
- Relatórios de verdade de seis fundos abrem com o saldo fechando em todas as linhas.

## Pendente
- Conferir a divisão do crédito com um demonstrativo de verdade da empresa.
- Relatório com mais de um fundo no mesmo arquivo continua recusado: tirar um por conta.
