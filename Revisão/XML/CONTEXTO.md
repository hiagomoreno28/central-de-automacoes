# XML × Escrituração

## Objetivo
Cruza os XMLs de NF-e e NFC-e do mês com as notas escrituradas no Domínio e aponta nota não escriturada, nota cancelada que foi escriturada e valor diferente. Só existe em Rust (`nativo/crates/automacoes/src/conferencia_xml/`).

## Arquivos do mês
Tudo em `{pasta da empresa}\AAAA\MM-AAAA` (e subpastas), ou o que for escolhido na tela:
- **XMLs**: todos os `.xml` e `.zip` da pasta do mês (ou da pasta escolhida em "Escolher pasta..."). Entram a NF-e (55) e a NFC-e (65) com ou sem o protocolo, o resumo da distribuição (`resNFe`) e os eventos de cancelamento (110111 e 110112). O que não é nenhum desses (NFS-e, CT-e, carta de correção) aparece na aba Arquivos como "de fora", com o motivo.
- **Relatório do Domínio** com as notas de entrada e de saída do mês: Excel (`.xls`/`.xlsx`), CSV ou PDF, com "ENTRADA" ou "SAIDA" no nome (padrões em `relatorio` do `cadastro/geral/conferencia_xml.json`); entradas e saídas podem vir em arquivos separados, todos entram. "Escolher..." aceita vários arquivos. **Preferir o Excel**: a leitura acha as colunas pelo título (número, série, espécie, data, CNPJ, participante, valor contábil, situação e, se tiver, a chave), sem depender do desenho. No PDF, cada linha passa pelos modelos de `modelos_pdf` (o modelo `livro` ainda é um palpite: conferir com o relatório real) e linha com a chave de acesso impressa vale sempre.

## Regras
- **Entrada ou saída** pelo CNPJ dos estabelecimentos do cadastro: emitente da empresa = saída (ou entrada própria, `tpNF` 0); destinatário da empresa = entrada; nenhum dos dois = "outro CNPJ" (de fora). No relatório, pelo título ou nome do arquivo e pelas linhas de seção ("Saídas").
- **Casamento**: pela chave de acesso quando o relatório traz; senão pelo número, com a série, a espécie (55/65) e o participante (CNPJ ou, sem ele, o nome) para separar notas de mesmo número; no empate, a de mesmo valor e a de data mais perto.
- **Apontamentos**:
  - *Não escriturada*: XML autorizado, emitido no mês, fora do relatório. ERRO; na entrada emitida nos últimos `dias_fim_mes` dias (3), ATENÇÃO (pode entrar no mês seguinte).
  - *Cancelada escriturada*: XML cancelado (evento ou protocolo 101/135/151/155) ou denegado e escriturado como normal. ERRO.
  - *Valor diferente*: `vNF` do XML × valor contábil do Domínio, acima da `tolerancia` (0,01). ERRO.
  - *Escriturada duas vezes*: a mesma nota em mais de uma linha (não cancelada). ERRO.
  - *Cancelada só no Domínio*: o Domínio diz cancelada e o XML está autorizado, sem o XML do cancelamento. ATENÇÃO.
  - *Escriturada sem XML*: nota no relatório sem o XML na pasta. ATENÇÃO.
- XML emitido fora da competência e não escriturado no mês: só aparece na aba Notas ("fora da competência").
- **Relatório sem um lado ou uma espécie** (só entradas, sem NFC-e) ou **pasta sem XML de um lado**: vira um aviso só, não milhares de apontamentos.
- **Histórico**: cada conferência grava `conferencia_xml_historico.json` (`{empresa: {MM/AAAA: {xmls, relatorios, notas, lancamentos, erros, atencao, em}}}`), o "feito" da tarefa do Mês (departamento Fiscal).
- **Exportar CSV**: os apontamentos, com a chave de acesso como texto.

## Tela
Empresa (a aberta pela Central), competência, a pasta dos XMLs e os relatórios do Domínio. A leitura roda em segundo plano (milhares de NFC-e não travam a Central). Abas: Apontamentos, Notas dos XMLs (com o que a conferência achou e "Procurar"), Domínio (cada linha do relatório com a nota casada), Arquivos (como cada relatório foi lido e os XMLs de fora) e Registro.

## Testes
`cargo test -p automacoes --lib conferencia_xml` (dentro de `nativo/`).
