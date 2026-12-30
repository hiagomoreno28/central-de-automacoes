# v5.40: Contas cadastradas por lado e das mais novas

**Data:** 30/12/2026 · **PR:** este

## O que mudou
- **Crédito e débito separados** na tela "Contas cadastradas" da Importação de Extrato (pedido do escritório): abas Todas, Crédito · entradas e Débito · saídas, com a contagem de cada uma.
- **Mais novas primeiro:** a conta cadastrada ou corrigida por último fica no topo, com a data e a hora. O filtro mostra só as de hoje ou as dos últimos 7 dias.
- **O cadastro guarda `cadastrada` e `lado`** em cada conta gravada pela tela. Corrigir a conta atualiza a data e mantém o lado.
- **Contas de antes desta versão** ficam no fim, como "sem data". O lado delas sai da regra do extrato (só entradas ou só saídas) ou dos lançamentos do mês aberto; sem isso, aparecem só em Todas, e a tela diz quantas são.
- **"N por gravar"** aparece ao lado dos filtros, porque uma alteração digitada pode estar fora da lista filtrada.
- **Versão** da Central nativa: 5.40.0. As contas usadas e o TXT não mudam.

## Testes
- `contas_cadastradas_por_lado_e_das_mais_novas`, com dados fictícios.
- Tela vista no container (Linux), com empresa fictícia.

## Pendências
- Gravar de novo uma conta que tem `prefixo` tira o prefixo dela, como já acontecia antes.
