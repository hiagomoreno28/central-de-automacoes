# v5.21: temas claro e escuro (design novo, etapa 1)

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Cores novas, grafite e jade**, com tema claro e escuro. A Central segue o tema do Windows, e o item "Tema" no pé do menu escolhe claro ou escuro.
- **Cor com significado:** vermelho só para erro ou atraso, âmbar para espera, verde para feito e para o botão principal. Os departamentos deixaram de ter cor própria.
- **Situações com ícone e texto**, para não depender da cor.
- **Desfazer:** ao mudar a situação ou marcar um passo de uma tarefa, um aviso embaixo da tela deixa voltar atrás.
- **Valores alinhados:** os algarismos têm todos a mesma largura.
- As regras das automações, os TXT, o robô e os arquivos de dados não mudaram.
- **Versão** da Central nativa: 5.21.0.

## Testes
- `textos_legiveis_nos_dois_temas` confere o contraste dos textos nos dois temas.
- `restaurar_desfaz_so_o_que_ninguem_mexeu_depois` confere o Desfazer.
- Os testes de paridade das automações continuam passando sem mudança.
- Telas conferidas no Linux, nos dois temas, com empresas fictícias.

## Pendente
- Conferir no Windows, com a escala de tela do escritório.
- Próximas etapas do design: Importação de Extrato (bancos e dias), Mês, Empresas, Gargalos, e as demais telas.
