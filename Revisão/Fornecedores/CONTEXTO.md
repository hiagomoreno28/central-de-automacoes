# Conciliação de Fornecedores

## Objetivo
Confere o **razão das contas de fornecedores** exportado do Domínio (o mesmo Excel da Conciliação Bancária, com várias contas) e aponta o que precisa de lançamento: saldo devedor, pagamento em duplicidade, nota antiga em aberto, adiantamento sem baixa, fornecedor com duas contas analíticas e pagamento antes da NF lançado direto no fornecedor. Só existe em Rust (`nativo/crates/automacoes/src/conciliacao_fornecedores/`).

## Arquivo do mês
O razão (`.xls`/`.xlsx`) em `{pasta da empresa}\AAAA\MM-AAAA` ou numa subpasta, pelo padrão `arquivo` de `cadastro/geral/conciliacao_fornecedores.json` (hoje `*RAZ*FORNEC*.xls*`); senão "Escolher...". Exportar do Domínio o razão das contas de fornecedores **e** da conta de adiantamento a fornecedores, de preferência desde alguns meses antes da competência: o saldo anterior entra como um item só (não dá para saber de quais notas ele é).

## Regras
- **Contas da empresa** (aba "Contas da empresa", gravadas em `cadastro/empresas/{id}/conciliacao_fornecedores.json`, `contas`): `adiantamento` (pagamento antes da NF; quando a NF chega, D fornecedor / C adiantamento), `juros` (pequeno pagamento a mais), `sem_nf` (fundo fixo e a conta de pagamentos sem NF) e `ignorar`. Os números mudam de empresa para empresa: nunca no código. As outras contas do razão são fornecedores.
- **Fornecedor = contas com o mesmo nome** (sem acento, pontuação e LTDA/ME/EPP/EIRELI/S.A. no fim) ou listadas juntas em `mesmo_fornecedor`.
- **Casamento** em cada fornecedor (notas = créditos, pagamentos = débitos): pelo número da NF no histórico, pelo valor (a nota de mesmo valor mais perto antes), pela soma (um pagamento de várias notas, ou várias parcelas de uma nota) e, no que sobra, pela ordem (a nota mais antiga primeiro). No adiantamento é o mesmo, com o adiantamento no lugar da nota e a baixa no lugar do pagamento. Débito no fornecedor com contrapartida no adiantamento = baixa do adiantamento; crédito com contrapartida em juros = ajuste de juros.
- **Apontamentos**:
  - *Pagamento em duplicidade*: a mesma NF paga mais de uma vez (ERRO); ou dois pagamentos de mesmo valor em até `dias_duplicidade` dias, sem duas notas desse valor e sem NF diferente nos dois (ATENÇÃO). Parcelas e pagamentos de várias notas que casaram inteiros não contam.
  - *Saldo devedor*: até `diferenca_pequena`, sugere D juros / C fornecedor; fornecedor sem nenhuma nota, sugere o fundo fixo / sem NF ou o adiantamento; senão, nota que falta ou adiantamento lançado direto no fornecedor.
  - *Nota antiga em aberto*: nota (ou saldo anterior) sem baixa há mais de `dias_nota_antiga` dias no fim da competência.
  - *Adiantamento*: sem baixa com uma nota em aberto de mesmo valor num fornecedor (sugere D fornecedor / C adiantamento; prefere o fornecedor cujo nome está no histórico); ou sem baixa há mais de `dias_adiantamento` dias; adiantamento com saldo credor.
  - *Duas contas*: fornecedor com mais de uma conta analítica (ATENÇÃO quando uma está devedora e outra credora, com o acerto entre elas).
  - *Pago antes da NF* (INFO): pagamento casado com uma nota de mês seguinte, lançado direto no fornecedor (o procedimento é o adiantamento).
  - *Sem NF de fornecedor* (INFO): pagamento no fundo fixo / sem NF com o nome de um fornecedor que tem conta e notas.
- **Histórico**: ler o razão grava `conciliacao_fornecedores_historico.json` (`{empresa: {MM/AAAA: {razao, contas, erros, atencao, em}}}`), o "feito" do Mês.
- **Exportar CSV**: apontamentos (com a sugestão) e as contas, na pasta do mês.

## Testes
`cargo test -p automacoes --lib conciliacao_fornecedores` (dentro de `nativo/`).
