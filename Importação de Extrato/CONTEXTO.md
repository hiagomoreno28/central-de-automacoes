# Importação de Extrato

## Objetivo
Transforma o **Lançamentos BANCOS** (exportação detalhada do sistema financeiro da empresa) no TXT de importação do Domínio, um banco por vez, conferindo cada lançamento com o **OFX** do banco. Só existe em Rust (`nativo/crates/automacoes/src/importacao_extrato/`).

Fontes que o programa lê no lugar do Lançamentos BANCOS, reconhecidas pelo título:
- **Relação das contas a pagar baixadas** (Excel do sistema da loja): cada título baixado é uma saída pelo Valor Líquido; o banco sai da "Descrição Cta Baixa" e a conta, da Razão Social.
- **Pagamentos por data de pagamento, sintético** (Excel): um banco só, dado pelo filtro do cabeçalho; a soma tem de bater com a linha TOTAL.
- **Stone** (`"extrato": "stone"`, sem `sistema`): tudo vem da planilha do app.
- **Sisplan** (`"sistema": "sisplan"`): "Relatório de Extrato do Conta Corrente", em CSV ou PDF (o CSV vale primeiro), um por conta de banco ou de cartão, com o saldo conferido linha a linha. A data é a da coluna DtCont ou, com `"data_sisplan": "DtLanc"` no banco, a da DtLanc (só no CSV). Cartão tem `"extrato": "nenhum"` (não há OFX).
- **Vendas da operadora** (`vendas.rs`, v5.37; `"vendas": "cielo"` ou `"stone"` no banco): a planilha de vendas no lugar do relatório do sistema. Venda pelo bruto na data da venda; a taxa de cada venda só com `"vendas_taxa": true`, e a que o banco de `"vendas_banco"` já lançou no recebimento (até 5 dias depois, somando algumas das vendas) sai como JA LANCADO. `"vendas_codigo"` limita a um estabelecimento ou Stonecode.

## Arquivos do mês
`{pasta da empresa}\AAAA\MM-AAAA\EXTRATOS`: o Lançamentos BANCOS (`.xls`/`.xlsx` com "BANCOS" no nome; o do banco certo é achado pelo nome do banco dentro do arquivo) e o OFX (achado pela conta do `bancos.json`). Por empresa: `extratos` (outro nome da pasta), `arquivo_sistema` (`"*"` = qualquer planilha) e `sistema_no_ano` (o Lançamentos BANCOS numa pasta do ano, `AAAA\{sistema_no_ano}`, com "MM-AAAA" no nome). O OFX pode ser `.ofx` ou `.ofc` e estar numa subpasta; com mais de um da mesma conta vale o que tem mais lançamentos no mês. Os TXT vão para `...\MM-AAAA\IMPORTAÇÃO`, um por mês da data dos lançamentos: `{código Domínio} - Pagamentos e Recebimentos - {BANCO} - AAAAMM.txt`, linhas `dd/mm/aaaa;débito;;crédito;;valor;histórico;código`, ANSI, CRLF, sem quebra no fim.

