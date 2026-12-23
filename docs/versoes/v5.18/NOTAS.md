# v5.18: Importação de Extrato pelos relatórios do Sisplan

**Data:** 23/12/2026 · **PR:** este

Pedido do escritório: usar os relatórios do Sisplan na Importação de Extrato.

## O que mudou
- **Leitor novo:** o "Relatório de Extrato do Conta Corrente" do Sisplan, em PDF, um por conta, em `MM-AAAA\EXTRATOS` ou nas subpastas. O saldo é conferido linha a linha.
- **Transferência entre banco e cartão** aparece nos dois relatórios: sai no TXT do banco e fica como já lançada no do cartão.
- **Conta só de um banco:** `contas` no `bancos.json` vale antes das contas da empresa.
- **Conta sem extrato** (`"extrato": "nenhum"`): os cartões, que só existem no sistema.
- **Versão** da Central nativa: 5.18.0.

O cadastro das empresas não vai neste PR: fica nos dados locais do programa.

## Testes
- `sisplan_*` e `conta_so_do_banco_vale_antes_da_conta_da_empresa`, com dados fictícios.
