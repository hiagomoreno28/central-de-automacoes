# v5.29: simular e gerar TXT (design novo, etapa 8)

**Data:** 28/12/2026 · **PR:** este

## O que mudou
Na EFD ICMS, na EFD Contribuições, no Estoque e na Recuperação Judicial:
- **Passos na tela:** empresa e competência, simular, avisos e gerar TXT, com uma frase dizendo a situação e que nada foi gravado.
- **Um botão principal por vez:** "Simular" até a simulação sair e, depois, "Gerar TXT". O "Gerar TXT" só libera depois de uma simulação sem erro. Ele continua simulando de novo e perguntando antes de gravar.
- Trocar a empresa, a competência ou um valor digitado pede outra simulação.
- **Avisos** em uma lista, no começo. Eles continuam sem impedir o TXT.
- **Lançamentos do TXT** em tabela com o total, os valores do mês e os arquivos lidos ao lado. O registro continua embaixo.
- O erro da simulação aparece na situação, e não só no registro.
- Depois de gerar, o botão "Abrir a pasta" leva ao arquivo.
- **Ctrl+Enter** simula.
- O cálculo, as conferências e o conteúdo do TXT não mudaram.
- **Versão** da Central nativa: 5.29.0.

## Testes
- `lancamentos_como_no_txt`, `gerar_so_depois_de_simular_os_mesmos_dados`, `erro_comprido_mostra_o_comeco`.
- Os testes que comparam o TXT com o da versão antiga continuam passando.
- Telas conferidas no Linux com empresas fictícias, nos dois temas e em janela pequena.

## Pendente
- Conferir no Windows, inclusive o "Abrir a pasta".
