# Automação de RJ
- Gera o TXT de importação na Domínio dos pagamentos da Recuperação Judicial. Formato `data;deb;;cred;;valor;historico;empresa`, UTF-8, CRLF. Saída em `{pasta_base}\AAAA\MM-AAAA\IMPORTAÇÃO\RJ.txt`.
- Planilha: a única `PRJ*.xlsx` em `{pasta_base}\AAAA\MM-AAAA\RJ\`. As colunas são achadas pelo nome do cabeçalho (Pgto, STATUS, Modo, CREDORES, Parcela, Pagamento Mínimo, Valor a pagar atualizado).
- Regras:
  - Primeiro confere STATUS = "Pago"; depois exige a data (coluna Pgto) no mês; só então busca a conta.
  - Modo "Caixa": o pagamento (D credor / C caixa) e os juros; pago por banco: só os juros, porque o principal vem na importação do extrato.
  - Juros = valor atualizado − pagamento mínimo (é o que a coluna O mostra, quando está preenchida).
  - Parcela: vem do cadastro e sobe +1 a cada mês novo. Gerar o mesmo mês de novo repete a parcela. A coluna "Parcela" da PRJ só serve de conferência (costuma vir trocada ou desatualizada).
- Configuração no cadastro da empresa (precisa do marcador `rj`):
  - `rj_credores.csv`: credor → CONTA, PARCELA e MES_REF (última parcela gerada).
  - `rj_desagio.csv`: lançamentos de deságio, com PARCELA e MES_REF.
- `rj_historico.json`: TXT gerados (totais por mês). "Simular" não grava nada; "Gerar TXT" grava o TXT, as parcelas e o histórico.

- Regras gerais em `cadastro/geral/rj.json` (pastas, `{juros_rj}`, `{caixa}`, histórico do deságio). Conta de juros ou de pagamento vazia agora é erro.
