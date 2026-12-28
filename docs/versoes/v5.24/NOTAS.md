# v5.24: tela do Mês (design novo, etapa 4)

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Quatro indicadores** no topo: empresas fechadas, atrasadas, com erro e o prazo mais perto. Só o que está fora do normal fica em vermelho. Saiu o anel da porcentagem.
- **Prazos dos departamentos** em faixas mais finas, com a meta e o limite escritos ao lado. Quem passou do limite com tarefa em aberto aparece como "venceu".
- **Checklists no próprio cartão do quadro:** os três próximos passos que faltam podem ser marcados ali. O cartão muda de coluna sozinho e fica em cima, para continuar marcando. Todos os passos continuam no painel da tarefa.
- **Atrasadas primeiro** em cada coluna, com o motivo ou o prazo escrito no cartão.
- **Grade:** segunda visão do mês, com uma linha por empresa e uma coluna por tarefa, os filtros "O que falta" e "Travadas" e a lista "Precisa de você". A visão escolhida continua na próxima vez que abrir a Central.
- **Fechar em lote** também no topo do Mês.
- Na janela estreita, clicar numa tarefa abre o painel dela (antes nada acontecia), e a faixa da tarefa em cima das automações não sobrepõe mais os textos.
- As situações, os prazos e os arquivos gravados não mudaram.
- **Versão** da Central nativa: 5.24.0.

## Testes
- `numeros_do_mes`, `cartao_mostra_os_proximos_passos`, `colunas_por_departamento_sem_repetir` e `filtro_da_grade`.
- Tela conferida no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
