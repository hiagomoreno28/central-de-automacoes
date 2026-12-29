# v5.36: contas por banco na Importação de Extrato, com os fornecedores em comum

**Data:** 28/12/2026 · **PR:** [18](https://github.com/hiagomoreno28/central-de-automacoes/pull/18)

## O que mudou
- **Cada banco com o seu cadastro de contas** (pedido do escritório): com `"contas_por_banco": true` no `importacao_extrato.json` da empresa, a conta e a regra do extrato gravadas na tela ficam em `contas_extrato/{id do banco}.json` e valem só para aquele banco. Antes, um IGNORAR marcado em um banco tirava lançamentos de outro.
- **Fornecedor continua em comum**: a conta de fornecedor gravada para um nome fica no arquivo da empresa e vale para todos os bancos. A empresa lista os códigos em `contas_fornecedores`. Fora da lista, a tela tem a marca "Fornecedor" (passo 2 e a conta do lançamento), e a conta marcada entra na lista.
- **Sempre só do banco**: regra da classe inteira ("*" no nome), `IGNORAR`, `JA LANCADO` e regra do texto do extrato.
- Cada banco começa com as contas que a empresa já tinha, então ligar a opção não muda nenhum lançamento.
- A tela diz para quem a conta vale, e o registro diz onde ela foi gravada.
- Empresa sem a opção continua como antes: uma lista para todos os bancos.
- **Versão** da Central nativa: 5.36.0.

## Testes
- `contas_separadas_mudam_so_no_banco_escolhido`, `conta_de_fornecedor_vale_para_todos_os_bancos` e `sem_a_opcao_os_bancos_continuam_com_as_contas_da_empresa`, com dados fictícios.
- Quatro meses de verdade de uma empresa com nove contas: a mesma conta em todos os lançamentos, com e sem a opção.
