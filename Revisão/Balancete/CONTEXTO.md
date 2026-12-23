# Revisão do Balancete mensal

## Objetivo
Parte da Central nativa (Rust) que lê o **balancete** em PDF do Domínio e aponta o que conferir em **fornecedores, bancos e despesas**, além de cruzamentos entre contas.

## Interface
- "Balancete do mês": ao escolher, já revisa. Avisa se a pasta `MM-AAAA` não bate com o período do PDF.
- "Mês anterior (opcional)": ativa a continuidade (saldo anterior = saldo final do mês anterior) e a variação mês a mês.
- Aba "Apontamentos": gravidade (ERRO / ATENÇÃO / INFO), grupo, conta, valor, problema, o que conferir. Filtros por gravidade e grupo.
- Aba "Bancos": duplo clique = digitar o saldo final do extrato (negativo = devedor no banco). Diferença vira ERRO. Não fica gravado (só vai no CSV). Na Central nativa (05/12/2026), aberta pela empresa, os saldos que a Conciliação Bancária em lote guardou para a competência do balancete já vêm preenchidos (a nota da aba diz quantos e de quando); o duplo clique continua trocando.
- Exportar CSV (`;`, abre no Excel). "Editar regras" = JSON.

## Leitura do PDF
- Mesmo filtro `visivel()` da Conferência Folha (texto cinza claro das linhas zebradas).
- Linha: `código classificação descrição saldo_ant[D/C] débito crédito saldo_atual[D/C]`.
- Checagem "Leitura": sintética = soma das filhas (D e C), total débitos = créditos, saldos fecham. Se aparecer, alguma linha não foi lida.

## Regras (`regras.json`)
- `grupos`: nome → prefixos de classificação. Bancos 1.1.1, Adiant. fornecedores 1.1.6.02, Fornecedores 2.1.1.01, Fornecedores RJ 2.2.3, Deduções 3.1.1.02, Custos 4.1, Despesas 4.2.
- `natureza`: 1 e 4 = D, 2 e 3 = C. Redutoras (descrição começa com "(-" ou está em `redutoras`, ex.: ESTOQUE FINAL) esperam o inverso.
- `transitorias` (TRANSFERENCIAS ENTRE CONTAS) têm de zerar.
- `paradas`: saldo sem movimento no mês (bancos, adiantamentos, fornecedores) = INFO.
- `recorrentes`: conta de resultado com saldo anterior e sem lançamento no mês = ATENÇÃO.
- `variacao`: movimento do mês x mês anterior (se carregado) ou média do saldo anterior. `variacao_pct` 30 e `variacao_minima` R$ 1.000.
- `apuracao: trimestral`: o resultado acumula por trimestre. Em julho/outubro/jan/abr não há base de comparação sem o mês anterior.
- `cruzamentos`: `[conta].campo` (classificação, código ou nome; debito, credito, saldo_anterior, saldo_atual sem sinal). Padrão: estoque inicial/final, ICMS venda/compra, PIS/COFINS venda, depreciação, pró-labore, juros RJ, receita RJ x deságios.
