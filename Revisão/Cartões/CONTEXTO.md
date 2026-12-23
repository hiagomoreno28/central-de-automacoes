# Vendas em Cartão × Banco

## Objetivo
Confere, bandeira por bandeira e dia a dia, se o **líquido** do relatório de cartões caiu no extrato do banco, e aponta as contas de cartão a receber paradas no razão. Só existe em Rust (`nativo/crates/automacoes/src/conciliacao_cartoes/`).

## Arquivos do mês
- **Relatório de cartões** da loja ou da adquirente e **extrato** do banco (OFX ou Excel), na pasta do mês.
- **Razão** (opcional): o mesmo da Conciliação Bancária em lote (arquivo com "razão" no nome dentro da pasta do mês). Com ele a aba "Contas no razão" mostra as contas de cartão a receber.

## Regras (`cadastro/geral/conciliacao_cartoes.json`; a empresa troca no arquivo dela)
- **Modelos**: `assinatura` (texto antes do cabeçalho) e os títulos aceitos de cada campo (`data`, `bandeira`, `bruto`, `taxa`, `liquido`, `conta`), iguais ao título sem acento. Vale o primeiro modelo que reconhecer o cabeçalho; linhas sem data ou sem valor (totais) ficam de fora. Sem a coluna `conta`, a venda vale para todos os bancos; com ela, a venda é do banco cujo número aparece na conta (baixa no caixa ou em outra conta vai para "Fora da conferência").
- **Grupos**: as bandeiras do relatório que caem juntas num histórico do extrato. Visa crédito = `CR COMPRAS VISA`, Visa débito = `CR COMPRAS VISA ELECTRON`, Mastercard = `CR COMPRAS MASTERCARD`, Maestro = `CR COMPRAS MAESTRO`, Elo débito = `CR COMPRAS DEB OUTRAS BANDEIRAS`, Elo crédito + American + Cabal alimentação = `CR COMPRAS CRE OUTRAS BANDEIRAS`, Cabal débito = `CR COMPRAS CABAL DÉBITO`. O histórico casa pelo começo, e vale o mais comprido (Visa Electron não cai na Visa). Bandeira fora dos grupos (PIX, vales, crediário da loja, promissória) aparece em "Fora da conferência".
- **Dia a dia**, por grupo, só dentro da competência: bate; **data trocada** (a diferença volta com o sinal trocado em até `dias_troca` dias: ATENÇÃO); **diferença no dia** (ERRO: estorno, chargeback, cancelamento, taxa diferente); **sem crédito no banco** (ERRO); **crédito sem baixa** no relatório (ATENÇÃO).
- **Histórico**: cada leitura grava `conciliacao_cartoes_historico.json` (`{empresa: {MM/AAAA: {relatorios, dias, erros, atencao, em}}}`), o "feito" (ou "com erro") da tarefa do Mês, no departamento Balancete.
- **Fechar o mês em lote**: entra no lote com a mesma leitura (`ler_mes`), sem gravar o histórico: ERRO vira erro, ATENÇÃO vira aviso, relatório ou extrato que falta vira "falta arquivo".
- **Exportar CSV**: apontamentos, bandeiras, dia a dia e contas, na pasta do mês.

## Testes
`cargo test -p automacoes --lib conciliacao_cartoes` (dentro de `nativo/`).
