# v5.27: linha do tempo por departamento (design novo, etapa 6)

**Data:** 28/12/2026 · **PR:** este

## O que mudou
- **Linha do tempo** na tela de Prazos, no lugar do quadro "previsão contra meta e limite". Cada departamento mostra os dias em que houve trabalho e os dias em que alguma tarefa ficou esperando ou com erro, com a meta, o limite, a previsão e quantas estão atrasadas.
- O mouse em cima de uma faixa mostra os dias e as tarefas.
- É só por departamento: a Central não guarda responsável (decisão do escritório em 28/12/2026). Nada mudou no que é gravado.
- No gráfico "Tarefas que faltam", os nomes dos limites e as datas do mês seguinte não ficam mais um em cima do outro.
- **Versão** da Central nativa: 5.27.0.

## Testes
- `dias_de_trabalho_e_de_espera`.
- Tela conferida no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
