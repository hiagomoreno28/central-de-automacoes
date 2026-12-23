# Conciliação Bancária pelo saldo diário

## Objetivo
Em vez de conciliar lançamento por lançamento na tela de Conciliação Bancária do Domínio: importa-se o TXT normalmente, gera-se o **razão do banco** no Domínio (exportado em Excel) e a ferramenta compara o **saldo final de cada dia** do razão com o do extrato. O dia em que a diferença **muda** é onde falta, sobra ou está errado um lançamento.

## Entradas
- Extrato, uma destas opções:
  - **Excel do banco** com o saldo do dia: preferir quando houver, porque o saldo vem do banco.
  - **OFX** (um ou vários da mesma conta; os repetidos por FITID entram uma vez). O OFX só traz o saldo final, então o saldo de cada dia é calculado de trás para frente.
- Razão em Excel (.xls do Domínio ou .xlsx): cabeçalho `Data | Número | Contrapartida/Histórico | Débito | Crédito | Saldo-Exercício`. O saldo é com sinal (positivo = devedor). Se não houver linha "Saldo anterior", ele é deduzido da 1ª linha (saldo − débito + crédito). Linhas "Conta: ..." separam contas, quando o razão tem várias (aparecem no combo).

## Tela
- Tabela dos dias: saldo do extrato, saldo do razão, diferença (razão − extrato), movimento do dia de cada lado e "Sem par". Vermelho = **DIVERGÊNCIA NOVA** (a diferença mudou nesse dia); laranja = diferença que vem de antes. Seleciona sozinha o 1º dia divergente.
- Ao clicar num dia: os lançamentos do extrato e do razão, casados pelo valor (mesmo sinal). Os sem par aparecem em vermelho, primeiro, e a coluna "Mesmo valor do outro lado em" indica se o valor está em outro dia (data trocada).
- Pagamentos de várias NFs juntas aparecem em azul (ver abaixo).
- "Exportar CSV": os dias, os lançamentos sem par nos dias divergentes e a lista dos pagamentos agrupados.

## Pagamentos de várias NFs juntas
- Problema: o Domínio só concilia valor exato, e muitas vezes um débito do banco paga duas ou mais NFs que estão separadas no razão.
- Depois do casamento um para um, cada débito do extrato que ficou sem par é comparado com os lançamentos sem par do razão **do mesmo dia e do mesmo fornecedor**. Para saber o fornecedor, a ferramenta usa a coluna `Cta.C.Part.` (contrapartida) e, se ela não existir, o nome em "VLR REF PAGTO <fornecedor> NF <número>". Primeiro tenta todas as NFs do fornecedor; se a soma não bater, tenta uma parte delas.
- Casa só quando um único fornecedor serve. Se dois servem, deixa sem par. Recebimentos não entram, porque todos os clientes têm a mesma contrapartida.
- Na tela, o lançamento do extrato mostra "= 2 do razão: NF 1001 + NF 1002" e os do razão mostram "pago junto: <valor> no extrato". A Situação do dia conta quantos pagamentos foram agrupados.

## Cadastro
- Históricos conhecidos em `cadastro/geral/conciliacao_bancaria.json` (RDC AUTOMÁTICO, DEP.CHEQUE BLOQ, BLOQUEIO JUDICIAL): aparecem na coluna "Mesmo valor do outro lado em" dos sem par e no CSV exportado.

## Conciliação em lote
- Empresa com bancos no `bancos.json` abre na aba **"Todas as contas"** (a tela de antes virou a aba "Uma conta"). "Conciliar todas": para cada banco acha o extrato do mês pelo `arquivo` do cadastro (vários OFX do mesmo padrão entram juntos; Excel, só um), acha a conta no razão (`conta_do_banco`) e roda a mesma comparação dia a dia, cortada no fim do mês (o que o extrato ou o razão já têm do mês seguinte não é divergência).
- Tabela: banco, conta contábil (a do cadastro, senão a da conta achada no razão), extrato, saldos no fim do mês, diferença, dias com diferença nova e a situação (a frase do `resumo`; Verde batendo, vermelho divergência nova, âmbar incompleta ou diferença de antes. Duplo clique (ou "Ver dias da conta") abre o banco em "Uma conta" com o extrato e o razão já carregados.
- Grava `conciliacao_bancaria_historico.json` na pasta da automação (`{empresa: {"MM/AAAA": {"conciliado_em", "bancos": [...]}}}`, com o saldo do extrato e do razão de cada banco). A **Revisão do Balancete** lê esse arquivo ao abrir o balancete da empresa e preenche a coluna Extrato da aba Bancos (pelo código contábil; sem ele, pelo número da conta na descrição), sem digitar. Não entrou como `"historico"` no catálogo: a conciliação em lote não marca a tarefa do Mês como feita.
- Regra em `nativo/crates/automacoes/src/conciliacao/lote.rs` (testes no próprio arquivo), tela em `conciliacao/tela/em_lote.rs`. O `.py` continua de uma conta por vez; a paridade só compara o que as duas têm.