## Regras
- **Leitura** (`cadastro/geral/importacao_extrato.json`, `colunas`): recusa a exportação agrupada (`D I V E R S O S`), a cortada (sem a linha final "Saldo Inicial") e a que não fecha (créditos e débitos iguais ao rodapé e saldo inicial + créditos − débitos = saldo final).
- **Data**: cada banco tem `"data"` no `bancos.json`: `"compensacao"` (Santander: os cheques batem com o extrato) ou `"lancamento"` (Itaú: bate com o PDF do banco).
- **Empresa (coluna E)**: `codigo_sistema` é um código, uma lista ("1,2,3") ou `"*"`; o nome de lançamento de outra empresa ganha " (E=x)" e acha outra regra.
- **Filial**: banco com `"estabelecimento"` no `bancos.json` sai com a `filial` desse estabelecimento na última coluna do TXT (o nome do arquivo continua com o código da empresa).
- **Conta**: histórico + nome do lançamento acham a conta em `contas` do `importacao_extrato.json` da empresa (uma só para todos os bancos; "*" no nome vale para o histórico inteiro, "*" no histórico vale para o nome). O banco escolhido dá a outra conta: recebimento D banco / C conta, pagamento D conta / C banco. `IGNORAR` tira do TXT e da conferência; `JA LANCADO` (transferência que já saiu pelo outro banco) fica fora do TXT mas entra na conferência. Conta fora do `plano_contas.csv` ou sintética fica pendente.
- **Conta só de um banco**: `contas` dentro do banco, no `bancos.json`, vale antes das da empresa (a mesma aplicação com conta diferente em cada banco, por exemplo). Sem `contas_por_banco`, a tela grava sempre nas da empresa.
- **Contas por banco** (v5.36, `"contas_por_banco": true` na empresa): cada banco lê e grava em `contas_extrato/{id}.json` (`contas` e `ofx.regras`). O arquivo nasce no primeiro Gravar, com as contas que a empresa tinha e as do `bancos.json` por cima; depois disso essas duas não valem mais para ele. A exceção é a conta de fornecedor (código em `contas_fornecedores`, ou marcada na tela) gravada para um nome: fica no arquivo da empresa e vale para todos os bancos. Na mesma chave, a do banco vale antes. A busca junta as duas listas, para o "* | nome" do fornecedor continuar na frente do "histórico | *" do banco.
- **Histórico do TXT**: o mesmo texto da planilha (`VLR REF PAGTO nome NF doc`, `VLR REF RECEBTO`, `VLR REF TRANSFERENCIA ENTRE BANCOS - banco`...).
- **Conciliação com o OFX**: dia que fecha inteiro = conciliado (só com lançamentos dos dois lados: um dia do extrato que zera sozinho, como recebível e Pix do mesmo valor na Stone, não conta como fechado); nos outros, mesmo valor no mesmo dia, soma de vários = um (antecipação = face − juros, ou o sistema lança o total do dia) e, por fim, mesmo valor com a data trocada em até `dias_de_folga`. O que **só o OFX tem** vira lançamento: `ofx.regras` dão o histórico pelo texto do OFX (rendimento → "RENDIMENTO DE APLICACAO"; título descontado pago a maior, tarifa de cobrança), senão "AJUSTE DE DIFERENCA COM O EXTRATO (ENTRADA/SAIDA)"; a conta vem de `contas`. O que **só o sistema tem** vai para o TXT com aviso. "Não lançar" (na aba Conciliação) tira um lançamento do TXT; a decisão fica no histórico (`_decisoes`).
- **Conciliação do dia** (23/12/2026): duplo clique num dia da aba Dias. As linhas vêm de `itens_do_dia` (`tela/dia.rs`), e a soma delas é sempre a linha da aba Dias. Tirar do TXT usa o mesmo "não lançar" (`_decisoes`); a observação fica em `_observacoes` do histórico, pelo id do lançamento, e o dia continua contando como diferença. Todo gravar do histórico passa por `mudar_historico`, que lê o arquivo de novo antes.
- **Stone** (`stone.rs`): a planilha do app faz o papel do OFX. Cada linha vira `STONE {Tipo} {origem ou destino}` (o "Desconhecido" sai); crédito pelo valor cheio e a tarifa (Valor − o que entrou no saldo) somada por dia em `TARIFA STONE`; o saldo antes de cada linha tem de ser o depois da anterior (senão recusa) e a linha que não mexe no saldo fica de fora.
- **Gerar TXT**: só sem pendência de conta; avisa quando não tem OFX, quando o OFX não cobre o período e quanto foi gerado pelo OFX.

## Lista de bancos (v5.22)
No passo 1, os bancos e fundos ficam numa lista na vertical, com busca, "Falta resolver" e a situação de cada um. Os arquivos dos outros bancos são lidos em segundo plano (`tela/bancos.rs`), só para contar: nada é gravado nem vai para o registro. Trocar o mês ou "Recarregar" lê tudo de novo; gravar uma conta conta de novo sem reler.

## Contas cadastradas (v5.11)
Cápsula ao lado dos passos: as contas que valem para o banco escolhido (histórico + nome → conta) com busca, conta nova e Apagar; Gravar confere a conta no plano e grava tudo; apagar faz o lançamento voltar ao passo 2.

## Testes
`cargo test -p automacoes --lib importacao_extrato` (dentro de `nativo/`).
