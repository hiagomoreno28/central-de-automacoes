# v5.32: andamento do robô da Folha (design novo, etapa 11)

**Data:** 28/12/2026 · **PR:** este

## O que mudou
Em Relatórios da Folha, o lado direito passa a ter três vistas:
- **Andamento** (abre ao Iniciar): a empresa e o relatório de agora, o passo, a barra com quantos relatórios terminaram e a lista por empresa, com o arquivo salvo, o que não tinha dados e o que deu erro.
- **Registro:** o mesmo texto de antes, agora com a altura inteira.
- **Receita:** abre com o duplo clique no relatório, como antes.

Com o robô trabalhando, a tela avisa para não usar o teclado nem o mouse. Na simulação, ela diz que nada foi enviado ao Domínio.

Na janela pequena, em Relatórios da Folha e em Emitir balancete, o lado direito desce para baixo do esquerdo.

**O robô não mudou:** os passos, as esperas, o Parar e o que ele grava são os mesmos. O andamento é montado com as linhas do registro. Pausar, tentar de novo e pular empresa ficam para um PR próprio, testado no Domínio.

**Versão** da Central nativa: 5.32.0.

## Testes
- `tudo_salvo`, `erro_e_sem_dados_ficam_na_empresa_certa`, `interrompido_nao_e_concluido`, `mostra_o_que_esta_rodando`.
- Tela conferida no Linux com empresas fictícias, em Simular e com erro, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows, com o robô de verdade no Domínio.
