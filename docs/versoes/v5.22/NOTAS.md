# v5.22: bancos da Importação de Extrato em lista (design novo, etapa 2)

**Data:** 23/12/2026 · **PR:** este

## O que mudou
- **Bancos e fundos numa lista na vertical**, com rolagem própria. Lado a lado, com muitos bancos, eles e os botões "Escolher..." saíam da tela.
- **Busca** por nome ou conta e filtro **Falta resolver**.
- **Situação de cada banco na lista:** pendentes, falta arquivo, dias com diferença, pronto ou TXT gerado. A Central lê os arquivos dos outros bancos em segundo plano, sem gravar nada, e a tela continua respondendo.
- **Setas** para o banco anterior e o próximo.
- O botão principal diz o próximo passo: "Resolver N pendentes" ou, sem nada pendente, "Conferir e gerar", que vai direto para a conciliação.
- Conta sem extrato (cartão e fundo) não aparece mais como "OFX não encontrado".
- O registro quebra as linhas compridas.
- As regras, o TXT e os arquivos gravados não mudaram.
- **Versão** da Central nativa: 5.22.0.

## Testes
- `busca_por_nome_sem_acento_e_por_conta`, `falta_resolver_mantem_o_escolhido` e `situacao_de_cada_banco`.
- Tela conferida no Linux com 14 bancos e fundos fictícios, nos dois temas e com a janela no tamanho mínimo.

## Pendente
- Conferir no Windows, com os arquivos na pasta de verdade, quanto tempo a leitura dos outros bancos leva.
