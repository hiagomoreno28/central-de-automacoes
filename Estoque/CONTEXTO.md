# Automação de ESTOQUE

## Como é hoje
- No padrão das EFDs: **não lê planilha nem PDF**. As contas e os históricos ficam no cadastro e o usuário digita os valores do mês.
- Cadastro: `cadastro/geral/estoque.json` (lançamentos `inicial` = D `{estoque_inicial}` / C `{estoque}` no dia 1º e `final` = D `{estoque}` / C `{estoque_final}` no último dia, histórico, saída) + `estoque.json` da empresa (inventários: `id`, `nome`, `estabelecimento`; cada um pode trocar papéis e históricos em `lancamentos` e tirar um lançamento em `desligar`) + `contas.json`. Editável na tela de cadastro da Central, aba Estoque ("Adicionar inventário" cria um na matriz com papéis próprios).
- Tela: empresa (pela Central, só a dela), competência e, por inventário, estoque inicial (preenchido com o final do mês anterior em `estoque_historico.json`) e final. "Simular" mostra o TXT e os avisos; "Gerar TXT" grava um por empresa em `IMPORTAÇÃO` e o histórico por inventário. Valor zero ou em branco não entra.
- Formato da linha: `data;deb;;cred;;valor;historico;filial`, UTF-8, CRLF.
