# v5.28: busca e atalhos de teclado (design novo, etapa 7)

**Data:** 28/12/2026 · **PR:** este

## O que mudou
- **Busca (Ctrl+K):** com o campo vazio, mostra Atrasadas, Aguardando e Com erro, com quantas tarefas há em cada um. Cada tarefa aparece com o ícone da situação dela. "Fechar o mês em lote" também é encontrado.
- **Esc na busca** limpa o texto na primeira vez e fecha na segunda. Ao fechar, o cursor volta para o campo em que estava.
- **Atalhos do menu:** Ctrl+1 Mês, Ctrl+2 Empresas, Ctrl+3 Gargalos, Ctrl+4 Prazos, Ctrl+5 Comparar e Ctrl+vírgula Configurações. O mouse em cima do item mostra o atalho.
- **Esc nas telas** fecha a tarefa aberta no Mês, a empresa aberta em Empresas e o dia aberto na Importação de Extrato. No dia, as setas para os lados vão ao dia anterior e ao próximo com diferença.
- Esc e setas só valem para a tela quando não há texto sendo digitado, lista aberta nem janela por cima.
- **Versão** da Central nativa: 5.28.0.

## Corrigido
- Buscar "com erro" tratava "com" como nome e não achava as tarefas.
- Esc para fechar a busca fechava também a empresa aberta atrás dela.

## Testes
- `esc_primeiro_sai_do_campo`, `esc_limpa_e_depois_fecha`, `sugestoes_viram_o_filtro`.
- Telas conferidas no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
