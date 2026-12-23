# Conferência de Serviços Tomados

Confere as notas de serviços tomados (PDFs da pasta do mês) com a relação emitida pelo Domínio. Código em `nativo/crates/automacoes/src/servicos_tomados/`.

## Entradas
- **Pasta das notas:** `{aaaa}/{mm}-{aaaa}/NF` dentro da pasta da empresa (`cadastro/geral/servicos_tomados.json`, `pasta_notas`). A pasta mistura de tudo: NFS-e, DANFE, NFCom, MTR, guias de ISS, fotos, notas de outras empresas do grupo.
- **Relação do Domínio:** PDF do **Acompanhamento de Entradas** (Escrita Fiscal). Não traz CNPJ.
  - O nome comprido do fornecedor invade as colunas CFOP, UF e valor: lido pela posição, as letras se misturam ("LT8D0,A00ISS"). Por isso a relação é lida com `leitura_pdf.texto_pdf(..., fluxo=True)` (ordem em que o PDF escreve): cada linha vem como "Outras Isentas Cód.fornecedor Data Nota Espécie Base Alíq. Valor Nome UF AC CFOP Contábil+ISS". Às vezes o nome gruda na UF ("...LTDAMG").
  - O modelo antigo, resumido por fornecedor (sem número), ainda é aceito: casa pelo nome e pela soma das notas.
  - Os dois são lidos por `ler_relacao(texto, modelo)` com os modelos de `relacoes` do JSON.
  - A tela procura o PDF em `FISCAL/*ntradas*.pdf` do mês (`relacao`).

## Modelos (um por estrutura de nota)
- `notas`: cada modelo tem `assinatura` (textos que reconhecem a estrutura), `quadros` (rótulos numa linha e valores na de baixo, campo por coluna), `rotulos` (regex com o valor na mesma linha; `{DINHEIRO}` = valor em reais), `linhas` (regex na linha depois de um rótulo, um campo por grupo), `marcas` (campo verdadeiro se a regex aparece, ex.: ISS retido pelo tomador) e `prestador` (rótulo do bloco do prestador). O primeiro que reconhece a nota é usado; sem nenhum, o `generico` (a nota sai com aviso).
- `relacoes.modelos`: o relatório do Domínio. "Acompanhamento de Entradas por nota" (`leitura: fluxo`) e "por fornecedor (sem número)" (`leitura: normal`), tentados na ordem; regex `inicio`, `imposto` e `fim` com grupos de nome (`numero`, `nome`, `valor`, `imposto`, `base`, `retido`...), `{V}` = número com vírgula.
- A **chave nacional** (50 dígitos) completa ou corrige CNPJ e número, porque não depende do desenho.
- `NAO_SERVICO`: MTR, carta de correção, NFCom (telecom), recibo de locação, nota de débito, fatura/duplicata, guia de arrecadação, DANFE, DACTE → "IGNORADO" com o motivo.
- Notas lidas **sem** o filtro do cinza claro (`leitura_pdf.texto_pdf(..., filtrar=False)`): nas guias e em algumas prefeituras o título vem em cinza claro.

## Conferência
- Nome: `chave_nome` (sem acento, espaço, números e LTDA/EIRELI/ME/SA no fim) e `parecido` ≥ 0,8 (igual, um começa com o outro, ou SequenceMatcher). Exceções: `"apelidos"` em `cadastro/empresas/{id}/servicos_tomados.json` (`{nome no Domínio: nome ou CNPJ da nota}`).
- Relação por nota (`conferir_por_nota`): mesmo número e mesmo fornecedor (ou mesmo número e mesmo valor); número só no fim ("15" da 2026000000015) com o mesmo fornecedor; sem número que bata, mesmo fornecedor e mesmo valor = DIVERGENTE "número: nota X x Domínio Y". Depois compara valor e ISS retido, IRRF, CRF e INSS. Nota sem linha: NÃO LANÇADA, dizendo se o Domínio tem outra nota do mesmo fornecedor. Linha sem nota: SEM ARQUIVO, com "talvez ARQUIVO (não lido)" quando um arquivo escaneado ou .jpeg tem o número no nome.
- Relação por fornecedor: a soma das notas do fornecedor = valor contábil; se não der, procura as notas que somam o valor (as outras ficam NÃO LANÇADA, "bate sem esta nota"); sem combinação, todas DIVERGENTE com a soma.
- CSV com todas as linhas ("Exportar CSV").

## Pendente
- Relação com ISS retido: ainda sem exemplo do Domínio com valor na linha do ISS (a posição de base, alíquota e valor é a mesma do IRRF).
- PDFs escaneados e .jpeg: só "conferir manualmente" (sem OCR).
