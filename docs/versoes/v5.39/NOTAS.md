# v5.39: planilhas do ProFrotas na Importação de Extrato

**Data:** 30/12/2026 · **PR:** este

## O que mudou
- **ProFrotas como mais um item da lista de bancos** (pedido do escritório): com `"planilhas": "profrotas"` no `bancos.json`, a Importação de Extrato lê os "Relatório Detalhamento da Cobrança - Frota" do mês, um por ciclo de cobrança, e gera um TXT só. Tem a própria situação na lista, como os bancos.
- **As planilhas do mês entram juntas:** a escolhida e as outras do mesmo mês na mesma pasta (`pasta_planilhas`, com `{aaaa}` e `{mm}`). Avisa o ciclo que falta; a planilha em dobro conta uma vez, pelo ID da transação.
- **Só o Postergado "Não" entra.** A soma por ciclo aparece no Registro, para conferir com o boleto. O "Sim" que não voltou em nenhuma cobrança do mês nem do anterior é avisado.
- **Data:** a do abastecimento; se for de mês anterior ao do ciclo, o primeiro dia do ciclo em que foi cobrado. Se a data do abastecimento foi trocada à mão, vale a da transação, quando é mais antiga.
- **Histórico:** `PGTO {posto} - PROFROTAS {empresa}`. Diesel com Arla é `COMBUSTIVEL PROFROTAS`; linha com outro serviço do posto é `SERVICOS PROFROTAS` e fica pendente até ter conta.
- **Fechar o mês** acusa as planilhas ou o ciclo que faltam.
- **Versão** da Central nativa: 5.39.0. Nada muda para as empresas que não usam essa opção.

## Testes
- `profrotas_so_o_que_foi_cobrado_e_com_a_data_no_mes` e `profrotas_recusa_o_que_nao_entende`, com dados fictícios.
- Três meses de verdade, comparados com os lançamentos já importados.

## Pendências
- O boleto do ciclo não é cruzado sozinho com o pagamento no banco: a soma aparece no Registro para conferir.
