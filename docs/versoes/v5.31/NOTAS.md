# v5.31: apontamentos de todas as empresas (design novo, etapa 10)

**Data:** 28/12/2026 · **PR:** este

## O que mudou
Tela nova, **Apontamentos**, em Análise:
- "Conferir agora" roda as mesmas conferências do Fechar o mês em lote e junta os erros e avisos numa lista só, os erros primeiro.
- Filtros por erro, aviso, empresa e automação. O que está sem arquivo não entra na lista: a tela diz quantas automações são.
- O detalhe mostra o texto inteiro e abre a automação da empresa.
- **Marcar corrigido** tira da lista. Se a próxima conferência ainda achar o mesmo, ele volta com um aviso.
- **Descartar com motivo** tira daquela competência. Os descartados ficam numa vista própria, com o motivo, e podem voltar para a lista.
- **Desfazer** volta a última decisão. J e K, ou as setas, andam na lista.
- "Copiar lista" copia o que está na tela.

## Arquivo novo
As decisões ficam no `apontamentos.json`, na pasta dos dados da Central, só neste computador. Nenhum arquivo que já existia mudou. Se ele não puder ser lido, a tela avisa e não grava por cima.

O apontamento é reconhecido pela empresa, pela automação e pelo texto. Se um valor mudar, ele aparece de novo, mesmo que o anterior tenha sido descartado.

As conferências não mudaram. **Versão** da Central nativa: 5.31.0.

## Testes
- `erros_primeiro_e_so_o_que_e_apontamento`, `a_decisao_fica_gravada_por_competencia`, `arquivo_estragado_nao_e_gravado_por_cima`.
- Tela conferida no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
