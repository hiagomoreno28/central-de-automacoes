# v5.25: tela de Empresas (design novo, etapa 5)

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Lista só com as empresas:** cada linha mostra o nome, quantas tarefas do mês estão feitas e se há erro ou atraso. Entra no lugar dos cartões em páginas e das abas de empresas; a lista rola.
- **Clicar na empresa abre o checklist dela ao lado**, por departamento, com o prazo de cada um. Clicar em outra troca; "Fechar", Esc ou clicar de novo na mesma fecha.
- **No checklist:** "Abrir" leva à automação e "Marcar feita" conclui a tarefa manual. Clicar numa tarefa manual mostra os passos para marcar ali mesmo, com Desfazer. Clicar numa automação abre a tarefa no Mês.
- **Últimos 6 meses** virou uma aba da empresa.
- Os botões Pasta, Validar e Cadastro continuam no topo da empresa. A pasta aparece ao passar o mouse no botão.
- Saiu o cartão "Dados rápidos" (pasta, quantas automações e checklists, origem do cadastro).
- Na janela estreita, a empresa aberta ocupa o lugar da lista, com "Empresas" para voltar.
- **Versão** da Central nativa: 5.25.0.

## Testes
- `resumo_da_empresa` e `detalhe_mostra_o_que_falta`. Saíram os testes da grade em páginas, que deixou de existir.
- Tela conferida no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
