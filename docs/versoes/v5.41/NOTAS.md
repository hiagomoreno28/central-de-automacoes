# v5.41: Históricos e marcações do Mês não se perdem mais

**Data:** 30/12/2026 · **PR:** este

## O que mudou
- **Duas empresas abertas em abas:** ao gravar, a tela lê o histórico de novo do arquivo. Antes ela gravava a cópia de quando foi aberta e apagava o que a outra aba tinha gravado. Vale para EFD ICMS, EFD Contribuições, Estoque, Recuperação Judicial, XML × Escrituração, Conciliação de Fornecedores e Revisão Fiscal.
- **Histórico danificado:** a automação avisa e não grava por cima. Antes começava um histórico vazio e perdia o anterior. Nas que geram TXT e gravam histórico, o TXT também não sai até o arquivo ser resolvido. Vale também para Importação de Extrato, Cartões, Conciliação em lote e pares da conciliação.
- **Mês danificado** (`fechamento/MM-AAAA.json`): marcar uma tarefa avisa e não apaga as marcações das outras empresas.
- **O aviso diz qual é o arquivo** e o que fazer: voltar uma cópia boa ou mudar o nome dele para começar um novo.
- **Versão** da Central nativa: 5.41.0. As contas e o conteúdo do TXT não mudam.

## Testes
- `tests/historico_seguro.rs` e `mes_danificado_nao_e_regravado`, com dados fictícios.

## Pendências
- As telas não foram abertas no Windows com um arquivo danificado de verdade; o comportamento foi conferido pelos testes.
