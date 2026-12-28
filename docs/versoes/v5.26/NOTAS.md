# v5.26: Gargalos com o mapa por empresa (design novo, etapa 6)

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Mapa por empresa:** uma linha por empresa e uma coluna por mês, com o dia em que ela fechou. Quanto mais tarde, mais forte a cor. A empresa que mais demora vem primeiro.
- O dia só aparece com todas as tarefas do mês feitas. Antes disso a casa mostra quantas faltam; sem nenhuma marcação, um traço.
- **O que mais segura:** a tarefa que ficou aguardando ou com erro em mais meses, com o motivo anotado, se houver. Clicar abre a tarefa no Mês; clicar na empresa abre o checklist dela.
- **Previsão do mês** em uma frase, com o botão "Ver os prazos".
- **Mostrar detalhes** abre o que a tela já tinha: quem você está esperando agora, para onde vai o tempo e o que se repete.
- A previsão agora diz "a Folha", e não "o Folha".
- Nada mudou no que é gravado.
- **Versão** da Central nativa: 5.26.0.

## Testes
- `como_a_empresa_ficou_no_mes` e `a_tarefa_que_mais_segura`.
- Tela conferida no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows.
- Linha do tempo por departamento: vem na v5.27.
