# v5.35: data da coluna DtLanc no CSV do Sisplan

**Data:** 28/12/2026 · **PR:** [17](https://github.com/hiagomoreno28/central-de-automacoes/pull/17)

## O que mudou
- **Data do CSV do Sisplan por banco** (pedido do escritório): com `"data_sisplan": "DtLanc"` no banco (`bancos.json`), a Importação de Extrato usa a data da coluna DtLanc. Sem isso, continua a da DtCont, que é a do PDF.
- **Por que por banco:** um banco teve um dia baixado no sistema seis dias depois, e só a DtLanc batia com o extrato. Fora da folga de dias, o mesmo pagamento entrava duas vezes: pelo sistema e pelo OFX. Em outra conta é a DtCont que bate com o extrato (vendas de sábado, que o banco credita na segunda).
- A lista de bancos mostra "data da coluna DtLanc" nos que usam essa opção.
- **Versão** da Central nativa: 5.35.0.

## Testes
- `sisplan_csv_com_a_data_da_coluna_do_banco`, com dados fictícios.
- Um mês de verdade com a diferença entre as duas colunas: com a DtLanc, todos os lançamentos do sistema ficaram conciliados com o OFX, sem sobra de nenhum lado.

## Pendências
- O PDF do Sisplan só tem uma data: a opção vale só para o CSV.
